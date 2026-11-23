//! Draw mode (DR5.17): the Draw tool (D) turns the canvas into a drawing surface with its own bar at the top:
//! pencil, highlighter (translucent, under the pencil), an eraser for whole strokes, one for the touched part,
//! and select; ink colour and width, the ink effect (the pen thins as it speeds up), hide/show drawings, Discard
//! and Done. Shift while drawing makes a straight line.
//!
//! - **Session.** Entering draw mode closes the open undo step, and nothing is committed until draw mode ends,
//!   so everything drawn in one session is one undo step (`FrankApp::at_rest` waits while a session is open).
//!   Done (or Esc, or another tool) keeps it; Discard undoes it.
//! - **Where a stroke goes.** A stroke joins the drawing it lands near on the same card, or the sketch it
//!   starts in (`fc_core::kinds::drawing::magnet::group_target`); otherwise it starts a new drawing, stuck to
//!   the card under it (the magnet). Double-clicking a drawing or a sketch opens draw mode on it, and every
//!   stroke of that session goes into it.
//! - Every change is a command (`item_create`, `drawing_stroke_add`, `drawing_erase`, `drawing_update`).
//!
//! The canvas calls [`handle`] before its own pointer handling, [`paint`] after the overlays, and [`bar`] last.

use super::emit;
use super::hit::hit;
use super::ink::{self, InkPoint};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::tool::Tool;
use eframe::egui::{self, Align2, CursorIcon, Order, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, pos2};
use fc_core::kinds::drawing::erase::{self, EraseMode};
use fc_core::kinds::drawing::{DrawingErase, DrawingStrokeAdd, DrawingUpdate, MAX_POINTS_PER_DRAWING, magnet};
use fc_core::kinds::{Drawing, DrawingCommand, Stroke as InkStroke, StrokePoint, StrokeTool};
use fc_core::{Aabb, BoardId, Command, Id, ItemKind, Outcome, Rgba, V2, command, v2};
use std::ops::ControlFlow;

/// Pencil and highlighter widths the bar offers (world units at 100 % zoom).
const PENCIL_WIDTHS: [f32; 3] = [2.0, 4.0, 8.0];
const HIGHLIGHTER_WIDTHS: [f32; 3] = [12.0, 20.0, 32.0];
/// Eraser radius on screen (screen points); in world units it shrinks as you zoom in.
const ERASER_RADIUS: f32 = 12.0;
/// A stroke gets a new point once the pointer moved this far (screen points).
const MIN_POINT_SPACING: f32 = 1.5;
/// Points one stroke takes at most; the pen stops adding points past it. 5 000 points at 1.5 points apart is
/// ~7 500 screen points of ink in one go, and 60 KB in the model.
const MAX_STROKE_POINTS: usize = 5_000;
/// Ink effect: at or below the slow speed the pen draws at full width, at or above the fast one at the minimum
/// pressure (screen points per second).
const INK_SLOW_SPEED: f32 = 150.0;
const INK_FAST_SPEED: f32 = 2_500.0;
const MIN_INK_PRESSURE: f32 = 0.25;
/// Share of the new pressure each point takes (the rest is the previous point's), so the width changes smoothly.
const INK_SMOOTHING: f32 = 0.35;
/// The bar's distance from the top of the canvas, its icon size, and its swatch size (screen points).
const BAR_TOP: f32 = 12.0;
const BAR_ICON: f32 = 20.0;
const SWATCH_SIDE: f32 = 20.0;
/// Width dots of the bar: the dot for the thinnest choice and the step between choices (screen points).
const WIDTH_DOT_MIN: f32 = 3.0;
const WIDTH_DOT_STEP: f32 = 2.5;
// ponytail: an invented ink set (content colours, not chrome); swap for the owner's pick when there is one.
const INKS: [Rgba; 8] = [
    Rgba::rgb(0x18, 0x18, 0x1B),
    Rgba::rgb(0xDC, 0x26, 0x26),
    Rgba::rgb(0xEA, 0x58, 0x0C),
    Rgba::rgb(0xFA, 0xCC, 0x15),
    Rgba::rgb(0x16, 0xA3, 0x4A),
    Rgba::rgb(0x25, 0x63, 0xEB),
    Rgba::rgb(0x93, 0x33, 0xEA),
    Rgba::rgb(0xFF, 0xFF, 0xFF),
];
/// Default inks: black for the pencil, yellow for the highlighter.
const PENCIL_INK: usize = 0;
const HIGHLIGHTER_INK: usize = 3;

