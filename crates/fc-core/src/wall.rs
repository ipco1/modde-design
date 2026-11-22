//! Walls: titled columns that stack cards (Milanote column / Storyflow wall).
//!
//! A card belongs to a wall when `item.parent == Some(wall_id)`. The wall's
//! own `transform` is the source of truth for its position and width; its
//! height and its children's positions are derived by [`layout`].
//! Order of children = their order in `doc.items`.
//!
//! Layout writes the base `item.transform` only; animation tracks are ignored.
//!
//! OWNER: agent `core-wall`.

use crate::math::{V2, v2};
use crate::model::{Document, Id, Item, ItemKind};
use std::collections::{HashMap, HashSet};

/// Wall inner padding (left/right/bottom) and gap between cards, in world units.
pub const PAD: f32 = 10.0;
pub const GAP: f32 = 8.0;
/// Height of the wall's title row (accent bar + title + count).
pub const HEADER: f32 = 40.0;
pub const DEFAULT_WIDTH: f32 = 288.0;
/// Minimum wall height when empty (room for a "Drop cards here" hint).
pub const EMPTY_HEIGHT: f32 = 120.0;

/// True if `id` names a wall in `doc`.
pub fn is_wall(doc: &Document, id: Id) -> bool {
    doc.item(id).is_some_and(|i| matches!(i.kind, ItemKind::Wall { .. }))
}

/// Children of `wall` in stacking order.
pub fn children(doc: &Document, wall: Id) -> Vec<Id> {
    doc.items.iter().filter(|i| i.parent == Some(wall)).map(|i| i.id).collect()
}

/// Per-wall geometry needed while stacking its children.
struct Column {
    center_x: f32,
    top: f32,
    inner_w: f32,
    /// Y of the next card's top edge.
    cursor: f32,
    count: usize,
}

/// Height a card takes when stacked in a column of inner width `inner_w`.
fn card_height(item: &Item, inner_w: f32) -> f32 {
    let size = item.transform.size;
    match item.kind {
        ItemKind::Media { .. } | ItemKind::BoardRef { .. } | ItemKind::ImageStack(_) if size.x > 1e-3 => inner_w * size.y / size.x,
        _ => size.y,
    }
}

/// Recomputes every wall in `doc`: children get the wall's inner width
/// (keeping their aspect ratio for media, keeping height for others) and are
/// stacked top to bottom; the wall's height grows to fit. Rotation of children
/// is reset to 0. Call after any edit that can change wall contents.
pub fn layout(doc: &mut Document) {
    let walls: HashSet<Id> =
        doc.items.iter().filter(|i| matches!(i.kind, ItemKind::Wall { .. })).map(|i| i.id).collect();

    // Clean up: walls never nest, and cards point only at existing walls.
    let mut columns: HashMap<Id, Column> = HashMap::new();
    for item in &mut doc.items {
        if walls.contains(&item.id) {
            item.parent = None;
            let t = &mut item.transform;
            t.rotation = 0.0;
            t.scale = 1.0;
            let top = t.pos.y - t.size.y * 0.5;
            let inner_w = (t.size.x - 2.0 * PAD).max(1.0);
            columns.insert(item.id, Column { center_x: t.pos.x, top, inner_w, cursor: top + HEADER, count: 0 });
        } else if item.parent.is_some_and(|p| !walls.contains(&p)) {
            item.parent = None;
        }
    }

    // Stack children in `doc.items` order.
    for item in &mut doc.items {
        let Some(col) = item.parent.and_then(|p| columns.get_mut(&p)) else { continue };
        let h = card_height(item, col.inner_w);
        let t = &mut item.transform;
        t.rotation = 0.0;
        t.scale = 1.0;
        t.size = v2(col.inner_w, h);
        t.pos = v2(col.center_x, col.cursor + h * 0.5);
        col.cursor += h + GAP;
        col.count += 1;
    }

    // Grow or shrink each wall to fit, keeping its top edge fixed.
    for item in &mut doc.items {
        let Some(col) = columns.get(&item.id) else { continue };
        let content = if col.count == 0 { col.cursor } else { col.cursor - GAP };
        let h = (content - col.top + PAD).max(EMPTY_HEIGHT);
        item.transform.size.y = h;
        item.transform.pos.y = col.top + h * 0.5;
    }
}

/// Index where a card dropped at world point `p` would be inserted in `wall`
/// (0 = top). Used for the drop indicator.
pub fn insertion_index(doc: &Document, wall: Id, p: V2) -> usize {
    doc.items.iter().filter(|i| i.parent == Some(wall) && i.transform.pos.y < p.y).count()
}

