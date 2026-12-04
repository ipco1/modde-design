//! Presenting a board (DR13.1–DR13.3) and locking editing (DR13.4).
//!
//! **Present:** full screen, no bars, panels or grid. The board, the selection (only the selected items are drawn),
//! one free wall step by step (`wall_slides`: the wall, then each card in it in reading order) or the board's zone
//! frames (`fc_core::kinds::zone`, one slide each, in their slide order) fill the screen. The arrow keys,
//! Page Up/Down and Space go through the slides, a click on a card zooms to it and a click on empty space goes back
//! to the slide, Esc ends it. The camera the board had comes back afterwards. MCP: `present`.
//!
//! **Slides** are the zone frames. The Slides panel (`slides.rs`) lists them to reorder by dragging (`zone_move`), and
//! `transition.rs` moves the view between them the way the preference `slide_transition` says: glide, fade or cut
//! (reduced motion always cuts). Recording a presentation to a video is not built.
//!
//! **Lock editing** is a view setting of this window, for the user at it, kept per board (not a board setting,
//! which every collaborator and agent would share; DR13.4 says "for the current user"). It is remembered across
//! restarts with the rest of the person's view state (`resume.rs`: [`restore_locks`] at start, saved when it
//! changes). A locked board pans, zooms, presents and selects for inspection, but the canvas takes no edit input: no
//! tool, no drag of items, no edit keys on the selection, no context menu entries that change the board. Agents can
//! still edit it. MCP: `view_set` `editing_locked`.
//!
//! Neither changes the project, so neither is a `Command`.

mod slides;
mod transition;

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
use crate::i18n::tr;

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
    slides_panel: Option<slides::SlidesPanel>,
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
    /// Fit this box instead of the slide (a click on a card), on the next frame.
    focus: Option<Aabb>,
    /// Whether a slide has been shown yet: the first one is cut in, not animated.
    has_shown_slide: bool,
    /// The view moving to the slide or card it was asked to fit.
    transition: Option<transition::Transition>,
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

/// Locks the boards the person had locked when the app last closed. Called once at start, before the first frame.
pub fn restore_locks(app: &mut FrankApp, boards: &[BoardId]) {
    app.present_ui.locked_boards.extend(boards.iter().copied().filter(|board| app.ws.board(*board).is_some()));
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
    let start = PresentSet { mode: Some(mode), board: None, slide: None, item: None };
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
        Some(mode) => start(app, mode, request.item)?,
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

fn start(app: &mut FrankApp, mode: PresentMode, item: Option<Id>) -> Result<(), String> {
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
        PresentMode::Wall => wall_slides(doc, item)?,
        PresentMode::Stop => return Ok(()),
    };
    let camera_before = match &app.present_ui.session {
        Some(session) => session.camera_before,
        None => app.canvas.cam,
    };
    let session = Session {
        board: app.current,
        slides,
        only,
        index: 0,
        needs_fit: true,
        focus: None,
        has_shown_slide: false,
        transition: None,
        camera_before,
    };
    app.present_ui.session = Some(session);
    app.sel.clear();
    app.canvas.editing = None;
    Ok(())
}

/// The steps of a free wall (DR7.1.7): the whole wall, then each item directly inside it in reading order. Only the
/// wall and what is inside it is drawn. Nothing is a step when the wall is empty: the wall alone is the one slide.
fn wall_slides(doc: &fc_core::model::Document, wall: Option<Id>) -> Result<(Vec<Aabb>, Option<HashSet<Id>>), String> {
    let wall = wall.ok_or("pass `item`: the free wall to present")?;
    let Some(found) = doc.item(wall) else { return Err(format!("item {wall} does not exist on this board")) };
    if !fc_core::kinds::free_wall::is_free_wall(&found.kind) {
        return Err(format!("item {wall} is a {}, not a free wall", found.kind.label()));
    }
    let parents = fc_core::kinds::free_wall::parents(doc);
    let inside: Vec<Aabb> = doc
        .items
        .iter()
        .filter(|item| parents.get(&item.id) == Some(&wall) && !item.is_hidden)
        .map(|item| item.transform.aabb())
        .collect();
    let mut slides = vec![found.transform.aabb()];
    slides.extend(reading_order(inside));
    let mut only: HashSet<Id> = fc_core::kinds::free_wall::descendants(doc, &parents, wall).into_iter().collect();
    only.insert(wall);
    // Cards stacked in a column inside the wall come with their column.
    let stacked: Vec<Id> = doc
        .items
        .iter()
        .filter(|item| item.parent.is_some_and(|column| only.contains(&column)))
        .map(|item| item.id)
        .collect();
    only.extend(stacked);
    Ok((slides, Some(only)))
}

