//! Draw mode (DR5.17, kit screen D-08): the Draw tool (D) dims the board and turns it into a drawing surface.
//! The draw bar (`Toolbar/DraftDrawing`) takes the floating toolbar's place at the bottom: pencil, highlighter
//! (translucent, under the pencil), an eraser for whole strokes, one for the touched part, and select; ink colour
//! and width, the ink effect (the pen thins as it speeds up), the magnet, hide/show drawings, undo, Discard and
//! Save. A pill at the top says how to leave. Shift while drawing makes a straight line.
//!
//! **Pen pressure.** A pen that reports pressure sets the width of each point (DR5.17.2). egui has no pressure on its
//! pointer events; it comes as the `force` of touch events, which winit fills from Windows Ink (WM_POINTER, pen and
//! touch). On Linux (X11, Wayland) and macOS winit reports no force for a pen, so there the ink effect is the only
//! thinning. A point's pressure is the pen's when the frame has one, else the ink effect's.
//!
//! - **Session.** Entering draw mode closes the open undo step, and nothing is committed until draw mode ends,
//!   so everything drawn in one session is one undo step (`FrankApp::at_rest` waits while a session is open).
//!   Save (or Esc, or another tool) keeps it; Discard undoes it. The bar's undo takes back the session's strokes
//!   one at a time, newest first, with `drawing_strokes_erase`; an eraser stroke can't be taken back that way.
//! - **Where a stroke goes.** A stroke joins the drawing it lands near on the same card, or the sketch it
//!   starts in (`fc_core::kinds::drawing::magnet::group_target`); otherwise it starts a new drawing, stuck to
//!   the card under it while the magnet is on. Double-clicking a drawing or a sketch opens draw mode on it, and
//!   every stroke of that session goes into it.
//! - Every change is a command (`item_create`, `drawing_stroke_add`, `drawing_strokes_erase`, `drawing_erase`,
//!   `drawing_update`).
//!
//! The canvas calls [`handle`] before its own pointer handling, [`paint`] after the overlays, and [`bar`] last.

use super::emit;
use super::hit::hit;
use super::ink::{self, InkPoint};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::tool::Tool;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, TooltipExt};
use eframe::egui::{
    self, Align2, CornerRadius, CursorIcon, Margin, Order, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, pos2,
    vec2,
};
use fc_core::kinds::drawing::erase::{self, EraseMode};
use fc_core::kinds::drawing::{
    DrawingErase, DrawingStrokeAdd, DrawingStrokesErase, DrawingUpdate, MAX_POINTS_PER_DRAWING, magnet,
};
use fc_core::kinds::{Drawing, DrawingCommand, Stroke as InkStroke, StrokePoint, StrokeTool};
use fc_core::{Aabb, BoardId, Command, Id, ItemKind, Outcome, Rgba, V2, command, v2};
use std::ops::ControlFlow;
use crate::i18n::trf;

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
/// The draw bar's distance from the canvas bottom (the floating toolbar's), its padding and the gap between its
/// buttons (screen points, kit `Toolbar/DraftDrawing`).
const BAR_EDGE: f32 = 16.0;
const BAR_PADDING: i8 = 8;
const BAR_GAP: f32 = 4.0;
/// The draw bar's width in one row, padding included (screen points; a test measures the real bar against it). A
/// canvas narrower than this plus the edges gets the bar in two rows.
const BAR_ONE_ROW_WIDTH: f32 = 880.0;
/// Height of the bar's group dividers.
const DIVIDER_HEIGHT: f32 = 20.0;
/// An ink swatch: its slot width and the swatch's diameter; the selected one gets an accent ring around it.
const SWATCH_SLOT: f32 = 22.0;
const SWATCH_DIAMETER: f32 = 20.0;
const SWATCH_RING_GAP: f32 = 2.0;
/// Width dots of the bar: the dot's radius for the thinnest choice and the step between choices (screen points).
const WIDTH_DOT_MIN: f32 = 2.0;
const WIDTH_DOT_STEP: f32 = 1.25;
/// How much of the canvas colour is laid over the board in draw mode, so the ink stands out (kit D-08).
const BOARD_DIM: f32 = 0.6;
/// The "Draw mode" pill at the top: distance from the canvas top, height, padding left and right.
const PILL_TOP: f32 = 16.0;
const PILL_HEIGHT: f32 = 32.0;
const PILL_PADDING_X: f32 = 16.0;
const PILL_ICON_GAP: f32 = 8.0;
const PILL_TEXT: &str = "Draw mode · Esc to exit";
/// Inks of the bar (content colours, not chrome): the kit's five (black, red, blue, green, orange), then the
/// yellow, purple and white the bar had before the kit.
// ponytail: yellow, purple and white are not in the kit's bar; yellow is the highlighter's default ink, and purple
// and white were offered before, so drawings made with them can still be continued in the same ink.
pub(crate) const INKS: [Rgba; 8] = [
    Rgba::rgb(0x18, 0x18, 0x1B),
    Rgba::rgb(0xDC, 0x26, 0x26),
    Rgba::rgb(0x25, 0x63, 0xEB),
    Rgba::rgb(0x16, 0xA3, 0x4A),
    Rgba::rgb(0xEA, 0x58, 0x0C),
    Rgba::rgb(0xFA, 0xCC, 0x15),
    Rgba::rgb(0x93, 0x33, 0xEA),
    Rgba::rgb(0xFF, 0xFF, 0xFF),
];
/// Default inks: black for the pencil, yellow for the highlighter.
const PENCIL_INK: usize = 0;
const HIGHLIGHTER_INK: usize = 5;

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

