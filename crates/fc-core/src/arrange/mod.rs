//! Arranging several items relative to each other (DR4.10–DR4.15) and converting items into other kinds (DR4.17).
//!
//! [`ArrangeCommand`] is wrapped by `Command::Arrange` and serialized as `{"type": "arrange", "op": "align", ...}`.
//! The MCP tool of an op is `arrange_<op>` (`arrange_align`). To add one: a variant here, its arms in [`apply`],
//! [`ArrangeCommand::board`] and [`ArrangeCommand::items`], and its tool in `fc-mcp/src/tools/arrange.rs`.
//!
//! One file per topic: [`align`] (align, distribute), [`layout`] (row, stack, grid, masonry, orbit; tree and flow in
//! [`graph`]), [`swap`],
//! [`room`] (avoid overlaps, make room), [`wrap`] (wrap in a wall), [`connect`] (bulk connect, disconnect) and
//! [`convert`]. Each command is one undo step, however many items it moves.
//!
//! Rules every op shares:
//! - Locked items refuse every op that names them (`items::check_unlocked`); the UI leaves them out of a mixed
//!   selection. [`room`] skips locked neighbours instead of refusing.
//! - Positions are the base transform (time 0). An animated item gets a key at 0 instead (see [`move_by`]).
//! - Cards stacked in a wall stay where their wall puts them, except for [`swap`], [`wrap`] and [`convert`], which
//!   work with wall slots.

pub mod align;
pub mod connect;
pub mod convert;
mod graph;
pub mod layout;
pub mod room;
pub mod selection;
#[cfg(test)]
mod selection_tests;
pub mod swap;
pub mod tidy;
pub mod wrap;

pub use align::{AlignEdge, Axis, ItemsAlign, ItemsDistribute};
pub use connect::{ConnectPattern, ItemsConnect, ItemsDisconnect};
pub use convert::{ConvertTarget, ItemsConvert};
pub use layout::{ItemsLayout, LayoutShape};
pub use room::{ItemsMakeRoom, RoomDirection};
pub use swap::ItemsSwap;
pub use tidy::ItemsTidy;
pub use wrap::ItemsWrap;

use crate::author::Stamp;
use crate::command::{CommandError, Outcome};
use crate::math::{Aabb, V2, v2};
use crate::model::{Document, Id, ItemKind};
use crate::motion::Prop;
use crate::wall;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Space left between arranged items when the caller doesn't choose one (world units, on the 4 px grid).
// ponytail: 16 matches the gap between walls in the v3 mood board; the spec gives no number.
pub const DEFAULT_GAP: f32 = 16.0;
/// Gaps an arrange command accepts (world units). Values outside are refused.
pub const MAX_GAP: f32 = 2000.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ArrangeCommand {
    Align(ItemsAlign),
    Distribute(ItemsDistribute),
    Layout(ItemsLayout),
    Tidy(ItemsTidy),
    SmartReflow(tidy::reflow::SmartReflow),
    Swap(ItemsSwap),
    MakeRoom(ItemsMakeRoom),
    Wrap(ItemsWrap),
    Connect(ItemsConnect),
    Disconnect(ItemsDisconnect),
    Convert(ItemsConvert),
}

impl ArrangeCommand {
    pub fn board(&self) -> BoardId {
        match self {
            ArrangeCommand::Align(align) => align.board,
            ArrangeCommand::Distribute(distribute) => distribute.board,
            ArrangeCommand::Layout(layout) => layout.board,
            ArrangeCommand::Tidy(tidy) => tidy.board,
            ArrangeCommand::SmartReflow(reflow) => reflow.board,
            ArrangeCommand::Swap(swap) => swap.board,
            ArrangeCommand::MakeRoom(room) => room.board,
            ArrangeCommand::Wrap(wrap) => wrap.board,
            ArrangeCommand::Connect(connect) => connect.board,
            ArrangeCommand::Disconnect(disconnect) => disconnect.board,
            ArrangeCommand::Convert(convert) => convert.board,
        }
    }

