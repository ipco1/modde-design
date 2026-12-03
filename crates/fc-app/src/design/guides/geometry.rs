//! Nearby vector geometry takes precedence over alignment of the enclosing boxes.

use super::bounds_of;
use crate::app::FrankApp;
use fc_core::{Aabb, Id, ItemKind, V2, v2};

// ponytail: bound the per-gesture work even when several imported outlines overlap.
const MAX_SNAP_SEGMENTS: usize = 8_192;

pub(super) fn snap_move(app: &FrankApp, item: Id, bounds: Aabb, threshold: f32) -> Option<V2> {
    let features = [
        bounds.min,
        v2(bounds.max.x, bounds.min.y),
        bounds.max,
        v2(bounds.min.x, bounds.max.y),
        (bounds.min + bounds.max) * 0.5,
    ];
    nearest(app, item, bounds, &features, v2(1.0, 1.0), threshold)
}

pub(super) fn snap_resize(app: &FrankApp, item: Id, bounds: Aabb, moving: V2, threshold: f32) -> Option<Aabb> {
    let edge = |sign, min, max| if sign < 0.0 { min } else { max };
    let x = edge(moving.x, bounds.min.x, bounds.max.x);
    let y = edge(moving.y, bounds.min.y, bounds.max.y);
    let corner = [v2(x, y)];
    let vertical = [v2(x, bounds.min.y), v2(x, (bounds.min.y + bounds.max.y) * 0.5), v2(x, bounds.max.y)];
    let horizontal = [v2(bounds.min.x, y), v2((bounds.min.x + bounds.max.x) * 0.5, y), v2(bounds.max.x, y)];
    let features: &[V2] = match (moving.x != 0.0, moving.y != 0.0) {
        (true, true) => &corner,
        (true, false) => &vertical,
        (false, true) => &horizontal,
        (false, false) => return None,
    };
    let axes = v2(moving.x.abs(), moving.y.abs());
    let offset = nearest(app, item, bounds, features, axes, threshold)?;
    let min = bounds.min + v2(
        if moving.x < 0.0 { offset.x } else { 0.0 },
        if moving.y < 0.0 { offset.y } else { 0.0 },
    );
    let max = bounds.max + v2(
        if moving.x > 0.0 { offset.x } else { 0.0 },
        if moving.y > 0.0 { offset.y } else { 0.0 },
    );
    let size = max - min;
    (size.x >= fc_core::auto_layout::MIN_ITEM_SIZE && size.y >= fc_core::auto_layout::MIN_ITEM_SIZE)
        .then_some(Aabb { min, max })
}

fn nearest(app: &FrankApp, item: Id, bounds: Aabb, features: &[V2], axes: V2, threshold: f32) -> Option<V2> {
    if !app.canvas.view.prefs.snaps_to_items {
        return None;
    }
    let tree = &app.design_ui.tree;
    let padding = v2(threshold, threshold);
    let near = Aabb { min: bounds.min - padding, max: bounds.max + padding };
    let mut best = None;
    let mut budget = MAX_SNAP_SEGMENTS;
    for &id in tree.siblings(item) {
        if budget == 0 {
            break;
        }
        if id == item || app.sel.items.contains(&id) {
            continue;
        }
        let Some(sibling) = tree.index_of(id)
            .and_then(|index| app.doc.items.get(index))
            .filter(|item| item.id == id)
            .or_else(|| app.doc.item(id))
        else {
            continue;
        };
        if sibling.is_hidden
            || !matches!(sibling.kind, ItemKind::Path { .. } | ItemKind::Polygon(_))
            || !bounds_of(&app.doc, tree, id).is_some_and(|bounds| near.intersects(&bounds))
        {
            continue;
        }
        let mut consider = |a, b| {
            for &feature in features {
                if let Some(target) = nearest_on_segment(feature, a, b, axes) {
                    let offset = target - feature;
                    let distance = offset.length();
                    if distance <= threshold && best.is_none_or(|(best, _)| distance < best) {
                        best = Some((distance, offset));
                    }
                }
            }
        };
        let transform = sibling.transform;
        let mut segment = |a, b| consider(transform.local_to_world(a), transform.local_to_world(b));
        match &sibling.kind {
            ItemKind::Path { points, closed } => {
                // ponytail: exact anchors and straight path segments, not the interiors of cubic curves.
                let count = points.len().min(budget);
                for (index, point) in points.iter().enumerate().take(count) {
                    let next = if index + 1 == points.len() && *closed {
                        points.first()
                    } else {
                        points.get(index + 1)
                    };
                    let end = next.filter(|next| point.handle == V2::ZERO && next.handle == V2::ZERO);
                    segment(point.p, end.map_or(point.p, |end| end.p));
                }
                budget -= count;
            }
            ItemKind::Polygon(polygon) => {
                let outline = polygon.outline(transform.size);
                let count = outline.len().min(budget);
                for (index, &point) in outline.iter().enumerate().take(count) {
                    segment(point, outline[(index + 1) % outline.len()]);
                }
                budget -= count;
            }
            _ => {}
        }
    }
    best.map(|(_, offset)| offset)
}

fn nearest_on_segment(point: V2, a: V2, b: V2, axes: V2) -> Option<V2> {
    let edge = b - a;
    let from = point - a;
    if axes.x == 0.0 || axes.y == 0.0 {
        let (delta, length) = if axes.x == 0.0 { (from.x, edge.x) } else { (from.y, edge.y) };
        if length != 0.0 {
            let t = delta / length;
            if !(0.0..=1.0).contains(&t) {
                return None;
            }
            let projected = a + edge * t;
            return Some(if axes.x == 0.0 { v2(point.x, projected.y) } else { v2(projected.x, point.y) });
        }
        if delta != 0.0 {
            return None;
        }
    }
    let length_squared = edge.x * edge.x + edge.y * edge.y;
    if length_squared == 0.0 {
        return Some(a);
    }
    let t = ((from.x * edge.x + from.y * edge.y) / length_squared).clamp(0.0, 1.0);
    Some(a + edge * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_projects_to_a_diagonal_but_edge_resize_keeps_the_untouched_axis() {
        let start = V2::ZERO;
        let end = v2(100.0, 100.0);
        assert_eq!(nearest_on_segment(v2(30.0, 34.0), start, end, v2(1.0, 1.0)), Some(v2(32.0, 32.0)));
        assert_eq!(nearest_on_segment(v2(30.0, 34.0), start, end, v2(1.0, 0.0)), Some(v2(34.0, 34.0)));
        assert_eq!(nearest_on_segment(v2(30.0, 110.0), start, end, v2(1.0, 0.0)), None);
    }
}