/// What the pointer does in draw mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawTool {
    Pencil,
    Highlighter,
    /// Takes every stroke it touches.
    StrokeEraser,
    /// Takes only the touched part of a stroke.
    PartEraser,
    /// Selects and moves, as the Select tool does.
    Select,
}

/// One line of the bar's tool buttons.
struct DrawToolInfo {
    tool: DrawTool,
    icon: Icon,
    name: &'static str,
}

const DRAW_TOOLS: [DrawToolInfo; 5] = [
    DrawToolInfo { tool: DrawTool::Pencil, icon: Icon::PencilSimple, name: "Pencil" },
    DrawToolInfo { tool: DrawTool::Highlighter, icon: Icon::Highlighter, name: "Highlighter" },
    DrawToolInfo { tool: DrawTool::StrokeEraser, icon: Icon::Eraser, name: "Eraser: whole strokes" },
    DrawToolInfo { tool: DrawTool::PartEraser, icon: Icon::Scissors, name: "Eraser: only what it touches" },
    DrawToolInfo { tool: DrawTool::Select, icon: Icon::Cursor, name: "Select" },
];

/// Colour and width of one pen.
#[derive(Clone, Copy, Debug)]
struct PenSettings {
    color: Rgba,
    width: f32,
}

/// Draw mode's state: the pens, the open session, and the stroke or eraser in progress.
pub struct DrawState {
    tool: DrawTool,
    pencil: PenSettings,
    highlighter: PenSettings,
    has_ink_effect: bool,
    session: Option<Session>,
    stroke: Option<StrokeInProgress>,
    /// Where the eraser was last frame (world units), while it is pressed.
    eraser_last: Option<V2>,
}

impl Default for DrawState {
    fn default() -> Self {
        DrawState {
            tool: DrawTool::Pencil,
            pencil: PenSettings { color: INKS[PENCIL_INK], width: PENCIL_WIDTHS[1] },
            highlighter: PenSettings { color: INKS[HIGHLIGHTER_INK], width: HIGHLIGHTER_WIDTHS[1] },
            has_ink_effect: true,
            session: None,
            stroke: None,
            eraser_last: None,
        }
    }
}

impl DrawState {
    /// Whether a draw session is open; its changes are committed as one undo step when it ends.
    pub fn is_in_session(&self) -> bool {
        self.session.is_some()
    }

    /// Picks the pointer's tool in draw mode (the bar's buttons).
    pub fn set_tool(&mut self, tool: DrawTool) {
        self.tool = tool;
    }

    /// The pen the current tool draws with, if it draws.
    fn pen(&self) -> Option<(StrokeTool, PenSettings)> {
        match self.tool {
            DrawTool::Pencil => Some((StrokeTool::Pencil, self.pencil)),
            DrawTool::Highlighter => Some((StrokeTool::Highlighter, self.highlighter)),
            DrawTool::StrokeEraser | DrawTool::PartEraser | DrawTool::Select => None,
        }
    }

    fn pen_mut(&mut self) -> Option<&mut PenSettings> {
        match self.tool {
            DrawTool::Pencil => Some(&mut self.pencil),
            DrawTool::Highlighter => Some(&mut self.highlighter),
            DrawTool::StrokeEraser | DrawTool::PartEraser | DrawTool::Select => None,
        }
    }
}

