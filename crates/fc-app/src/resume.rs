//! Reopens each project where the user left it (DR1.2), keeps the list of recently opened boards (DR1.4.4) and
//! remembers which boards the user locked for editing (DR13.4).
//!
//! The data is `fc_core::view_state` for the local person, in `<root>/view-state.json`. It is view state, not
//! content: no command, no undo. At startup [`start`] opens the board the user had open last, with its camera, and
//! locks the boards that were locked; the cameras of the other boards are handed to the canvas once the window has
//! its real size; it also opens the rows of the projects tree and the side panels the way they were left. Every
//! frame [`track`] notices board changes, camera moves, locks and changes of the side panels; at most once per
//! [`SAVE_DELAY`] it queues the file for the save thread (`autosave.rs`, the one thread that writes the project's
//! files), so the UI thread never waits on the disk. [`save_on_exit`] queues the last state without waiting for the
//! delay, and the window's close waits for the save thread, so what the person did in their last second is kept.
//!
//! MCP: `view_state_read` reads the same file; `board_open` and `view_set` take an agent where the user left off.

use crate::app::FrankApp;
use crate::autosave::LocalFile;
use crate::canvas::{CanvasState, Camera};
use eframe::egui;
use fc_core::author::unix_ms_now;
use fc_core::ids::PersonId;
use fc_core::kinds::comment::inbox::{self, CommentsMarked, CommentsRead};
use fc_core::view_state::{BoardCamera, CommentRead, Recent, RecentRemoved, SidebarView, ViewState};
use fc_core::{BoardId, Id};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// How long after a change the file is written; changes in between are written together.
const SAVE_DELAY: Duration = Duration::from_secs(1);
/// Frames during which the restored startup camera is applied again, while the window settles to its real size.
const SETTLE_FRAMES: u8 = 10;
/// Zoom limits of a restored camera (the canvas camera's limits).
const MIN_ZOOM: f32 = 0.05;
const MAX_ZOOM: f32 = 8.0;

/// What resuming remembers between frames. Lives in `DashboardState::resume`.
#[derive(Default)]
pub struct ResumeState {
    state: ViewState,
    /// The camera of the board opened at startup, applied again for `settle_frames` frames.
    startup_camera: Option<BoardCamera>,
    settle_frames: u8,
    /// The saved cameras of other boards were given to the canvas (needs the settled canvas size).
    has_seeded_cameras: bool,
    /// The board seen last frame, to notice when another one opens.
    last_board: Option<BoardId>,
    /// The camera seen last frame (board, offset, zoom, canvas size), to notice a move.
    last_camera: Option<(BoardId, [f32; 2], f32, [f32; 2])>,
    /// The open tree rows and panels seen last frame, to notice a change.
    last_sidebar: Option<SidebarSeen>,
    /// When the pending change gets queued for the save thread. `None` = nothing waits.
    save_at: Option<Instant>,
    /// The text last queued, so an unchanged state isn't queued again.
    last_written: String,
}

/// What the side panels looked like: the open rows of the projects tree and the open panels.
struct SidebarSeen {
    expanded: HashSet<BoardId>,
    panels: crate::topbar::OpenPanels,
}

/// Loads the view state and opens the board the user left open, with its camera, as Settings › General asks:
/// Home instead when "Open on start" says so, and no saved camera when "Restore zoom and position" is off. Called
/// once from `FrankApp::new`.
pub fn start(app: &mut FrankApp) {
    let mut state = ViewState::load(&app.root);
    state.prune(&app.ws);
    let prefs = crate::prefs::get();
    let person = state.person(PersonId::LOCAL).cloned().unwrap_or_default();
    crate::present::restore_locks(app, &person.locked_boards);
    if let Some(project) = person.last_project.filter(|project| app.ws.projects.contains(project)) {
        app.open_board(person.resume_board(&app.ws, project));
    }
    apply_sidebar(app, &person.sidebar);
    let camera = person.camera(app.current).filter(|camera| prefs.restores_board_view && is_valid(camera));
    if let Some(camera) = camera {
        app.canvas.startup_frames = 0;
        app.canvas.fit_requested = false;
        apply_camera(&mut app.canvas, camera);
        app.dashboard_ui.resume.startup_camera = Some(camera);
        app.dashboard_ui.resume.settle_frames = SETTLE_FRAMES;
    }
    let resume = &mut app.dashboard_ui.resume;
    resume.last_written = state.to_json();
    resume.state = state;
    resume.last_board = Some(app.current);
    // Without a restored view the other boards open fitted too, as if never seen.
    resume.has_seeded_cameras = !prefs.restores_board_view;
    match prefs.opens_on_start {
        crate::prefs::StartPlace::LastBoard => {}
        crate::prefs::StartPlace::Home => crate::dashboard::open(app),
        crate::prefs::StartPlace::NewBoard => open_new_board(app, person.last_project),
    }
}

