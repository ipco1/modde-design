//! Angular (conic) gradient fills on the canvas. egui meshes only blend colours between vertices, which can't turn a
//! colour round a point, so the shape's triangles are cut into the same flat wedges the SVG export writes
//! (`fc_core::paint::ANGULAR_WEDGES`, one colour each). A wedge is the part between two rays from the shape's
//! centre, so each cut is two straight lines through the origin; a triangle is only cut by the wedges it can meet.

use fc_core::paint::{ANGULAR_WEDGES, GradientStop, angular_edge_degrees, angular_wedge_color};
use fc_core::{Rgba, V2, v2};

/// How near the centre a triangle's corner or edge counts as touching it (local units).
const CENTER_TOLERANCE: f32 = 1e-3;
/// A cut piece smaller than this is a sliver along a wedge's edge and isn't drawn (local units squared).
const MIN_PIECE_AREA: f32 = 1e-4;

/// A flat-coloured convex piece of the shape inside one wedge, in the shape's local space.
pub(super) struct WedgePiece {
    pub points: Vec<V2>,
    pub color: Rgba,
}

/// The triangles cut along the wedges of a gradient that starts at `start_degrees`, with the stops' colours.
pub(super) fn pieces(triangles: &[[V2; 3]], start_degrees: f32, stops: &[GradientStop]) -> Vec<WedgePiece> {
    let rays: Vec<V2> = (0..=ANGULAR_WEDGES)
        .map(|edge| {
            let angle = angular_edge_degrees(start_degrees, edge).to_radians();
            v2(angle.cos(), angle.sin())
        })
        .collect();
    let colors: Vec<Rgba> = (0..ANGULAR_WEDGES).map(|wedge| angular_wedge_color(stops, wedge)).collect();
    let mut pieces = Vec::new();
    for triangle in triangles {
        for wedge in wedges_met(triangle, start_degrees) {
            let (from, to) = (rays[wedge], rays[wedge + 1]);
            let inside_from = clip(triangle.to_vec(), |point| cross(from, point));
            let inside = clip(inside_from, |point| -cross(to, point));
            if inside.len() >= 3 && area(&inside) > MIN_PIECE_AREA {
                pieces.push(WedgePiece { points: inside, color: colors[wedge] });
            }
        }
    }
    pieces
}

/// The indices of the wedges `triangle` can reach: all of them when it touches the centre, else the ones between its
/// corners' directions (a triangle that leaves the centre out spans under half a turn), one extra on each side.
fn wedges_met(triangle: &[V2; 3], start_degrees: f32) -> Vec<usize> {
    let count = ANGULAR_WEDGES as i64;
    if touches_center(triangle) {
        return (0..ANGULAR_WEDGES).collect();
    }
    let turns = triangle.map(|corner| turn_in_wedges(corner, start_degrees));
    let wrapped = |from: f32, to: f32| (to - from + count as f32 / 2.0).rem_euclid(count as f32) - count as f32 / 2.0;
    let offsets = [0.0, wrapped(turns[0], turns[1]), wrapped(turns[0], turns[2])];
    let lowest = offsets.iter().copied().fold(f32::MAX, f32::min);
    let highest = offsets.iter().copied().fold(f32::MIN, f32::max);
    let first = (turns[0] + lowest).floor() as i64 - 1;
    let last = (turns[0] + highest).floor() as i64 + 1;
    let wanted = (last - first + 1).min(count);
    (0..wanted).map(|step| (first + step).rem_euclid(count) as usize).collect()
}

/// Where `point` is round the centre, in wedges from the start: 0 up to [`ANGULAR_WEDGES`].
fn turn_in_wedges(point: V2, start_degrees: f32) -> f32 {
    let degrees = point.y.atan2(point.x).to_degrees() - start_degrees;
    (degrees / 360.0).rem_euclid(1.0) * ANGULAR_WEDGES as f32
}

/// Whether the origin is in the triangle or within [`CENTER_TOLERANCE`] of its edge.
fn touches_center(triangle: &[V2; 3]) -> bool {
    let [a, b, c] = *triangle;
    let sides = [cross(b - a, v2(0.0, 0.0) - a), cross(c - b, v2(0.0, 0.0) - b), cross(a - c, v2(0.0, 0.0) - c)];
    sides.iter().all(|side| *side >= -CENTER_TOLERANCE) || sides.iter().all(|side| *side <= CENTER_TOLERANCE)
}

fn cross(a: V2, b: V2) -> f32 {
    a.x * b.y - a.y * b.x
}

/// The area of a polygon.
fn area(points: &[V2]) -> f32 {
    let count = points.len();
    (0..count).map(|index| cross(points[index], points[(index + 1) % count])).sum::<f32>().abs() * 0.5
}