    /// The items the command moves, resizes or replaces: they must be unlocked, and they are stamped `edited`.
    /// Empty for the ops that don't move what they name: making room (it moves the neighbours, and stamps them
    /// itself) and connecting (it only adds or removes links).
    pub fn items(&self) -> &[Id] {
        match self {
            ArrangeCommand::Align(align) => &align.items,
            ArrangeCommand::Distribute(distribute) => &distribute.items,
            ArrangeCommand::Layout(layout) => &layout.items,
            ArrangeCommand::Tidy(tidy) => &tidy.items,
            ArrangeCommand::SmartReflow(reflow) => &reflow.items,
            ArrangeCommand::Swap(swap) => &swap.items,
            ArrangeCommand::Wrap(wrap) => &wrap.items,
            ArrangeCommand::Convert(convert) => &convert.items,
            ArrangeCommand::MakeRoom(_) | ArrangeCommand::Connect(_) | ArrangeCommand::Disconnect(_) => &[],
        }
    }
}

/// Applies an arrange command made with `stamp`. On error nothing is changed.
pub(crate) fn apply(
    doc: &mut Document, command: &ArrangeCommand, stamp: &Stamp, palette: &crate::variables::Palette,
) -> Result<Outcome, CommandError> {
    match command {
        ArrangeCommand::Align(args) => align::align(doc, args),
        ArrangeCommand::Distribute(args) => align::distribute(doc, args),
        ArrangeCommand::Layout(args) => layout::apply(doc, args),
        ArrangeCommand::Tidy(args) => tidy::apply(doc, args),
        ArrangeCommand::SmartReflow(args) => tidy::reflow::apply_edit(doc, args, palette),
        ArrangeCommand::Swap(args) => swap::apply(doc, args),
        ArrangeCommand::MakeRoom(args) => room::apply(doc, args, stamp),
        ArrangeCommand::Wrap(args) => wrap::apply(doc, args),
        ArrangeCommand::Connect(args) => connect::connect(doc, args),
        ArrangeCommand::Disconnect(args) => connect::disconnect(doc, args),
        ArrangeCommand::Convert(args) => convert::apply(doc, args, stamp),
    }
}

/// How a command orders the items it lays out or connects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SequenceOrder {
    /// By where they are on the board: reading order (rows top to bottom, then left to right). Row layouts read
    /// left to right, stacks top to bottom, and orbits clockwise from the top.
    #[default]
    Position,
    /// In the order of `items` (the order they were selected in).
    List,
}

/// An item that is not stacked in a wall, with its box on the board.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placed {
    pub id: Id,
    /// Index in `doc.items`.
    pub index: usize,
    pub bounds: Aabb,
}

impl Placed {
    pub fn size(&self) -> V2 {
        self.bounds.max - self.bounds.min
    }

    pub fn center(&self) -> V2 {
        (self.bounds.min + self.bounds.max) * 0.5
    }
}

/// Every item's index in `doc.items`, built once per command so lookups inside loops stay O(1).
pub(crate) fn index_by_id(doc: &Document) -> HashMap<Id, usize> {
    doc.items.iter().enumerate().map(|(index, item)| (item.id, index)).collect()
}

/// Refuses ids that aren't on the board.
pub(crate) fn check_exist(index: &HashMap<Id, usize>, items: &[Id]) -> Result<(), CommandError> {
    match items.iter().find(|id| !index.contains_key(id)) {
        Some(missing) => Err(CommandError(format!("item {missing} does not exist on this board"))),
        None => Ok(()),
    }
}

/// The named items that aren't stacked in a wall, in the order of `items`, each once.
pub(crate) fn free_items(doc: &Document, index: &HashMap<Id, usize>, items: &[Id]) -> Vec<Placed> {
    let mut seen = HashSet::new();
    let mut placed = Vec::new();
    for id in items {
        let Some(&at) = index.get(id) else { continue };
        let item = &doc.items[at];
        if item.parent.is_some() || !seen.insert(*id) {
            continue;
        }
        placed.push(Placed { id: *id, index: at, bounds: doc.transform_at(item, 0.0).aabb() });
    }
    placed
}

/// The box around every box.
pub(crate) fn union(boxes: impl IntoIterator<Item = Aabb>) -> Option<Aabb> {
    boxes.into_iter().reduce(|all, next| Aabb { min: all.min.min(next.min), max: all.max.max(next.max) })
}

/// Moves an item so its box's top-left corner lands on `min`, given its current box.
pub(crate) fn move_box_to(doc: &mut Document, placed: &Placed, min: V2) {
    move_by(doc, placed.index, min - placed.bounds.min);
}

/// Moves the item at `index` in `doc.items` by `delta` (world units).
// ponytail: arranging works at time 0 and ignores the rest of the Motion timeline; revisit when Motion comes back.
pub(crate) fn move_by(doc: &mut Document, index: usize, delta: V2) {
    let pos = doc.transform_at(&doc.items[index], 0.0).pos;
    set_base(doc, index, Prop::X, pos.x + delta.x);
    set_base(doc, index, Prop::Y, pos.y + delta.y);
}

