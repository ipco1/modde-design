//! Bulk connect and disconnect (DR4.15, DR5.16.4): links between the selected items in a chain, a star or a cycle,
//! and removing every link of the selection.

use super::{SequenceOrder, check_exist, index_by_id, reading_sequence};
use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Links the items in a pattern (context menu Connect > Chain, Star or Cycle). Pairs that are already linked in that
/// direction are skipped. Returns the new links.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsConnect {
    pub board: BoardId,
    /// Two or more items.
    pub items: Vec<Id>,
    pub pattern: ConnectPattern,
    /// Chain and cycle: the order the links follow. Default: by position (reading order).
    #[serde(default)]
    pub order: SequenceOrder,
    /// Star: the item every link starts from. Default: the first of `items`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<Id>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectPattern {
    /// 1 → 2 → 3 → …
    Chain,
    /// The centre → every other item.
    Star,
    /// A chain whose last item links back to the first (three or more items).
    Cycle,
}

/// Deletes every link attached to one of the items, including free-ended lines that start or end on them (context
/// menu Connect > Disconnect).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsDisconnect {
    pub board: BoardId,
    pub items: Vec<Id>,
}

pub(super) fn connect(doc: &mut Document, connect: &ItemsConnect) -> Result<Outcome, CommandError> {
    let index = index_by_id(doc);
    check_exist(&index, &connect.items)?;
    let mut seen = HashSet::new();
    let listed: Vec<Id> = connect.items.iter().copied().filter(|id| seen.insert(*id)).collect();
    if listed.len() < 2 {
        return Err(CommandError("connect needs two or more different items".into()));
    }
    let sequence = match connect.order {
        SequenceOrder::Position => reading_sequence(doc, &index, &listed),
        SequenceOrder::List => listed.clone(),
    };
    let pairs = match connect.pattern {
        ConnectPattern::Chain => chain(&sequence),
        ConnectPattern::Cycle => {
            let mut pairs = chain(&sequence);
            if sequence.len() >= 3 {
                pairs.push((sequence[sequence.len() - 1], sequence[0]));
            }
            pairs
        }
        ConnectPattern::Star => {
            let center = connect.center.unwrap_or(listed[0]);
            if !listed.contains(&center) {
                return Err(CommandError(format!("the centre {center} must be one of the items")));
            }
            listed.iter().filter(|id| **id != center).map(|id| (center, *id)).collect()
        }
    };
    let links = pairs.into_iter().filter_map(|(from, to)| doc.add_link(from, to)).collect();
    Ok(Outcome { links, ..Default::default() })
}

fn chain(sequence: &[Id]) -> Vec<(Id, Id)> {
    sequence.windows(2).map(|pair| (pair[0], pair[1])).collect()
}

pub(super) fn disconnect(doc: &mut Document, disconnect: &ItemsDisconnect) -> Result<Outcome, CommandError> {
    let index = index_by_id(doc);
    check_exist(&index, &disconnect.items)?;
    let targets: HashSet<Id> = disconnect.items.iter().copied().collect();
    let touches = |id: Option<Id>| id.is_some_and(|id| targets.contains(&id));
    doc.links.retain(|link| !touches(link.from.item_id()) && !touches(link.to.item_id()));
    Ok(Outcome::default())
}

#[cfg(test)]
mod tests {
    use super::super::ArrangeCommand;
    use super::super::test_support::{arrange, board, note};
    use super::*;
    use crate::math::v2;
    use crate::workspace::Workspace;

    fn three_in_a_row() -> (Workspace, BoardId, [Id; 3]) {
        let (mut ws, board) = board();
        let c = note(&mut ws, board, v2(600.0, 0.0), v2(100.0, 50.0));
        let a = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 50.0));
        let b = note(&mut ws, board, v2(300.0, 0.0), v2(100.0, 50.0));
        (ws, board, [a, b, c])
    }

    fn connect(board: BoardId, items: Vec<Id>, pattern: ConnectPattern) -> ArrangeCommand {
        ArrangeCommand::Connect(ItemsConnect { board, items, pattern, order: SequenceOrder::Position, center: None })
    }

    fn pairs(ws: &Workspace, board: BoardId) -> Vec<(Id, Id)> {
        let doc = &ws.board(board).unwrap().doc;
        doc.links.iter().map(|link| (link.from.item_id().unwrap(), link.to.item_id().unwrap())).collect()
    }

    #[test]
    fn chain_by_position_links_left_to_right_and_skips_existing_links() {
        let (mut ws, board, [a, b, c]) = three_in_a_row();
        let outcome = arrange(&mut ws, connect(board, vec![c, a, b], ConnectPattern::Chain)).unwrap();
        assert_eq!(outcome.links.len(), 2);
        assert_eq!(pairs(&ws, board), vec![(a, b), (b, c)]);
        let again = arrange(&mut ws, connect(board, vec![c, a, b], ConnectPattern::Chain)).unwrap();
        assert!(again.links.is_empty());
    }

    #[test]
    fn cycle_closes_the_chain_and_star_starts_from_the_first_item() {
        let (mut ws, board, [a, b, c]) = three_in_a_row();
        arrange(&mut ws, connect(board, vec![a, b, c], ConnectPattern::Cycle)).unwrap();
        assert_eq!(pairs(&ws, board), vec![(a, b), (b, c), (c, a)]);
        let (mut ws, board, [a, b, c]) = three_in_a_row();
        arrange(&mut ws, connect(board, vec![b, a, c], ConnectPattern::Star)).unwrap();
        assert_eq!(pairs(&ws, board), vec![(b, a), (b, c)]);
    }

    #[test]
    fn disconnect_removes_every_link_touching_the_items() {
        let (mut ws, board, [a, b, c]) = three_in_a_row();
        arrange(&mut ws, connect(board, vec![a, b, c], ConnectPattern::Cycle)).unwrap();
        arrange(&mut ws, ArrangeCommand::Disconnect(ItemsDisconnect { board, items: vec![a] })).unwrap();
        assert_eq!(pairs(&ws, board), vec![(b, c)]);
    }

    #[test]
    fn connect_needs_two_different_items() {
        let (mut ws, board, [a, _, _]) = three_in_a_row();
        assert!(arrange(&mut ws, connect(board, vec![a, a], ConnectPattern::Chain)).is_err());
    }
}