/// Opens the rows of the projects tree and the side panels the way the person left them. A panel they never touched
/// keeps its default.
fn apply_sidebar(app: &mut FrankApp, sidebar: &SidebarView) {
    let exists = |board: &BoardId| app.ws.board(*board).is_some();
    let open_rows: Vec<BoardId> = sidebar.expanded.iter().copied().filter(exists).collect();
    app.projects_ui.expanded.extend(open_rows);
    if let Some(is_open) = sidebar.is_projects_open {
        app.show_projects = is_open;
    }
    if let Some(is_open) = sidebar.is_inspector_open {
        app.show_inspector = is_open;
    }
}

/// Opens Settings' "A new board" start: an empty board at the root of `project` (the one opened last, else the
/// first project), made with the same command as the canvas's New board. Home when there is no project.
fn open_new_board(app: &mut FrankApp, project: Option<BoardId>) {
    let project = project.filter(|project| app.ws.projects.contains(project)).or(app.ws.projects.first().copied());
    let Some(project) = project else {
        crate::dashboard::open(app);
        return;
    };
    let create = fc_core::command::BoardCreate {
        parent: project,
        name: "New board".into(),
        kind: fc_core::BoardKind::Board,
        at: None,
        wall: None,
        index: None,
    };
    let Ok(outcome) = app.dispatch(fc_core::Command::BoardCreate(create)) else {
        crate::dashboard::open(app);
        return;
    };
    let Some(&board) = outcome.boards.first() else { return };
    if let Some(update) = crate::prefs::new_board_update(board) {
        // The new board's grid and zoom; a refusal only leaves the defaults.
        let _ = app.dispatch(fc_core::Command::Board(fc_core::board::BoardCommand::Update(update)));
    }
    app.open_board(board);
}

/// Follows board changes and camera moves and saves them. Called once per frame, after the canvas.
pub fn track(app: &mut FrankApp, ctx: &egui::Context) {
    settle_startup_camera(app, ctx);
    seed_cameras(app);
    note_board_change(app);
    note_camera_move(app);
    note_lock_change(app);
    note_sidebar_change(app);
    save_when_due(app, ctx);
}

/// Closing the window: queues the state as it is now, without waiting for [`SAVE_DELAY`], even when it looks
/// unchanged (a first save may have made the folder since the last attempt). The save thread writes it before the
/// window is gone.
pub fn save_on_exit(app: &mut FrankApp) {
    // A board opened, a lock set or a panel changed after the last frame's `track` is part of it too.
    note_board_change(app);
    note_lock_change(app);
    note_sidebar_change(app);
    let json = refreshed_json(app);
    queue_save(app, json);
}

/// Opens `project` where the user left it: its last board (which restores that board's camera), or its root.
pub fn open_project(app: &mut FrankApp, project: BoardId) {
    let board = match app.dashboard_ui.resume.state.person(PersonId::LOCAL) {
        Some(person) => person.resume_board(&app.ws, project),
        None => project,
    };
    app.open_board(board);
}

/// Records that the large editor opened a document (a page item), for the dashboard's Recent row.
pub fn note_document_opened(app: &mut FrankApp, board: BoardId, item: Id) {
    let resume = &mut app.dashboard_ui.resume;
    resume.state.person_mut(PersonId::LOCAL).record_document(board, item, unix_ms_now());
    resume.save_at.get_or_insert_with(|| Instant::now() + SAVE_DELAY);
}

/// Takes `project` off the local person's recent list (Home's "Remove from recents", MCP `recent_remove`). The
/// file is written with the next save. Refuses a project that doesn't exist.
pub fn forget_recent_project(app: &mut FrankApp, project: BoardId) -> Result<RecentRemoved, String> {
    if !app.ws.projects.contains(&project) {
        return Err(format!("project {project} does not exist"));
    }
    let resume = &mut app.dashboard_ui.resume;
    let removed = resume.state.person_mut(PersonId::LOCAL).forget_recent_project(&app.ws, project);
    if removed > 0 {
        resume.save_at.get_or_insert_with(|| Instant::now() + SAVE_DELAY);
    }
    Ok(RecentRemoved { removed })
}

