//! Align and distribute (DR4.10): line items up on an edge or centre, or spread them with equal gaps.

use super::{Placed, check_exist, free_items, index_by_id, move_box_to, relayout_if_walls, union};
use crate::command::{CommandError, Outcome};
use crate::math::{Aabb, v2};
use crate::model::{Document, Id};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Lines items up on one edge or centre of the box around them (context menu Arrange > Align), or of another item's
/// box with `to` (align to a card, "18 from its left edge" with `inset`). Cards stacked in a wall stay where their
/// wall puts them; at least two items are needed, or one with `to`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsAlign {
    pub board: BoardId,
    pub items: Vec<Id>,
    pub edge: AlignEdge,
    /// Line up on this item's box instead of the box around the items. It doesn't move.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Id>,
    /// Distance inside the box's edge (world units) for `left`, `right`, `top` and `bottom`; ignored for the centres.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub inset: f32,
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

/// Where aligned items line up, on the box around all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AlignEdge {
    /// Left edges on the box's left edge.
    Left,
    /// Horizontal centres on the box's vertical centre line.
    Center,
    Right,
    Top,
    /// Vertical centres on the box's horizontal centre line.
    Middle,
    Bottom,
}

/// Spreads items so the gaps between them are equal, horizontally or vertically (context menu Arrange >
/// Distribute). The first and the last item on that axis stay where they are. Cards stacked in a wall stay where
/// their wall puts them; at least three other items are needed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsDistribute {
    pub board: BoardId,
    pub items: Vec<Id>,
    pub axis: Axis,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    /// Left to right.
    Horizontal,
    /// Top to bottom.
    Vertical,
}

pub(super) fn align(doc: &mut Document, align: &ItemsAlign) -> Result<Outcome, CommandError> {
    let index = index_by_id(doc);
    check_exist(&index, &align.items)?;
    if !align.inset.is_finite() {
        return Err(CommandError("inset must be a number".into()));
    }
    let moving: Vec<Id> = align.items.iter().copied().filter(|id| Some(*id) != align.to).collect();
    let placed = free_items(doc, &index, &moving);
    let reference = match align.to {
        Some(to) => {
            check_exist(&index, &[to])?;
            Some(doc.items[index[&to]].transform.aabb())
        }
        None => None,
    };
    let needed = if reference.is_some() { 1 } else { 2 };
    if placed.len() < needed {
        return Err(CommandError("align needs two or more items that aren't stacked in a wall, or one and `to`".into()));
    }
    let Some(all) = reference.or_else(|| union(placed.iter().map(|item| item.bounds))) else {
        return Ok(Outcome::default());
    };
    let inset = match align.edge {
        AlignEdge::Left | AlignEdge::Top => align.inset,
        AlignEdge::Right | AlignEdge::Bottom => -align.inset,
        AlignEdge::Center | AlignEdge::Middle => 0.0,
    };
    let target = edge_of(align.edge, &all) + inset;
    for item in &placed {
        let shift = target - edge_of(align.edge, &item.bounds);
        let min = match align.edge {
            AlignEdge::Left | AlignEdge::Center | AlignEdge::Right => v2(item.bounds.min.x + shift, item.bounds.min.y),
            AlignEdge::Top | AlignEdge::Middle | AlignEdge::Bottom => v2(item.bounds.min.x, item.bounds.min.y + shift),
        };
        move_box_to(doc, item, min);
    }
    relayout_if_walls(doc, &placed);
    Ok(Outcome::default())
}

/// The x (left, center, right) or y (top, middle, bottom) of `edge` on `bounds`.
fn edge_of(edge: AlignEdge, bounds: &Aabb) -> f32 {
    match edge {
        AlignEdge::Left => bounds.min.x,
        AlignEdge::Center => (bounds.min.x + bounds.max.x) * 0.5,
        AlignEdge::Right => bounds.max.x,
        AlignEdge::Top => bounds.min.y,
        AlignEdge::Middle => (bounds.min.y + bounds.max.y) * 0.5,
        AlignEdge::Bottom => bounds.max.y,
    }
}

pub(super) fn distribute(doc: &mut Document, distribute: &ItemsDistribute) -> Result<Outcome, CommandError> {
    let index = index_by_id(doc);
    check_exist(&index, &distribute.items)?;
    let mut placed = free_items(doc, &index, &distribute.items);
    if placed.len() < 3 {
        return Err(CommandError("distribute needs three or more items that aren't stacked in a wall".into()));
    }
    let along = |item: &Placed| match distribute.axis {
        Axis::Horizontal => item.center().x,
        Axis::Vertical => item.center().y,
    };
    placed.sort_by(|a, b| along(a).total_cmp(&along(b)));
    let (start, end, lengths) = match distribute.axis {
        Axis::Horizontal => (placed[0].bounds.min.x, placed[placed.len() - 1].bounds.max.x, sizes(&placed, true)),
        Axis::Vertical => (placed[0].bounds.min.y, placed[placed.len() - 1].bounds.max.y, sizes(&placed, false)),
    };
    // Overlapping items can make the gap negative: they then overlap by equal amounts, as in Figma.
    let gap = (end - start - lengths.iter().sum::<f32>()) / (placed.len() - 1) as f32;
    let mut cursor = start;
    for (item, length) in placed.iter().zip(&lengths) {
        let min = match distribute.axis {
            Axis::Horizontal => v2(cursor, item.bounds.min.y),
            Axis::Vertical => v2(item.bounds.min.x, cursor),
        };
        move_box_to(doc, item, min);
        cursor += length + gap;
    }
    relayout_if_walls(doc, &placed);
    Ok(Outcome::default())
}