/// The part of the convex `polygon` where `side` is 0 or more (Sutherland–Hodgman against one line). `side` is a
/// signed distance from a line through the origin, so a cut point is the same whichever wedge makes it.
fn clip(polygon: Vec<V2>, side: impl Fn(V2) -> f32) -> Vec<V2> {
    let count = polygon.len();
    let mut kept = Vec::with_capacity(count + 1);
    for index in 0..count {
        let current = polygon[index];
        let previous = polygon[(index + count - 1) % count];
        let (current_side, previous_side) = (side(current), side(previous));
        if (current_side >= 0.0) != (previous_side >= 0.0) {
            let along = previous_side / (previous_side - current_side);
            kept.push(previous + (current - previous) * along);
        }
        if current_side >= 0.0 {
            kept.push(current);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_stops() -> Vec<GradientStop> {
        vec![GradientStop::new(0.0, Rgba::rgb(255, 0, 0)), GradientStop::new(1.0, Rgba::rgb(0, 0, 255))]
    }

    fn square(half: f32) -> [[V2; 3]; 2] {
        let (a, b, c, d) = (v2(-half, -half), v2(half, -half), v2(half, half), v2(-half, half));
        [[a, b, c], [a, c, d]]
    }

    #[test]
    fn the_wedges_of_a_box_add_up_to_the_box_with_no_gap_or_overlap() {
        let all = pieces(&square(50.0), 0.0, &two_stops());
        let total: f32 = all.iter().map(|piece| area(&piece.points)).sum();
        assert!((total - 100.0 * 100.0).abs() < 1.0, "{total}");
        assert!(all.len() >= ANGULAR_WEDGES, "every wedge shows in a box round the centre");
    }

    #[test]
    fn every_piece_has_the_colour_the_gradient_has_where_the_piece_is() {
        use fc_core::paint::{FillKind, gradient_color, gradient_position};
        let stops = two_stops();
        let kind = FillKind::Angular { angle_degrees: 30.0, stops: stops.clone() };
        let size = v2(100.0, 60.0);
        let half = size * 0.5;
        let (a, b, c, d) = (v2(-half.x, -half.y), v2(half.x, -half.y), v2(half.x, half.y), v2(-half.x, half.y));
        for piece in pieces(&[[a, b, c], [a, c, d]], 30.0, &stops) {
            let sum = piece.points.iter().fold(v2(0.0, 0.0), |sum, point| sum + *point);
            let center = sum * (1.0 / piece.points.len() as f32);
            let expected = gradient_color(&stops, gradient_position(&kind, size, center)).0;
            let color = piece.color.0;
            let is_close = (0..3).all(|channel| (i32::from(color[channel]) - i32::from(expected[channel])).abs() <= 8);
            // A piece the seam runs through is one wedge wide and may sit on either side of it.
            let is_at_seam = !(0.02..=0.98).contains(&gradient_position(&kind, size, center));
            assert!(is_close || is_at_seam, "{color:?} vs {expected:?} at {center:?}");
        }
    }

    #[test]
    fn a_triangle_off_to_one_side_is_cut_by_few_wedges_with_the_right_colours() {
        let off_centre = [[v2(40.0, -4.0), v2(60.0, -4.0), v2(60.0, 4.0)]];
        let cut = pieces(&off_centre, -90.0, &two_stops());
        assert!(cut.len() < 8, "{}", cut.len());
        let total: f32 = cut.iter().map(|piece| area(&piece.points)).sum();
        assert!((total - area(&off_centre[0])).abs() < 1e-2);
        // To the right with the start at the top is a quarter turn: halfway between red and blue.
        let middle = cut[cut.len() / 2].color.0;
        assert!((i32::from(middle[0]) - 190).abs() < 8 && (i32::from(middle[2]) - 65).abs() < 8, "{middle:?}");
    }

    #[test]
    fn a_triangle_across_the_wrap_is_cut_on_both_sides_of_the_start() {
        // Straight up is the start; the triangle straddles it.
        let across = [[v2(-3.0, -40.0), v2(3.0, -40.0), v2(0.0, -60.0)]];
        let cut = pieces(&across, -90.0, &two_stops());
        let total: f32 = cut.iter().map(|piece| area(&piece.points)).sum();
        assert!((total - area(&across[0])).abs() < 1e-2, "{total}");
        let reds = cut.iter().filter(|piece| piece.color.0[0] > 250).count();
        let blues = cut.iter().filter(|piece| piece.color.0[2] > 250).count();
        assert!(reds > 0 && blues > 0, "the seam is between red and blue: {reds} {blues}");
    }
}