/// Marks comment threads of the open board or another board read for the local person (opening a thread, the
/// comments panel, MCP `comment_read`). The file is written with the next save. Refuses a thread that isn't one.
pub fn mark_comments_read(app: &mut FrankApp, read: &CommentsRead) -> Result<CommentsMarked, String> {
    if app.ws.board(read.board).is_none() {
        return Err(format!("board {} does not exist", read.board));
    }
    let doc = if read.board == app.current { Some(&app.doc) } else { app.ws.board(read.board).map(|board| &board.doc) };
    let Some(doc) = doc else { return Err(format!("board {} does not exist", read.board)) };
    let resume = &mut app.dashboard_ui.resume;
    let marked = inbox::mark_read(resume.state.person_mut(PersonId::LOCAL), doc, read)?;
    if marked.marked > 0 {
        resume.save_at.get_or_insert_with(|| Instant::now() + SAVE_DELAY);
    }
    Ok(marked)
}

/// The local person's comment read marks, for the comments panel and the pins.
pub fn comment_reads(resume: &ResumeState) -> &[CommentRead] {
    resume.state.person(PersonId::LOCAL).map_or(&[], |person| person.comment_reads.as_slice())
}

/// The local person's recent boards and documents, newest first.
pub fn recent(app: &FrankApp) -> &[Recent] {
    app.dashboard_ui.resume.state.person(PersonId::LOCAL).map_or(&[], |person| person.recent.as_slice())
}

/// The local person's view state, if any was recorded.
#[cfg(test)]
pub fn person(app: &FrankApp) -> Option<&fc_core::view_state::PersonView> {
    app.dashboard_ui.resume.state.person(PersonId::LOCAL)
}

fn is_valid(camera: &BoardCamera) -> bool {
    camera.center.x.is_finite() && camera.center.y.is_finite() && camera.zoom.is_finite() && camera.zoom > 0.0
}

fn apply_camera(canvas: &mut CanvasState, camera: BoardCamera) {
    let rect = canvas.rect;
    canvas.cam.zoom = camera.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    canvas.cam.center_on(rect, camera.center);
}

/// A canvas camera as a saved camera: the world point at the centre of the canvas, and the zoom.
fn board_camera(board: BoardId, camera: Camera, canvas_rect: egui::Rect) -> BoardCamera {
    let center = camera.to_world(canvas_rect, canvas_rect.center());
    BoardCamera { board, center, zoom: camera.zoom }
}

/// Keeps the startup camera in place while the window settles, unless the user already moves the view.
fn settle_startup_camera(app: &mut FrankApp, ctx: &egui::Context) {
    let resume = &mut app.dashboard_ui.resume;
    let Some(camera) = resume.startup_camera else { return };
    let is_user_moving = ctx.input(|input| input.pointer.any_down() || input.smooth_scroll_delta != egui::Vec2::ZERO);
    if resume.settle_frames == 0 || is_user_moving {
        resume.startup_camera = None;
        resume.settle_frames = 0;
        return;
    }
    resume.settle_frames -= 1;
    apply_camera(&mut app.canvas, camera);
}

/// Gives the canvas the saved cameras of the other boards, once its size is settled.
fn seed_cameras(app: &mut FrankApp) {
    let resume = &mut app.dashboard_ui.resume;
    let is_settled = app.canvas.startup_frames == 0 && resume.startup_camera.is_none();
    if resume.has_seeded_cameras || !is_settled {
        return;
    }
    resume.has_seeded_cameras = true;
    let Some(person) = resume.state.person(PersonId::LOCAL) else { return };
    let rect = app.canvas.rect;
    for saved in person.cameras.iter().filter(|saved| saved.board != app.current && is_valid(saved)) {
        let mut camera = app.canvas.cam;
        camera.zoom = saved.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        camera.center_on(rect, saved.center);
        app.canvas.cameras.entry(saved.board).or_insert(camera);
    }
}

