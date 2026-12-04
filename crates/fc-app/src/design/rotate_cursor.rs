//! The rotate cursor of a design space: a curved double arrow, turned to face away from the layer. It shows while
//! the pointer is just outside a corner of the selection (where a press already rotates, `handles::ROTATE_ZONE`) and
//! all through a rotation drag. egui has no rotate cursor, so the system cursor is hidden and this one is painted
//! at the pointer.
//!
//! UI only: nothing here changes the board.

use super::handles::{Grab, grab_at, group_grab_at};
use crate::app::FrankApp;
use crate::canvas::drag::Drag;
use crate::canvas::handles::selection_box;
use eframe::egui::{self, Color32, CursorIcon, LayerId, Order, Painter, Pos2, Rect, Shape, Stroke, vec2};
use fc_core::V2;

/// Radius of the arrow's arc, and how far the arc runs either side of the facing direction (screen points, radians).
const ARC_RADIUS: f32 = 9.0;
const ARC_HALF_SPAN: f32 = 0.9;
/// How many straight pieces the arc is drawn with.
const ARC_STEPS: usize = 12;
/// The arrowheads at both ends of the arc: length and half width (screen points).
const HEAD_LENGTH: f32 = 6.0;
const HEAD_HALF_WIDTH: f32 = 4.0;
/// The arrow's line, and the outline that keeps it readable on any colour (screen points).
const LINE_WIDTH: f32 = 1.5;
const OUTLINE_WIDTH: f32 = 4.0;
/// The arrow's ink: black on white, like the system's own cursors, in both themes.
const CURSOR_INK: Color32 = Color32::BLACK;

/// Hides the system cursor and paints the rotate cursor at `screen` while it is over a rotate zone or a rotation is
/// being dragged. Call it each frame the pointer is over the canvas.
pub fn show(app: &FrankApp, ctx: &egui::Context, screen: Pos2, rect: Rect) {
    let Some(center) = rotation_center(app, screen, rect) else { return };
    let facing = (screen - center).angle();
    ctx.set_cursor_icon(CursorIcon::None);
    let layer = LayerId::new(Order::Tooltip, egui::Id::unique("fc-rotate-cursor"));
    paint(&ctx.layer_painter(layer), screen, facing);
}

/// The screen point the layer or selection turns around, when the pointer is in a rotate zone or a rotation is on.
fn rotation_center(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<Pos2> {
    let cam = app.canvas.cam;
    let to_screen = |world: V2| cam.to_screen(rect, world);
    match app.canvas.drag() {
        Drag::Rotate { center, .. } | Drag::GroupRotate { center, .. } => return Some(to_screen(*center)),
        Drag::None => {}
        _ => return None,
    }
    if let Some(bounds) = selection_box(app) {
        let grab = group_grab_at(app, bounds, screen, rect)?;
        return (grab == Grab::Rotate).then(|| to_screen((bounds.min + bounds.max) * 0.5));
    }
    let (id, grab) = grab_at(app, screen, rect)?;
    if grab != Grab::Rotate {
        return None;
    }
    let item = app.doc.item(id)?;
    Some(to_screen(app.doc.transform_at(item, app.time).pos))
}

/// The arrow's points: an arc around `at`, centred on the direction `facing` (radians, screen), with its two ends.
/// The arc bulges away from the layer, as Figma's does.
fn arc_points(at: Pos2, facing: f32) -> Vec<Pos2> {
    // The arc's own centre sits behind the pointer, so the arc passes through the pointer on the side facing away.
    let center = at - vec2(facing.cos(), facing.sin()) * ARC_RADIUS;
    (0..=ARC_STEPS)
        .map(|step| {
            let t = step as f32 / ARC_STEPS as f32;
            let angle = facing - ARC_HALF_SPAN + 2.0 * ARC_HALF_SPAN * t;
            center + vec2(angle.cos(), angle.sin()) * ARC_RADIUS
        })
        .collect()
}

/// A triangle at `tip`, pointing along `direction` (radians).
fn arrow_head(tip: Pos2, direction: f32) -> [Pos2; 3] {
    let forward = vec2(direction.cos(), direction.sin());
    let side = vec2(-forward.y, forward.x);
    let base = tip - forward * HEAD_LENGTH;
    [tip, base + side * HEAD_HALF_WIDTH, base - side * HEAD_HALF_WIDTH]
}

fn paint(painter: &Painter, at: Pos2, facing: f32) {
    let points = arc_points(at, facing);
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else { return };
    // The arc runs clockwise on screen: the head at the end points along the travel, the one at the start against it.
    let end_direction = facing + ARC_HALF_SPAN + std::f32::consts::FRAC_PI_2;
    let start_direction = facing - ARC_HALF_SPAN - std::f32::consts::FRAC_PI_2;
    let heads = [arrow_head(last, end_direction), arrow_head(first, start_direction)];
    // ponytail: drawn with the painter instead of a kit icon (the kit has no rotate cursor), white outline under a
    // dark line like the resize cursors of the system.
    for (color, width) in [(Color32::WHITE, OUTLINE_WIDTH), (CURSOR_INK, LINE_WIDTH)] {
        painter.add(Shape::line(points.clone(), Stroke::new(width, color)));
        for head in &heads {
            let outline = Stroke::new(if color == Color32::WHITE { OUTLINE_WIDTH } else { 0.0 }, color);
            painter.add(Shape::convex_polygon(head.to_vec(), color, outline));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn the_arc_passes_through_the_pointer_and_its_ends_sit_either_side_of_the_facing_direction() {
        let at = pos2(100.0, 100.0);
        for facing in [0.0_f32, 1.0, -2.0, std::f32::consts::PI] {
            let points = arc_points(at, facing);
            let middle = points[ARC_STEPS / 2];
            assert!((middle - at).length() < 1e-3, "facing {facing}: {middle:?}");
            let (first, last) = (points[0], points[ARC_STEPS]);
            assert!(((first - at).length() - (last - at).length()).abs() < 1e-3, "the ends mirror each other");
            assert!((first - last).length() > ARC_RADIUS, "the arc has a real span");
        }
    }
}
