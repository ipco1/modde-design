//! Auto layouts of a selection (DR4.11, DR16.5.8): row, stack, grid, masonry, orbit, and the graph layouts tree and
//! flow (in [`super::graph`]), each one undo step.
//!
//! Row, stack, grid and masonry start at the top-left corner of the box around the items, so the selection stays
//! roughly where it was. Orbit keeps its centre item still and rings the others around it; tree keeps its root's
//! left edge and middle; flow starts at the top of the box, centred on it.

use super::{
    Placed, SequenceOrder, check_exist, free_items, gap_or_default, height_at_width, index_by_id, move_box_to,
    move_by, reading_order, relayout_if_walls, set_base, union,
};
use crate::command::{CommandError, Outcome};
use crate::math::{Aabb, V2, v2};
use crate::model::{Document, Id, ItemKind};
use crate::motion::Prop;
use crate::wall;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, TAU};

/// Columns a grid or masonry layout accepts.
pub const MAX_COLUMNS: u32 = 200;
/// Masonry column widths a layout accepts (world units).
pub const MIN_COLUMN_WIDTH: f32 = 24.0;
pub const MAX_COLUMN_WIDTH: f32 = 4000.0;

/// Lays the items out in one structure (context menu Arrange > Layout). Cards stacked in a wall stay where their
/// wall puts them; at least two other items are needed. The whole layout is one undo step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsLayout {
    pub board: BoardId,
    pub items: Vec<Id>,
    pub shape: LayoutShape,
    /// Space between items, world units (default 16).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f32>,
    /// Grid and masonry: the number of columns, 1–200. Default: about the square root of the item count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<u32>,
    /// Masonry: the width every item takes, world units (24–4000). Default: the median width of the items.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_width: Option<f32>,
    /// Orbit: the item the others circle around. Tree: the root. Default: the first of `items`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<Id>,
    /// The order items take their places in. Default: by their current position.
    #[serde(default)]
    pub order: SequenceOrder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LayoutShape {
    /// One horizontal line, tops aligned, equal gaps.
    Row,
    /// One vertical column, left edges aligned, equal gaps.
    Stack,
    /// `columns` columns; each column is as wide as its widest item and each row as tall as its tallest.
    Grid,
    /// Pinterest-style columns of one width: every item takes the column width (images keep their aspect ratio)
    /// and drops into the shortest column. The mood board layout. Resets rotation.
    Masonry,
    /// A ring around the `center` item, clockwise from the top, for idea maps.
    Orbit,
    /// A mind map: a tree growing to the right from the `center` item along the links between the items (either
    /// direction). Each depth is a column, a parent is centred on its children. Items the root doesn't reach make
    /// more trees below.
    Tree,
    /// A flow chart: rows from top to bottom following the links' arrows, each item one row below the items that
    /// point at it, rows centred and ordered so lines cross less. Items without links go in the first row.
    Flow,
}

pub(super) fn apply(doc: &mut Document, layout: &ItemsLayout) -> Result<Outcome, CommandError> {
    let index = index_by_id(doc);
    check_exist(&index, &layout.items)?;
    let gap = gap_or_default(layout.gap)?;
    let placed = free_items(doc, &index, &layout.items);
    if placed.len() < 2 {
        return Err(CommandError("a layout needs two or more items that aren't stacked in a wall".into()));
    }
    let Some(all) = union(placed.iter().map(|item| item.bounds)) else { return Ok(Outcome::default()) };
    match layout.shape {
        LayoutShape::Row => line(doc, &ordered(placed.clone(), layout.order, by_left), all.min, gap, Line::Row),
        LayoutShape::Stack => line(doc, &ordered(placed.clone(), layout.order, by_top), all.min, gap, Line::Stack),
        LayoutShape::Grid => {
            let columns = columns_or_default(layout.columns, placed.len())?;
            grid(doc, &ordered_for_reading(placed.clone(), layout.order), all.min, gap, columns);
        }
        LayoutShape::Masonry => {
            let columns = columns_or_default(layout.columns, placed.len())?;
            let width = column_width_or_median(layout.column_width, &placed)?;
            let sequence = ordered_for_reading(placed.clone(), layout.order);
            masonry(doc, &sequence, all.min, gap, Columns { count: columns, width });
        }
        LayoutShape::Orbit => orbit(doc, &placed, layout, gap)?,
        LayoutShape::Tree => {
            let root = position_of_center(&placed, layout)?;
            super::graph::tree(doc, &placed, root, gap, layout.order);
        }
        LayoutShape::Flow => {
            let origin = v2((all.min.x + all.max.x) * 0.5, all.min.y);
            super::graph::flow(doc, &placed, origin, gap, layout.order);
        }
    }
    relayout_if_walls(doc, &placed);
    Ok(Outcome::default())
}