/// One line of the bar's tool buttons: what the tooltip says, and the hint under it (the Draw tool's hint line).
struct DrawToolInfo {
    tool: DrawTool,
    icon: Icon,
    name: &'static str,
    hint: &'static str,
}

const DRAW_TOOLS: [DrawToolInfo; 5] = [
    DrawToolInfo {
        tool: DrawTool::Pencil,
        icon: Icon::PencilSimple,
        name: "Pencil",
        hint: "Draw freehand; Shift draws a straight line.",
    },
    DrawToolInfo {
        tool: DrawTool::Highlighter,
        icon: Icon::HighlighterCircle,
        name: "Highlighter",
        hint: "See-through ink under the pencil's; Shift draws a straight line.",
    },
    DrawToolInfo {
        tool: DrawTool::StrokeEraser,
        icon: Icon::Eraser,
        name: "Eraser: whole strokes",
        hint: "Takes every stroke it touches.",
    },
    DrawToolInfo {
        tool: DrawTool::PartEraser,
        icon: Icon::Scissors,
        name: "Eraser: only what it touches",
        hint: "Cuts the touched part out of a stroke.",
    },
    DrawToolInfo {
        tool: DrawTool::Select,
        icon: Icon::Cursor,
        name: "Select",
        hint: "Select and move drawings and cards without leaving draw mode.",
    },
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
    /// Whether a new drawing sticks to the card under it (the bar's magnet).
    has_magnet: bool,
    session: Option<Session>,
    stroke: Option<StrokeInProgress>,
    /// Where the eraser was last frame (world units), while it is pressed.
    eraser_last: Option<V2>,
    /// The finger or pen whose force sets the width while a stroke is drawn; the other touches are ignored.
    pen_touch: Option<egui::TouchId>,
    /// What Design's draw bar has picked (brush or pencil, which brush); Draft's bar doesn't read it.
    pub(crate) design: crate::design::draw_bar::DesignDraw,
}