/// Sets a transform property of the item at `index` at time 0: a key when the property is animated, otherwise the
/// base transform. Looks the item up by index, so it costs O(1) in a loop over the items.
pub(crate) fn set_base(doc: &mut Document, index: usize, prop: Prop, value: f32) {
    let id = doc.items[index].id;
    if doc.timeline.track(id, prop).is_some() {
        doc.set_prop(id, prop, value, 0.0, false);
    } else {
        doc.items[index].transform.set(prop, value);
    }
}

/// Whether a kind keeps its aspect ratio when its width changes: media, image stacks and board cards. Other cards
/// keep their height (a note's height then follows its text). The same rule `wall::layout` stacks cards by.
pub(crate) fn keeps_aspect(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Media { .. } | ItemKind::BoardRef { .. } | ItemKind::ImageStack(_))
}

/// The height an item of `size` takes at `width` (see [`keeps_aspect`]).
pub(crate) fn height_at_width(kind: &ItemKind, size: V2, width: f32) -> f32 {
    if keeps_aspect(kind) && size.x > 1e-3 {
        return width * size.y / size.x;
    }
    size.y
}

/// Re-stacks walls when one of the moved items is a wall, so its cards follow it.
pub(crate) fn relayout_if_walls(doc: &mut Document, moved: &[Placed]) {
    let has_wall = moved.iter().any(|placed| matches!(doc.items[placed.index].kind, ItemKind::Wall { .. }));
    if has_wall {
        wall::layout(doc);
    }
}

/// A gap from the caller, or [`DEFAULT_GAP`].
pub(crate) fn gap_or_default(gap: Option<f32>) -> Result<f32, CommandError> {
    let gap = gap.unwrap_or(DEFAULT_GAP);
    if !gap.is_finite() || !(0.0..=MAX_GAP).contains(&gap) {
        return Err(CommandError(format!("gap must be 0–{MAX_GAP} world units")));
    }
    Ok(gap)
}

/// Indices of `boxes` in reading order: rows top to bottom, each row left to right. A box joins the current row
/// when its centre is above the row's lowest bottom edge, so cards of different heights side by side read as one
/// row.
pub(crate) fn reading_order(boxes: &[Aabb]) -> Vec<usize> {
    let mut by_top: Vec<usize> = (0..boxes.len()).collect();
    by_top.sort_by(|a, b| boxes[*a].min.y.total_cmp(&boxes[*b].min.y));
    let mut order = Vec::with_capacity(boxes.len());
    let mut row: Vec<usize> = Vec::new();
    let mut row_bottom = f32::NEG_INFINITY;
    for index in by_top {
        let center_y = (boxes[index].min.y + boxes[index].max.y) * 0.5;
        if !row.is_empty() && center_y > row_bottom {
            flush_row(boxes, &mut row, &mut order);
            row_bottom = f32::NEG_INFINITY;
        }
        row.push(index);
        row_bottom = row_bottom.max(boxes[index].max.y);
    }
    flush_row(boxes, &mut row, &mut order);
    order
}

fn flush_row(boxes: &[Aabb], row: &mut Vec<usize>, order: &mut Vec<usize>) {
    row.sort_by(|a, b| boxes[*a].min.x.total_cmp(&boxes[*b].min.x));
    order.append(row);
}

/// The named items in reading order, cards in a wall counted as their wall: walls and free items are read by
/// position, and a wall's cards follow each other in their wall's order. Missing ids are skipped.
pub(crate) fn reading_sequence(doc: &Document, index: &HashMap<Id, usize>, items: &[Id]) -> Vec<Id> {
    let mut seen = HashSet::new();
    let mut members_of_unit: HashMap<Id, Vec<Id>> = HashMap::new();
    let mut units: Vec<Id> = Vec::new();
    for id in items {
        let Some(&at) = index.get(id) else { continue };
        if !seen.insert(*id) {
            continue;
        }
        let unit = doc.items[at].parent.unwrap_or(*id);
        let members = members_of_unit.entry(unit).or_default();
        if members.is_empty() {
            units.push(unit);
        }
        members.push(*id);
    }
    let boxes: Vec<Aabb> = units
        .iter()
        .map(|unit| match index.get(unit) {
            Some(&at) => doc.transform_at(&doc.items[at], 0.0).aabb(),
            None => Aabb::from_points(V2::ZERO, V2::ZERO),
        })
        .collect();
    let mut sequence = Vec::with_capacity(seen.len());
    for unit in reading_order(&boxes).into_iter().map(|position| units[position]) {
        let Some(mut members) = members_of_unit.remove(&unit) else { continue };
        members.sort_by_key(|id| index.get(id).copied().unwrap_or(usize::MAX));
        sequence.extend(members);
    }
    sequence
}

