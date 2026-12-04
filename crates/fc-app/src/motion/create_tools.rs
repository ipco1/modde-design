//! The creation tools beyond the click-to-place shapes (MO2.2): Polygon and Star (a click, like Rectangle), the
//! Line (a drag from one end to the other) and the Pen (G: clicks add points, a click on the first point closes the
//! path, a double-click ends it). They make the same layers Design's tools make (`ItemCreate` of a polygon, and
//! `PathCreate` for a line or a pen path), so what is made here is a Design node in the frame, and shows from the
//! playhead on (`viewer::start_at_playhead`).
//!
//! A pen path ends with a double-click, Enter, a click on its first point (closes it) or picking another tool (a
//! path with two points or more is kept, as in Design). Escape drops the points that are waiting. The points live in
//! the viewer's own [`PenDraft`], so Draft's and Design's pen never meets them.
//!
//! `Q` goes through the shapes (Rectangle, Ellipse, Polygon, Star, Line); the Pen has its own key.

use super::viewer::{self, CreateTool, ViewerDrag};
use crate::app::FrankApp;
use crate::canvas::PathEnd;
use crate::theme;
use eframe::egui::{self, Pos2, Rect, Stroke, Vec2};
use fc_core::command::PathCreate;
use fc_core::design_tree::apply::MoveOp;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeRef};
use fc_core::kinds::polygon::{DEFAULT_POLYGON_CORNERS, Polygon};
use fc_core::{Command, Id, ItemKind, PathPoint, V2};

/// A click this close (points) to a pen path's first point closes it.
const PEN_CLOSE_REACH: f32 = 10.0;
/// A line shorter than this (world units) isn't made.
const MIN_LINE_LENGTH: f32 = 2.0;
/// The size of a pen path's points and of the ring on the first one (points).
const PEN_POINT_SIZE: f32 = 6.0;
const PEN_FIRST_RING: f32 = 5.0;

/// The pen path being drawn: its points in world units, and the frame it is being drawn for.
#[derive(Default)]
pub struct PenDraft {
    /// The composition's frame when the first point went down. A path left over from another composition is dropped
    /// instead of landing in this one.
    pub(super) frame: Option<Id>,
    points: Vec<PathPoint>,
}

impl PenDraft {
    /// Whether points are waiting for the path to end.
    pub fn is_started(&self) -> bool {
        !self.points.is_empty()
    }

    /// The points placed so far (world units).
    pub fn points(&self) -> &[PathPoint] {
        &self.points
    }
}

/// The kind a click-to-place tool makes, `None` for the tools that draw or that make nothing.
pub fn kind_of(tool: CreateTool) -> Option<ItemKind> {
    match tool {
        CreateTool::Rectangle => Some(ItemKind::Rect { radius: 0.0 }),
        CreateTool::Ellipse => Some(ItemKind::Ellipse),
        CreateTool::Polygon => Some(ItemKind::Polygon(Polygon::regular(DEFAULT_POLYGON_CORNERS))),
        CreateTool::Star => Some(ItemKind::Polygon(Polygon::star())),
        CreateTool::Text => Some(ItemKind::Text { text: "Text".into(), font_size: 24.0 }),
        CreateTool::Line | CreateTool::Pen | CreateTool::MotionPath | CreateTool::None => None,
    }
}

/// `Q` again: the shape after `current` (the first one from any other tool).
pub fn next_shape(current: CreateTool) -> CreateTool {
    match current {
        CreateTool::Rectangle => CreateTool::Ellipse,
        CreateTool::Ellipse => CreateTool::Polygon,
        CreateTool::Polygon => CreateTool::Star,
        CreateTool::Star => CreateTool::Line,
        CreateTool::Line | CreateTool::Pen | CreateTool::MotionPath | CreateTool::Text | CreateTool::None => {
            CreateTool::Rectangle
        }
    }
}

/// The pointer over the viewer with the Line or Pen tool: a line is a drag, the pen clicks.
pub fn interact(app: &mut FrankApp, response: &egui::Response, rect: Rect, pointer: Pos2, tool: CreateTool) {
    let world = app.motion_ui.viewer.cam.to_world(rect, pointer);
    match tool {
        CreateTool::Line => {
            if response.drag_started_by(egui::PointerButton::Primary) {
                app.motion_ui.playback = None;
                app.motion_ui.viewer.drag = Some(ViewerDrag::Line { start: world, end: world });
            }
            if let Some(ViewerDrag::Line { end, .. }) = &mut app.motion_ui.viewer.drag {
                *end = world;
            }
            if response.drag_stopped()
                && let Some(ViewerDrag::Line { start, end }) = app.motion_ui.viewer.drag.take()
            {
                finish_line(app, start, end);
            }
        }
        CreateTool::Pen => {
            // The first click of a double-click already added the last point, so the second only ends the path.
            if response.double_clicked() || response.triple_clicked() {
                end_pen(app, PathEnd::Open);
            } else if response.clicked_by(egui::PointerButton::Primary) {
                add_pen_point(app, rect, pointer, world);
            }
        }
        _ => {}
    }
}

