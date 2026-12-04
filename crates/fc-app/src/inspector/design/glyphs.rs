//! Small glyphs the Design panel paints itself, for the labels and segments Phosphor has no icon for: the corner
//! radius and angle labels of the number fields, the stroke weight, and the line ends, joins and dashes of the
//! stroke's segmented rows. Each is drawn in the 16 point square a label or an icon segment gives it.
// ponytail: the kit draws these as its own icons (`icon/prop/*`); these are simple strokes in the same spirit until
// the kit's SVGs are vendored.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use std::f32::consts::{FRAC_PI_2, PI};

/// Stroke of the line glyphs.
const LINE: f32 = 1.5;
/// Steps of the arcs.
const ARC_STEPS: usize = 8;
/// Thickness of the line-end bars, and the length of a bar.
const BAR_HEIGHT: f32 = 4.0;
const BAR_LENGTH: f32 = 10.0;
/// How far a round or square end reaches past the bar's end.
const END_REACH: f32 = 2.0;

fn stroke(color: Color32) -> Stroke {
    Stroke::new(LINE, color)
}

fn line(painter: &Painter, points: Vec<Pos2>, color: Color32) {
    painter.add(Shape::line(points, stroke(color)));
}

/// The corner radius label: a quarter circle bulging to the top left.
pub(in crate::inspector) fn corner(painter: &Painter, rect: Rect, color: Color32) {
    let area = rect.shrink(3.0);
    let center = pos2(area.right(), area.bottom());
    let radius = area.width();
    let points = (0..=ARC_STEPS)
        .map(|step| {
            let angle = PI + FRAC_PI_2 * step as f32 / ARC_STEPS as f32;
            center + radius * vec2(angle.cos(), angle.sin())
        })
        .collect();
    line(painter, points, color);
}

/// The rotation label: two rays from a corner.
pub(in crate::inspector) fn angle(painter: &Painter, rect: Rect, color: Color32) {
    let area = rect.shrink(3.0);
    let vertex = pos2(area.left(), area.bottom());
    let along = pos2(area.right(), area.bottom());
    let up = pos2(area.right() - 2.0, area.top() + 2.0);
    line(painter, vec![up, vertex, along], color);
}

/// The stroke weight label: three lines.
pub(in crate::inspector) fn weight(painter: &Painter, rect: Rect, color: Color32) {
    let area = rect.shrink2(vec2(3.0, 4.0));
    for y in [area.top(), area.center().y, area.bottom()] {
        painter.hline(area.x_range(), y, stroke(color));
    }
}

fn bar(rect: Rect, length: f32) -> Rect {
    Rect::from_center_size(rect.center(), vec2(length, BAR_HEIGHT))
}

/// A line that ends flat, at its end.
pub(in crate::inspector) fn end_flat(painter: &Painter, rect: Rect, color: Color32) {
    painter.rect_filled(bar(rect, BAR_LENGTH), 0.0, color);
}

/// A line that ends rounded, past its end.
pub(in crate::inspector) fn end_round(painter: &Painter, rect: Rect, color: Color32) {
    painter.rect_filled(bar(rect, BAR_LENGTH + 2.0 * END_REACH), BAR_HEIGHT / 2.0, color);
}

/// A line that ends square, past its end: the reach is lighter, so the line's own end shows.
pub(in crate::inspector) fn end_square(painter: &Painter, rect: Rect, color: Color32) {
    painter.rect_filled(bar(rect, BAR_LENGTH + 2.0 * END_REACH), 0.0, color.gamma_multiply(0.45));
    painter.rect_filled(bar(rect, BAR_LENGTH), 0.0, color);
}

/// A corner joined with a sharp point, rounded, or cut.
fn join(painter: &Painter, rect: Rect, color: Color32, corner_points: Vec<Pos2>) {
    let area = rect.shrink(3.0);
    let mut points = vec![pos2(area.left(), area.bottom())];
    points.extend(corner_points);
    points.push(pos2(area.right(), area.top()));
    painter.add(Shape::line(points, Stroke::new(2.0, color)));
}

pub(in crate::inspector) fn join_miter(painter: &Painter, rect: Rect, color: Color32) {
    let area = rect.shrink(3.0);
    join(painter, rect, color, vec![pos2(area.left(), area.top())]);
}

pub(in crate::inspector) fn join_round(painter: &Painter, rect: Rect, color: Color32) {
    let area = rect.shrink(3.0);
    let radius = area.width() / 2.0;
    let center = pos2(area.left() + radius, area.top() + radius);
    let points = (0..=ARC_STEPS)
        .map(|step| {
            let angle = PI + FRAC_PI_2 * step as f32 / ARC_STEPS as f32;
            center + radius * vec2(angle.cos(), angle.sin())
        })
        .collect();
    join(painter, rect, color, points);
}

pub(in crate::inspector) fn join_bevel(painter: &Painter, rect: Rect, color: Color32) {
    let area = rect.shrink(3.0);
    let cut = area.width() / 2.0;
    join(painter, rect, color, vec![pos2(area.left(), area.top() + cut), pos2(area.left() + cut, area.top())]);
}

/// A solid line.
pub(in crate::inspector) fn dash_solid(painter: &Painter, rect: Rect, color: Color32) {
    painter.hline(rect.shrink2(vec2(1.0, 0.0)).x_range(), rect.center().y, Stroke::new(2.0, color));
}

/// A dashed line: three dashes.
pub(in crate::inspector) fn dash_dashed(painter: &Painter, rect: Rect, color: Color32) {
    let area = rect.shrink2(vec2(1.0, 0.0));
    let step = area.width() / 5.0;
    for index in 0..3 {
        let start = area.left() + step * (index as f32 * 5.0 / 3.0 * 0.6 + 0.0);
        painter.hline(start..=start + step * 1.0, area.center().y, Stroke::new(2.0, color));
    }
}

/// The kit's `↦` on the horizontal padding field: an arrow that starts at a bar on the left.
pub(in crate::inspector) fn pad_horizontal(painter: &Painter, rect: Rect, color: Color32) {
    let area = rect.shrink(3.0);
    let middle = area.center().y;
    painter.vline(area.left(), area.y_range(), stroke(color));
    let tip = pos2(area.right(), middle);
    line(painter, vec![pos2(area.left(), middle), tip], color);
    let wings = vec![pos2(tip.x - ARROW_HEAD, middle - ARROW_HEAD), tip, pos2(tip.x - ARROW_HEAD, middle + ARROW_HEAD)];
    line(painter, wings, color);
}

/// The kit's `↧` on the vertical padding field: an arrow that starts at a bar on top.
pub(in crate::inspector) fn pad_vertical(painter: &Painter, rect: Rect, color: Color32) {
    let area = rect.shrink(3.0);
    let middle = area.center().x;
    painter.hline(area.x_range(), area.top(), stroke(color));
    let tip = pos2(middle, area.bottom());
    line(painter, vec![pos2(middle, area.top()), tip], color);
    let wings = vec![pos2(middle - ARROW_HEAD, tip.y - ARROW_HEAD), tip, pos2(middle + ARROW_HEAD, tip.y - ARROW_HEAD)];
    line(painter, wings, color);
}

/// How far an arrow head's wings reach back and to the side.
const ARROW_HEAD: f32 = 2.5;
