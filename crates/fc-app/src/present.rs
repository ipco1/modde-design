//! Presenting a board (DR13.1–DR13.3) and locking editing (DR13.4).
//!
//! **Present:** full screen, no bars, panels or grid. The board, the selection (only the selected items are drawn)
//! or the board's zone frames (`fc_core::kinds::zone`, one slide each, in their slide order) fill the screen. The
//! arrow keys, Page Up/Down and Space go through the slides, a click on a card zooms to it and a click on empty
//! space goes back to the slide, Esc ends it. The camera the board had comes back afterwards. MCP: `present`.
//!
//! **Lock editing** is a view setting of this window, for the user at it, kept per board while the app runs (not a
//! board setting, which every collaborator and agent would share; DR13.4 says "for the current user"). A locked
//! board pans, zooms, presents and selects for inspection, but the canvas takes no edit input: no tool, no drag of
//! items, no edit keys on the selection,
//! no context menu entries that change the board. Agents can still edit it. MCP: `view_set` `editing_locked`.
//!
//! Neither changes the project, so neither is a `Command`.

use crate::app::FrankApp;
use crate::canvas::menu::{entry, toggle_entry};
use crate::shortcuts::{Binding, Group, Keys, Scope};
use crate::theme;
use eframe::egui::{self, Align2, Key, KeyboardShortcut, Modifiers, PointerButton, ViewportCommand};
use fc_core::kinds::zone;
use fc_core::math::Aabb;
use fc_core::remote::{PresentMode, PresentSet, PresentStatus};
use fc_core::{BoardId, Id};
use std::collections::HashSet;

/// Ctrl+Alt+P presents (spec appendix A).
pub const BINDINGS: &[Binding] = &[Binding {
    id: "view.present",
    name: "Present",
    group: Group::View,
    keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::ALT), Key::P)]),
    // App, not Canvas: a locked board still presents.
    scope: Scope::App,
    run: present_default,
}];

/// The slide counter's distance from the bottom edge, and its padding (screen points).
const COUNTER_MARGIN: f32 = 24.0;
const COUNTER_PADDING: f32 = 12.0;
/// The locked-board pill's distance from the top of the canvas (screen points).
const LOCK_PILL_MARGIN: f32 = 12.0;

/// This window's presentation and editing locks.
#[derive(Default)]
pub struct PresentState {
    session: Option<Session>,
    locked_boards: HashSet<BoardId>,
    /// The presentation made the window full screen, so its end puts it back (a window that was full screen before
    /// stays so).
    was_fullscreen_set: bool,
}

struct Session {
    board: BoardId,
    slides: Vec<Aabb>,
    /// Draw only these items (presenting the selection).
    only: Option<HashSet<Id>>,
    index: usize,
    /// Fit the camera to the current slide on the next frame (the canvas rect is known then).
    needs_fit: bool,
    /// The camera before the presentation, put back at the end.
    camera_before: crate::canvas::Camera,
}

/// Whether a presentation is running.
pub fn is_active(app: &FrankApp) -> bool {
    app.present_ui.session.is_some()
}

/// Whether editing of the open board is locked for this window's user, or a presentation or an export runs.
pub fn is_locked(app: &FrankApp) -> bool {
    show_instead_is_running(app) || is_board_locked(app, app.current)
}

pub fn is_board_locked(app: &FrankApp, board: BoardId) -> bool {
    app.present_ui.locked_boards.contains(&board)
}

/// The UI's local command policy. Agent eligibility is checked separately by live access settings.
pub fn local_edit_refusal(app: &FrankApp, target: Option<BoardId>) -> Option<fc_core::command::CommandError> {
    local_edit_refusal_for(app, target)
}

pub fn local_edit_refusal_for(
    app: &FrankApp,
    targets: impl IntoIterator<Item = BoardId>,
) -> Option<fc_core::command::CommandError> {
    (is_board_locked(app, app.current) || targets.into_iter().any(|board| is_board_locked(app, board)))
        .then(|| fc_core::command::CommandError("Editing is locked for this board".to_owned()))
}

pub fn has_edit_locks(app: &FrankApp) -> bool {
    !app.present_ui.locked_boards.is_empty()
}

pub fn locked_boards(state: &PresentState) -> &HashSet<BoardId> {
    &state.locked_boards
}

pub fn subtree_has_lock(app: &FrankApp, root: BoardId) -> bool {
    app.present_ui.locked_boards.iter().any(|&board| app.ws.path(board).contains(&root))
}