/// A box of `size` with its top-left corner at `min`.
pub(crate) fn box_at(min: V2, size: V2) -> Aabb {
    Aabb { min, max: min + size }
}

/// The overlap of two boxes on each axis; positive on both when they overlap.
pub(crate) fn overlap(a: &Aabb, b: &Aabb) -> V2 {
    v2(a.max.x.min(b.max.x) - a.min.x.max(b.min.x), a.max.y.min(b.max.y) - a.min.y.max(b.min.y))
}

#[cfg(test)]
pub(crate) mod test_support {
    use crate::author::{Author, Stamp};
    use crate::command::{Command, CommandError, ItemCreate, Outcome, apply};
    use crate::math::V2;
    use crate::model::{Id, Item, ItemKind};
    use crate::workspace::{BoardId, Workspace};

    pub fn user() -> Stamp {
        Stamp::new(Author::User, 0)
    }

    pub fn board() -> (Workspace, BoardId) {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        (ws, board)
    }

    /// Creates an item with its centre at `pos`.
    pub fn create(ws: &mut Workspace, board: BoardId, kind: ItemKind, pos: V2, size: V2, wall: Option<Id>) -> Id {
        let create = ItemCreate { board, kind, pos: Some(pos), size: Some(size), name: None, wall, index: None };
        apply(ws, &Command::ItemCreate(create), &user()).unwrap().items[0]
    }

    pub fn note(ws: &mut Workspace, board: BoardId, pos: V2, size: V2) -> Id {
        create(ws, board, ItemKind::Note { text: String::new() }, pos, size, None)
    }

    pub fn wall(ws: &mut Workspace, board: BoardId, pos: V2) -> Id {
        let size = crate::command::default_size(&ItemKind::Wall { title: String::new() });
        create(ws, board, ItemKind::Wall { title: "Fog".into() }, pos, size, None)
    }

    pub fn arrange(ws: &mut Workspace, cmd: super::ArrangeCommand) -> Result<Outcome, CommandError> {
        apply(ws, &Command::Arrange(cmd), &user())
    }

    pub fn item(ws: &Workspace, board: BoardId, id: Id) -> Item {
        ws.board(board).unwrap().doc.item(id).unwrap().clone()
    }

    pub fn top_left(ws: &Workspace, board: BoardId, id: Id) -> V2 {
        item(ws, board, id).transform.aabb().min
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::Workspace;

    fn boxed(x: f32, y: f32, w: f32, h: f32) -> Aabb {
        box_at(v2(x, y), v2(w, h))
    }

    #[test]
    fn reading_order_reads_rows_top_to_bottom_and_each_row_left_to_right() {
        // Two rows; in the first, a taller card starts a little lower but reads in the same row.
        let boxes = [boxed(300.0, 10.0, 100.0, 200.0), boxed(0.0, 0.0, 100.0, 100.0), boxed(0.0, 400.0, 100.0, 100.0)];
        assert_eq!(reading_order(&boxes), vec![1, 0, 2]);
    }

    #[test]
    fn reading_sequence_reads_a_walls_cards_in_wall_order_before_the_next_wall() {
        let (mut ws, board) = test_support::board();
        let left = test_support::wall(&mut ws, board, v2(0.0, 0.0));
        let right = test_support::wall(&mut ws, board, v2(400.0, 0.0));
        let card = |ws: &mut Workspace, wall| {
            let kind = ItemKind::Note { text: String::new() };
            test_support::create(ws, board, kind, V2::ZERO, v2(100.0, 50.0), Some(wall))
        };
        let right_first = card(&mut ws, right);
        let left_first = card(&mut ws, left);
        let left_second = card(&mut ws, left);
        let doc = &ws.board(board).unwrap().doc;
        let index = index_by_id(doc);
        let sequence = reading_sequence(doc, &index, &[right_first, left_second, left_first]);
        assert_eq!(sequence, vec![left_first, left_second, right_first]);
    }
}