/// One draw session: from entering draw mode to leaving it.
struct Session {
    board: BoardId,
    /// The drawing opened with a double-click: every stroke goes into it.
    target: Option<Id>,
    /// Whether a command of this session changed the board (Discard only undoes when it did).
    has_changes: bool,
}

/// The stroke being drawn, in world units.
struct StrokeInProgress {
    points: Vec<StrokePoint>,
    last_screen: Pos2,
    last_time_secs: f64,
    /// Pressure of the last point (the ink effect smooths towards the next one).
    pressure: f32,
}

/// Pointer input in draw mode, and the double-click that opens a drawing in draw mode. Returns true when it
/// took the input; with draw mode's Select tool, the canvas handles it as the Select tool does.
pub fn handle(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) -> bool {
    sync_session(app);
    if app.tool != Tool::Draw {
        return open_on_double_click(app, response, rect);
    }
    if app.canvas.draw.tool == DrawTool::Select {
        return false;
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
    }
    if response.secondary_clicked()
        && let Some(screen) = response.interact_pointer_pos()
    {
        app.canvas.menu_world = app.canvas.cam.to_world(rect, screen);
    }
    let is_down = response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
    let pointer = response.interact_pointer_pos();
    match (is_down, pointer) {
        (true, Some(screen)) if app.canvas.draw.pen().is_some() => {
            let time_secs = ui.input(|i| i.time);
            add_point(app, screen, rect, time_secs);
        }
        (true, Some(screen)) => erase_at(app, screen, rect),
        _ => {
            let is_straight = ui.input(|i| i.modifiers.shift);
            finish_stroke(app, is_straight);
            app.canvas.draw.eraser_last = None;
        }
    }
    true
}

/// Opens draw mode on `drawing`: every stroke of the session goes into it.
pub fn edit(app: &mut FrankApp, drawing: Id) {
    match &mut app.canvas.draw.session {
        Some(session) => session.target = Some(drawing),
        None => begin_session(app, Some(drawing)),
    }
}

/// Opens and closes the session with the Draw tool, and starts a new one when the board changes.
fn sync_session(app: &mut FrankApp) {
    let wants_session = app.tool == Tool::Draw;
    let is_stale = app.canvas.draw.session.as_ref().is_some_and(|session| session.board != app.current);
    if app.canvas.draw.session.is_some() && (!wants_session || is_stale) {
        end_session(app);
    }
    if wants_session && app.canvas.draw.session.is_none() {
        begin_session(app, None);
    }
}

fn begin_session(app: &mut FrankApp, target: Option<Id>) {
    // Close what came before, so the session is an undo step of its own.
    app.commit_history();
    app.canvas.draw.session = Some(Session { board: app.current, target, has_changes: false });
}

fn end_session(app: &mut FrankApp) {
    finish_stroke(app, false);
    app.canvas.draw.session = None;
    app.canvas.draw.eraser_last = None;
}

/// Leaves draw mode and undoes everything drawn in the session.
pub(super) fn discard(app: &mut FrankApp) {
    app.canvas.draw.stroke = None;
    let has_changes = app.canvas.draw.session.as_ref().is_some_and(|session| session.has_changes);
    if has_changes {
        app.undo();
    }
    app.set_tool(Tool::Select);
}

/// Dispatches a command of the session. A refusal is on the status line (`FrankApp::dispatch`).
fn dispatch(app: &mut FrankApp, cmd: Command) -> Option<Outcome> {
    let outcome = app.dispatch(cmd).ok()?;
    if let Some(session) = &mut app.canvas.draw.session {
        session.has_changes = true;
    }
    Some(outcome)
}

