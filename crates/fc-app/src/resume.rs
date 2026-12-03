//! Reopens each project where the user left it (DR1.2) and keeps the list of recently opened boards (DR1.4.4).
//!
//! The data is `fc_core::view_state` for the local person, in `<root>/view-state.json`. It is view state, not
//! content: no command, no undo. At startup [`start`] opens the board the user had open last, with its camera, and
//! the cameras of the other boards are handed to the canvas once the window has its real size; it also opens the
//! rows of the projects tree and the side panels the way they were left. Every frame [`track`] notices board
//! changes, camera moves and changes of the side panels; at most once per [`SAVE_DELAY`] it writes the file on a
//! worker thread, so the UI thread never waits on the disk.
//!
//! MCP: `view_state_read` reads the same file; `board_open` and `view_set` take an agent where the user left off.

use crate::app::FrankApp;
use crate::canvas::{CanvasState, Camera};
use eframe::egui;
use fc_core::author::unix_ms_now;
use fc_core::ids::PersonId;
use fc_core::view_state::{self, BoardCamera, Recent, RecentRemoved, SidebarView, ViewState};
use fc_core::{BoardId, Id};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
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
    /// When the pending change gets written. `None` = nothing to write.
    save_at: Option<Instant>,
    last_written: String,
    writer: Option<Sender<String>>,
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
    note_sidebar_change(app);
    save_when_due(app, ctx);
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

/// Writes the view state when its delay is over; until then asks for one repaint at that time.
fn save_when_due(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(save_at) = app.dashboard_ui.resume.save_at else { return };
    let now = Instant::now();
    if now < save_at {
        ctx.request_repaint_after(save_at - now);
        return;
    }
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
    let json = resume.state.to_json();
    if json == resume.last_written {
        return;
    }
    if resume.writer.is_none() {
        resume.writer = spawn_writer(app.root.clone());
    }
    let Some(writer) = &resume.writer else { return };
    if writer.send(json.clone()).is_ok() {
        resume.last_written = json;
    }
}

/// A thread that writes the newest view state it receives. It ends when the app drops the sender.
// ponytail: a write still queued when the app quits is lost (at most `SAVE_DELAY` of camera moves).
fn spawn_writer(root: PathBuf) -> Option<Sender<String>> {
    let (sender, receiver) = mpsc::channel::<String>();
    let spawned = std::thread::Builder::new().name("fc-view-state".into()).spawn(move || {
        while let Ok(mut json) = receiver.recv() {
            // Only the newest state matters.
            while let Ok(newer) = receiver.try_recv() {
                json = newer;
            }
            // The project folder appears with the first save of the workspace; until then there is nowhere to write.
            if let Err(e) = view_state::write(&root, &json)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                eprintln!("frankencanvas: could not save {}: {e}", view_state::VIEW_STATE_FILE);
            }
        }
    });
    match spawned {
        Ok(_) => Some(sender),
        Err(e) => {
            eprintln!("frankencanvas: no thread to save the view state: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::{BoardKind, Command, V2, command, v2};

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
