//! The Motion pen (MO2.3.4): draws the selected layer's position path in the viewer. Each click adds a point (a
//! press and drag bends the path there, as a pen tool's handle does); a double-click, the toolbar button again or the
//! shortcut finishes, and the points become `x` and `y` keys with `motion_path_draw` (`edit::draw_path`), one undo
//! step, replacing the layer's old position keys. Escape or another tool drops the path unfinished.
//!
//! The first point is at the playhead and the next ones 500 ms apart, squeezed to fit the composition's end; the
//! keys are where a person retimes them afterwards in the timeline. Editing a path already drawn is `path.rs`.

use super::viewer::CreateTool;
use super::{composition, edit};
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};
use fc_core::motion::apply::DrawnPoint;
use fc_core::{Id, V2};

/// Gap between two points' keys when the composition has room (milliseconds), as `motion_path_draw`'s default.
const STEP_MS: f32 = fc_core::motion::apply::DEFAULT_PEN_STEP_MS;
/// Size of a point's square and radius of a handle's knob (points).
const POINT_SIZE: f32 = 7.0;
const KNOB_RADIUS: f32 = 3.5;
/// A double-click this close (points) to the last point ends the path.
const DOUBLE_CLICK_REACH: f32 = 8.0;

/// A point being drawn: where it is (world) and the handle the path leaves it along (the arriving one mirrors it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PenPoint {
    pub at: V2,
    pub handle: V2,
}

/// The path being drawn.
#[derive(Default)]
pub struct PenState {
    pub node: Option<Id>,
    pub points: Vec<PenPoint>,
    /// A press is bending the last point's handle.
    is_bending: bool,
}

/// The pen's tool button and shortcut: starts a path on the selected layer, or finishes the one being drawn.
pub fn start(app: &mut FrankApp) {
    if app.motion_ui.viewer.create_tool == CreateTool::MotionPath {
        finish(app);
        return;
    }
    let Some(&node) = edit::selected_nodes(app).first() else {
        app.status = "Select a layer to draw its motion path".into();
        return;
    };
    app.motion_ui.playback = None;
    app.motion_ui.viewer.pen = PenState { node: Some(node), ..PenState::default() };
    app.motion_ui.viewer.create_tool = CreateTool::MotionPath;
}

/// Clicks add points, a press and drag bends the last one, a double-click finishes.
pub fn interact(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    let cam = app.motion_ui.viewer.cam;
    let Some(pointer) = response.interact_pointer_pos().or(response.hover_pos()) else { return };
    let world = cam.to_world(rect, pointer);
    // egui calls two quick clicks a double-click wherever they are, so only one on the last point ends the path;
    // quick clicks elsewhere are just more points.
    let last_on_screen = app.motion_ui.viewer.pen.points.last().map(|last| cam.to_screen(rect, last.at));
    let is_on_last = last_on_screen.is_some_and(|last| last.distance(pointer) <= DOUBLE_CLICK_REACH);
    if (response.double_clicked() || response.triple_clicked()) && is_on_last {
        finish(app);
        return;
    }
    let pen = &mut app.motion_ui.viewer.pen;
    // A click first: a release can say "clicked" and "drag stopped" in the same frame.
    if response.clicked_by(egui::PointerButton::Primary) {
        pen.points.push(PenPoint { at: world, handle: V2::ZERO });
        pen.is_bending = false;
        return;
    }
    if response.drag_started_by(egui::PointerButton::Primary) {
        let press = ui.input(|input| input.pointer.press_origin()).unwrap_or(pointer);
        pen.points.push(PenPoint { at: cam.to_world(rect, press), handle: V2::ZERO });
        pen.is_bending = true;
    }
    if response.dragged_by(egui::PointerButton::Primary)
        && pen.is_bending
        && let Some(last) = pen.points.last_mut()
    {
        last.handle = world - last.at;
    }
    if response.drag_stopped() {
        pen.is_bending = false;
    }
}

