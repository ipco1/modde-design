//! The creation tools beyond the click-to-place shapes (MO2.2): Polygon and Star (a click, like Rectangle), the
//! Line (a drag from one end to the other) and the Pen (G: clicks add points, a click on the first point closes the
//! path, a double-click ends it). They make the same layers Design's tools make (`ItemCreate` of a polygon, and
//! `PathCreate` for a line or a pen path), so what is made here is a Design node in the frame, and shows from the
//! playhead on (`viewer::start_at_playhead`).
//!
//! `Q` goes through the shapes (Rectangle, Ellipse, Polygon, Star, Line); the Pen has its own key.

use super::viewer::{self, CreateTool, ViewerDrag};
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Pos2, Rect, Stroke, Vec2};
use fc_core::command::PathCreate;
use fc_core::kinds::polygon::{DEFAULT_POLYGON_CORNERS, Polygon};
use fc_core::{Command, ItemKind, PathPoint, V2};

/// A click this close (points) to a pen path's first point closes it.
const PEN_CLOSE_REACH: f32 = 10.0;
/// A line shorter than this (world units) isn't made.
const MIN_LINE_LENGTH: f32 = 2.0;
/// The size of a pen path's points and of the ring on the first one (points).
const PEN_POINT_SIZE: f32 = 6.0;
const PEN_FIRST_RING: f32 = 5.0;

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
            // Quick clicks before it can make the second one count as a triple-click.
            if response.double_clicked() || response.triple_clicked() {
                finish_pen(app, false);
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
    let closes = match app.canvas.pen.first() {
        Some(first) => app.canvas.pen.len() >= 2 && cam.to_screen(rect, first.p).distance(pointer) < PEN_CLOSE_REACH,
        None => false,
    };
    if closes {
        finish_pen(app, true);
        return;
    }
    app.canvas.pen.push(PathPoint { p: world, handle: V2::ZERO });
}

/// Makes the pen path as a layer (open, or closed back to its first point); fewer than two points make nothing.
pub fn finish_pen(app: &mut FrankApp, is_closed: bool) {
    let points = std::mem::take(&mut app.canvas.pen);
    app.motion_ui.viewer.create_tool = CreateTool::None;
    if points.len() < 2 {
        return;
    }
    let create = PathCreate { board: app.current, points, closed: is_closed, name: None };
    let Ok(outcome) = app.dispatch(Command::PathCreate(create)) else { return };
    if let Some(&path) = outcome.items.first() {
        viewer::start_at_playhead(app, path);
    }
}

/// Draws what is half made: the line being dragged, and the pen path with a rubber band to the pointer. A pen path
/// left over when another tool takes over is dropped.
pub fn paint_pending(app: &mut FrankApp, ui: &egui::Ui, painter: &egui::Painter, rect: Rect) {
    if app.motion_ui.viewer.create_tool != CreateTool::Pen && !app.canvas.pen.is_empty() {
        app.canvas.pen.clear();
    }
    let cam = app.motion_ui.viewer.cam;
    let stroke = Stroke::new(1.5, theme::accent());
    if let Some(ViewerDrag::Line { start, end }) = &app.motion_ui.viewer.drag {
        painter.line_segment([cam.to_screen(rect, *start), cam.to_screen(rect, *end)], stroke);
    }
    let points: Vec<Pos2> = app.canvas.pen.iter().map(|point| cam.to_screen(rect, point.p)).collect();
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