/// Whether the board is drawn without the Draft shell this frame: a presentation or a board export runs.
pub fn show_instead_is_running(app: &FrankApp) -> bool {
    is_active(app) || crate::board_export::is_running(app)
}

/// The only items a presentation or an export of a selection draws, or `None` when it draws everything. Takes the
/// two states, not the app, so the paint loop can call it while it holds other parts of the app.
pub fn shown_only<'a>(
    present: &'a PresentState,
    export: &'a crate::board_export::ExportState,
) -> Option<&'a HashSet<Id>> {
    export.shown_only().or_else(|| present.session.as_ref().and_then(|session| session.only.as_ref()))
}

/// Whether the presentation or the export hides this item (presenting or exporting a selection draws only it).
pub fn hides(app: &FrankApp, item: Id) -> bool {
    if crate::board_export::hides(app, item) {
        return true;
    }
    let Some(session) = &app.present_ui.session else { return false };
    session.only.as_ref().is_some_and(|only| !only.contains(&item))
}

/// Locks or unlocks editing of the open board (canvas menu "Lock editing", `view_set editing_locked`).
pub fn set_locked(app: &mut FrankApp, is_locked: bool) {
    if is_locked {
        app.present_ui.locked_boards.insert(app.current);
        app.canvas.cancel_edit_gestures();
    } else {
        app.present_ui.locked_boards.remove(&app.current);
    }
}

/// Ctrl+Alt+P: the zones when the board has some, else the selection when there is one, else the whole board.
fn present_default(app: &mut FrankApp) {
    let mode = if !zone::slides(&app.doc).is_empty() {
        PresentMode::Zones
    } else if app.sel.items.is_empty() {
        PresentMode::Board
    } else {
        PresentMode::Selection
    };
    let start = PresentSet { mode: Some(mode), board: None, slide: None };
    if let Err(message) = apply(app, start) {
        app.status = message;
    }
}

/// Applies a `present` request (menus, the shortcut and MCP live mode). Answers what is shown now.
pub fn apply(app: &mut FrankApp, request: PresentSet) -> Result<PresentStatus, String> {
    if let Some(board) = request.board.filter(|board| *board != app.current) {
        if app.ws.board(board).is_none() {
            return Err(format!("board {board} does not exist"));
        }
        app.open_board(board);
    }
    match request.mode {
        Some(PresentMode::Stop) => stop(app),
        Some(mode) => start(app, mode)?,
        None if !is_active(app) => return Err("no presentation is running; pass a mode".into()),
        None => {}
    }
    if let (Some(slide), Some(session)) = (request.slide, app.present_ui.session.as_mut()) {
        session.index = slide.min(session.slides.len().saturating_sub(1));
        session.needs_fit = true;
    }
    Ok(status(app))
}

/// What the presentation shows now.
pub fn status(app: &FrankApp) -> PresentStatus {
    match &app.present_ui.session {
        Some(session) => PresentStatus { is_presenting: true, slide: session.index, slides: session.slides.len() },
        None => PresentStatus::default(),
    }
}

fn start(app: &mut FrankApp, mode: PresentMode) -> Result<(), String> {
    let doc = &app.doc;
    let bounds_of = |ids: &mut dyn Iterator<Item = Id>| -> Option<Aabb> {
        ids.filter_map(|id| doc.item(id)).filter(|item| !item.is_hidden).map(|item| item.transform.aabb()).reduce(union)
    };
    let (slides, only) = match mode {
        PresentMode::Board => {
            let bounds = bounds_of(&mut doc.items.iter().map(|item| item.id)).ok_or("the board is empty")?;
            (vec![bounds], None)
        }
        PresentMode::Selection => {
            let bounds = bounds_of(&mut app.sel.items.iter().copied()).ok_or("nothing is selected")?;
            let mut only: HashSet<Id> = app.sel.items.iter().copied().collect();
            // A selected column brings its cards.
            let is_stacked = |item: &&fc_core::Item| item.parent.is_some_and(|wall| only.contains(&wall));
            let stacked: Vec<Id> = doc.items.iter().filter(is_stacked).map(|item| item.id).collect();
            only.extend(stacked);
            (vec![bounds], Some(only))
        }
        PresentMode::Zones => {
            let slides: Vec<Aabb> =
                zone::slides(doc).iter().filter_map(|id| doc.item(*id)).map(|item| item.transform.aabb()).collect();
            if slides.is_empty() {
                return Err("the board has no zone frames to present".into());
            }
            (slides, None)
        }
        PresentMode::Stop => return Ok(()),
    };
    let camera_before = match &app.present_ui.session {
        Some(session) => session.camera_before,
        None => app.canvas.cam,
    };
    let session = Session { board: app.current, slides, only, index: 0, needs_fit: true, camera_before };
    app.present_ui.session = Some(session);
    app.sel.clear();
    app.canvas.editing = None;
    Ok(())
}

