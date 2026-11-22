//! Where a link runs on the board: its ends on the edges of their items and the path between them, for each
//! [`Routing`]. Pure geometry in world units, shared by the app's drawing and hit testing.
//!
//! The path goes from the start, through the waypoints in order, to the end:
//! - straight: one segment per pair of points;
//! - curved: a smooth curve through every point (Catmull-Rom), or with no waypoints one bezier whose ends leave
//!   their items square to the side they attach to;
//! - orthogonal: horizontal and vertical segments only, with elbows between the points.
//!
//! An end on an item with the `Auto` anchor sits where the line towards the next point leaves the item's box.
//! `Top`, `Right`, `Bottom` and `Left` are the middles of those sides (they turn with the item); `Center` is the
//! center.

use super::{Anchor, Link, Routing};
use crate::math::{Aabb, V2, cubic_bezier, v2};
use crate::model::{Transform, dist_to_segment};

/// Points per curved segment once flattened.
const CURVE_STEPS: usize = 16;
/// Handle length of a curve without waypoints, as a share of the distance between its ends.
const CURVE_HANDLE_SHARE: f32 = 0.4;

/// Where one end of a link is this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// On an item: its transform at the current time and where on it the end attaches.
    Item { transform: Transform, anchor: Anchor },
    /// A free point.
    Point(V2),
}

impl Place {
    /// The point the other end aims at when nothing lies between them.
    fn aim(&self) -> V2 {
        match self {
            Place::Item { transform, .. } => transform.pos,
            Place::Point(point) => *point,
        }
    }
}

/// One end once placed: its point and, when it sits on a side of an item, the direction out of that side.
#[derive(Clone, Copy, Debug)]
struct Attached {
    point: V2,
    normal: Option<V2>,
}

/// The link's path from its start to its end, with curves flattened. Always at least two points.
pub fn route(link: &Link, from: Place, to: Place) -> Vec<V2> {
    let start_aim = link.waypoints.first().copied().unwrap_or(to.aim());
    let start = attach(from, start_aim);
    let end_aim = link.waypoints.last().copied().unwrap_or(start.point);
    let end = attach(to, end_aim);
    let mut controls = Vec::with_capacity(link.waypoints.len() + 2);
    controls.push(start.point);
    controls.extend(&link.waypoints);
    controls.push(end.point);
    let path = match link.routing {
        Routing::Straight => controls,
        Routing::Curved => curved(&controls, start.normal, end.normal),
        Routing::Orthogonal => orthogonal(&controls, start.normal, end.normal),
    };
    without_repeats(path)
}

/// World point where an end with `anchor` attaches to the item, aiming at `aim` for `Anchor::Auto`.
pub fn anchor_point(transform: &Transform, anchor: Anchor, aim: V2) -> V2 {
    attach(Place::Item { transform: *transform, anchor }, aim).point
}

/// World middle of one side of the item, or `None` for `Auto` and `Center`.
pub fn side_middle(transform: &Transform, anchor: Anchor) -> Option<V2> {
    let direction = side_direction(anchor)?;
    let half = transform.size * 0.5;
    Some(transform.local_to_world(v2(direction.x * half.x, direction.y * half.y)))
}

/// The side of the item whose middle is closest to the world point.
pub fn nearest_side(transform: &Transform, point: V2) -> Anchor {
    const SIDES: [Anchor; 4] = [Anchor::Top, Anchor::Right, Anchor::Bottom, Anchor::Left];
    let distance = |anchor: Anchor| {
        side_middle(transform, anchor).map_or(f32::INFINITY, |side| (side - point).length())
    };
    SIDES.into_iter().min_by(|a, b| distance(*a).total_cmp(&distance(*b))).unwrap_or(Anchor::Auto)
}

/// Point where the segment from the item's center towards `toward` leaves its box.
pub fn box_exit(transform: &Transform, toward: V2) -> V2 {
    let local = transform.world_to_local(toward);
    let half = transform.size * 0.5;
    let reach = (half.x / local.x.abs().max(1e-6)).min(half.y / local.y.abs().max(1e-6)).min(1.0);
    transform.local_to_world(local * reach)
}

/// Total length of a path.
pub fn length(path: &[V2]) -> f32 {
    path.windows(2).map(|pair| (pair[1] - pair[0]).length()).sum()
}

/// The point halfway along a path and the path's direction there (not normalized; zero on a point).
pub fn halfway(path: &[V2]) -> (V2, V2) {
    let Some(first) = path.first() else { return (V2::ZERO, V2::ZERO) };
    let mut left = length(path) * 0.5;
    for pair in path.windows(2) {
        let segment = pair[1] - pair[0];
        let segment_length = segment.length();
        if segment_length >= left && segment_length > 0.0 {
            return (pair[0] + segment * (left / segment_length), segment);
        }
        left -= segment_length;
    }
    (*first, V2::ZERO)
}

