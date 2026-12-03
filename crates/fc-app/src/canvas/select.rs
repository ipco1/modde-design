//! Selection rules (DR4.2) that the pointer, the keys and the menu share.
//!
//! - A click selects the item under the pointer; Shift+click or Ctrl+click (⌘ on a Mac) adds it or takes it out.
//! - **Area rule:** a marquee (drag on empty space) or a lasso (Alt+drag on empty space) selects every item whose
//!   box it touches, cards stacked in a wall included. Shift or Ctrl adds them to the selection instead.
//! - Ctrl+A selects every item on the board. With only walls selected, it selects their cards instead.
//! - Select by kind or label: the context menu's Select entries, over `fc_core::select::find_items` (MCP's
//!   `items_find`, then `selection_set`).
//!
//! The selection is view state of this window (`app.sel`); live mode's `selection_set` sets it too.

use super::view_menu;
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{Painter, Pos2, Rect, Shape, Stroke};
use fc_core::{Aabb, Id, ItemKind, V2, v2};
use std::collections::HashSet;

/// The lasso adds a point once the pointer has moved this far from the last one (screen points).
pub const LASSO_STEP: f32 = 4.0;
/// Most points a lasso keeps. At one point per 4 screen points that is a path of 8 000 points, longer than any
/// gesture across a 4K screen; past it the lasso stops growing instead of slowing the end of the drag.
pub const MAX_LASSO_POINTS: usize = 2000;

/// Adds `id` to the selection, or takes it out when it is already in.
pub fn toggle(app: &mut FrankApp, id: Id) {
    if let Some(index) = app.sel.items.iter().position(|selected| *selected == id) {
        app.sel.items.remove(index);
    } else {
        app.sel.items.push(id);
    }
    app.sel.link = None;
}

/// Adds `ids` to the selection (each once), or replaces it unless `is_additive`. In a design space they come in as
/// the layers at the depth of the area's `start` (`design::pick::area_targets`).
pub fn select_area(app: &mut FrankApp, ids: Vec<Id>, start: V2, is_additive: bool) {
    let ids = super::hit::without_hidden_comments(app, ids);
    let ids = if crate::design::is_design_board(app) {
        let start_hit = super::hit::hit(&app.doc, start, app.time);
        crate::design::pick::area_targets(app, start_hit, &ids)
    } else {
        ids
    };
    if !is_additive {
        app.sel.clear();
    }
    let mut selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    for id in ids {
        if selected.insert(id) {
            app.sel.items.push(id);
        }
    }
}

/// Ctrl+A (DR4.2.4): the cards of the selected walls when only walls are selected and they hold cards, else every
/// item on the board.
pub fn select_all_or_contents(app: &mut FrankApp) {
    let cards = selected_wall_cards(app);
    if cards.is_empty() {
        view_menu::select_all(app);
        return;
    }
    app.sel.items = cards;
    app.sel.link = None;
}

/// The cards stacked in the selected walls, in board order, when every selected item is a wall. Else empty.
pub fn selected_wall_cards(app: &FrankApp) -> Vec<Id> {
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let is_only_walls = !selected.is_empty()
        && app
            .doc
            .items
            .iter()
            .filter(|item| selected.contains(&item.id))
            .all(|item| matches!(item.kind, ItemKind::Wall { .. }));
    if !is_only_walls {
        return Vec::new();
    }
    let is_in_selected_wall = |parent: Option<Id>| parent.is_some_and(|wall_id| selected.contains(&wall_id));
    app.doc.items.iter().filter(|item| is_in_selected_wall(item.parent)).map(|item| item.id).collect()
}

/// The items a lasso through `points` (world units, closed back to the first) touches: by the area rule, every
/// item whose box shares any area with the lasso.
pub fn lasso_hits(app: &FrankApp, points: &[V2]) -> Vec<Id> {
    let Some(bounds) = polygon_bounds(points) else { return Vec::new() };
    let time = app.time;
    let is_touched = |item_bounds: Aabb| item_bounds.intersects(&bounds) && polygon_touches_box(points, item_bounds);
    app.doc
        .items
        .iter()
        .filter(|item| is_touched(app.doc.transform_at(item, time).aabb()))
        .map(|item| item.id)
        .collect()
}

fn polygon_bounds(points: &[V2]) -> Option<Aabb> {
    let first = *points.first()?;
    let bounds = points.iter().fold(Aabb { min: first, max: first }, |bounds, point| Aabb {
        min: bounds.min.min(*point),
        max: bounds.max.max(*point),
    });
    Some(bounds)
}