fn stop(app: &mut FrankApp) {
    if let Some(session) = app.present_ui.session.take()
        && session.board == app.current
    {
        app.canvas.cam = session.camera_before;
    }
}

fn union(a: Aabb, b: Aabb) -> Aabb {
    Aabb { min: a.min.min(b.min), max: a.max.max(b.max) }
}

/// The presentation or export screen, instead of the Draft shell, when one runs. Returns the canvas rect (where
/// toasts go), or `None` when the Draft shell should draw as usual.
pub fn show_instead(app: &mut FrankApp, ui: &mut egui::Ui) -> Option<egui::Rect> {
    if crate::board_export::is_running(app) {
        let mut canvas_rect = ui.max_rect();
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let response = crate::canvas::show_presentation(app, ui);
            canvas_rect = response.rect;
            crate::board_export::drive(app, ui.ctx(), response.rect);
        });
        return Some(canvas_rect);
    }
    let ctx = ui.ctx().clone();
    let is_fullscreen = ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
    if !is_active(app) {
        if app.present_ui.was_fullscreen_set && is_fullscreen {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        app.present_ui.was_fullscreen_set = false;
        return None;
    }
    Some(show(app, ui))
}

/// The presentation screen. Returns the canvas rect.
fn show(app: &mut FrankApp, ui: &mut egui::Ui) -> egui::Rect {
    let ctx = ui.ctx().clone();
    // The board was closed or changed under the presentation (an agent opened another one): end it.
    if app.present_ui.session.as_ref().is_some_and(|session| session.board != app.current) {
        app.present_ui.session = None;
    }
    let is_fullscreen = ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
    if is_active(app) && !is_fullscreen && !app.present_ui.was_fullscreen_set {
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
        app.present_ui.was_fullscreen_set = true;
    }
    let mut canvas_rect = ui.max_rect();
    egui::CentralPanel::no_frame().show(ui, |ui| {
        let response = crate::canvas::show_presentation(app, ui);
        canvas_rect = response.rect;
        handle_input(app, &ctx, &response);
        fit_if_needed(app, response.rect);
        paint_counter(app, ui, response.rect);
    });
    canvas_rect
}

fn handle_input(app: &mut FrankApp, ctx: &egui::Context, response: &egui::Response) {
    let (next, previous, first, last, escape) = ctx.input(|input| {
        let next = input.key_pressed(Key::ArrowRight)
            || input.key_pressed(Key::ArrowDown)
            || input.key_pressed(Key::PageDown)
            || input.key_pressed(Key::Space);
        let previous =
            input.key_pressed(Key::ArrowLeft) || input.key_pressed(Key::ArrowUp) || input.key_pressed(Key::PageUp);
        (next, previous, input.key_pressed(Key::Home), input.key_pressed(Key::End), input.key_pressed(Key::Escape))
    });
    if escape {
        stop(app);
        return;
    }
    if response.dragged_by(PointerButton::Primary) {
        app.canvas.cam.offset += response.drag_delta();
    }
    let Some(session) = app.present_ui.session.as_mut() else { return };
    let last_index = session.slides.len().saturating_sub(1);
    let index = if first {
        0
    } else if last {
        last_index
    } else if next {
        (session.index + 1).min(last_index)
    } else if previous {
        session.index.saturating_sub(1)
    } else {
        session.index
    };
    if index != session.index || first || last {
        session.index = index;
        session.needs_fit = true;
    }
    if response.clicked()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let world = app.canvas.cam.to_world(response.rect, pointer);
        click_to_focus(app, world, response.rect);
    }
}

