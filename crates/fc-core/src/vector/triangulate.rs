//! Filling any simple polygon, concave ones included: ear clipping, and [`keyhole`] to join holes to their outer
//! contour so a shape with holes is one polygon. The app paints closed paths through this (egui's own polygon fill
//! is convex only), and boolean results are stored as keyholed paths.

use crate::math::V2;

/// Triangles covering the simple polygon `points` (either winding), as indices into `points`. A polygon that
/// isn't simple (it crosses itself) still gets triangles, though some may overlap.
pub fn triangulate(points: &[V2]) -> Vec<[usize; 3]> {
    let count = points.len();
    if count < 3 {
        return Vec::new();
    }
    let mut remaining: Vec<usize> = (0..count).collect();
    if signed_area(points) < 0.0 {
        remaining.reverse();
    }
    let mut triangles = Vec::with_capacity(count - 2);
    let mut misses = 0;
    let mut cursor = 0;
    while remaining.len() > 3 {
        let length = remaining.len();
        let previous = remaining[(cursor + length - 1) % length];
        let current = remaining[cursor % length];
        let next = remaining[(cursor + 1) % length];
        if is_ear(points, &remaining, previous, current, next) {
            triangles.push([previous, current, next]);
            remaining.remove(cursor % length);
            misses = 0;
            continue;
        }
        cursor = (cursor + 1) % length;
        misses += 1;
        // No ear in a whole turn: the polygon crosses itself. Fan out what is left rather than loop forever.
        if misses > length {
            for index in 1..remaining.len() - 1 {
                triangles.push([remaining[0], remaining[index], remaining[index + 1]]);
            }
            return triangles;
        }
    }
    triangles.push([remaining[0], remaining[1], remaining[2]]);
    triangles
}

/// Twice the polygon's area, positive when it turns counter-clockwise in a y-up frame (clockwise on screen).
pub fn signed_area(points: &[V2]) -> f32 {
    let count = points.len();
    (0..count)
        .map(|index| {
            let a = points[index];
            let b = points[(index + 1) % count];
            a.x * b.y - b.x * a.y
        })
        .sum()
}

fn cross(a: V2, b: V2, c: V2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn is_ear(points: &[V2], remaining: &[usize], previous: usize, current: usize, next: usize) -> bool {
    let (a, b, c) = (points[previous], points[current], points[next]);
    let turn = cross(a, b, c);
    if turn < 0.0 {
        return false;
    }
    if turn == 0.0 {
        // A spike or a repeated point (keyhole bridges have both): cutting it off loses no area.
        return true;
    }
    !remaining.iter().any(|&index| {
        if index == previous || index == current || index == next {
            return false;
        }
        let point = points[index];
        if point == a || point == b || point == c {
            return false;
        }
        is_in_triangle(point, a, b, c)
    })
}

fn is_in_triangle(point: V2, a: V2, b: V2, c: V2) -> bool {
    cross(a, b, point) >= 0.0 && cross(b, c, point) >= 0.0 && cross(c, a, point) >= 0.0
}

/// One polygon for an outer contour and its holes: each hole is joined to the outer contour by a two-way cut from
/// its rightmost point, so ear clipping fills the outer contour and leaves the holes empty.
pub fn keyhole(outer: &[V2], holes: &[Vec<V2>]) -> Vec<V2> {
    let mut polygon: Vec<V2> = outer.to_vec();
    if signed_area(&polygon) < 0.0 {
        polygon.reverse();
    }
    let mut sorted: Vec<Vec<V2>> = holes.iter().filter(|hole| hole.len() >= 3).cloned().collect();
    let rightmost_x = |hole: &Vec<V2>| hole.iter().map(|point| point.x).fold(f32::MIN, f32::max);
    sorted.sort_by(|a, b| rightmost_x(b).total_cmp(&rightmost_x(a)));
    for mut hole in sorted {
        if signed_area(&hole) > 0.0 {
            hole.reverse();
        }
        let start = (0..hole.len()).max_by(|a, b| hole[*a].x.total_cmp(&hole[*b].x)).expect("a hole has points");
        let Some(bridge) = bridge_vertex(&polygon, hole[start]) else { continue };
        let mut joined = Vec::with_capacity(polygon.len() + hole.len() + 2);
        joined.extend_from_slice(&polygon[..=bridge]);
        for step in 0..=hole.len() {
            joined.push(hole[(start + step) % hole.len()]);
        }
        joined.push(polygon[bridge]);
        joined.extend_from_slice(&polygon[bridge + 1..]);
        polygon = joined;
    }
    polygon
}

/// The vertex of `polygon` a cut from `from` goes to: the end, right of `from`, of the nearest edge a ray to the
/// right meets.
// ponytail: the edge's right end can be hidden behind another edge in odd shapes (Eberly checks reflex vertices
// inside the triangle); boolean results haven't needed it.
fn bridge_vertex(polygon: &[V2], from: V2) -> Option<usize> {
    let count = polygon.len();
    let mut best: Option<(f32, usize)> = None;
    for index in 0..count {
        let a = polygon[index];
        let b = polygon[(index + 1) % count];
        if (a.y > from.y) == (b.y > from.y) {
            continue;
        }
        let x = a.x + (from.y - a.y) / (b.y - a.y) * (b.x - a.x);
        if x < from.x {
            continue;
        }
        let candidate = if a.x > b.x { index } else { (index + 1) % count };
        if best.is_none_or(|(nearest, _)| x < nearest) {
            best = Some((x, candidate));
        }
    }
    best.map(|(_, index)| index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v2;

    fn area_of(points: &[V2], triangles: &[[usize; 3]]) -> f32 {
        triangles.iter().map(|[a, b, c]| cross(points[*a], points[*b], points[*c]).abs() * 0.5).sum()
    }

    #[test]
    fn a_concave_l_shape_fills_its_area_and_nothing_else() {
        let l_shape = [v2(0.0, 0.0), v2(20.0, 0.0), v2(20.0, 10.0), v2(10.0, 10.0), v2(10.0, 20.0), v2(0.0, 20.0)];
        let triangles = triangulate(&l_shape);
        assert_eq!(triangles.len(), 4);
        assert!((area_of(&l_shape, &triangles) - 300.0).abs() < 1e-3);
        let mut reversed = l_shape;
        reversed.reverse();
        assert!((area_of(&reversed, &triangulate(&reversed)) - 300.0).abs() < 1e-3);
    }

    #[test]
    fn a_keyholed_square_with_a_hole_fills_the_ring() {
        let outer = [v2(0.0, 0.0), v2(30.0, 0.0), v2(30.0, 30.0), v2(0.0, 30.0)];
        let hole = vec![v2(10.0, 10.0), v2(20.0, 10.0), v2(20.0, 20.0), v2(10.0, 20.0)];
        let polygon = keyhole(&outer, &[hole]);
        assert_eq!(polygon.len(), 4 + 5 + 1);
        assert!((area_of(&polygon, &triangulate(&polygon)) - 800.0).abs() < 1e-2);
    }
}