/// Puts `item` into `wall` at `index` (moves it in `doc.items` so order matches),
/// then runs [`layout`]. No-op if `item` is itself a wall.
pub fn insert(doc: &mut Document, wall: Id, item: Id, index: usize) {
    if item == wall || !is_wall(doc, wall) || is_wall(doc, item) {
        return;
    }
    let Some(from) = doc.items.iter().position(|i| i.id == item) else { return };
    let mut card = doc.items.remove(from);
    card.parent = Some(wall);

    // Positions (after removal) of the wall's other children, in order.
    let siblings: Vec<usize> =
        doc.items.iter().enumerate().filter(|(_, i)| i.parent == Some(wall)).map(|(k, _)| k).collect();
    let at = match (index, siblings.as_slice()) {
        // Empty wall: draw the card right above the wall.
        (_, []) => doc.items.iter().position(|i| i.id == wall).map_or(doc.items.len(), |k| k + 1),
        (0, s) => s[0],
        (n, s) => s[(n - 1).min(s.len() - 1)] + 1,
    };
    doc.items.insert(at, card);
    layout(doc);
}

/// Takes `item` out of its wall, leaving it where it currently is on the canvas.
pub fn detach(doc: &mut Document, item: Id) {
    let Some(it) = doc.item_mut(item) else { return };
    if it.parent.take().is_some() {
        // Re-stack the old wall; the detached card keeps its transform.
        layout(doc);
    }
}