fn by_left(item: &Placed) -> f32 {
    item.bounds.min.x
}

fn by_top(item: &Placed) -> f32 {
    item.bounds.min.y
}

/// `placed` sorted by `key` (position order), or as listed.
fn ordered(mut placed: Vec<Placed>, order: SequenceOrder, key: fn(&Placed) -> f32) -> Vec<Placed> {
    if order == SequenceOrder::Position {
        placed.sort_by(|a, b| key(a).total_cmp(&key(b)));
    }
    placed
}

/// `placed` in reading order (position order), or as listed.
fn ordered_for_reading(placed: Vec<Placed>, order: SequenceOrder) -> Vec<Placed> {
    if order == SequenceOrder::List {
        return placed;
    }
    let boxes: Vec<Aabb> = placed.iter().map(|item| item.bounds).collect();
    reading_order(&boxes).into_iter().map(|position| placed[position]).collect()
}

fn columns_or_default(columns: Option<u32>, count: usize) -> Result<usize, CommandError> {
    match columns {
        Some(columns) if !(1..=MAX_COLUMNS).contains(&columns) => {
            Err(CommandError(format!("columns must be 1–{MAX_COLUMNS}")))
        }
        Some(columns) => Ok(usize::try_from(columns).unwrap_or(1).min(count)),
        None => Ok(default_columns(count)),
    }
}

/// About the square root of `count`, so a layout comes out roughly square.
fn default_columns(count: usize) -> usize {
    let root = (count as f32).sqrt().ceil();
    (root as usize).clamp(1, count.max(1))
}