/// Distance from `point` to the nearest segment of a path.
pub fn distance(path: &[V2], point: V2) -> f32 {
    match path {
        [] => f32::INFINITY,
        [only] => (*only - point).length(),
        _ => path.windows(2).map(|pair| dist_to_segment(point, pair[0], pair[1])).fold(f32::INFINITY, f32::min),
    }
}

/// Bounding box of a path.
pub fn bounds(path: &[V2]) -> Option<Aabb> {
    let (first, rest) = path.split_first()?;
    let mut bounds = Aabb::from_points(*first, *first);
    for point in rest {
        bounds.min = bounds.min.min(*point);
        bounds.max = bounds.max.max(*point);
    }
    Some(bounds)
}

fn attach(place: Place, aim: V2) -> Attached {
    let (transform, anchor) = match place {
        Place::Point(point) => return Attached { point, normal: None },
        Place::Item { transform, anchor } => (transform, anchor),
    };
    match anchor {
        Anchor::Center => Attached { point: transform.pos, normal: None },
        Anchor::Auto => {
            let point = box_exit(&transform, aim);
            Attached { point, normal: Some(exit_normal(&transform, point)) }
        }
        Anchor::Top | Anchor::Right | Anchor::Bottom | Anchor::Left => {
            let direction = side_direction(anchor).unwrap_or(V2::ZERO);
            let point = side_middle(&transform, anchor).unwrap_or(transform.pos);
            Attached { point, normal: Some(direction.rotate(transform.rotation)) }
        }
    }
}

/// Local unit direction from the center to a side, or `None` for `Auto` and `Center`.
fn side_direction(anchor: Anchor) -> Option<V2> {
    match anchor {
        Anchor::Top => Some(v2(0.0, -1.0)),
        Anchor::Right => Some(v2(1.0, 0.0)),
        Anchor::Bottom => Some(v2(0.0, 1.0)),
        Anchor::Left => Some(v2(-1.0, 0.0)),
        Anchor::Auto | Anchor::Center => None,
    }
}

/// World direction out of the side of the box that the edge point `point` lies on.
fn exit_normal(transform: &Transform, point: V2) -> V2 {
    let local = transform.world_to_local(point);
    let half = (transform.size * 0.5).max(v2(1e-3, 1e-3));
    let local_normal = if local.x.abs() / half.x >= local.y.abs() / half.y {
        v2(local.x.signum(), 0.0)
    } else {
        v2(0.0, local.y.signum())
    };
    local_normal.rotate(transform.rotation)
}

fn unit(direction: V2) -> V2 {
    let length = direction.length();
    if length > 0.0 { direction / length } else { V2::ZERO }
}

fn curved(controls: &[V2], start_normal: Option<V2>, end_normal: Option<V2>) -> Vec<V2> {
    if let [start, end] = controls {
        let reach = (*end - *start).length() * CURVE_HANDLE_SHARE;
        let toward = unit(*end - *start);
        let start_handle = *start + start_normal.unwrap_or(toward) * reach;
        let end_handle = *end + end_normal.unwrap_or(-toward) * reach;
        return flatten(*start, start_handle, end_handle, *end, vec![*start]);
    }
    // Catmull-Rom through every point, as one bezier per segment.
    let last = controls.len() - 1;
    let mut path = vec![controls[0]];
    for index in 0..last {
        let before = controls[index.saturating_sub(1)];
        let from = controls[index];
        let to = controls[index + 1];
        let after = controls[(index + 2).min(last)];
        let from_handle = from + (to - before) / 6.0;
        let to_handle = to - (after - from) / 6.0;
        path = flatten(from, from_handle, to_handle, to, path);
    }
    path
}

/// Appends the bezier's points after its start to `path`.
fn flatten(start: V2, start_handle: V2, end_handle: V2, end: V2, mut path: Vec<V2>) -> Vec<V2> {
    for step in 1..=CURVE_STEPS {
        let t = step as f32 / CURVE_STEPS as f32;
        path.push(cubic_bezier(start, start_handle, end_handle, end, t));
    }
    path
}

/// Whether a direction is closer to horizontal than to vertical.
fn is_horizontal(direction: V2) -> bool {
    direction.x.abs() >= direction.y.abs()
}