/// A click on a card zooms to it; a click on empty space (or an area) goes back to the slide (Milanote's
/// presentation mode).
fn click_to_focus(app: &mut FrankApp, world: fc_core::V2, rect: egui::Rect) {
    let hit = app.doc.items.iter().rev().find(|item| {
        !item.is_hidden
            && !hides(app, item.id)
            && !fc_core::kinds::free_wall::is_area(&item.kind)
            && app.doc.item_contains(item, world, app.time)
    });
    match hit.map(|item| item.transform.aabb()) {
        Some(bounds) => crate::canvas::fit_world(app, rect, bounds),
        None => {
            if let Some(session) = app.present_ui.session.as_mut() {
                session.needs_fit = true;
            }
        }
    }
}

fn fit_if_needed(app: &mut FrankApp, rect: egui::Rect) {
    let Some(session) = app.present_ui.session.as_mut() else { return };
    if !session.needs_fit {
        return;
    }
    session.needs_fit = false;
    let Some(bounds) = session.slides.get(session.index).copied() else { return };
    crate::canvas::fit_world(app, rect, bounds);
}

/// "2 / 5" at the bottom centre while there is more than one slide; nothing on a one-slide presentation.
fn paint_counter(app: &FrankApp, ui: &egui::Ui, rect: egui::Rect) {
    let Some(session) = &app.present_ui.session else { return };
    if session.slides.len() < 2 {
        return;
    }
    let text = format!("{} / {}", session.index + 1, session.slides.len());
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(text, theme::regular(theme::UI_XS), theme::text_secondary());
    let size = galley.size() + egui::Vec2::splat(COUNTER_PADDING);
    let pill = Align2::CENTER_BOTTOM.anchor_size(rect.center_bottom() - egui::vec2(0.0, COUNTER_MARGIN), size);
    painter.rect_filled(pill, pill.height() * 0.5, theme::bg_elevated());
    painter.galley(pill.center() - galley.size() * 0.5, galley, theme::text_secondary());
}

/// While the open board is locked (and nothing is presented): a pill at the top of the canvas that says so, with
/// the way out.
pub fn show_lock_pill(app: &mut FrankApp, ui: &mut egui::Ui, rect: egui::Rect) {
    if is_active(app) || !app.present_ui.locked_boards.contains(&app.current) {
        return;
    }
    let anchor = rect.center_top() + egui::vec2(0.0, LOCK_PILL_MARGIN);
    egui::Area::new(egui::Id::unique("fc-lock-pill"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_TOP)
        .fixed_pos(anchor)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(theme::bg_elevated())
                .corner_radius(theme::RADIUS_XL)
                .stroke(egui::Stroke::new(1.0, theme::border()))
                .inner_margin(egui::Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Editing locked").color(theme::text_secondary()));
                        if ui.button("Unlock").clicked() {
                            set_locked(app, false);
                        }
                    });
                });
        });
}

/// The canvas menu's Present ›: present the board or its zones, and lock editing.
pub fn menu_rows(app: &mut FrankApp, ui: &mut egui::Ui) {
    present_entries(app, ui);
    let is_locked = app.present_ui.locked_boards.contains(&app.current);
    if toggle_entry(ui, is_locked, "Lock editing") {
        set_locked(app, !is_locked);
        ui.close();
    }
}

/// The only menu a locked board has: present, unlock, export.
pub fn locked_menu(app: &mut FrankApp, ui: &mut egui::Ui) {
    present_entries(app, ui);
    if entry(ui, "Unlock editing", "") {
        set_locked(app, false);
        ui.close();
    }
    crate::board_export::menu_entries(app, ui);
}

fn present_entries(app: &mut FrankApp, ui: &mut egui::Ui) {
    let mut mode = None;
    if entry(ui, "Present board", "Ctrl+Alt+P") {
        mode = Some(PresentMode::Board);
    }
    if !zone::slides(&app.doc).is_empty() && entry(ui, "Present zones as slides", "") {
        mode = Some(PresentMode::Zones);
    }
    if let Some(mode) = mode {
        ui.close();
        if let Err(message) = apply(app, PresentSet { mode: Some(mode), board: None, slide: None }) {
            app.status = message;
        }
    }
}