/// Whether the closed polygon `polygon` and the box share any area: a polygon point in the box, a box corner in the
/// polygon, or an edge of one crossing an edge of the other.
pub fn polygon_touches_box(polygon: &[V2], bounds: Aabb) -> bool {
    if polygon.len() < 3 {
        return polygon.iter().any(|point| bounds.contains(*point));
    }
    if polygon.iter().any(|point| bounds.contains(*point)) {
        return true;
    }
    let corners = [bounds.min, v2(bounds.max.x, bounds.min.y), bounds.max, v2(bounds.min.x, bounds.max.y)];
    if corners.iter().any(|corner| contains_point(polygon, *corner)) {
        return true;
    }
    let box_edges = [
        (corners[0], corners[1]),
        (corners[1], corners[2]),
        (corners[2], corners[3]),
        (corners[3], corners[0]),
    ];
    polygon_edges(polygon).any(|(a, b)| box_edges.iter().any(|(c, d)| segments_cross(a, b, *c, *d)))
}

/// The edges of a closed polygon, the last one back to the first point.
fn polygon_edges(polygon: &[V2]) -> impl Iterator<Item = (V2, V2)> + '_ {
    polygon.iter().zip(polygon.iter().cycle().skip(1)).map(|(a, b)| (*a, *b))
}

/// Even-odd rule: whether `point` is inside the closed polygon.
fn contains_point(polygon: &[V2], point: V2) -> bool {
    let mut is_inside = false;
    for (a, b) in polygon_edges(polygon) {
        let crosses_row = (a.y > point.y) != (b.y > point.y);
        if crosses_row && point.x < a.x + (point.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            is_inside = !is_inside;
        }
    }
    is_inside
}

/// Whether segment a–b crosses segment c–d (touching counts; segments on one line count where they overlap).
fn segments_cross(a: V2, b: V2, c: V2, d: V2) -> bool {
    let side = |p: V2, q: V2, r: V2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (d1, d2) = (side(c, d, a), side(c, d, b));
    let (d3, d4) = (side(a, b, c), side(a, b, d));
    let is_collinear = d1 == 0.0 && d2 == 0.0;
    if is_collinear {
        let overlaps = |p: f32, q: f32, r: f32, s: f32| p.min(q) <= r.max(s) && r.min(s) <= p.max(q);
        return overlaps(a.x, b.x, c.x, d.x) && overlaps(a.y, b.y, c.y, d.y);
    }
    d1 * d2 <= 0.0 && d3 * d4 <= 0.0
}

/// The lasso in progress: its path, closed back to the start.
pub fn paint_lasso(app: &FrankApp, painter: &Painter, rect: Rect, points: &[V2]) {
    let cam = app.canvas.cam;
    let screen: Vec<Pos2> = points.iter().map(|point| cam.to_screen(rect, *point)).collect();
    if screen.len() < 2 {
        return;
    }
    // A freehand path isn't convex and egui fills convex shapes only, so the lasso is its outline.
    painter.add(Shape::closed_line(screen, Stroke::new(1.0, theme::selection_box())));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(min: V2, side: f32) -> Vec<V2> {
        vec![min, min + v2(side, 0.0), min + v2(side, side), min + v2(0.0, side)]
    }

    #[test]
    fn a_lasso_touches_a_box_it_overlaps_and_misses_one_outside() {
        let lasso = square(v2(0.0, 0.0), 100.0);
        let overlapping = Aabb { min: v2(90.0, 90.0), max: v2(150.0, 150.0) };
        let outside = Aabb { min: v2(200.0, 0.0), max: v2(250.0, 50.0) };
        assert!(polygon_touches_box(&lasso, overlapping));
        assert!(!polygon_touches_box(&lasso, outside));
    }

    #[test]
    fn a_lasso_inside_a_box_or_around_it_touches_it() {
        let big = Aabb { min: v2(-500.0, -500.0), max: v2(500.0, 500.0) };
        assert!(polygon_touches_box(&square(v2(0.0, 0.0), 10.0), big), "lasso drawn inside a large card");
        let small = Aabb { min: v2(40.0, 40.0), max: v2(60.0, 60.0) };
        assert!(polygon_touches_box(&square(v2(0.0, 0.0), 100.0), small), "lasso drawn around a card");
    }

    #[test]
    fn a_thin_lasso_crossing_a_box_touches_it_though_no_point_is_inside() {
        let lasso = vec![v2(-100.0, 49.0), v2(200.0, 49.0), v2(200.0, 51.0), v2(-100.0, 51.0)];
        let crossed = Aabb { min: v2(0.0, 0.0), max: v2(100.0, 100.0) };
        assert!(polygon_touches_box(&lasso, crossed));
    }

    #[test]
    fn an_l_shaped_lasso_misses_a_box_in_its_notch() {
        let lasso = vec![
            v2(0.0, 0.0),
            v2(100.0, 0.0),
            v2(100.0, 20.0),
            v2(20.0, 20.0),
            v2(20.0, 100.0),
            v2(0.0, 100.0),
        ];
        let in_notch = Aabb { min: v2(50.0, 50.0), max: v2(90.0, 90.0) };
        assert!(!polygon_touches_box(&lasso, in_notch));
    }
}
