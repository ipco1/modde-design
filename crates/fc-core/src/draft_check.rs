//! A check for a Draft board that nothing lies on top of something else by accident.
//!
//! Used by the tests that guard the shipped sample project (`sample.rs`, and the app's own check over the board as
//! the canvas lays it out). It looks only at the cards on the board itself: the cards stacked inside a wall are the
//! wall's business (`wall::layout`), and the things that overlap on purpose are left out. A free wall holds the cards
//! inside it, so a card that is completely inside one is fine and a card that sticks out of one is not.

use crate::kinds::comment::Presentation;
use crate::model::{Document, Id, Item, ItemKind};

/// The height a comment card is drawn at when it has a message and a reaction or two, in world units. A card's
/// stored height (120) is where it starts; the canvas grows it with its messages, so the check uses the larger one.
// ponytail: the sample's thread ("1 message", one reaction row, the reply field) measures 228 in the app.
pub const COMMENT_CARD_SHOWN_HEIGHT: f32 = 240.0;
/// Overlaps smaller than this on either side are rounding, not a mistake (world units).
const SLACK: f32 = 0.5;

/// Pairs of top-level items (by id) whose boxes overlap, the cards a user would see on top of each other.
///
/// Left out, because they overlap on purpose: zones (areas that mark what is inside them), pin comments (a pin sits
/// on its item), drawings and Design frames, and everything inside a wall or a frame. A free wall counts against
/// every card that is partly inside it.
pub fn top_level_overlaps(doc: &Document) -> Vec<(Id, Id)> {
    let boxes: Vec<(Id, [f32; 4])> = doc.items.iter().filter(|item| is_checked(item)).map(|item| (item.id, shown_box(item))).collect();
    let mut overlaps = Vec::new();
    for (index, (first, a)) in boxes.iter().enumerate() {
        for (second, b) in &boxes[index + 1..] {
            let across_x = a[2].min(b[2]) - a[0].max(b[0]);
            let across_y = a[3].min(b[3]) - a[1].max(b[1]);
            if across_x > SLACK && across_y > SLACK && !is_inside_a_free_wall(doc, (*first, a), (*second, b)) {
                overlaps.push((*first, *second));
            }
        }
    }
    overlaps
}

/// Whether one of the two is a free wall that holds the other completely.
fn is_inside_a_free_wall(doc: &Document, (first, a): (Id, &[f32; 4]), (second, b): (Id, &[f32; 4])) -> bool {
    let is_free_wall = |id: Id| doc.item(id).is_some_and(|item| matches!(item.kind, ItemKind::FreeWall(_)));
    let holds = |outer: &[f32; 4], inner: &[f32; 4]| {
        outer[0] - SLACK <= inner[0] && outer[1] - SLACK <= inner[1] && inner[2] <= outer[2] + SLACK && inner[3] <= outer[3] + SLACK
    };
    (is_free_wall(first) && holds(a, b)) || (is_free_wall(second) && holds(b, a))
}

fn is_checked(item: &Item) -> bool {
    if item.parent.is_some() || item.frame.is_some() || item.is_hidden {
        return false;
    }
    match &item.kind {
        ItemKind::Zone(_) | ItemKind::Drawing(_) | ItemKind::Frame(_) => false,
        ItemKind::Comment(thread) => thread.presentation == Presentation::Card,
        _ => true,
    }
}

/// `[min x, min y, max x, max y]` of the item as the canvas shows it.
fn shown_box(item: &Item) -> [f32; 4] {
    let mut bounds = item.transform.aabb();
    if matches!(item.kind, ItemKind::Comment(_)) {
        bounds.max.y = bounds.max.y.max(bounds.min.y + COMMENT_CARD_SHOWN_HEIGHT);
    }
    [bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{V2, v2};

    #[test]
    fn two_cards_on_top_of_each_other_are_found_and_touching_ones_are_not() {
        let mut doc = Document::default();
        let a = doc.add_item(ItemKind::Note { text: String::new() }, v2(50.0, 50.0), v2(100.0, 100.0));
        let b = doc.add_item(ItemKind::Note { text: String::new() }, v2(120.0, 50.0), v2(100.0, 100.0));
        doc.add_item(ItemKind::Note { text: String::new() }, v2(250.0, 50.0), v2(100.0, 100.0));
        assert_eq!(top_level_overlaps(&doc), vec![(a, b)]);
    }

    #[test]
    fn a_free_wall_does_not_count_against_what_is_inside_it_but_does_against_what_sticks_out() {
        let mut doc = Document::default();
        doc.add_item(ItemKind::Note { text: String::new() }, V2::ZERO, v2(100.0, 100.0));
        doc.add_item(ItemKind::FreeWall(Default::default()), V2::ZERO, v2(400.0, 400.0));
        assert!(top_level_overlaps(&doc).is_empty());
        let out = doc.add_item(ItemKind::Note { text: String::new() }, v2(200.0, 0.0), v2(100.0, 100.0));
        let found = top_level_overlaps(&doc);
        assert_eq!(found.len(), 1);
        assert!(found[0].0 == out || found[0].1 == out, "the card that sticks out is the one named: {found:?}");
    }
}