fn open_on_double_click(app: &mut FrankApp, response: &egui::Response, rect: Rect) -> bool {
    if app.tool != Tool::Select || !response.double_clicked() {
        return false;
    }
    let Some(screen) = response.interact_pointer_pos() else { return false };
    let point = app.canvas.cam.to_world(rect, screen);
    let Some(id) = hit(&app.doc, point, app.time) else { return false };
    if !app.doc.item(id).is_some_and(|item| matches!(item.kind, ItemKind::Drawing(_))) {
        return false;
    }
    app.sel.set(id);
    app.set_tool(Tool::Draw);
    edit(app, id);
    true
}

fn add_point(app: &mut FrankApp, screen: Pos2, rect: Rect, time_secs: f64) {
    let world = app.canvas.cam.to_world(rect, screen);
    let draw = &mut app.canvas.draw;
    let has_ink_effect = draw.has_ink_effect && draw.tool == DrawTool::Pencil;
    let Some(stroke) = &mut draw.stroke else {
        let first = StrokePoint { x: world.x, y: world.y, pressure: 1.0 };
        let stroke = StrokeInProgress { points: vec![first], last_screen: screen, last_time_secs: time_secs, pressure: 1.0 };
        draw.stroke = Some(stroke);
        return;
    };
    let distance = screen.distance(stroke.last_screen);
    if distance < MIN_POINT_SPACING || stroke.points.len() >= MAX_STROKE_POINTS {
        return;
    }
    let elapsed_secs = (time_secs - stroke.last_time_secs).max(1e-3) as f32;
    if has_ink_effect {
        stroke.pressure = ink_pressure(distance / elapsed_secs, stroke.pressure);
    }
    stroke.points.push(StrokePoint { x: world.x, y: world.y, pressure: stroke.pressure });
    stroke.last_screen = screen;
    stroke.last_time_secs = time_secs;
}

/// The ink effect: pressure for a pen moving at `speed` (screen points per second), eased from `previous`.
fn ink_pressure(speed: f32, previous: f32) -> f32 {
    let fastness = ((speed - INK_SLOW_SPEED) / (INK_FAST_SPEED - INK_SLOW_SPEED)).clamp(0.0, 1.0);
    let target = 1.0 - fastness * (1.0 - MIN_INK_PRESSURE);
    previous + (target - previous) * INK_SMOOTHING
}

/// The stroke in progress as it will be saved: with Shift, a straight line from its first to its last point.
fn stroke_points(stroke: &StrokeInProgress, is_straight: bool) -> Vec<StrokePoint> {
    match stroke.points.as_slice() {
        [first, .., last] if is_straight => {
            vec![StrokePoint { pressure: 1.0, ..*first }, StrokePoint { pressure: 1.0, ..*last }]
        }
        points => points.to_vec(),
    }
}

fn finish_stroke(app: &mut FrankApp, is_straight: bool) {
    let Some(in_progress) = app.canvas.draw.stroke.take() else { return };
    let Some((tool, pen)) = app.canvas.draw.pen() else { return };
    let points = stroke_points(&in_progress, is_straight);
    let Some(first) = points.first().map(StrokePoint::pos) else { return };
    let bounds = stroke_bounds(&points, pen.width);
    let stroke = InkStroke { points, tool, color: pen.color, width: pen.width };
    let Some(item) = target_drawing(app, first, bounds, stroke.points.len()) else { return };
    let add = DrawingStrokeAdd { board: app.current, item, stroke };
    dispatch(app, Command::Drawing(DrawingCommand::StrokeAdd(add)));
}

fn stroke_bounds(points: &[StrokePoint], width: f32) -> Aabb {
    let half = v2(width * 0.5, width * 0.5);
    let mut bounds = Aabb::from_points(points[0].pos() - half, points[0].pos() + half);
    for point in points {
        bounds.min = bounds.min.min(point.pos() - half);
        bounds.max = bounds.max.max(point.pos() + half);
    }
    bounds
}