/// Makes the line the Line tool drew, a two-point path in the frame.
pub fn finish_line(app: &mut FrankApp, start: V2, end: V2) {
    app.motion_ui.viewer.create_tool = CreateTool::None;
    if (end - start).length() < MIN_LINE_LENGTH {
        return;
    }
    // Design's own line: a stroked two-point path named "Line".
    crate::design::create_line(app, start, end);
    if let Some(&line) = app.sel.items.first() {
        viewer::start_at_playhead(app, line);
    }
}

fn add_pen_point(app: &mut FrankApp, rect: Rect, pointer: Pos2, world: V2) {
    let cam = app.motion_ui.viewer.cam;
    let draft = &app.motion_ui.viewer.pen_draft;
    let closes = match draft.points.first() {
        Some(first) => draft.points.len() >= 2 && cam.to_screen(rect, first.p).distance(pointer) < PEN_CLOSE_REACH,
        None => false,
    };
    if closes {
        end_pen(app, PathEnd::Closed);
        return;
    }
    let frame = super::active_frame(app);
    let draft = &mut app.motion_ui.viewer.pen_draft;
    draft.frame = frame;
    draft.points.push(PathPoint { p: world, handle: V2::ZERO });
}

/// Ends the pen path and leaves the Pen tool, as the Rectangle and Line tools do after one use.
fn end_pen(app: &mut FrankApp, end: PathEnd) {
    app.motion_ui.viewer.create_tool = CreateTool::None;
    finish_pen(app, end);
}

/// Enter: ends the pen path in progress. Returns whether there was one, so Enter does nothing else then.
pub fn finish_pen_on_enter(app: &mut FrankApp) -> bool {
    if !app.motion_ui.viewer.pen_draft.is_started() {
        return false;
    }
    end_pen(app, PathEnd::Open);
    true
}

/// Escape: drops the points waiting for the path to end. Returns whether there were any, so Escape does nothing
/// else then (a second Escape leaves the tool).
pub fn cancel_pen(app: &mut FrankApp) -> bool {
    let is_started = app.motion_ui.viewer.pen_draft.is_started();
    app.motion_ui.viewer.pen_draft = PenDraft::default();
    is_started
}

/// Makes the pen path as a layer of the composition's frame (open, or closed back to its first point), selects it
/// and starts it at the playhead. Fewer than two points make nothing. A refusal from the command reaches the user
/// through the status line (`FrankApp::dispatch`), so it is never silent.
pub fn finish_pen(app: &mut FrankApp, end: PathEnd) {
    let draft = std::mem::take(&mut app.motion_ui.viewer.pen_draft);
    let Some(frame) = super::active_frame(app).filter(|frame| draft.frame == Some(*frame)) else { return };
    if draft.points.len() < 2 {
        return;
    }
    let create = PathCreate { board: app.current, points: draft.points, closed: end == PathEnd::Closed, name: None };
    let Ok(outcome) = app.dispatch(Command::PathCreate(create)) else { return };
    let Some(&path) = outcome.items.first() else { return };
    put_in_frame(app, path, frame);
    viewer::start_at_playhead(app, path);
}

/// A new item joins the frame under its centre. A path drawn mostly beside the frame has its centre outside it, so
/// it is moved in: what the Pen makes in Motion is always a layer of the composition.
fn put_in_frame(app: &mut FrankApp, path: Id, frame: Id) {
    if super::top_frame_of(app, path) == Some(frame) {
        return;
    }
    let op = DesignOp::Move(MoveOp {
        node: NodeRef::Id(path),
        parent: Some(Some(NodeRef::Id(frame))),
        index: None,
        slot: None,
    });
    let apply = DesignApply { board: app.current, ops: vec![op] };
    // A refusal is on the status line already (`FrankApp::dispatch`); the path then stays where it was drawn.
    let _ = app.dispatch(Command::Design(DesignCommand::Apply(apply)));
}

/// Draws what is half made: the line being dragged, and the pen path with a rubber band to the pointer. A pen path
/// left over when another tool takes over is made, if it has two points or more (as Design does).
pub fn paint_pending(app: &mut FrankApp, ui: &egui::Ui, painter: &egui::Painter, rect: Rect) {
    if app.motion_ui.viewer.create_tool != CreateTool::Pen && app.motion_ui.viewer.pen_draft.is_started() {
        finish_pen(app, PathEnd::Open);
    }
    let cam = app.motion_ui.viewer.cam;
    let stroke = Stroke::new(1.5, theme::accent());
    if let Some(ViewerDrag::Line { start, end }) = &app.motion_ui.viewer.drag {
        painter.line_segment([cam.to_screen(rect, *start), cam.to_screen(rect, *end)], stroke);
    }
    let points: Vec<Pos2> = app.motion_ui.viewer.pen_draft.points().iter().map(|point| cam.to_screen(rect, point.p)).collect();
    if points.is_empty() {
        return;
    }
    painter.add(egui::Shape::line(points.clone(), stroke));
    if let Some(pointer) = ui.input(|input| input.pointer.hover_pos()).filter(|pointer| rect.contains(*pointer)) {
        painter.line_segment([points[points.len() - 1], pointer], Stroke::new(1.0, theme::accent()));
    }
    for point in &points {
        painter.rect_filled(Rect::from_center_size(*point, Vec2::splat(PEN_POINT_SIZE)), 1.0, theme::accent());
    }
    if points.len() >= 2 {
        painter.circle_stroke(points[0], PEN_FIRST_RING, stroke);
    }
}