/// Item menu: present the selection (DR13.2).
pub fn selection_section(app: &mut FrankApp, ui: &mut egui::Ui) -> std::ops::ControlFlow<()> {
    if entry(ui, "Present selection", "") {
        ui.close();
        if let Err(message) = apply(app, PresentSet { mode: Some(PresentMode::Selection), board: None, slide: None }) {
            app.status = message;
        }
    }
    std::ops::ControlFlow::Continue(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::{Author, Command, ItemKind, command, v2};

    fn app_with_zones() -> (FrankApp, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("fc-app-present-{}-{}", std::process::id(), rand_suffix()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        for x in [0.0, 1200.0] {
            let create = command::ItemCreate {
                board: app.current,
                kind: ItemKind::Zone(Default::default()),
                pos: Some(v2(x, 0.0)),
                size: Some(v2(960.0, 540.0)),
                name: None,
                wall: None,
                index: None,
            };
            app.dispatch(Command::ItemCreate(create)).unwrap();
        }
        (app, dir)
    }

    fn rand_suffix() -> u128 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos())
    }

    #[test]
    fn presenting_zones_makes_a_slide_of_each_and_stop_gives_the_camera_back() {
        let (mut app, dir) = app_with_zones();
        let camera = app.canvas.cam;
        let zones = PresentSet { mode: Some(PresentMode::Zones), board: None, slide: Some(5) };
        let shown = apply(&mut app, zones).unwrap();
        assert_eq!(shown, PresentStatus { is_presenting: true, slide: 1, slides: 2 });
        assert!(is_locked(&app), "nothing is edited while presenting");
        app.canvas.cam.zoom = 3.0;
        apply(&mut app, PresentSet { mode: Some(PresentMode::Stop), board: None, slide: None }).unwrap();
        assert!(!is_active(&app));
        assert_eq!(app.canvas.cam.zoom, camera.zoom);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn presenting_the_selection_hides_the_rest_and_needs_a_selection() {
        let (mut app, dir) = app_with_zones();
        let selection_mode = PresentSet { mode: Some(PresentMode::Selection), board: None, slide: None };
        app.sel.clear();
        assert!(apply(&mut app, selection_mode.clone()).is_err());
        let first = app.doc.items[0].id;
        let second = app.doc.items[1].id;
        app.sel.set(first);
        apply(&mut app, selection_mode).unwrap();
        assert!(!hides(&app, first));
        assert!(hides(&app, second));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn locking_a_board_keeps_selection_and_refuses_local_edits_to_that_board() {
        let (mut app, dir) = app_with_zones();
        let board = app.current;
        let item = app.doc.items[0].id;
        app.commit_history();
        let before = app.doc.clone();
        app.sel.set(item);
        set_locked(&mut app, true);
        assert!(is_locked(&app));
        assert_eq!(app.sel.single(), Some(item));
        assert!(local_edit_refusal(&app, Some(board)).is_some());
        let delete = Command::ItemsDelete(command::ItemsDelete { board, items: vec![item] });
        assert!(app.dispatch(delete.clone()).is_err());
        app.undo();
        assert_eq!(app.doc, before);
        let key = fc_core::journal::TransactionKey::AgentTurn { turn: 1 };
        app.dispatch_as(delete, Author::Agent { client: "Review agent".into() }, key).unwrap();
        assert!(app.doc.item(item).is_none());
        set_locked(&mut app, false);
        assert!(!is_locked(&app));
        assert!(local_edit_refusal(&app, Some(board)).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn another_board_remains_editable_but_local_history_cannot_modify_the_locked_board() {
        let (mut app, dir) = app_with_zones();
        let board = app.current;
        let other = app.dispatch(Command::BoardCreate(command::BoardCreate {
            parent: board, name: "Other".into(), kind: fc_core::BoardKind::Board,
            at: None, wall: None, index: None,
        })).unwrap().boards[0];
        app.commit_history();
        let before = app.doc.clone();
        set_locked(&mut app, true);
        app.open_board(other);
        let rename = Command::BoardRename(command::BoardRename { board: other, name: "Changed".into() });
        assert!(app.dispatch(rename).is_err(), "renaming would edit the locked parent's board card");
        assert_eq!(app.ws.board(other).unwrap().name, "Other");
        app.undo();
        assert!(app.ws.board(other).is_some());
        let create = Command::ItemCreate(command::ItemCreate {
            board: other, kind: ItemKind::Rect { radius: 0.0 }, pos: Some(v2(0.0, 0.0)),
            size: None, name: None, wall: None, index: None,
        });
        let item = app.dispatch(create).unwrap().items[0];
        app.undo();
        assert!(app.doc.item(item).is_none());
        app.redo();
        assert!(app.doc.item(item).is_some());
        app.open_board(board);
        assert!(is_locked(&app));
        assert_eq!(app.doc, before);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