/// The drawing a new stroke goes into: the session's drawing, else a nearby one, else a new drawing stuck to
/// the card under the stroke.
fn target_drawing(app: &mut FrankApp, start: V2, bounds: Aabb, points: usize) -> Option<Id> {
    let session_target = app.canvas.draw.session.as_ref().and_then(|session| session.target);
    let has_room = |id: Id| {
        app.doc.item(id).is_some_and(|item| match &item.kind {
            ItemKind::Drawing(drawing) => drawing.point_count() + points <= MAX_POINTS_PER_DRAWING,
            _ => false,
        })
    };
    if let Some(target) = session_target.filter(|id| has_room(*id)) {
        return Some(target);
    }
    if let Some(nearby) = magnet::group_target(&app.doc, start, bounds, points) {
        return Some(nearby);
    }
    let center = (bounds.min + bounds.max) * 0.5;
    let card = magnet::card_under(&app.doc, center, None);
    let create = command::ItemCreate {
        board: app.current,
        kind: ItemKind::Drawing(Drawing { attached_to: card, ..Default::default() }),
        pos: Some(start),
        size: Some(v2(1.0, 1.0)),
        name: None,
        wall: None,
        index: None,
    };
    dispatch(app, Command::ItemCreate(create))?.items.first().copied()
}

/// Erases along the pointer's path since last frame, on every visible drawing it touches.
fn erase_at(app: &mut FrankApp, screen: Pos2, rect: Rect) {
    let cam = app.canvas.cam;
    let world = cam.to_world(rect, screen);
    let from = app.canvas.draw.eraser_last.unwrap_or(world);
    app.canvas.draw.eraser_last = Some(world);
    let radius = ERASER_RADIUS / cam.zoom.max(1e-4);
    let path = vec![from, world];
    let reach = Aabb::from_points(from.min(world) - v2(radius, radius), from.max(world) + v2(radius, radius));
    let mode = if app.canvas.draw.tool == DrawTool::PartEraser { EraseMode::Part } else { EraseMode::Strokes };
    let touched: Vec<Id> = app
        .doc
        .items
        .iter()
        .filter(|item| !item.is_hidden && item.transform.aabb().intersects(&reach))
        .filter(|item| match &item.kind {
            ItemKind::Drawing(drawing) => {
                let local: Vec<V2> = path.iter().map(|point| item.transform.world_to_local(*point)).collect();
                erase::touches(&drawing.strokes, &local, radius / item.transform.scale.max(1e-4))
            }
            _ => false,
        })
        .map(|item| item.id)
        .collect();
    let board = app.current;
    for item in touched {
        let erase = DrawingErase { board, item, path: path.clone(), radius, mode };
        dispatch(app, Command::Drawing(DrawingCommand::Erase(erase)));
    }
}

/// Hides every drawing on the board, or shows them all when they are all hidden (DR5.17.7).
fn toggle_drawings_hidden(app: &mut FrankApp) {
    let drawings: Vec<(Id, bool)> = app
        .doc
        .items
        .iter()
        .filter(|item| matches!(item.kind, ItemKind::Drawing(_)))
        .map(|item| (item.id, item.is_hidden))
        .collect();
    let should_hide = drawings.iter().any(|(_, is_hidden)| !is_hidden);
    let board = app.current;
    for (item, is_hidden) in drawings {
        if is_hidden != should_hide {
            let update = DrawingUpdate { board, item, attached_to: None, is_hidden: Some(should_hide) };
            dispatch(app, Command::Drawing(DrawingCommand::Update(update)));
        }
    }
}

/// Whether some drawing on the board is hidden and none is shown.
fn are_drawings_hidden(app: &FrankApp) -> bool {
    let mut drawings = app.doc.items.iter().filter(|item| matches!(item.kind, ItemKind::Drawing(_))).peekable();
    drawings.peek().is_some() && drawings.all(|item| item.is_hidden)
}