/// Boxes in reading order: top to bottom in rows, left to right inside a row. The topmost box of a row decides where
/// the row ends: a box joins it when its centre is higher than that box's bottom edge, so cards that are roughly in
/// line read as one row. Later boxes never stretch the row, so one tall card can't pull the next row into this one.
fn reading_order(mut boxes: Vec<Aabb>) -> Vec<Aabb> {
    boxes.sort_by(|a, b| a.min.y.total_cmp(&b.min.y).then(a.min.x.total_cmp(&b.min.x)));
    let mut rows: Vec<(f32, Vec<Aabb>)> = Vec::new();
    for bounds in boxes {
        let center_y = (bounds.min.y + bounds.max.y) * 0.5;
        match rows.last_mut() {
            Some((row_bottom, row)) if center_y < *row_bottom => row.push(bounds),
            _ => rows.push((bounds.max.y, vec![bounds])),
        }
    }
    let mut ordered = Vec::new();
    for (_, mut row) in rows {
        row.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
        ordered.extend(row);
    }
    ordered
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
        fit_if_needed(app, &ctx, response.rect);
        let dim = advance_transition(app, &ctx, response.rect);
        transition::paint_dim(ui, response.rect, dim);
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
        // Taking hold of the view ends a glide: the user is placing it.
        if let Some(session) = app.present_ui.session.as_mut() {
            session.transition = None;
        }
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
        click_to_focus(app, world);
    }
}

/// A click on a card zooms to it; a click on empty space (or an area) goes back to the slide (Milanote's
/// presentation mode).
fn click_to_focus(app: &mut FrankApp, world: fc_core::V2) {
    let hit = app.doc.items.iter().rev().find(|item| {
        !item.is_hidden
            && !hides(app, item.id)
            && !fc_core::kinds::free_wall::is_area(&item.kind)
            && app.doc.item_contains(item, world, app.time)
    });
    match hit.map(|item| item.transform.aabb()) {
        Some(bounds) => {
            if let Some(session) = app.present_ui.session.as_mut() {
                session.focus = Some(bounds);
                session.needs_fit = true;
            }
        }
        None => {
            if let Some(session) = app.present_ui.session.as_mut() {
                session.needs_fit = true;
            }
        }
    }
}

/// Points the view at the slide (or the card clicked) it was asked to show: at once for the first slide, under
/// reduced motion or with the cut transition, else by starting a transition that [`advance_transition`] plays.
fn fit_if_needed(app: &mut FrankApp, ctx: &egui::Context, rect: egui::Rect) {
    let Some(session) = app.present_ui.session.as_mut() else { return };
    if !session.needs_fit {
        return;
    }
    // Read only now: a frame that needs no fit must not copy the preferences.
    let wanted = crate::prefs::get().slide_transition;
    session.needs_fit = false;
    let Some(bounds) = session.focus.take().or_else(|| session.slides.get(session.index).copied()) else { return };
    let kind = transition::effective_kind(wanted, !session.has_shown_slide, ctx);
    session.has_shown_slide = true;
    let from = app.canvas.cam;
    crate::canvas::fit_world(app, rect, bounds);
    if kind == crate::prefs::SlideTransition::Cut {
        return;
    }
    let to = app.canvas.cam;
    app.canvas.cam = from;
    let now = ctx.input(|input| input.time);
    if let Some(session) = app.present_ui.session.as_mut() {
        session.transition = Some(transition::Transition::begin(kind, from, to, now));
    }
}