impl Default for DrawState {
    fn default() -> Self {
        DrawState {
            tool: DrawTool::Pencil,
            pencil: PenSettings { color: INKS[PENCIL_INK], width: PENCIL_WIDTHS[1] },
            highlighter: PenSettings { color: INKS[HIGHLIGHTER_INK], width: HIGHLIGHTER_WIDTHS[1] },
            has_ink_effect: true,
            has_magnet: true,
            session: None,
            stroke: None,
            eraser_last: None,
            pen_touch: None,
            design: crate::design::draw_bar::DesignDraw::default(),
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

    /// The pointer's tool in draw mode.
    pub(crate) fn tool(&self) -> DrawTool {
        self.tool
    }

    /// The current pen's colour and width, when the tool draws.
    pub(crate) fn pen_look(&self) -> Option<(Rgba, f32)> {
        self.pen().map(|(_, pen)| (pen.color, pen.width))
    }

    /// Sets the current pen's colour; an eraser or select has no pen and ignores it.
    pub(crate) fn set_pen_color(&mut self, color: Rgba) {
        if let Some(pen) = self.pen_mut() {
            pen.color = color;
        }
    }

    /// Sets the current pen's width (world units), kept inside what a drawing accepts.
    pub(crate) fn set_pen_width(&mut self, width: f32) {
        if let Some(pen) = self.pen_mut() {
            pen.width = width.clamp(fc_core::kinds::drawing::MIN_STROKE_WIDTH, fc_core::kinds::drawing::MAX_STROKE_WIDTH);
        }
    }

    /// Whether the pencil thins as the pointer speeds up.
    pub(crate) fn set_ink_effect(&mut self, has_ink_effect: bool) {
        self.has_ink_effect = has_ink_effect;
    }

    /// Whether a new drawing sticks to the card under it.
    pub(crate) fn has_magnet(&self) -> bool {
        self.has_magnet
    }

    pub(crate) fn toggle_magnet(&mut self) {
        self.has_magnet = !self.has_magnet;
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
    /// The strokes this session added, oldest first, as (drawing, stroke index): what the bar's undo takes back.
    /// Emptied by an eraser, which can move the indices.
    added_strokes: Vec<(Id, usize)>,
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
    if crate::design::is_design_board(app) {
        crate::design::draw_bar::sync_pen(app);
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
            let mut pen_touch = app.canvas.draw.pen_touch;
            let (time_secs, device_pressure) = ui.input(|i| (i.time, pen_pressure(&i.events, &mut pen_touch)));
            app.canvas.draw.pen_touch = pen_touch;
            add_point(app, screen, rect, time_secs, device_pressure);
        }
        (true, Some(screen)) => erase_at(app, screen, rect),
        _ => {
            let is_straight = ui.input(|i| i.modifiers.shift);
            finish_stroke(app, is_straight);
            app.canvas.draw.eraser_last = None;
            app.canvas.draw.pen_touch = None;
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
    // The ink effect and the magnet start as the preferences say (Settings › Canvas › Drawing); the bar's buttons
    // change them for this session only.
    let prefs = crate::prefs::get();
    app.canvas.draw.has_ink_effect = prefs.draws_with_ink_effect;
    app.canvas.draw.has_magnet = prefs.draws_with_magnet;
    let session = Session { board: app.current, target, has_changes: false, added_strokes: Vec::new() };
    app.canvas.draw.session = Some(session);
}

fn end_session(app: &mut FrankApp) {
    finish_stroke(app, false);
    app.canvas.draw.session = None;
    app.canvas.draw.eraser_last = None;
}

/// Leaves draw mode and undoes everything drawn in the session.
pub(crate) fn discard(app: &mut FrankApp) {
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

/// The pressure a pen reports this frame (`MIN_INK_PRESSURE`..1), from the last event that has force of the active
/// touch: the first one seen, until it ends (`active` keeps it between frames). A second finger on the screen
/// doesn't change the width. `None` for a mouse, a trackpad and any platform whose pen gives no force. A pen that
/// reports 0 at the first touch still draws a thin line instead of an invisible one.
fn pen_pressure(events: &[egui::Event], active: &mut Option<egui::TouchId>) -> Option<f32> {
    let mut pressure = None;
    for event in events {
        let egui::Event::Touch { id, phase, force, .. } = event else { continue };
        if *active.get_or_insert(*id) != *id {
            continue;
        }
        if let Some(force) = force.filter(|force| force.is_finite()) {
            pressure = Some(force.clamp(0.0, 1.0).max(MIN_INK_PRESSURE));
        }
        if matches!(phase, egui::TouchPhase::End | egui::TouchPhase::Cancel) {
            *active = None;
        }
    }
    pressure
}

fn add_point(app: &mut FrankApp, screen: Pos2, rect: Rect, time_secs: f64, device_pressure: Option<f32>) {
    let world = app.canvas.cam.to_world(rect, screen);
    let draw = &mut app.canvas.draw;
    let has_ink_effect = draw.has_ink_effect && draw.tool == DrawTool::Pencil;
    let Some(stroke) = &mut draw.stroke else {
        let pressure = device_pressure.unwrap_or(1.0);
        let first = StrokePoint { x: world.x, y: world.y, pressure };
        let stroke =
            StrokeInProgress { points: vec![first], last_screen: screen, last_time_secs: time_secs, pressure };
        draw.stroke = Some(stroke);
        return;
    };
    let distance = screen.distance(stroke.last_screen);
    if distance < MIN_POINT_SPACING || stroke.points.len() >= MAX_STROKE_POINTS {
        return;
    }
    let elapsed_secs = (time_secs - stroke.last_time_secs).max(1e-3) as f32;
    if let Some(pressure) = device_pressure {
        stroke.pressure = pressure;
    } else if has_ink_effect {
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
    let Some(outcome) = dispatch(app, Command::Drawing(DrawingCommand::StrokeAdd(add))) else { return };
    let added = outcome.parts.first().and_then(|index| usize::try_from(*index).ok());
    if let (Some(index), Some(session)) = (added, &mut app.canvas.draw.session) {
        session.added_strokes.push((item, index));
    }
}

/// Switches the pointer's tool from a bar's button: the stroke being drawn is kept first.
pub(crate) fn pick_tool(app: &mut FrankApp, tool: DrawTool) {
    finish_stroke(app, false);
    app.canvas.draw.set_tool(tool);
}

/// The bar's undo: takes back the newest stroke of the session. A drawing left without strokes goes with it.
pub(crate) fn undo_stroke(app: &mut FrankApp) {
    let Some(session) = &mut app.canvas.draw.session else { return };
    let Some((item, index)) = session.added_strokes.pop() else { return };
    let erase = DrawingStrokesErase { board: app.current, item, strokes: vec![index] };
    dispatch(app, Command::Drawing(DrawingCommand::StrokesErase(erase)));
}

pub(crate) fn can_undo_stroke(app: &FrankApp) -> bool {
    app.canvas.draw.session.as_ref().is_some_and(|session| !session.added_strokes.is_empty())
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
    let card = if app.canvas.draw.has_magnet { magnet::card_under(&app.doc, center, None) } else { None };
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
    if !touched.is_empty()
        && let Some(session) = &mut app.canvas.draw.session
    {
        session.added_strokes.clear();
    }
    for item in touched {
        let erase = DrawingErase { board, item, path: path.clone(), radius, mode };
        dispatch(app, Command::Drawing(DrawingCommand::Erase(erase)));
    }
}

/// Hides every drawing on the board, or shows them all when they are all hidden (DR5.17.7).
pub(crate) fn toggle_drawings_hidden(app: &mut FrankApp) {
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
pub(crate) fn are_drawings_hidden(app: &FrankApp) -> bool {
    let mut drawings = app.doc.items.iter().filter(|item| matches!(item.kind, ItemKind::Drawing(_))).peekable();
    drawings.peek().is_some() && drawings.all(|item| item.is_hidden)
}

/// Dims the board, paints the drawings near the view again on top of the dim, then the stroke in progress, the
/// eraser under the pointer, and an outline on the drawing being edited.
pub fn paint(app: &FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    if app.tool != Tool::Draw {
        return;
    }
    painter.rect_filled(rect, 0.0, theme::bg_canvas().gamma_multiply(BOARD_DIM));
    paint_drawings_over_dim(app, painter, rect);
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

/// The picture area on screen of the cropped image a drawing is stuck to (DR5.17.6): its ink is cut there, as the
/// crop cuts the picture. `None` for a drawing on anything else, or on an image shown whole (its strokes may run
/// past the edges, as drawn).
// ponytail: one look-up of the image per drawing stuck to a picture and on screen (`Document::item` scans the
// board); a clip on a turned image is its upright box.
pub fn cropped_picture(
    doc: &fc_core::Document,
    drawing: &Drawing,
    cam: &super::camera::Camera,
    rect: egui::Rect,
) -> Option<egui::Rect> {
    let image = doc.item(drawing.attached_to?)?;
    if !matches!(image.kind, ItemKind::Media { .. }) {
        return None;
    }
    let crop = image.image.as_ref().and_then(|edits| edits.crop)?;
    if crop.is_full() {
        return None;
    }
    let caption = if image.caption.is_empty() { 0.0 } else { fc_core::kinds::image::CAPTION_HEIGHT };
    let geo = super::paint::Geo::new(cam, rect, &image.transform);
    let picture = egui::vec2(image.transform.size.x, (image.transform.size.y - caption).max(0.0));
    Some(geo.sub(egui::Vec2::ZERO, picture))
}

/// The ink of every shown drawing near the view, so it stays at full strength over the dimmed board. A sketch's
/// ink is cut off at its frame, as its card does. Only the items near the view are visited (the board index);
/// while the index is stale this frame, the ink stays dimmed.
fn paint_drawings_over_dim(app: &FrankApp, painter: &Painter, rect: Rect) {
    let Some(near_view) = super::items_near_view(app) else { return };
    let cam = app.canvas.cam;
    // One buffer for every stroke's screen points, so the pass allocates once, not once per stroke.
    let mut points: Vec<InkPoint> = Vec::new();
    for index in near_view {
        let Some(item) = app.doc.items.get(index) else { continue };
        let ItemKind::Drawing(drawing) = &item.kind else { continue };
        if item.is_hidden {
            continue;
        }
        let transform = app.doc.transform_at(item, app.time);
        let geo = super::paint::Geo::new(&cam, rect, &transform);
        let clipped;
        let ink_painter = if drawing.has_frame {
            clipped = painter.with_clip_rect(geo.full().intersect(rect));
            &clipped
        } else if let Some(picture) = cropped_picture(&app.doc, drawing, &cam, rect) {
            clipped = painter.with_clip_rect(picture.intersect(rect));
            &clipped
        } else {
            painter
        };
        // Highlighter first, so pencil ink stays on top of it (as the drawing card paints them).
        for tool in [StrokeTool::Highlighter, StrokeTool::Pencil] {
            for stroke in drawing.strokes.iter().filter(|stroke| stroke.tool == tool) {
                points.clear();
                points.extend(stroke.points.iter().map(|point| InkPoint {
                    pos: cam.to_screen(rect, transform.local_to_world(point.pos())),
                    pressure: point.pressure,
                }));
                let color = theme::color(stroke.color, geo.opacity);
                ink::paint_stroke(ink_painter, &points, stroke.width * geo.scale, color, tool);
            }
        }
    }
}

/// How the draw bar's buttons are laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarRows {
    /// The kit's bar: everything in one row.
    One,
    /// The pen row (tools, inks, widths) over the action row (ink effect, magnet, hide, undo, Discard, Save), for a
    /// canvas too narrow for one row (a window of 1100 points with both panels docked is about 620 wide).
    // ponytail: two rows is my answer to a bar the kit draws only in one; a compact bar like the toolbar's would
    // hide controls instead.
    Two,
}

/// The rows a canvas `canvas_width` wide gives the draw bar.
fn bar_rows(canvas_width: f32) -> BarRows {
    if canvas_width < BAR_ONE_ROW_WIDTH + 2.0 * BAR_EDGE { BarRows::Two } else { BarRows::One }
}

/// While the Draw tool is on: the draw bar at the bottom of the canvas, where the floating toolbar sits (the
/// toolbar steps aside, `toolbar::show`), and the "Draw mode" pill at the top.
pub fn bar(app: &mut FrankApp, ui: &egui::Ui) {
    if app.tool != Tool::Draw {
        return;
    }
    let rect = app.canvas.rect;
    mode_pill(ui.ctx(), rect);
    if crate::design::is_design_board(app) {
        crate::design::draw_bar::show(app, ui);
        return;
    }
    let frame = theme::island_frame().inner_margin(Margin::same(BAR_PADDING)).outer_margin(Margin::ZERO);
    let rows = bar_rows(rect.width());
    egui::Area::new(egui::Id::unique("fc-draw-bar"))
        .order(Order::Foreground)
        .fixed_pos(pos2(rect.center().x, rect.bottom() - BAR_EDGE).round())
        .pivot(Align2::CENTER_BOTTOM)
        .constrain(false)
        .show(ui.ctx(), |ui| {
            frame.show(ui, |ui| bar_contents(app, ui, rows));
        });
}

/// The dark pill at the top of the canvas: "Draw mode · Esc to exit". Not interactive.
fn mode_pill(ctx: &egui::Context, canvas: Rect) {
    let layer = egui::LayerId::new(Order::Foreground, egui::Id::unique("fc-draw-pill"));
    let painter = ctx.layer_painter(layer).with_clip_rect(canvas);
    // The tooltip fill in both themes, so the text on it is white.
    let text_color = theme::palette().text_on_accent;
    let galley = painter.layout_no_wrap(PILL_TEXT.to_owned(), theme::medium(theme::UI_MD), text_color);
    let width = PILL_PADDING_X * 2.0 + theme::ICON_SIZE + PILL_ICON_GAP + galley.size().x;
    let pill_center = pos2(canvas.center().x, canvas.top() + PILL_TOP + PILL_HEIGHT * 0.5);
    let pill = Rect::from_center_size(pill_center, vec2(width, PILL_HEIGHT)).round();
    painter.rect_filled(pill, CornerRadius::same((PILL_HEIGHT * 0.5) as u8), theme::bg_tooltip());
    let icon_center = pos2(pill.left() + PILL_PADDING_X + theme::ICON_SIZE * 0.5, pill.center().y);
    let icon_rect = Rect::from_center_size(icon_center, Vec2::splat(theme::ICON_SIZE));
    icons::paint(&painter, icon_rect, Icon::Scribble, text_color);
    let text_left = icon_center.x + theme::ICON_SIZE * 0.5 + PILL_ICON_GAP;
    painter.galley(pos2(text_left, pill.center().y - galley.size().y * 0.5), galley, text_color);
}

/// The bar, left to right: draw tools | inks | widths, ink effect | magnet, hide drawings | undo | Discard, Save.
/// In two rows the line breaks before the ink effect.
fn bar_contents(app: &mut FrankApp, ui: &mut egui::Ui, rows: BarRows) {
    match rows {
        BarRows::One => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = BAR_GAP;
                pen_row(app, ui);
                action_row(app, ui);
            });
        }
        BarRows::Two => {
            ui.spacing_mut().item_spacing.y = BAR_GAP;
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = BAR_GAP;
                    pen_row(app, ui);
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = BAR_GAP;
                    action_row(app, ui);
                });
            });
        }
    }
}

