//! The two erasers of draw mode (DR5.17.1): one takes every stroke it touches, the other cuts away only the
//! touched part, which can split a stroke into several. Geometry in the drawing's local units.

use super::Stroke;
use crate::math::V2;
use crate::model::dist_to_segment;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What an eraser takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EraseMode {
    /// Every stroke the eraser touches, whole.
    #[default]
    Strokes,
    /// Only the touched part of each stroke.
    Part,
}

/// Erases along `path` (local points) with `radius` (local units). A stroke counts as touched where its ink,
/// not only its center line, comes within the radius.
pub fn erase(strokes: &mut Vec<Stroke>, path: &[V2], radius: f32, mode: EraseMode) {
    match mode {
        EraseMode::Strokes => strokes.retain(|stroke| !is_touched(stroke, path, radius)),
        EraseMode::Part => {
            let pieces: Vec<Stroke> = strokes.drain(..).flat_map(|stroke| cut(stroke, path, radius)).collect();
            *strokes = pieces;
        }
    }
}

/// Whether an eraser along `path` with `radius` (local units) would take anything from these strokes, so the
/// app only sends an erase command when it changes something.
pub fn touches(strokes: &[Stroke], path: &[V2], radius: f32) -> bool {
    strokes.iter().any(|stroke| is_touched(stroke, path, radius))
}

fn is_touched(stroke: &Stroke, path: &[V2], radius: f32) -> bool {
    let reach = radius + stroke.width * 0.5;
    match stroke.points.as_slice() {
        [only] => distance_to_path(path, only.pos()) <= reach,
        points => points.windows(2).any(|pair| segment_to_path(path, pair[0].pos(), pair[1].pos()) <= reach),
    }
}

/// The pieces of `stroke` the eraser leaves. Points within reach go; a segment between two kept points that
/// the eraser crosses is cut there. Pieces of a single point left from a longer stroke are dropped.
fn cut(stroke: Stroke, path: &[V2], radius: f32) -> Vec<Stroke> {
    let reach = radius + stroke.width * 0.5;
    if let [only] = stroke.points.as_slice() {
        let is_erased = distance_to_path(path, only.pos()) <= reach;
        return if is_erased { Vec::new() } else { vec![stroke] };
    }
    let mut pieces = Vec::new();
    let mut current = Vec::new();
    for (index, point) in stroke.points.iter().enumerate() {
        if distance_to_path(path, point.pos()) <= reach {
            pieces.push(std::mem::take(&mut current));
            continue;
        }
        let is_cut_before = index > 0
            && !current.is_empty()
            && segment_to_path(path, stroke.points[index - 1].pos(), point.pos()) <= reach;
        if is_cut_before {
            pieces.push(std::mem::take(&mut current));
        }
        current.push(*point);
    }
    pieces.push(current);
    pieces
        .into_iter()
        .filter(|points| points.len() >= 2)
        .map(|points| Stroke { points, ..stroke.clone() })
        .collect()
}

fn distance_to_path(path: &[V2], point: V2) -> f32 {
    match path {
        [] => f32::INFINITY,
        [only] => (*only - point).length(),
        _ => path.windows(2).map(|pair| dist_to_segment(point, pair[0], pair[1])).fold(f32::INFINITY, f32::min),
    }
}

/// Smallest distance between the segment `a`–`b` and the path.
fn segment_to_path(path: &[V2], a: V2, b: V2) -> f32 {
    match path {
        [] => f32::INFINITY,
        [only] => dist_to_segment(*only, a, b),
        _ => path.windows(2).map(|pair| segment_distance(a, b, pair[0], pair[1])).fold(f32::INFINITY, f32::min),
    }
}

/// Distance between two segments: zero when they cross, else the nearest end to the other segment.
fn segment_distance(a: V2, b: V2, c: V2, d: V2) -> f32 {
    if segments_cross(a, b, c, d) {
        return 0.0;
    }
    let ends = [dist_to_segment(a, c, d), dist_to_segment(b, c, d), dist_to_segment(c, a, b), dist_to_segment(d, a, b)];
    ends.into_iter().fold(f32::INFINITY, f32::min)
}

fn segments_cross(a: V2, b: V2, c: V2, d: V2) -> bool {
    let side = |p: V2, q: V2, r: V2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (d1, d2) = (side(c, d, a), side(c, d, b));
    let (d3, d4) = (side(a, b, c), side(a, b, d));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

#[cfg(test)]
mod tests {
    use super::super::tests::stroke;
    use super::*;
    use crate::math::v2;

    #[test]
    fn a_fast_stroke_with_far_apart_points_is_still_cut_where_the_eraser_crosses_it() {
        let mut strokes = vec![stroke(&[(0.0, 0.0), (100.0, 0.0), (200.0, 0.0)])];
        erase(&mut strokes, &[v2(50.0, -30.0), v2(50.0, 30.0)], 2.0, EraseMode::Part);
        assert_eq!(strokes.len(), 1, "the left piece is a single point and goes: {strokes:?}");
        assert_eq!(strokes[0].points.len(), 2);
        assert_eq!(strokes[0].points[0].pos(), v2(100.0, 0.0));
    }

    #[test]
    fn an_eraser_that_misses_leaves_everything() {
        let mut strokes = vec![stroke(&[(0.0, 0.0), (100.0, 0.0)]), stroke(&[(0.0, 5.0)])];
        let before = strokes.clone();
        for mode in [EraseMode::Strokes, EraseMode::Part] {
            erase(&mut strokes, &[v2(0.0, 100.0), v2(100.0, 100.0)], 4.0, mode);
            assert_eq!(strokes, before);
        }
    }
}