/// Moves the view one step along the running transition. Returns how much a fade dims the board now (0 to 1).
fn advance_transition(app: &mut FrankApp, ctx: &egui::Context, rect: egui::Rect) -> f32 {
    let Some(session) = app.present_ui.session.as_mut() else { return 0.0 };
    let Some(running) = session.transition else { return 0.0 };
    let step = running.step(ctx.input(|input| input.time), rect);
    if step.is_done {
        session.transition = None;
    } else {
        ctx.request_repaint();
    }
    app.canvas.cam = step.camera;
    step.dim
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

/// The floating pieces of presenting over the canvas of a board that isn't being presented: the Slides panel, and
/// while the board is locked a pill at the top that says so, with the way out.
pub fn show_lock_pill(app: &mut FrankApp, ui: &mut egui::Ui, rect: egui::Rect) {
    if is_active(app) {
        return;
    }
    slides::show(app, ui, rect);
    if !app.present_ui.locked_boards.contains(&app.current) {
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
                        ui.label(egui::RichText::new(tr("Editing locked")).color(theme::text_secondary()));
                        if ui.button(tr("Unlock")).clicked() {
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
    let has_slides = !zone::slides(&app.doc).is_empty();
    if has_slides && entry(ui, "Present zones as slides", "") {
        mode = Some(PresentMode::Zones);
    }
    if has_slides && entry(ui, "Arrange slides...", "") {
        slides::toggle(app);
        ui.close();
    }
    if let Some(mode) = mode {
        ui.close();
        if let Err(message) = apply(app, PresentSet { mode: Some(mode), board: None, slide: None, item: None }) {
            app.status = message;
        }
    }
}

/// Item menu: present the selection (DR13.2).
pub fn selection_section(app: &mut FrankApp, ui: &mut egui::Ui) -> std::ops::ControlFlow<()> {
    if entry(ui, "Present selection", "") {
        ui.close();
        let request = PresentSet { mode: Some(PresentMode::Selection), board: None, slide: None, item: None };
        if let Err(message) = apply(app, request) {
            app.status = message;
        }
    }
    let selected_wall = app.sel.single().filter(|id| {
        app.doc.item(*id).is_some_and(|item| fc_core::kinds::free_wall::is_free_wall(&item.kind))
    });
    if let Some(wall) = selected_wall
        && entry(ui, "Present wall step by step", "")
    {
        ui.close();
        let request = PresentSet { mode: Some(PresentMode::Wall), board: None, slide: None, item: Some(wall) };
        if let Err(message) = apply(app, request) {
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

    /// Far from the cards a new board starts with, so the wall holds only what the test puts in it.
    const WALL_ORIGIN: f32 = 10_000.0;

    /// A board with a free wall around three notes (two on one row, one below) and one note outside it. Returns the
    /// wall, the notes inside in the order they were made, and the note outside.
    fn app_with_free_wall() -> (FrankApp, std::path::PathBuf, Id, Vec<Id>, Id) {
        let dir = std::env::temp_dir().join(format!("fc-app-present-wall-{}-{}", std::process::id(), rand_suffix()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let create_wall = fc_core::kinds::free_wall::FreeWallCreate {
            board: app.current,
            pos: Some(v2(WALL_ORIGIN + 400.0, WALL_ORIGIN + 300.0)),
            size: Some(v2(800.0, 600.0)),
            ..Default::default()
        };
        let wall = app.dispatch(Command::FreeWall(fc_core::kinds::FreeWallCommand::Create(create_wall))).unwrap().items[0];
        let mut note_at = |x: f32, y: f32| {
            let create = command::ItemCreate {
                board: app.current,
                kind: ItemKind::Note { text: "a".into() },
                pos: Some(v2(WALL_ORIGIN + x, WALL_ORIGIN + y)),
                size: Some(v2(120.0, 80.0)),
                name: None,
                wall: None,
                index: None,
            };
            app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
        };
        let below = note_at(200.0, 400.0);
        let right = note_at(600.0, 130.0);
        let left = note_at(200.0, 120.0);
        let outside = note_at(3000.0, 0.0);
        (app, dir, wall, vec![below, right, left], outside)
    }

    #[test]
    fn presenting_a_free_wall_steps_through_its_cards_in_reading_order_and_draws_only_the_wall() {
        let (mut app, dir, wall, inside, outside) = app_with_free_wall();
        let request = PresentSet { mode: Some(PresentMode::Wall), board: None, slide: None, item: Some(wall) };
        let shown = apply(&mut app, request).unwrap();
        assert_eq!(shown, PresentStatus { is_presenting: true, slide: 0, slides: 4 }, "the wall, then three cards");
        let session = app.present_ui.session.as_ref().unwrap();
        let step_x: Vec<f32> = session.slides[1..].iter().map(|bounds| bounds.min.x).collect();
        let left_of_row = app.doc.item(inside[2]).unwrap().transform.aabb().min.x;
        let right_of_row = app.doc.item(inside[1]).unwrap().transform.aabb().min.x;
        let below_row = app.doc.item(inside[0]).unwrap().transform.aabb().min.x;
        assert_eq!(step_x, vec![left_of_row, right_of_row, below_row], "the row first, left to right, then below");
        assert!(!hides(&app, wall) && !hides(&app, inside[0]));
        assert!(hides(&app, outside), "what is outside the wall is not drawn");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn presenting_a_wall_needs_a_free_wall_to_be_named() {
        let (mut app, dir, wall, inside, _) = app_with_free_wall();
        let no_item = PresentSet { mode: Some(PresentMode::Wall), board: None, slide: None, item: None };
        assert!(apply(&mut app, no_item).unwrap_err().contains("free wall"));
        let note = PresentSet { mode: Some(PresentMode::Wall), board: None, slide: None, item: Some(inside[0]) };
        assert!(apply(&mut app, note).unwrap_err().contains("not a free wall"));
        let missing = PresentSet { mode: Some(PresentMode::Wall), board: None, slide: None, item: Some(wall + 999) };
        assert!(apply(&mut app, missing).unwrap_err().contains("does not exist"));
        assert!(!is_active(&app), "a refusal starts nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cards_roughly_in_line_read_as_one_row_from_left_to_right() {
        let boxes = |tops: [f32; 4]| -> Vec<Aabb> {
            tops.iter()
                .zip([300.0, 0.0, 100.0, 200.0])
                .map(|(top, left)| Aabb { min: v2(left, *top), max: v2(left + 80.0, top + 60.0) })
                .collect()
        };
        // The second box is 20 higher than its row-mates: still the same row, so left to right.
        let ordered = reading_order(boxes([5.0, 25.0, 10.0, 0.0]));
        let lefts: Vec<f32> = ordered.iter().map(|bounds| bounds.min.x).collect();
        assert_eq!(lefts, vec![0.0, 100.0, 200.0, 300.0]);
        let two_rows = reading_order(boxes([0.0, 200.0, 0.0, 200.0]));
        let lefts: Vec<f32> = two_rows.iter().map(|bounds| bounds.min.x).collect();
        assert_eq!(lefts, vec![100.0, 300.0, 0.0, 200.0]);
        assert!(reading_order(Vec::new()).is_empty());
    }

    #[test]
    fn an_empty_wall_is_a_single_slide() {
        let (mut app, dir, wall, inside, _) = app_with_free_wall();
        app.dispatch(Command::ItemsDelete(command::ItemsDelete { board: app.current, items: inside })).unwrap();
        let request = PresentSet { mode: Some(PresentMode::Wall), board: None, slide: None, item: Some(wall) };
        assert_eq!(apply(&mut app, request).unwrap().slides, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn presenting_zones_makes_a_slide_of_each_and_stop_gives_the_camera_back() {
        let (mut app, dir) = app_with_zones();
        let camera = app.canvas.cam;
        let zones = PresentSet { mode: Some(PresentMode::Zones), board: None, slide: Some(5), item: None };
        let shown = apply(&mut app, zones).unwrap();
        assert_eq!(shown, PresentStatus { is_presenting: true, slide: 1, slides: 2 });
        assert!(is_locked(&app), "nothing is edited while presenting");
        app.canvas.cam.zoom = 3.0;
        apply(&mut app, PresentSet { mode: Some(PresentMode::Stop), board: None, slide: None, item: None }).unwrap();
        assert!(!is_active(&app));
        assert_eq!(app.canvas.cam.zoom, camera.zoom);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn presenting_the_selection_hides_the_rest_and_needs_a_selection() {
        let (mut app, dir) = app_with_zones();
        let selection_mode = PresentSet { mode: Some(PresentMode::Selection), board: None, slide: None, item: None };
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