/// The bar's first half: draw tools | inks | widths.
fn pen_row(app: &mut FrankApp, ui: &mut egui::Ui) {
    for info in &DRAW_TOOLS {
        let is_current = app.canvas.draw.tool == info.tool;
        let button = widgets::tool_button(ui, info.icon, is_current, false);
        if button.tooltip_with_hint(info.name, "", info.hint).clicked() {
            finish_stroke(app, false);
            app.canvas.draw.set_tool(info.tool);
        }
    }
    widgets::vertical_separator(ui, DIVIDER_HEIGHT);
    // The pen controls stay in place, greyed out, while an eraser or select is on, so the bar keeps its width.
    let has_pen = app.canvas.draw.pen().is_some();
    ui.add_enabled_ui(has_pen, |ui| ink_swatches(app, ui));
    widgets::vertical_separator(ui, DIVIDER_HEIGHT);
    ui.add_enabled_ui(has_pen, |ui| pen_widths(app, ui));
}

/// The bar's second half: ink effect | magnet, hide drawings | undo | Discard, Save.
fn action_row(app: &mut FrankApp, ui: &mut egui::Ui) {
    let is_pencil = app.canvas.draw.tool == DrawTool::Pencil;
    ui.add_enabled_ui(is_pencil, |ui| {
        let draw = &mut app.canvas.draw;
        let tip = "Ink effect: the line thins as you draw faster";
        if widgets::icon_button(ui, Icon::PenNib, IconButtonSize::Large, draw.has_ink_effect, tip).clicked() {
            draw.has_ink_effect = !draw.has_ink_effect;
        }
    });
    widgets::vertical_separator(ui, DIVIDER_HEIGHT);
    let draw = &mut app.canvas.draw;
    let magnet_tip = if draw.has_magnet {
        "Magnet on: a new drawing sticks to the card under it"
    } else {
        "Magnet off: new drawings stay free"
    };
    if widgets::icon_button(ui, Icon::Magnet, IconButtonSize::Large, draw.has_magnet, magnet_tip).clicked() {
        draw.has_magnet = !draw.has_magnet;
    }
    let are_hidden = are_drawings_hidden(app);
    let hide_icon = if are_hidden { Icon::Eye } else { Icon::EyeSlash };
    let hide_name = if are_hidden { "Show drawings" } else { "Hide drawings" };
    if widgets::icon_button(ui, hide_icon, IconButtonSize::Large, false, hide_name).clicked() {
        toggle_drawings_hidden(app);
    }
    widgets::vertical_separator(ui, DIVIDER_HEIGHT);
    let can_undo = can_undo_stroke(app);
    ui.add_enabled_ui(can_undo, |ui| {
        let tip = "Undo the last stroke";
        if widgets::icon_button(ui, Icon::ArrowUUpLeft, IconButtonSize::Large, false, tip).clicked() {
            undo_stroke(app);
        }
    });
    widgets::vertical_separator(ui, DIVIDER_HEIGHT);
    let discard_tip = "Leave draw mode and drop everything drawn since you entered it";
    let discard_button = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Discard");
    if discard_button.tooltip(discard_tip).clicked() {
        discard(app);
        return;
    }
    let save_tip = "Keep the drawing and leave draw mode";
    let save_button = widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Save");
    if save_button.tooltip_with_shortcut(save_tip, "Esc").clicked() {
        app.set_tool(Tool::Select);
    }
}