/// Paints the stroke in progress, the eraser under the pointer, and an outline on the drawing being edited.
pub fn paint(app: &FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    if app.tool != Tool::Draw {
        return;
    }
    let cam = app.canvas.cam;
    let draw = &app.canvas.draw;
    if let Some(target) = draw.session.as_ref().and_then(|session| session.target)
        && let Some(item) = app.doc.item(target)
    {
        let geo = super::paint::Geo::new(&cam, rect, &item.transform);
        let stroke = Stroke::new(1.0, theme::accent().gamma_multiply(0.5));
        let outline = egui::epaint::RectShape::stroke(geo.full(), 0.0, stroke, StrokeKind::Outside);
        painter.add(outline.with_angle(item.transform.rotation));
    }
    if let (Some(in_progress), Some((tool, pen))) = (&draw.stroke, draw.pen()) {
        let is_straight = ui.input(|i| i.modifiers.shift);
        let points: Vec<InkPoint> = stroke_points(in_progress, is_straight)
            .iter()
            .map(|point| InkPoint { pos: cam.to_screen(rect, point.pos()), pressure: point.pressure })
            .collect();
        ink::paint_stroke(painter, &points, pen.width * cam.zoom, theme::color(pen.color, 1.0), tool);
    }
    let is_erasing = matches!(draw.tool, DrawTool::StrokeEraser | DrawTool::PartEraser);
    if is_erasing
        && let Some(hover) = ui.input(|i| i.pointer.hover_pos()).filter(|hover| rect.contains(*hover))
    {
        painter.circle_stroke(hover, ERASER_RADIUS, Stroke::new(1.5, theme::text_secondary()));
    }
}

/// The draw bar at the top of the canvas, while the Draw tool is on.
pub fn bar(app: &mut FrankApp, ui: &egui::Ui) {
    if app.tool != Tool::Draw {
        return;
    }
    let rect = app.canvas.rect;
    egui::Area::new(egui::Id::unique("fc-draw-bar"))
        .order(Order::Foreground)
        .fixed_pos(pos2(rect.center().x, rect.top() + BAR_TOP))
        .pivot(Align2::CENTER_TOP)
        .show(ui.ctx(), |ui| {
            theme::island_frame().show(ui, |ui| {
                ui.horizontal(|ui| bar_contents(app, ui));
            });
        });
}

fn bar_contents(app: &mut FrankApp, ui: &mut egui::Ui) {
    for info in &DRAW_TOOLS {
        let is_current = app.canvas.draw.tool == info.tool;
        if icons::icon_button(ui, info.icon, BAR_ICON, is_current).on_hover_text(info.name).clicked() {
            finish_stroke(app, false);
            app.canvas.draw.set_tool(info.tool);
        }
    }
    if app.canvas.draw.pen().is_some() {
        ui.separator();
        pen_controls(app, ui);
    }
    ui.separator();
    let hide_icon = if are_drawings_hidden(app) { Icon::Eye } else { Icon::EyeSlash };
    let hide_name = if are_drawings_hidden(app) { "Show drawings" } else { "Hide drawings" };
    if icons::icon_button(ui, hide_icon, BAR_ICON, false).on_hover_text(hide_name).clicked() {
        toggle_drawings_hidden(app);
    }
    if icons::icon_button(ui, Icon::X, BAR_ICON, false).on_hover_text("Discard this session's drawing").clicked() {
        discard(app);
        return;
    }
    if icons::icon_button(ui, Icon::Check, BAR_ICON, false).on_hover_text("Done (Esc)").clicked() {
        app.set_tool(Tool::Select);
    }
}