fn note_board_change(app: &mut FrankApp) {
    let resume = &mut app.dashboard_ui.resume;
    if resume.last_board == Some(app.current) {
        return;
    }
    resume.last_board = Some(app.current);
    let project = app.ws.project_of(app.current);
    resume.state.person_mut(PersonId::LOCAL).record_open(project, app.current, unix_ms_now());
    resume.save_at.get_or_insert_with(|| Instant::now() + SAVE_DELAY);
}

fn note_camera_move(app: &mut FrankApp) {
    let cam = app.canvas.cam;
    let size = app.canvas.rect.size();
    let seen = (app.current, [cam.offset.x, cam.offset.y], cam.zoom, [size.x, size.y]);
    let resume = &mut app.dashboard_ui.resume;
    if resume.last_camera == Some(seen) {
        return;
    }
    let is_first_frame = resume.last_camera.is_none();
    resume.last_camera = Some(seen);
    if !is_first_frame {
        resume.save_at.get_or_insert_with(|| Instant::now() + SAVE_DELAY);
    }
}

/// Notices a board locked or unlocked for editing (DR13.4), which `present` keeps for the open window, and saves it
/// with the rest of the view state.
fn note_lock_change(app: &mut FrankApp) {
    let locked = crate::present::locked_boards(&app.present_ui);
    let resume = &mut app.dashboard_ui.resume;
    let saved = resume.state.person(PersonId::LOCAL).map_or(&[][..], |person| person.locked_boards.as_slice());
    let is_same = saved.len() == locked.len() && saved.iter().all(|board| locked.contains(board));
    if is_same {
        return;
    }
    resume.state.person_mut(PersonId::LOCAL).set_locked_boards(locked.iter().copied());
    resume.save_at.get_or_insert_with(|| Instant::now() + SAVE_DELAY);
}

/// Notices a row of the projects tree opening or closing, or a side panel being shown or put away. The first frame
/// only looks: what it sees is what [`start`] loaded.
fn note_sidebar_change(app: &mut FrankApp) {
    let panels = crate::topbar::open_panels(app);
    let expanded = &app.projects_ui.expanded;
    let resume = &mut app.dashboard_ui.resume;
    if resume.last_sidebar.as_ref().is_some_and(|seen| seen.panels == panels && seen.expanded == *expanded) {
        return;
    }
    let is_first_frame = resume.last_sidebar.is_none();
    resume.last_sidebar = Some(SidebarSeen { expanded: expanded.clone(), panels });
    if is_first_frame {
        return;
    }
    let mut open_rows: Vec<BoardId> = expanded.iter().copied().collect();
    open_rows.sort_unstable();
    let sidebar = SidebarView {
        expanded: open_rows,
        is_projects_open: Some(panels.projects),
        is_inspector_open: Some(panels.inspector),
    };
    resume.state.person_mut(PersonId::LOCAL).sidebar = sidebar;
    resume.save_at.get_or_insert_with(|| Instant::now() + SAVE_DELAY);
}

/// Queues the view state when its delay is over; until then asks for one repaint at that time.
fn save_when_due(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(save_at) = app.dashboard_ui.resume.save_at else { return };
    let now = Instant::now();
    if now < save_at {
        ctx.request_repaint_after(save_at - now);
        return;
    }
    let json = refreshed_json(app);
    if json == app.dashboard_ui.resume.last_written {
        return;
    }
    queue_save(app, json);
}

/// The view state as the file holds it, with the cameras of the boards as they are now. Clears the pending save.
fn refreshed_json(app: &mut FrankApp) -> String {
    let rect = app.canvas.rect;
    let current = board_camera(app.current, app.canvas.cam, rect);
    let resume = &mut app.dashboard_ui.resume;
    resume.save_at = None;
    let person = resume.state.person_mut(PersonId::LOCAL);
    for (board, camera) in &app.canvas.cameras {
        if *board != app.current {
            person.set_camera(board_camera(*board, *camera, rect));
        }
    }
    person.set_camera(current);
    resume.state.prune(&app.ws);
    resume.state.to_json()
}

