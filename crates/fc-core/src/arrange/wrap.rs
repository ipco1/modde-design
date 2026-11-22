//! Wrap the selection in a new wall (DR4.14).
//!
//! Our wall stacks its cards in a column (Milanote column), so the new wall starts at the selection's top-left
//! corner, is as wide as its widest card plus the wall's padding, and stacks the cards in reading order.
// ponytail: a free-form container that keeps the cards where they are is DR7.1 (out of this run's scope); until then
// wrapping means stacking.

use super::{check_exist, index_by_id, reading_sequence, union};
use crate::command::{CommandError, Outcome};
use crate::math::v2;
use crate::model::{Document, Id, Item, ItemKind};
use crate::wall;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Puts the items into a new wall at their top-left corner, in reading order (context menu Arrange > Wrap in wall).
/// Cards already in another wall move to the new one. Walls can't go in walls. Returns the new wall.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsWrap {
    pub board: BoardId,
    pub items: Vec<Id>,
    /// The wall's title (one line). Default: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

pub(super) fn apply(doc: &mut Document, wrap: &ItemsWrap) -> Result<Outcome, CommandError> {
    let index = index_by_id(doc);
    check_exist(&index, &wrap.items)?;
    if wrap.items.is_empty() {
        return Err(CommandError("wrap needs at least one item".into()));
    }
    if let Some(found) = wrap.items.iter().find(|id| wall::is_wall(doc, **id)) {
        return Err(CommandError(format!("item {found} is a wall; walls can't go in walls")));
    }
    let title = wrap.title.clone().unwrap_or_default();
    if title.contains('\n') {
        return Err(CommandError("a wall title is one line".into()));
    }
    let sequence = reading_sequence(doc, &index, &wrap.items);
    let boxes: Vec<_> = sequence.iter().map(|id| doc.transform_at(&doc.items[index[id]], 0.0).aabb()).collect();
    let Some(all) = union(boxes.iter().copied()) else { return Ok(Outcome::default()) };
    let widest = boxes.iter().map(|bounds| bounds.max.x - bounds.min.x).fold(0.0, f32::max);
    let size = v2(widest + 2.0 * wall::PAD, wall::EMPTY_HEIGHT);
    let wall_id = doc.add_item(ItemKind::Wall { title }, all.min + size * 0.5, size);
    stack_in_new_wall(doc, wall_id, &sequence);
    Ok(Outcome { items: vec![wall_id], ..Default::default() })
}

/// Moves the cards right after `wall_id` (the last item) in `sequence` order and stacks them, in one pass.
fn stack_in_new_wall(doc: &mut Document, wall_id: Id, sequence: &[Id]) {
    let wanted: HashSet<Id> = sequence.iter().copied().collect();
    let (mut cards, rest): (Vec<Item>, Vec<Item>) =
        std::mem::take(&mut doc.items).into_iter().partition(|item| wanted.contains(&item.id));
    doc.items = rest;
    let position: HashMap<Id, usize> =
        sequence.iter().enumerate().map(|(position, id)| (*id, position)).collect();
    cards.sort_by_key(|card| position[&card.id]);
    for card in &mut cards {
        card.parent = Some(wall_id);
    }
    doc.items.extend(cards);
    wall::layout(doc);
}

#[cfg(test)]
mod tests {
    use super::super::ArrangeCommand;
    use super::super::test_support::{arrange, board, item, note, wall};
    use super::*;

    #[test]
    fn wrapping_stacks_the_items_in_reading_order_in_a_new_wall_at_their_corner() {
        let (mut ws, board) = board();
        let second = note(&mut ws, board, v2(400.0, 50.0), v2(200.0, 100.0));
        let first = note(&mut ws, board, v2(100.0, 50.0), v2(100.0, 100.0));
        let third = note(&mut ws, board, v2(100.0, 400.0), v2(100.0, 60.0));
        let wrap = ItemsWrap { board, items: vec![third, second, first], title: Some("Fog".into()) };
        let outcome = arrange(&mut ws, ArrangeCommand::Wrap(wrap)).unwrap();
        let new_wall = outcome.items[0];
        let doc = &ws.board(board).unwrap().doc;
        assert_eq!(wall::children(doc, new_wall), vec![first, second, third]);
        let wall_box = item(&ws, board, new_wall).transform.aabb();
        assert_eq!(wall_box.min, v2(50.0, 0.0));
        assert_eq!(wall_box.max.x - wall_box.min.x, 200.0 + 2.0 * wall::PAD);
        assert!(matches!(&item(&ws, board, new_wall).kind, ItemKind::Wall { title } if title == "Fog"));
    }

    #[test]
    fn a_wall_cant_be_wrapped() {
        let (mut ws, board) = board();
        let fog = wall(&mut ws, board, v2(0.0, 0.0));
        let loose = note(&mut ws, board, v2(600.0, 0.0), v2(100.0, 50.0));
        let wrap = ItemsWrap { board, items: vec![fog, loose], title: None };
        assert!(arrange(&mut ws, ArrangeCommand::Wrap(wrap)).is_err());
    }
}