/// The current pen's ink colours. Greyed out when the `Ui` is disabled (no pen on).
fn ink_swatches(app: &mut FrankApp, ui: &mut egui::Ui) {
    let Some(pen) = app.canvas.draw.pen_mut() else {
        // No pen: the same swatches, inert, so the bar keeps its width.
        for ink in INKS {
            paint_swatch(ui, ink, false);
        }
        return;
    };
    for ink in INKS {
        if paint_swatch(ui, ink, pen.color == ink).clicked() {
            pen.color = ink;
        }
    }
}

pub(crate) fn paint_swatch(ui: &mut egui::Ui, ink: Rgba, is_current: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(SWATCH_SLOT, theme::TOOL_BUTTON_SIZE), Sense::click());
    let opacity = if ui.is_enabled() { 1.0 } else { 0.4 };
    let radius = SWATCH_DIAMETER * 0.5;
    let border = Stroke::new(1.0, theme::border_strong().gamma_multiply(opacity));
    ui.painter().circle(rect.center(), radius, theme::color(ink, opacity), border);
    if is_current && ui.is_enabled() {
        let ring = Stroke::new(2.0, theme::accent());
        ui.painter().circle_stroke(rect.center(), radius + SWATCH_RING_GAP, ring);
    }
    response
}

/// The current pen's widths, as dots of growing size.
fn pen_widths(app: &mut FrankApp, ui: &mut egui::Ui) {
    let is_highlighter = app.canvas.draw.tool == DrawTool::Highlighter;
    let widths = if is_highlighter { HIGHLIGHTER_WIDTHS } else { PENCIL_WIDTHS };
    let current = app.canvas.draw.pen().map(|(_, pen)| pen.width);
    for (index, width) in widths.into_iter().enumerate() {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(theme::TOOL_BUTTON_SIZE), Sense::click());
        let is_current = current == Some(width);
        let is_hovered = response.hovered() && ui.is_enabled();
        if is_current || is_hovered {
            let fill = if is_current { theme::bg_pressed() } else { theme::bg_hover() };
            ui.painter().rect_filled(rect, theme::RADIUS_MD, fill);
        }
        let dot_color = if ui.is_enabled() { theme::icon_default() } else { theme::icon_disabled() };
        let dot = WIDTH_DOT_MIN + WIDTH_DOT_STEP * index as f32;
        ui.painter().circle_filled(rect.center(), dot, dot_color);
        // The tooltip's text is built only while the dot is hovered.
        let response = if response.hovered() { response.tooltip(&trf("{} wide", &[&width])) } else { response };
        if response.clicked()
            && let Some(pen) = app.canvas.draw.pen_mut()
        {
            pen.width = width;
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
    fn a_canvas_too_narrow_for_the_bar_gets_it_in_two_rows() {
        assert_eq!(bar_rows(1440.0 - 480.0), BarRows::One, "both panels docked at 1440 points leave 960");
        assert_eq!(bar_rows(1100.0 - 480.0), BarRows::Two, "both panels docked at 1100 points leave 620");
        let narrowest_for_one_row = BAR_ONE_ROW_WIDTH + 2.0 * BAR_EDGE;
        assert_eq!(bar_rows(narrowest_for_one_row), BarRows::One);
        assert_eq!(bar_rows(narrowest_for_one_row - 1.0), BarRows::Two);
    }

    /// The width of the bar's widest row as the app draws it, padding included.
    fn drawn_bar_width(rows: BarRows) -> f32 {
        let dir = std::env::temp_dir().join(format!("fc-draw-bar-{}-{rows:?}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        app.tool = Tool::Draw;
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let frame = |ctx: &egui::Context, add: &mut dyn FnMut(&mut egui::Ui)| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 900.0))),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| add(ui));
            output.textures_delta.clear();
        };
        frame(&ctx, &mut |_| {}); // the app's fonts load one frame after `theme::apply`
        let mut width = 0.0;
        frame(&ctx, &mut |ui| {
            width = ui.scope(|ui| bar_contents(&mut app, ui, rows)).response.rect.width();
        });
        let _ = std::fs::remove_dir_all(&dir);
        width + f32::from(BAR_PADDING) * 2.0
    }

    #[test]
    fn the_bar_in_one_row_is_no_wider_than_the_width_that_chooses_it_and_two_rows_fit_a_narrow_canvas() {
        let one_row = drawn_bar_width(BarRows::One);
        assert!(one_row <= BAR_ONE_ROW_WIDTH, "the one-row bar is {one_row} points wide");
        let two_rows = drawn_bar_width(BarRows::Two);
        assert!(two_rows + 2.0 * BAR_EDGE <= 620.0, "the wider of the two rows is {two_rows} points");
    }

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

    fn touch(force: Option<f32>) -> egui::Event {
        touch_of(1, force)
    }

    fn touch_of(id: u64, force: Option<f32>) -> egui::Event {
        egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(id),
            phase: egui::TouchPhase::Move,
            pos: Pos2::ZERO,
            force,
        }
    }

    #[test]
    fn a_pen_reports_the_pressure_of_the_last_touch_that_has_one() {
        let mut active = None;
        assert_eq!(pen_pressure(&[], &mut active), None, "a mouse has none");
        assert_eq!(pen_pressure(&[touch(None)], &mut None), None, "a touch screen without force has none");
        assert_eq!(pen_pressure(&[touch(Some(0.4)), touch(Some(0.6)), touch(None)], &mut None), Some(0.6));
        assert_eq!(pen_pressure(&[touch(Some(3.0))], &mut None), Some(1.0), "clamped to 1");
        assert_eq!(pen_pressure(&[touch(Some(f32::NAN))], &mut None), None, "a bad reading is no reading");
    }

    #[test]
    fn a_pressure_of_zero_still_leaves_a_visible_line() {
        assert_eq!(pen_pressure(&[touch(Some(0.0))], &mut None), Some(MIN_INK_PRESSURE));
        assert_eq!(pen_pressure(&[touch(Some(-1.0))], &mut None), Some(MIN_INK_PRESSURE));
    }

    #[test]
    fn only_the_first_touch_sets_the_pressure_until_it_ends() {
        let mut active = None;
        let events = [touch_of(7, Some(0.5)), touch_of(9, Some(1.0))];
        assert_eq!(pen_pressure(&events, &mut active), Some(0.5), "the second finger is ignored");
        assert_eq!(active, Some(egui::TouchId(7)));
        assert_eq!(pen_pressure(&[touch_of(9, Some(0.9))], &mut active), None, "so it is next frame");
        let end = egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(7),
            phase: egui::TouchPhase::End,
            pos: Pos2::ZERO,
            force: None,
        };
        assert_eq!(pen_pressure(&[end], &mut active), None);
        assert_eq!(active, None, "the touch ended");
    }

    /// A draw session on a throwaway project, with a stroke moved over two points 20 screen points apart.
    fn stroke_after_two_points(first: Option<f32>, second: Option<f32>, has_ink_effect: bool) -> Vec<f32> {
        let dir = std::env::temp_dir().join(format!("fc-pen-pressure-{}-{first:?}-{second:?}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        app.canvas.draw.has_ink_effect = has_ink_effect;
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        add_point(&mut app, pos2(100.0, 100.0), rect, 0.0, first);
        add_point(&mut app, pos2(120.0, 100.0), rect, 0.001, second);
        let stroke = app.canvas.draw.stroke.take().expect("a stroke started");
        let _ = std::fs::remove_dir_all(&dir);
        stroke.points.iter().map(|point| point.pressure).collect()
    }

    #[test]
    fn the_pens_pressure_sets_each_points_width_and_wins_over_the_ink_effect() {
        let pressures = stroke_after_two_points(Some(0.3), Some(0.8), true);
        assert_eq!(pressures, vec![0.3, 0.8], "20 points in a millisecond is fast, but the pen's pressure wins");
    }

    #[test]
    fn without_a_pen_pressure_the_ink_effect_or_full_width_applies_as_before() {
        let thinned = stroke_after_two_points(None, None, true);
        assert_eq!(thinned[0], 1.0);
        assert!(thinned[1] < 1.0, "a fast mouse stroke thins with the ink effect on: {thinned:?}");
        assert_eq!(stroke_after_two_points(None, None, false), vec![1.0, 1.0], "with it off the width stays full");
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