fn orthogonal(controls: &[V2], start_normal: Option<V2>, end_normal: Option<V2>) -> Vec<V2> {
    let last_segment = controls.len() - 2;
    let mut path = vec![controls[0]];
    for (index, pair) in controls.windows(2).enumerate() {
        let (from, to) = (pair[0], pair[1]);
        let leaves_horizontally = match start_normal {
            Some(normal) if index == 0 => is_horizontal(normal),
            _ => is_horizontal(to - from),
        };
        let arrives_horizontally = match end_normal {
            Some(normal) if index == last_segment => is_horizontal(normal),
            _ => leaves_horizontally,
        };
        let middle = (from + to) * 0.5;
        match (leaves_horizontally, arrives_horizontally) {
            (true, true) => path.extend([v2(middle.x, from.y), v2(middle.x, to.y)]),
            (false, false) => path.extend([v2(from.x, middle.y), v2(to.x, middle.y)]),
            (true, false) => path.push(v2(to.x, from.y)),
            (false, true) => path.push(v2(from.x, to.y)),
        }
        path.push(to);
    }
    path
}

/// Drops points equal to the one before, keeping at least two points.
fn without_repeats(path: Vec<V2>) -> Vec<V2> {
    let mut kept: Vec<V2> = Vec::with_capacity(path.len());
    for point in &path {
        if kept.last() != Some(point) {
            kept.push(*point);
        }
    }
    if kept.len() < 2 {
        return vec![path[0], path[path.len() - 1]];
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::Endpoint;

    fn card(x: f32, y: f32) -> Place {
        Place::Item { transform: Transform::new(v2(x, y), v2(100.0, 60.0)), anchor: Anchor::Auto }
    }

    fn link(routing: Routing, waypoints: Vec<V2>) -> Link {
        let mut link = Link::new(1, Endpoint::item(2), Endpoint::item(3));
        link.routing = routing;
        link.waypoints = waypoints;
        link
    }

    fn passes_through(path: &[V2], point: V2) -> bool {
        distance(path, point) < 1e-3
    }

    #[test]
    fn a_straight_link_runs_between_the_facing_edges() {
        let path = route(&link(Routing::Straight, vec![]), card(0.0, 0.0), card(300.0, 0.0));
        assert_eq!(path, vec![v2(50.0, 0.0), v2(250.0, 0.0)]);
    }

    #[test]
    fn a_side_anchor_attaches_at_the_middle_of_that_side_and_turns_with_the_item() {
        let mut transform = Transform::new(v2(0.0, 0.0), v2(100.0, 60.0));
        let to = Place::Point(v2(0.0, 500.0));
        let from = Place::Item { transform, anchor: Anchor::Top };
        assert_eq!(route(&link(Routing::Straight, vec![]), from, to)[0], v2(0.0, -30.0));
        transform.rotation = std::f32::consts::FRAC_PI_2;
        let rotated = anchor_point(&transform, Anchor::Top, V2::ZERO);
        assert!((rotated - v2(30.0, 0.0)).length() < 1e-3, "{rotated:?}");
    }

    #[test]
    fn every_routing_passes_through_its_waypoints_and_keeps_its_ends() {
        let bend = v2(150.0, 200.0);
        for routing in [Routing::Straight, Routing::Curved, Routing::Orthogonal] {
            let path = route(&link(routing, vec![bend]), card(0.0, 0.0), card(300.0, 0.0));
            assert!(passes_through(&path, bend), "{routing:?}: {path:?}");
            assert!(path[0].y > 0.0 && path.last().unwrap().y > 0.0, "{routing:?} aims at the bend: {path:?}");
        }
    }

    #[test]
    fn an_orthogonal_link_has_only_horizontal_and_vertical_segments() {
        let path = route(&link(Routing::Orthogonal, vec![]), card(0.0, 0.0), card(300.0, 200.0));
        assert!(path.len() >= 3, "{path:?}");
        for pair in path.windows(2) {
            assert!(pair[0].x == pair[1].x || pair[0].y == pair[1].y, "{pair:?}");
        }
    }

    #[test]
    fn a_curve_without_waypoints_bends_away_from_the_straight_line() {
        let straight = route(&link(Routing::Straight, vec![]), card(0.0, 0.0), card(300.0, 200.0));
        let curve = route(&link(Routing::Curved, vec![]), card(0.0, 0.0), card(300.0, 200.0));
        assert_eq!((curve[0], *curve.last().unwrap()), (straight[0], straight[1]));
        assert!(length(&curve) > length(&straight));
    }

    #[test]
    fn halfway_is_the_middle_by_length_and_the_nearest_side_is_found() {
        let (middle, direction) = halfway(&[v2(0.0, 0.0), v2(10.0, 0.0), v2(10.0, 30.0)]);
        assert_eq!(middle, v2(10.0, 10.0));
        assert_eq!(direction, v2(0.0, 30.0));
        let transform = Transform::new(V2::ZERO, v2(100.0, 60.0));
        assert_eq!(nearest_side(&transform, v2(45.0, 5.0)), Anchor::Right);
        assert_eq!(nearest_side(&transform, v2(0.0, 40.0)), Anchor::Bottom);
    }
}