/// Hands the view state's text to the save thread.
fn queue_save(app: &mut FrankApp, json: String) {
    app.dashboard_ui.resume.last_written = json.clone();
    app.write_local_file(LocalFile::ViewState, json);
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::view_state;
    use fc_core::{BoardKind, Command, V2, command, v2};
    use std::path::PathBuf;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fc-resume-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn opening_on_a_new_board_makes_one_in_the_last_project_and_opens_it() {
        let root = temp_root("new-board");
        let mut app = FrankApp::new(Some(root.clone()));
        let project = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Manor".into() })).unwrap();
        let project = project.boards[0];
        let boards_before = app.ws.boards.len();
        open_new_board(&mut app, Some(project));
        assert_eq!(app.ws.boards.len(), boards_before + 1, "one new board");
        assert_ne!(app.current, project, "the new board is open");
        let opened = app.ws.board(app.current).unwrap();
        assert_eq!(opened.parent, Some(project));
        assert_eq!(opened.kind, BoardKind::Board);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A saved workspace with a project "Manor" holding "Cellar", and the app that has it open.
    fn manor(root: &std::path::Path) -> (BoardId, BoardId) {
        let mut ws = fc_core::Workspace::default();
        let manor = ws.add_project("Manor");
        let cellar = ws.add_child(manor, "Cellar", BoardKind::Board, V2::ZERO).unwrap();
        fc_core::project::save(root, &ws).unwrap();
        (manor, cellar)
    }

    #[test]
    fn the_app_starts_on_the_board_and_camera_the_user_left() {
        let root = temp_root("start");
        let (manor, cellar) = manor(&root);
        let mut state = ViewState::default();
        let person = state.person_mut(PersonId::LOCAL);
        person.record_open(manor, cellar, 1);
        person.set_camera(BoardCamera { board: cellar, center: v2(500.0, 300.0), zoom: 2.0 });
        view_state::write(&root, &state.to_json()).unwrap();

        let app = FrankApp::new(Some(root.clone()));

        assert_eq!(app.current, cellar, "`FrankApp::new` resumes");
        assert_eq!(app.canvas.cam.zoom, 2.0);
        let center = app.canvas.cam.to_world(app.canvas.rect, app.canvas.rect.center());
        assert!((center.x - 500.0).abs() < 0.01 && (center.y - 300.0).abs() < 0.01, "{center:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_camera_moved_in_the_last_second_is_saved_when_the_app_quits() {
        let root = temp_root("quit-camera");
        let (_, cellar) = manor(&root);
        let mut app = FrankApp::new(Some(root.clone()));
        let ctx = egui::Context::default();
        app.open_board(cellar);
        track(&mut app, &ctx);
        app.canvas.cam.zoom = 3.0;
        track(&mut app, &ctx);
        assert!(app.dashboard_ui.resume.save_at.is_some(), "the move still waits for its delay");

        eframe::App::on_exit(&mut app);

        let saved = ViewState::load(&root);
        let person = saved.person(PersonId::LOCAL).expect("the person's view was saved");
        assert_eq!(person.camera(cellar).map(|camera| camera.zoom), Some(3.0), "the last move is on disk");
        assert_eq!(person.last_project, Some(app.ws.project_of(cellar)));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_board_locked_for_editing_is_still_locked_after_a_restart_until_it_is_unlocked() {
        let root = temp_root("lock");
        let (manor, cellar) = manor(&root);
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(root.clone()));
        app.open_board(cellar);
        crate::present::set_locked(&mut app, true);
        // No frame between the lock and closing the window: the exit saves it by itself.
        eframe::App::on_exit(&mut app);
        drop(app);

        let mut restarted = FrankApp::new(Some(root.clone()));
        assert_eq!(restarted.current, cellar, "it resumes at the board that was left, the locked one");
        assert!(crate::present::is_board_locked(&restarted, cellar), "the lock came back");
        assert!(!crate::present::is_board_locked(&restarted, manor), "only the locked board");
        crate::present::set_locked(&mut restarted, false);
        track(&mut restarted, &ctx);
        eframe::App::on_exit(&mut restarted);
        drop(restarted);

        let unlocked = FrankApp::new(Some(root.clone()));
        assert!(!crate::present::is_board_locked(&unlocked, cellar), "unlocking is remembered too");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_project_the_app_could_not_open_keeps_its_view_state() {
        let root = temp_root("unreadable");
        let (_, cellar) = manor(&root);
        let mut state = ViewState::default();
        state.person_mut(PersonId::LOCAL).set_locked_boards([cellar]);
        let saved_text = state.to_json();
        view_state::write(&root, &saved_text).unwrap();
        std::fs::write(fc_core::project::workspace_path(&root), "{\"version\": 999}").unwrap();
        let mut app = FrankApp::new(Some(root.clone()));
        let ctx = egui::Context::default();
        app.canvas.cam.zoom = 2.0;
        track(&mut app, &ctx);

        eframe::App::on_exit(&mut app);

        let on_disk = std::fs::read_to_string(view_state::view_state_path(&root)).unwrap();
        assert_eq!(on_disk, saved_text, "the sample the window shows doesn't replace the user's view state");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_app_opens_the_tree_rows_and_panels_the_way_the_user_left_them() {
        let root = temp_root("sidebar-start");
        let (manor, _cellar) = manor(&root);
        let mut state = ViewState::default();
        state.person_mut(PersonId::LOCAL).sidebar = SidebarView {
            expanded: vec![manor, 9_999],
            is_projects_open: Some(false),
            is_inspector_open: Some(true),
        };
        view_state::write(&root, &state.to_json()).unwrap();

        let app = FrankApp::new(Some(root.clone()));

        assert!(app.projects_ui.expanded.contains(&manor), "the row that was open is open");
        assert!(!app.projects_ui.expanded.contains(&9_999), "a board that is gone is not");
        assert!(!app.show_projects, "the panel the user closed stays closed");
        assert!(app.show_inspector, "and the one they opened stays open");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_panel_the_user_never_touched_keeps_its_default() {
        let root = temp_root("sidebar-default");
        manor(&root);
        let empty_root = temp_root("sidebar-default-empty");
        let defaults = FrankApp::new(Some(empty_root.clone()));
        let app = FrankApp::new(Some(root.clone()));
        assert_eq!((app.show_projects, app.show_inspector), (defaults.show_projects, defaults.show_inspector));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&empty_root);
    }

    #[test]
    fn opening_a_row_or_closing_a_panel_is_recorded_and_the_first_frame_only_looks() {
        let root = temp_root("sidebar-track");
        let (manor, _cellar) = manor(&root);
        let mut app = FrankApp::new(Some(root.clone()));
        let ctx = egui::Context::default();
        track(&mut app, &ctx);
        assert!(app.dashboard_ui.resume.save_at.is_none(), "nothing changed since the start");
        let saved = |app: &FrankApp| person(app).map(|person| person.sidebar.clone()).unwrap_or_default();
        assert_eq!(saved(&app), SidebarView::default());

        app.projects_ui.expanded.insert(manor);
        app.show_projects = false;
        track(&mut app, &ctx);

        let sidebar = saved(&app);
        assert_eq!(sidebar.expanded, vec![manor]);
        assert_eq!(sidebar.is_projects_open, Some(false));
        assert!(app.dashboard_ui.resume.save_at.is_some(), "a change is written after the save delay");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn opening_a_project_goes_back_to_its_last_board() {
        let root = temp_root("open");
        let (manor, cellar) = manor(&root);
        let mut app = FrankApp::new(Some(root.clone()));
        let ctx = egui::Context::default();
        let lighthouse = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Lighthouse".into() }));
        let lighthouse = lighthouse.unwrap().boards[0];
        app.open_board(cellar);
        track(&mut app, &ctx);
        app.open_board(lighthouse);
        track(&mut app, &ctx);

        open_project(&mut app, manor);

        assert_eq!(app.current, cellar);
        let recent: Vec<BoardId> = recent(&app).iter().map(|entry| entry.target.board()).collect();
        assert_eq!(recent, vec![lighthouse, cellar]);
        assert_eq!(person(&app).and_then(|person| person.last_project), Some(lighthouse));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn removing_a_project_from_recents_keeps_the_other_projects_and_refuses_an_unknown_one() {
        let root = temp_root("forget");
        let (manor, cellar) = manor(&root);
        let mut app = FrankApp::new(Some(root.clone()));
        let ctx = egui::Context::default();
        let lighthouse = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Lighthouse".into() }));
        let lighthouse = lighthouse.unwrap().boards[0];
        app.open_board(cellar);
        track(&mut app, &ctx);
        app.open_board(lighthouse);
        track(&mut app, &ctx);

        let removed = forget_recent_project(&mut app, manor).unwrap();

        assert_eq!(removed.removed, 1);
        let recent: Vec<BoardId> = recent(&app).iter().map(|entry| entry.target.board()).collect();
        assert_eq!(recent, vec![lighthouse]);
        assert!(forget_recent_project(&mut app, 9_999).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