/// Ink colours, widths and the ink effect of the current pen.
fn pen_controls(app: &mut FrankApp, ui: &mut egui::Ui) {
    let is_pencil = app.canvas.draw.tool == DrawTool::Pencil;
    let widths = if is_pencil { PENCIL_WIDTHS } else { HIGHLIGHTER_WIDTHS };
    let Some(pen) = app.canvas.draw.pen_mut() else { return };
    for ink in INKS {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(SWATCH_SIDE), Sense::click());
        let swatch_radius = SWATCH_SIDE * 0.5 - 2.0;
        ui.painter().circle(rect.center(), swatch_radius, theme::color(ink, 1.0), Stroke::new(1.0, theme::border_strong()));
        if pen.color == ink {
            ui.painter().circle_stroke(rect.center(), SWATCH_SIDE * 0.5, Stroke::new(2.0, theme::accent()));
        }
        if response.clicked() {
            pen.color = ink;
        }
    }
    ui.separator();
    for (index, width) in widths.into_iter().enumerate() {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(SWATCH_SIDE + 4.0), Sense::click());
        let is_current = pen.width == width;
        if is_current || response.hovered() {
            let fill = if is_current { theme::bg_pressed() } else { theme::bg_hover() };
            ui.painter().rect_filled(rect, 6.0, fill);
        }
        let dot = WIDTH_DOT_MIN + WIDTH_DOT_STEP * index as f32;
        ui.painter().circle_filled(rect.center(), dot, theme::text_primary());
        if response.on_hover_text(format!("{width} wide")).clicked() {
            pen.width = width;
        }
    }
    if is_pencil {
        let draw = &mut app.canvas.draw;
        let toggle = ui.selectable_label(draw.has_ink_effect, "Ink");
        if toggle.on_hover_text("Ink effect: the line thins as you draw faster").clicked() {
            draw.has_ink_effect = !draw.has_ink_effect;
        }
    }
}

/// Context menu section for a single selected drawing: stick it to the card under it, or unstick it.
pub fn stick_section(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let Some(id) = app.sel.single() else { return ControlFlow::Continue(()) };
    let Some(item) = app.doc.item(id) else { return ControlFlow::Continue(()) };
    let ItemKind::Drawing(drawing) = &item.kind else { return ControlFlow::Continue(()) };
    let board = app.current;
    let attached_to = match drawing.attached_to {
        Some(_) => Some(None),
        None => magnet::card_under(&app.doc, item.transform.pos, Some(id)).map(Some),
    };
    let Some(attached_to) = attached_to else { return ControlFlow::Continue(()) };
    let label = if attached_to.is_some() { "Stick to the card under it" } else { "Unstick from its card" };
    if ui.button(label).clicked() {
        let update = DrawingUpdate { board, item: id, attached_to: Some(attached_to), is_hidden: None };
        emit(app, Command::Drawing(DrawingCommand::Update(update)));
        ui.close();
    }
    ControlFlow::Continue(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ink_effect_thins_a_fast_pen_and_keeps_a_slow_one_full() {
        let mut pressure = 1.0;
        for _ in 0..30 {
            pressure = ink_pressure(INK_FAST_SPEED * 2.0, pressure);
        }
        assert!((pressure - MIN_INK_PRESSURE).abs() < 0.01, "{pressure}");
        for _ in 0..30 {
            pressure = ink_pressure(INK_SLOW_SPEED * 0.5, pressure);
        }
        assert!((pressure - 1.0).abs() < 0.01, "{pressure}");
    }

    #[test]
    fn shift_turns_the_stroke_into_a_straight_line_between_its_ends() {
        let points: Vec<StrokePoint> =
            (0..5).map(|step| StrokePoint { x: step as f32, y: (step * step) as f32, pressure: 0.5 }).collect();
        let stroke = StrokeInProgress { points, last_screen: Pos2::ZERO, last_time_secs: 0.0, pressure: 0.5 };
        let straight = stroke_points(&stroke, true);
        assert_eq!(straight.len(), 2);
        assert_eq!((straight[0].pos(), straight[1].pos()), (v2(0.0, 0.0), v2(4.0, 16.0)));
        assert_eq!(stroke_points(&stroke, false).len(), 5);
    }
}