/// Widths (`is_horizontal`) or heights of the boxes.
fn sizes(placed: &[Placed], is_horizontal: bool) -> Vec<f32> {
    let length = |item: &Placed| if is_horizontal { item.size().x } else { item.size().y };
    placed.iter().map(length).collect()
}

#[cfg(test)]
mod tests {
    use super::super::ArrangeCommand;
    use super::super::test_support::{arrange, board, create, item, note, top_left, wall};
    use super::*;
    use crate::math::V2;
    use crate::model::ItemKind;

    fn align_cmd(board: BoardId, items: Vec<Id>, edge: AlignEdge) -> ArrangeCommand {
        ArrangeCommand::Align(ItemsAlign { board, items, edge, to: None, inset: 0.0 })
    }

    #[test]
    fn align_to_an_item_with_an_inset_lines_up_inside_its_edge() {
        let (mut ws, board) = board();
        let card = note(&mut ws, board, v2(0.0, 0.0), v2(400.0, 200.0));
        let label = note(&mut ws, board, v2(300.0, 300.0), v2(100.0, 40.0));
        let align = ItemsAlign { board, items: vec![label], edge: AlignEdge::Left, to: Some(card), inset: 18.0 };
        arrange(&mut ws, ArrangeCommand::Align(align)).unwrap();
        assert_eq!(item(&ws, board, label).transform.aabb().min.x, -200.0 + 18.0);
        assert_eq!(item(&ws, board, card).transform.pos, v2(0.0, 0.0));
    }

    #[test]
    fn align_left_puts_every_left_edge_on_the_leftmost_one() {
        let (mut ws, board) = board();
        let narrow = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 50.0));
        let wide = note(&mut ws, board, v2(300.0, 200.0), v2(200.0, 50.0));
        arrange(&mut ws, align_cmd(board, vec![narrow, wide], AlignEdge::Left)).unwrap();
        assert_eq!(item(&ws, board, wide).transform.pos, v2(50.0, 200.0), "left edge at -50, y unchanged");
        assert_eq!(item(&ws, board, narrow).transform.pos, v2(0.0, 0.0));
    }

    #[test]
    fn align_middle_centres_vertically_on_the_box_around_all_items() {
        let (mut ws, board) = board();
        let top = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 100.0));
        let low = note(&mut ws, board, v2(300.0, 400.0), v2(100.0, 100.0));
        arrange(&mut ws, align_cmd(board, vec![top, low], AlignEdge::Middle)).unwrap();
        assert_eq!(item(&ws, board, top).transform.pos.y, 200.0);
        assert_eq!(item(&ws, board, low).transform.pos.y, 200.0);
    }

    #[test]
    fn align_skips_cards_in_a_wall_and_needs_two_free_items() {
        let (mut ws, board) = board();
        let fog = wall(&mut ws, board, V2::ZERO);
        let kind = ItemKind::Note { text: String::new() };
        let card = create(&mut ws, board, kind, V2::ZERO, v2(100.0, 50.0), Some(fog));
        let loose = note(&mut ws, board, v2(600.0, 0.0), v2(100.0, 50.0));
        assert!(arrange(&mut ws, align_cmd(board, vec![card, loose], AlignEdge::Left)).is_err());
        assert!(arrange(&mut ws, align_cmd(board, vec![loose, 999], AlignEdge::Left)).is_err());
    }

    #[test]
    fn distribute_horizontally_leaves_equal_gaps_and_keeps_the_outer_items() {
        let (mut ws, board) = board();
        // Left edges at 0, 150 and 500; widths 100, 50 and 100.
        let first = note(&mut ws, board, v2(50.0, 0.0), v2(100.0, 40.0));
        let middle = note(&mut ws, board, v2(175.0, 80.0), v2(50.0, 40.0));
        let last = note(&mut ws, board, v2(550.0, 30.0), v2(100.0, 40.0));
        let cmd = ArrangeCommand::Distribute(ItemsDistribute {
            board,
            items: vec![last, first, middle],
            axis: Axis::Horizontal,
        });
        arrange(&mut ws, cmd).unwrap();
        assert_eq!(top_left(&ws, board, first), v2(0.0, -20.0));
        assert_eq!(top_left(&ws, board, last), v2(500.0, 10.0));
        // Span 600, widths 250: two gaps of 175. The middle note keeps its y.
        assert_eq!(top_left(&ws, board, middle), v2(275.0, 60.0));
    }

    #[test]
    fn distribute_needs_three_items() {
        let (mut ws, board) = board();
        let a = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 40.0));
        let b = note(&mut ws, board, v2(300.0, 0.0), v2(100.0, 40.0));
        let cmd = ArrangeCommand::Distribute(ItemsDistribute { board, items: vec![a, b], axis: Axis::Vertical });
        assert!(arrange(&mut ws, cmd).is_err());
    }
}