/// Topmost wall whose box contains `p` (ignoring `except`), for drop targeting.
pub fn wall_at(doc: &Document, p: V2, except: Option<Id>) -> Option<Id> {
    doc.items
        .iter()
        .rev()
        .filter(|i| matches!(i.kind, ItemKind::Wall { .. }) && Some(i.id) != except)
        .find(|i| i.transform.aabb().contains(p))
        .map(|i| i.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::MediaKind;

    fn wall(doc: &mut Document, pos: V2) -> Id {
        doc.add_item(ItemKind::Wall { title: "W".into() }, pos, v2(DEFAULT_WIDTH, EMPTY_HEIGHT))
    }

    fn note(doc: &mut Document, h: f32) -> Id {
        doc.add_item(ItemKind::Note { text: String::new() }, v2(500.0, 500.0), v2(100.0, h))
    }

    fn tr(doc: &Document, id: Id) -> crate::model::Transform {
        doc.item(id).unwrap().transform
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn stacks_children_top_to_bottom() {
        let mut doc = Document::default();
        let w = wall(&mut doc, v2(0.0, 0.0));
        let a = note(&mut doc, 50.0);
        let b = note(&mut doc, 30.0);
        doc.item_mut(a).unwrap().transform.rotation = 0.5;
        doc.item_mut(b).unwrap().transform.scale = 2.0;
        insert(&mut doc, w, a, 0);
        insert(&mut doc, w, b, 1);

        let top = -EMPTY_HEIGHT * 0.5;
        let inner = DEFAULT_WIDTH - 2.0 * PAD;
        let (ta, tb) = (tr(&doc, a), tr(&doc, b));
        assert_eq!(children(&doc, w), vec![a, b]);
        assert!(close(ta.size.x, inner) && close(ta.size.y, 50.0));
        assert!(close(ta.pos.x, 0.0) && close(ta.pos.y, top + HEADER + 25.0));
        assert!(close(tb.pos.y, top + HEADER + 50.0 + GAP + 15.0));
        assert_eq!((ta.rotation, tb.scale), (0.0, 1.0));
    }

    #[test]
    fn auto_height_with_minimum_and_fixed_top() {
        let mut doc = Document::default();
        let w = wall(&mut doc, v2(0.0, 100.0));
        let top = tr(&doc, w).pos.y - tr(&doc, w).size.y * 0.5;

        layout(&mut doc);
        assert!(close(tr(&doc, w).size.y, EMPTY_HEIGHT));

        let a = note(&mut doc, 200.0);
        let b = note(&mut doc, 100.0);
        insert(&mut doc, w, a, 0);
        insert(&mut doc, w, b, 1);
        let t = tr(&doc, w);
        assert!(close(t.size.y, HEADER + 300.0 + GAP + PAD));
        assert!(close(t.pos.y - t.size.y * 0.5, top));

        detach(&mut doc, a);
        detach(&mut doc, b);
        let t = tr(&doc, w);
        assert!(close(t.size.y, EMPTY_HEIGHT));
        assert!(close(t.pos.y - t.size.y * 0.5, top));
    }

    #[test]
    fn media_keeps_aspect_ratio() {
        let mut doc = Document::default();
        let w = wall(&mut doc, v2(0.0, 0.0));
        let m = doc.add_item(
            ItemKind::Media { asset: Default::default(), media: MediaKind::Image },
            v2(400.0, 0.0),
            v2(400.0, 200.0),
        );
        insert(&mut doc, w, m, 0);
        let inner = DEFAULT_WIDTH - 2.0 * PAD;
        let t = tr(&doc, m);
        assert!(close(t.size.x, inner) && close(t.size.y, inner * 0.5));
    }

    #[test]
    fn insert_at_index_orders_items() {
        let mut doc = Document::default();
        let w = wall(&mut doc, v2(0.0, 0.0));
        let (a, b, c) = (note(&mut doc, 40.0), note(&mut doc, 40.0), note(&mut doc, 40.0));
        insert(&mut doc, w, a, 0);
        insert(&mut doc, w, b, 0); // before a
        insert(&mut doc, w, c, 1); // between b and a
        assert_eq!(children(&doc, w), vec![b, c, a]);
        assert!(tr(&doc, b).pos.y < tr(&doc, c).pos.y && tr(&doc, c).pos.y < tr(&doc, a).pos.y);

        // Moving an existing child to the end; out-of-range index clamps.
        insert(&mut doc, w, b, 99);
        assert_eq!(children(&doc, w), vec![c, a, b]);

        // Drop indicator: above c → 0, between c and a → 1, below all → 3.
        let (yc, ya) = (tr(&doc, c).pos.y, tr(&doc, a).pos.y);
        assert_eq!(insertion_index(&doc, w, v2(0.0, yc - 1.0)), 0);
        assert_eq!(insertion_index(&doc, w, v2(0.0, (yc + ya) * 0.5)), 1);
        assert_eq!(insertion_index(&doc, w, v2(0.0, 1e6)), 3);

        // Children draw above the wall.
        let pos = |id| doc.items.iter().position(|i| i.id == id).unwrap();
        assert!(pos(w) < pos(c));

        // Walls can't go inside walls; unknown ids are ignored.
        let w2 = wall(&mut doc, v2(1000.0, 0.0));
        insert(&mut doc, w, w2, 0);
        insert(&mut doc, w, 9999, 0);
        insert(&mut doc, 9999, a, 0);
        assert_eq!(doc.item(w2).unwrap().parent, None);
        assert_eq!(children(&doc, w), vec![c, a, b]);
    }

    #[test]
    fn detach_keeps_position() {
        let mut doc = Document::default();
        let w = wall(&mut doc, v2(0.0, 0.0));
        let a = note(&mut doc, 40.0);
        let b = note(&mut doc, 40.0);
        insert(&mut doc, w, a, 0);
        insert(&mut doc, w, b, 1);
        let before = tr(&doc, a);
        detach(&mut doc, a);
        assert_eq!(doc.item(a).unwrap().parent, None);
        assert_eq!(tr(&doc, a), before);
        assert_eq!(children(&doc, w), vec![b]);
        // b moved up into a's slot.
        assert!(close(tr(&doc, b).pos.y, before.pos.y));
    }

    #[test]
    fn orphans_and_nested_walls_are_cleaned_up() {
        let mut doc = Document::default();
        let w = wall(&mut doc, v2(0.0, 0.0));
        let w2 = wall(&mut doc, v2(500.0, 0.0));
        let n = note(&mut doc, 40.0);
        let orphan = note(&mut doc, 40.0);
        let in_note = note(&mut doc, 40.0);
        doc.item_mut(w2).unwrap().parent = Some(w);
        doc.item_mut(orphan).unwrap().parent = Some(9999);
        doc.item_mut(in_note).unwrap().parent = Some(n);
        layout(&mut doc);
        assert_eq!(doc.item(w2).unwrap().parent, None);
        assert_eq!(doc.item(orphan).unwrap().parent, None);
        assert_eq!(doc.item(in_note).unwrap().parent, None);
        assert!(children(&doc, w).is_empty());

        // Deleting a wall frees its cards on the next layout.
        insert(&mut doc, w, n, 0);
        doc.remove(&[w]);
        layout(&mut doc);
        assert_eq!(doc.item(n).unwrap().parent, None);
    }

    #[test]
    fn wall_at_picks_topmost() {
        let mut doc = Document::default();
        let back = wall(&mut doc, v2(0.0, 0.0));
        let front = wall(&mut doc, v2(50.0, 0.0));
        // A big note on top must not count as a drop target.
        doc.add_item(ItemKind::Note { text: String::new() }, v2(50.0, 0.0), v2(500.0, 500.0));
        let p = v2(40.0, 0.0);
        assert_eq!(wall_at(&doc, p, None), Some(front));
        assert_eq!(wall_at(&doc, p, Some(front)), Some(back));
        assert_eq!(wall_at(&doc, v2(-130.0, 0.0), None), Some(back));
        assert_eq!(wall_at(&doc, v2(5000.0, 0.0), None), None);
    }
}