/// The key times of `count` points drawn with the playhead at `playhead_ms` in a composition `duration_ms` long: the
/// first at the playhead (the start when it is at the end), `STEP_MS` apart, closer together when the end is near.
pub fn pen_times(playhead_ms: f32, duration_ms: f32, count: usize) -> Vec<f32> {
    let start_ms = if playhead_ms < duration_ms { playhead_ms.max(0.0) } else { 0.0 };
    let gaps = count.saturating_sub(1).max(1) as f32;
    let step_ms = STEP_MS.min(((duration_ms - start_ms) / gaps).max(1.0));
    (0..count).map(|index| start_ms + step_ms * index as f32).collect()
}

/// The points as `motion_path_draw` takes them: a point with a handle bends the path out of it, and into it from
/// the other side.
pub fn drawn_points(points: &[PenPoint], times: &[f32]) -> Vec<DrawnPoint> {
    points
        .iter()
        .zip(times)
        .map(|(point, time_ms)| {
            let has_handle = point.handle != V2::ZERO;
            DrawnPoint {
                x: point.at.x,
                y: point.at.y,
                time_ms: Some(*time_ms),
                path_in: has_handle.then_some([-point.handle.x, -point.handle.y]),
                path_out: has_handle.then_some([point.handle.x, point.handle.y]),
            }
        })
        .collect()
}

/// Makes the path as the layer's position keys; fewer than two points make nothing.
pub fn finish(app: &mut FrankApp) {
    let pen = std::mem::take(&mut app.motion_ui.viewer.pen);
    app.motion_ui.viewer.create_tool = CreateTool::None;
    let (Some(node), Some(duration_ms)) = (pen.node, composition(app).map(|composition| composition.duration_ms)) else {
        return;
    };
    if pen.points.len() < 2 {
        return;
    }
    let times = pen_times(app.motion_ui.playhead_ms, duration_ms, pen.points.len());
    edit::draw_path(app, node, drawn_points(&pen.points, &times));
}

/// Draws the path so far with a rubber band to the pointer. A path left over when another tool takes over is dropped.
pub fn paint(app: &mut FrankApp, ui: &egui::Ui, painter: &egui::Painter, rect: Rect) {
    if app.motion_ui.viewer.create_tool != CreateTool::MotionPath {
        if !app.motion_ui.viewer.pen.points.is_empty() {
            app.motion_ui.viewer.pen = PenState::default();
        }
        return;
    }
    let cam = app.motion_ui.viewer.cam;
    let accent = theme::accent();
    let line = Stroke::new(1.5, accent);
    let points = &app.motion_ui.viewer.pen.points;
    let on_screen = |world: V2| cam.to_screen(rect, world);
    for pair in points.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let curve = egui::epaint::CubicBezierShape::from_points_stroke(
            [on_screen(from.at), on_screen(from.at + from.handle), on_screen(to.at - to.handle), on_screen(to.at)],
            false,
            egui::Color32::TRANSPARENT,
            line,
        );
        painter.add(curve);
    }
    for point in points {
        let at = on_screen(point.at);
        if point.handle != V2::ZERO {
            for knob in [on_screen(point.at + point.handle), on_screen(point.at - point.handle)] {
                painter.line_segment([at, knob], Stroke::new(1.0, accent));
                painter.circle(knob, KNOB_RADIUS, theme::bg_panel(), Stroke::new(1.0, accent));
            }
        }
        painter.rect_filled(Rect::from_center_size(at, Vec2::splat(POINT_SIZE)), 1.0, accent);
    }
    if let (Some(last), Some(pointer)) = (points.last(), ui.input(|input| input.pointer.hover_pos()))
        && rect.contains(pointer)
    {
        painter.line_segment([on_screen(last.at), pointer], Stroke::new(1.0, accent.gamma_multiply(0.6)));
    }
    let hint = "Motion pen: click to add points, drag to bend, double-click to finish";
    let at = Pos2::new(rect.center().x, rect.bottom() - 12.0);
    painter.text(at, Align2::CENTER_BOTTOM, hint, theme::regular(theme::UI_SM), theme::text_secondary());
}
