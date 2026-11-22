//! Swap two items (DR4.12): each takes the other's place and size.

use super::{check_exist, height_at_width, index_by_id, keeps_aspect, set_base};
use crate::command::{CommandError, Outcome};
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind};
use crate::motion::Prop;
use crate::wall;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Swaps two items: each takes the other's position and size (context menu Arrange > Swap). Images keep their
/// aspect ratio: they take the other's width. A card in a wall swaps slots with the other item, which may come from
/// another wall or from the board; a wall can't take a card's slot in a wall.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsSwap {
    pub board: BoardId,
    /// Exactly two items.
    pub items: Vec<Id>,
}

pub(super) fn apply(doc: &mut Document, swap: &ItemsSwap) -> Result<Outcome, CommandError> {
    let index = index_by_id(doc);
    check_exist(&index, &swap.items)?;
    let [first, second] = swap.items[..] else {
        return Err(CommandError("swap needs exactly two items".into()));
    };
    if first == second {
        return Err(CommandError("swap needs two different items".into()));
    }
    let (a, b) = (index[&first], index[&second]);
    let is_wall = |at: usize| matches!(doc.items[at].kind, ItemKind::Wall { .. });
    let is_in_wall = |at: usize| doc.items[at].parent.is_some();
    if (is_wall(a) && is_in_wall(b)) || (is_wall(b) && is_in_wall(a)) {
        return Err(CommandError("a wall can't take the place of a card in a wall".into()));
    }
    let place_a = doc.transform_at(&doc.items[a], 0.0);
    let place_b = doc.transform_at(&doc.items[b], 0.0);
    let size_a = fitted(&doc.items[a].kind, place_a.size, place_b.size);
    let size_b = fitted(&doc.items[b].kind, place_b.size, place_a.size);
    let uses_walls = is_in_wall(a) || is_in_wall(b) || is_wall(a) || is_wall(b);
    let takes_slots = is_in_wall(a) || is_in_wall(b);
    doc.items[a].transform.size = size_a;
    doc.items[b].transform.size = size_b;
    set_base(doc, a, Prop::X, place_b.pos.x);
    set_base(doc, a, Prop::Y, place_b.pos.y);
    set_base(doc, b, Prop::X, place_a.pos.x);
    set_base(doc, b, Prop::Y, place_a.pos.y);
    if takes_slots {
        // A wall stacks its cards in `doc.items` order, so the slot is the parent plus the place in that list.
        let parent_a = doc.items[a].parent;
        doc.items[a].parent = doc.items[b].parent;
        doc.items[b].parent = parent_a;
        doc.items.swap(a, b);
    }
    if uses_walls {
        wall::layout(doc);
    }
    Ok(Outcome::default())
}

/// The size an item of `own` size takes in a place of `other` size: the other's size, or its width at the item's
/// own aspect ratio for kinds that keep it.
fn fitted(kind: &ItemKind, own: V2, other: V2) -> V2 {
    if keeps_aspect(kind) {
        return v2(other.x, height_at_width(kind, own, other.x));
    }
    other
}

#[cfg(test)]
mod tests {
    use super::super::ArrangeCommand;
    use super::super::test_support::{arrange, board, create, item, note, wall};
    use super::*;
    use crate::assets::MediaKind;

    #[test]
    fn swapping_two_notes_swaps_their_places_and_sizes() {
        let (mut ws, board) = board();
        let small = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 50.0));
        let large = note(&mut ws, board, v2(500.0, 200.0), v2(300.0, 150.0));
        arrange(&mut ws, ArrangeCommand::Swap(ItemsSwap { board, items: vec![small, large] })).unwrap();
        let (small, large) = (item(&ws, board, small).transform, item(&ws, board, large).transform);
        assert_eq!((small.pos, small.size), (v2(500.0, 200.0), v2(300.0, 150.0)));
        assert_eq!((large.pos, large.size), (v2(0.0, 0.0), v2(100.0, 50.0)));
    }

    #[test]
    fn a_swapped_image_takes_the_other_width_and_keeps_its_aspect_ratio() {
        let (mut ws, board) = board();
        let kind = ItemKind::Media { asset: Default::default(), media: MediaKind::Image };
        let photo = create(&mut ws, board, kind, v2(0.0, 0.0), v2(200.0, 100.0), None);
        let other = note(&mut ws, board, v2(500.0, 0.0), v2(100.0, 300.0));
        arrange(&mut ws, ArrangeCommand::Swap(ItemsSwap { board, items: vec![photo, other] })).unwrap();
        assert_eq!(item(&ws, board, photo).transform.size, v2(100.0, 50.0));
    }

    #[test]
    fn a_card_in_a_wall_swaps_slots_with_a_free_card() {
        let (mut ws, board) = board();
        let fog = wall(&mut ws, board, v2(0.0, 0.0));
        let kind = ItemKind::Note { text: String::new() };
        let stacked = create(&mut ws, board, kind, V2::ZERO, v2(100.0, 50.0), Some(fog));
        let loose = note(&mut ws, board, v2(900.0, 0.0), v2(100.0, 80.0));
        arrange(&mut ws, ArrangeCommand::Swap(ItemsSwap { board, items: vec![stacked, loose] })).unwrap();
        assert_eq!(item(&ws, board, loose).parent, Some(fog));
        assert_eq!(item(&ws, board, stacked).parent, None);
        assert_eq!(item(&ws, board, stacked).transform.pos, v2(900.0, 0.0));
        assert_eq!(wall::children(&ws.board(board).unwrap().doc, fog), vec![loose]);
    }

    #[test]
    fn swap_needs_two_items_and_a_wall_cant_enter_a_wall() {
        let (mut ws, board) = board();
        let fog = wall(&mut ws, board, v2(0.0, 0.0));
        let mist = wall(&mut ws, board, v2(600.0, 0.0));
        let kind = ItemKind::Note { text: String::new() };
        let stacked = create(&mut ws, board, kind, V2::ZERO, v2(100.0, 50.0), Some(fog));
        let refused = [vec![stacked], vec![stacked, stacked], vec![mist, stacked]];
        for items in refused {
            assert!(arrange(&mut ws, ArrangeCommand::Swap(ItemsSwap { board, items })).is_err());
        }
    }
}
