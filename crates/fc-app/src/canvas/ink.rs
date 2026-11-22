//! Painting ink strokes on screen: the drawing card's strokes and draw mode's stroke in progress (DR5.17).
//!
//! A pencil stroke whose pressure varies is painted segment by segment, each as wide as its points' pressure
//! says, with a round dot at every point to close the joints. A stroke with even pressure, and every highlighter
//! stroke, is one anti-aliased polyline (a translucent highlighter painted in segments would darken at each
//! overlap). Points closer than `MIN_POINT_GAP` on screen are skipped, so a zoomed-out drawing costs few shapes.

use eframe::egui::{Color32, Painter, Pos2, Shape, Stroke};
use fc_core::kinds::StrokeTool;

/// Opacity of highlighter ink.
pub const HIGHLIGHTER_OPACITY: f32 = 0.4;
/// Points closer than this on screen to the last painted one are skipped (screen points).
const MIN_POINT_GAP: f32 = 1.0;
/// Width at zero pressure, as a share of the stroke's full width.
const MIN_PRESSURE_WIDTH: f32 = 0.3;
/// Pressures within this of each other paint as one even polyline.
const EVEN_PRESSURE: f32 = 0.05;
/// Strokes are never thinner than this on screen (screen points), so ink stays visible zoomed out.
const MIN_SCREEN_WIDTH: f32 = 0.75;

/// One stroke point on screen.
#[derive(Clone, Copy, Debug)]
pub struct InkPoint {
    pub pos: Pos2,
    /// 0..1.
    pub pressure: f32,
}

/// Paints a stroke `full_width` screen points wide at full pressure.
pub fn paint_stroke(painter: &Painter, points: &[InkPoint], full_width: f32, color: Color32, tool: StrokeTool) {
    let points = decimated(points);
    let color = match tool {
        StrokeTool::Pencil => color,
        StrokeTool::Highlighter => color.gamma_multiply(HIGHLIGHTER_OPACITY),
    };
    let width_at = |pressure: f32| (full_width * pressure_share(pressure)).max(MIN_SCREEN_WIDTH);
    match points.as_slice() {
        [] => {}
        [only] => {
            painter.circle_filled(only.pos, width_at(only.pressure) * 0.5, color);
        }
        _ if tool == StrokeTool::Highlighter || has_even_pressure(&points) => {
            let width = width_at(points[0].pressure);
            painter.add(Shape::line(points.iter().map(|point| point.pos).collect(), Stroke::new(width, color)));
        }
        _ => {
            for pair in points.windows(2) {
                let width = width_at((pair[0].pressure + pair[1].pressure) * 0.5);
                painter.line_segment([pair[0].pos, pair[1].pos], Stroke::new(width, color));
            }
            for point in &points {
                painter.circle_filled(point.pos, width_at(point.pressure) * 0.5, color);
            }
        }
    }
}

/// Width share at a pressure: `MIN_PRESSURE_WIDTH` at 0, full at 1.
fn pressure_share(pressure: f32) -> f32 {
    MIN_PRESSURE_WIDTH + (1.0 - MIN_PRESSURE_WIDTH) * pressure.clamp(0.0, 1.0)
}

fn has_even_pressure(points: &[InkPoint]) -> bool {
    let min = points.iter().map(|point| point.pressure).fold(f32::INFINITY, f32::min);
    let max = points.iter().map(|point| point.pressure).fold(f32::NEG_INFINITY, f32::max);
    max - min <= EVEN_PRESSURE
}

/// The points to paint: each at least `MIN_POINT_GAP` from the one before, and always the last one.
fn decimated(points: &[InkPoint]) -> Vec<InkPoint> {
    let mut kept: Vec<InkPoint> = Vec::with_capacity(points.len());
    for point in points {
        match kept.last() {
            Some(last) if last.pos.distance(point.pos) < MIN_POINT_GAP => {}
            _ => kept.push(*point),
        }
    }
    if let (Some(last), Some(kept_last)) = (points.last(), kept.last())
        && kept.len() > 1
        && kept_last.pos != last.pos
    {
        kept.push(*last);
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn point(x: f32) -> InkPoint {
        InkPoint { pos: pos2(x, 0.0), pressure: 1.0 }
    }

    #[test]
    fn points_closer_than_a_screen_point_are_skipped_but_the_last_one_stays() {
        let points = [point(0.0), point(0.2), point(0.4), point(0.6), point(5.0)];
        let kept: Vec<f32> = decimated(&points).iter().map(|point| point.pos.x).collect();
        assert_eq!(kept, vec![0.0, 5.0]);
        let crowded = [point(0.0), point(0.3), point(1.5), point(1.8)];
        let kept: Vec<f32> = decimated(&crowded).iter().map(|point| point.pos.x).collect();
        assert_eq!(kept, vec![0.0, 1.5, 1.8]);
    }

    #[test]
    fn pressure_thins_a_stroke_down_to_a_floor() {
        assert_eq!(pressure_share(1.0), 1.0);
        assert_eq!(pressure_share(0.0), MIN_PRESSURE_WIDTH);
    }
}