fn column_width_or_median(width: Option<f32>, placed: &[Placed]) -> Result<f32, CommandError> {
    if let Some(width) = width {
        if !width.is_finite() || !(MIN_COLUMN_WIDTH..=MAX_COLUMN_WIDTH).contains(&width) {
            return Err(CommandError(format!("column_width must be {MIN_COLUMN_WIDTH}–{MAX_COLUMN_WIDTH}")));
        }
        return Ok(width);
    }
    let mut widths: Vec<f32> = placed.iter().map(|item| item.size().x).collect();
    widths.sort_by(f32::total_cmp);
    Ok(widths[widths.len() / 2].clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Line {
    Row,
    Stack,
}

fn line(doc: &mut Document, sequence: &[Placed], origin: V2, gap: f32, line: Line) {
    let mut cursor = 0.0;
    for item in sequence {
        let size = item.size();
        match line {
            Line::Row => {
                move_box_to(doc, item, v2(origin.x + cursor, origin.y));
                cursor += size.x + gap;
            }
            Line::Stack => {
                move_box_to(doc, item, v2(origin.x, origin.y + cursor));
                cursor += size.y + gap;
            }
        }
    }
}

fn grid(doc: &mut Document, sequence: &[Placed], origin: V2, gap: f32, columns: usize) {
    let rows = sequence.len().div_ceil(columns);
    let mut column_widths = vec![0.0f32; columns];
    let mut row_heights = vec![0.0f32; rows];
    for (position, item) in sequence.iter().enumerate() {
        let size = item.size();
        column_widths[position % columns] = column_widths[position % columns].max(size.x);
        row_heights[position / columns] = row_heights[position / columns].max(size.y);
    }
    let column_starts = starts(&column_widths, gap);
    let row_starts = starts(&row_heights, gap);
    for (position, item) in sequence.iter().enumerate() {
        let min = origin + v2(column_starts[position % columns], row_starts[position / columns]);
        move_box_to(doc, item, min);
    }
}

/// Where each cell starts, given the cells' lengths and the gap between them.
fn starts(lengths: &[f32], gap: f32) -> Vec<f32> {
    let mut cursor = 0.0;
    let mut result = Vec::with_capacity(lengths.len());
    for length in lengths {
        result.push(cursor);
        cursor += length + gap;
    }
    result
}

#[derive(Clone, Copy)]
struct Columns {
    count: usize,
    width: f32,
}

/// Every item takes the column width, then drops into the shortest column, in sequence order.
// ponytail: a note's height follows its text, which the app measures after the resize, so a note whose text
// reflows can leave a gap or an overlap in its column until the layout runs again.
fn masonry(doc: &mut Document, sequence: &[Placed], origin: V2, gap: f32, columns: Columns) {
    let mut has_wall = false;
    for item in sequence {
        set_base(doc, item.index, Prop::Rotation, 0.0);
        set_base(doc, item.index, Prop::Scale, 1.0);
        let card = &mut doc.items[item.index];
        has_wall |= matches!(card.kind, ItemKind::Wall { .. });
        let height = height_at_width(&card.kind, card.transform.size, columns.width);
        card.transform.size = v2(columns.width, height);
    }
    // A wall's height comes from its cards, which take its new width first.
    if has_wall {
        wall::layout(doc);
    }
    let mut bottoms = vec![origin.y; columns.count];
    for item in sequence {
        let column = shortest(&bottoms);
        let size = doc.items[item.index].transform.size;
        let center = v2(origin.x + column as f32 * (columns.width + gap), bottoms[column]) + size * 0.5;
        set_base(doc, item.index, Prop::X, center.x);
        set_base(doc, item.index, Prop::Y, center.y);
        bottoms[column] += size.y + gap;
    }
}

/// The first column with the lowest bottom edge.
fn shortest(bottoms: &[f32]) -> usize {
    let mut best = 0;
    for (column, bottom) in bottoms.iter().enumerate() {
        if *bottom < bottoms[best] {
            best = column;
        }
    }
    best
}

/// Where the `center` item (default: the first) is in `placed`, or an error when it isn't one of them.
fn position_of_center(placed: &[Placed], layout: &ItemsLayout) -> Result<usize, CommandError> {
    let center_id = layout.center.unwrap_or(placed[0].id);
    match placed.iter().position(|item| item.id == center_id) {
        Some(position) => Ok(position),
        None => Err(CommandError(format!("the root {center_id} must be one of the items, and not stacked in a wall"))),
    }
}

/// Rings the other items around the centre item. The ring is wide enough that the items clear the centre item and,
/// laid around the circle, clear each other.
fn orbit(doc: &mut Document, placed: &[Placed], layout: &ItemsLayout, gap: f32) -> Result<(), CommandError> {
    let center_id = layout.center.unwrap_or(placed[0].id);
    let Some(center) = placed.iter().find(|item| item.id == center_id).copied() else {
        let message = format!("the centre {center_id} must be one of the items, and not stacked in a wall");
        return Err(CommandError(message));
    };
    let middle = center.center();
    let mut others: Vec<Placed> = placed.iter().filter(|item| item.id != center_id).copied().collect();
    if layout.order == SequenceOrder::Position {
        let angle = |item: &Placed| clockwise_from_top(item.center() - middle);
        others.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
    }
    let half_diagonal = |item: &Placed| item.size().length() * 0.5;
    let widest = others.iter().map(half_diagonal).fold(0.0, f32::max);
    let around: f32 = others.iter().map(|item| 2.0 * half_diagonal(item) + gap).sum();
    let radius = (half_diagonal(&center) + gap + widest).max(around / TAU);
    for (position, item) in others.iter().enumerate() {
        let angle = -FRAC_PI_2 + TAU * position as f32 / others.len() as f32;
        let target = middle + v2(angle.cos(), angle.sin()) * radius;
        move_by(doc, item.index, target - item.center());
    }
    Ok(())
}

/// The angle of `offset`, clockwise on screen (y points down) from straight up, in 0..TAU.
fn clockwise_from_top(offset: V2) -> f32 {
    (offset.y.atan2(offset.x) + FRAC_PI_2).rem_euclid(TAU)
}

#[cfg(test)]
mod tests {
    use super::super::ArrangeCommand;
    use super::super::DEFAULT_GAP;
    use super::super::test_support::{arrange, board, create, item, note, top_left};
    use super::*;
    use crate::assets::MediaKind;
    use crate::workspace::Workspace;

    fn layout(board: BoardId, items: Vec<Id>, shape: LayoutShape) -> ItemsLayout {
        ItemsLayout {
            board,
            items,
            shape,
            gap: None,
            columns: None,
            column_width: None,
            center: None,
            order: SequenceOrder::Position,
        }
    }

    fn image(ws: &mut Workspace, board: BoardId, pos: V2, size: V2) -> Id {
        let kind = ItemKind::Media { asset: "a.png".into(), media: MediaKind::Image };
        create(ws, board, kind, pos, size, None)
    }

    #[test]
    fn row_puts_items_left_to_right_from_the_top_left_corner_with_equal_gaps() {
        let (mut ws, board) = board();
        let right = note(&mut ws, board, v2(500.0, 300.0), v2(100.0, 60.0));
        let left = note(&mut ws, board, v2(50.0, 20.0), v2(100.0, 40.0));
        arrange(&mut ws, ArrangeCommand::Layout(layout(board, vec![right, left], LayoutShape::Row))).unwrap();
        assert_eq!(top_left(&ws, board, left), v2(0.0, 0.0));
        assert_eq!(top_left(&ws, board, right), v2(100.0 + DEFAULT_GAP, 0.0));
    }

    #[test]
    fn stack_in_list_order_follows_the_given_order() {
        let (mut ws, board) = board();
        let a = note(&mut ws, board, v2(50.0, 20.0), v2(100.0, 40.0));
        let b = note(&mut ws, board, v2(300.0, 300.0), v2(100.0, 40.0));
        let mut stack = layout(board, vec![b, a], LayoutShape::Stack);
        stack.order = SequenceOrder::List;
        stack.gap = Some(8.0);
        arrange(&mut ws, ArrangeCommand::Layout(stack)).unwrap();
        assert_eq!(top_left(&ws, board, b), v2(0.0, 0.0));
        assert_eq!(top_left(&ws, board, a), v2(0.0, 48.0));
    }

    #[test]
    fn grid_sizes_columns_by_their_widest_item_and_rows_by_their_tallest() {
        let (mut ws, board) = board();
        let wide = note(&mut ws, board, v2(100.0, 25.0), v2(200.0, 50.0));
        let tall = note(&mut ws, board, v2(400.0, 50.0), v2(50.0, 100.0));
        let third = note(&mut ws, board, v2(25.0, 300.0), v2(50.0, 50.0));
        let mut grid = layout(board, vec![wide, tall, third], LayoutShape::Grid);
        grid.columns = Some(2);
        grid.gap = Some(10.0);
        arrange(&mut ws, ArrangeCommand::Layout(grid)).unwrap();
        assert_eq!(top_left(&ws, board, wide), v2(0.0, 0.0));
        assert_eq!(top_left(&ws, board, tall), v2(210.0, 0.0));
        assert_eq!(top_left(&ws, board, third), v2(0.0, 110.0));
    }

    #[test]
    fn masonry_gives_every_item_the_column_width_and_fills_the_shortest_column() {
        let (mut ws, board) = board();
        // Reading order: tall, wide (first row), then small.
        let tall = image(&mut ws, board, v2(50.0, 100.0), v2(100.0, 200.0));
        let wide = image(&mut ws, board, v2(400.0, 50.0), v2(400.0, 100.0));
        let small = note(&mut ws, board, v2(150.0, 500.0), v2(300.0, 60.0));
        let mut masonry = layout(board, vec![tall, wide, small], LayoutShape::Masonry);
        masonry.columns = Some(2);
        masonry.column_width = Some(200.0);
        masonry.gap = Some(10.0);
        arrange(&mut ws, ArrangeCommand::Layout(masonry)).unwrap();
        // Images keep their aspect ratio; the note keeps its height.
        assert_eq!(item(&ws, board, tall).transform.size, v2(200.0, 400.0));
        assert_eq!(item(&ws, board, wide).transform.size, v2(200.0, 50.0));
        assert_eq!(item(&ws, board, small).transform.size, v2(200.0, 60.0));
        assert_eq!(top_left(&ws, board, tall), v2(0.0, 0.0));
        assert_eq!(top_left(&ws, board, wide), v2(210.0, 0.0));
        // The second column (bottom at 60) is shorter than the first (410).
        assert_eq!(top_left(&ws, board, small), v2(210.0, 60.0));
    }

    #[test]
    fn masonry_refuses_a_column_width_out_of_range() {
        let (mut ws, board) = board();
        let a = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 40.0));
        let b = note(&mut ws, board, v2(300.0, 0.0), v2(100.0, 40.0));
        let mut masonry = layout(board, vec![a, b], LayoutShape::Masonry);
        masonry.column_width = Some(1.0);
        assert!(arrange(&mut ws, ArrangeCommand::Layout(masonry)).is_err());
    }

    #[test]
    fn orbit_rings_the_others_around_the_centre_without_moving_it() {
        let (mut ws, board) = board();
        let hub = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 100.0));
        let spokes: Vec<Id> =
            (0..4).map(|k| note(&mut ws, board, v2(50.0 * k as f32, 400.0), v2(60.0, 60.0))).collect();
        let mut items = vec![hub];
        items.extend(&spokes);
        arrange(&mut ws, ArrangeCommand::Layout(layout(board, items, LayoutShape::Orbit))).unwrap();
        assert_eq!(item(&ws, board, hub).transform.pos, v2(0.0, 0.0));
        let distances: Vec<f32> = spokes.iter().map(|id| item(&ws, board, *id).transform.pos.length()).collect();
        let hub_half_diagonal = v2(100.0, 100.0).length() * 0.5;
        let spoke_half_diagonal = v2(60.0, 60.0).length() * 0.5;
        for distance in &distances {
            assert!((distance - distances[0]).abs() < 1e-3, "one ring: {distances:?}");
            assert!(*distance >= hub_half_diagonal + spoke_half_diagonal, "clears the centre: {distance}");
        }
    }

    #[test]
    fn orbit_refuses_a_centre_outside_the_items() {
        let (mut ws, board) = board();
        let a = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 40.0));
        let b = note(&mut ws, board, v2(300.0, 0.0), v2(100.0, 40.0));
        let mut orbit = layout(board, vec![a, b], LayoutShape::Orbit);
        orbit.center = Some(999);
        assert!(arrange(&mut ws, ArrangeCommand::Layout(orbit)).is_err());
    }

    fn link(ws: &mut Workspace, board: BoardId, from: Id, to: Id) {
        ws.board_mut(board).unwrap().doc.add_link(from, to).unwrap();
    }

    #[test]
    fn tree_grows_right_from_the_root_with_each_parent_centred_on_its_children() {
        let (mut ws, board) = board();
        let root = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 40.0));
        let first = note(&mut ws, board, v2(500.0, -300.0), v2(80.0, 40.0));
        let second = note(&mut ws, board, v2(-400.0, 200.0), v2(80.0, 40.0));
        let grandchild = note(&mut ws, board, v2(900.0, 900.0), v2(60.0, 40.0));
        link(&mut ws, board, root, first);
        // A link drawn towards the root still hangs the item from it.
        link(&mut ws, board, second, root);
        link(&mut ws, board, first, grandchild);
        let mut tree = layout(board, vec![root, first, second, grandchild], LayoutShape::Tree);
        tree.gap = Some(16.0);
        arrange(&mut ws, ArrangeCommand::Layout(tree)).unwrap();
        // The root keeps its left edge and its middle.
        assert_eq!(top_left(&ws, board, root), v2(-50.0, -20.0));
        let level = 16.0 * 3.0;
        // Depth 1 starts one root width and one level gap to the right; depth 2 after the widest depth-1 item.
        assert_eq!(top_left(&ws, board, first).x, -50.0 + 100.0 + level);
        assert_eq!(top_left(&ws, board, second).x, -50.0 + 100.0 + level);
        assert_eq!(top_left(&ws, board, grandchild).x, -50.0 + 100.0 + level + 80.0 + level);
        // Children are stacked with the gap, first (higher up before) on top, and the root sits on their middle.
        let first_y = item(&ws, board, first).transform.pos.y;
        let second_y = item(&ws, board, second).transform.pos.y;
        assert!(first_y < second_y);
        assert_eq!(second_y - first_y, 40.0 + 16.0);
        assert_eq!((first_y + second_y) * 0.5, 0.0);
        assert_eq!(item(&ws, board, grandchild).transform.pos.y, first_y);
    }

    #[test]
    fn tree_puts_items_the_root_does_not_reach_in_another_tree_below() {
        let (mut ws, board) = board();
        let root = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 40.0));
        let child = note(&mut ws, board, v2(300.0, 0.0), v2(100.0, 40.0));
        let alone = note(&mut ws, board, v2(-300.0, -300.0), v2(100.0, 40.0));
        link(&mut ws, board, root, child);
        let mut tree = layout(board, vec![root, child, alone], LayoutShape::Tree);
        tree.center = Some(root);
        arrange(&mut ws, ArrangeCommand::Layout(tree)).unwrap();
        assert_eq!(item(&ws, board, root).transform.pos.y, item(&ws, board, child).transform.pos.y);
        assert!(top_left(&ws, board, alone).y > item(&ws, board, root).transform.aabb().max.y);
        assert_eq!(top_left(&ws, board, alone).x, top_left(&ws, board, root).x);
    }

    #[test]
    fn flow_puts_each_item_one_row_below_what_points_at_it() {
        let (mut ws, board) = board();
        let start = note(&mut ws, board, v2(400.0, 400.0), v2(100.0, 40.0));
        let yes = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 40.0));
        let no = note(&mut ws, board, v2(200.0, 0.0), v2(100.0, 40.0));
        let end = note(&mut ws, board, v2(100.0, 200.0), v2(100.0, 40.0));
        link(&mut ws, board, start, yes);
        link(&mut ws, board, start, no);
        link(&mut ws, board, yes, end);
        link(&mut ws, board, no, end);
        // A loop back to the start doesn't stop the layout.
        link(&mut ws, board, end, start);
        let mut flow = layout(board, vec![start, yes, no, end], LayoutShape::Flow);
        flow.gap = Some(16.0);
        arrange(&mut ws, ArrangeCommand::Layout(flow)).unwrap();
        let row = |id| top_left(&ws, board, id).y;
        assert!(row(start) < row(yes));
        assert_eq!(row(yes), row(no));
        assert!(row(no) < row(end));
        assert_eq!(row(yes) - row(start), 40.0 + 16.0 * 3.0);
        // Rows are centred on one another.
        let middle = |id| item(&ws, board, id).transform.pos.x;
        assert_eq!(middle(start), middle(end));
        assert_eq!((middle(yes) + middle(no)) * 0.5, middle(start));
    }

    #[test]
    fn flow_sends_a_retry_loop_back_up_and_keeps_the_steps_before_it_in_order() {
        let (mut ws, board) = board();
        let size = v2(100.0, 40.0);
        // Made in the order a person would list them: brief, scout, permit, pick another place, shoot, cut.
        let ids: Vec<Id> = (0..6).map(|number| note(&mut ws, board, v2(number as f32 * 150.0, 0.0), size)).collect();
        let [brief, scout, permit, pick, shoot, cut] = ids[..] else { unreachable!("six notes") };
        for (from, to) in [(brief, scout), (scout, permit), (permit, pick), (pick, scout), (permit, shoot), (shoot, cut)] {
            link(&mut ws, board, from, to);
        }
        arrange(&mut ws, ArrangeCommand::Layout(layout(board, ids, LayoutShape::Flow))).unwrap();
        let row = |id| top_left(&ws, board, id).y;
        assert!(row(brief) < row(scout) && row(scout) < row(permit), "the steps before the loop run down the page");
        assert!(row(permit) < row(pick) && row(pick) == row(shoot), "both ways out of the question are one row down");
        assert!(row(shoot) < row(cut));
        assert!(row(pick) > row(scout), "only the arrow back to the scout goes up");
    }

    #[test]
    fn tree_refuses_a_root_outside_the_items() {
        let (mut ws, board) = board();
        let a = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 40.0));
        let b = note(&mut ws, board, v2(300.0, 0.0), v2(100.0, 40.0));
        let mut tree = layout(board, vec![a, b], LayoutShape::Tree);
        tree.center = Some(999);
        assert!(arrange(&mut ws, ArrangeCommand::Layout(tree)).is_err());
    }

    #[test]
    fn a_layout_is_one_undo_step() {
        use crate::author::{Author, Stamp};
        use crate::command::Command;
        use crate::journal::{Journal, TransactionKey};
        let (mut ws, board) = board();
        let a = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 40.0));
        let b = note(&mut ws, board, v2(300.0, 300.0), v2(100.0, 40.0));
        let c = note(&mut ws, board, v2(700.0, 100.0), v2(100.0, 40.0));
        let before = ws.clone();
        let mut journal = Journal::new(&ws);
        let cmd = Command::Arrange(ArrangeCommand::Layout(layout(board, vec![a, b, c], LayoutShape::Row)));
        journal.apply(&mut ws, &cmd, &Stamp::new(Author::User, 0), TransactionKey::Gesture).unwrap();
        journal.settle(&ws);
        journal.undo(&mut ws);
        assert_eq!(ws, before);
    }
}
