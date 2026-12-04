//! What changed between two workspaces, unit by unit, and how to put it back (DR11.1, DR11.2, DR11.3).
//!
//! [`diff`] compares two workspaces and returns [`Changes`]: for each *unit* that differs, its value before and
//! after. A unit is one item, one link, one board's own fields (name, settings, project fields: everything but its
//! items and links), the people list or one trash entry. The draw order of each board and the order of the
//! projects are kept apart as [`OrderChange`]s, because adding one card shifts every index after it.
//!
//! [`revert`] puts the `before` values back and [`reapply`] the `after` values, one unit at a time, and only where
//! the unit still holds what the step left there. A unit someone changed since is *kept* and reported
//! ([`Kept`]), so undoing an agent's turn after the user edited some of its cards reverts the rest (DR11.2). Orders
//! never conflict: they are merged.
//!
//! Some fields are derived and don't count as a change by someone else: the place and size of a card in a wall and
//! the height of a wall below its top edge (`wall::layout`), a board's `changed` stamp and the id counters (ids are
//! never handed out twice, so counters only grow).

use crate::ids::TrashId;
use crate::link::Link;
use crate::model::{Document, Id, Item, ItemKind};
use crate::project_info::Person;
use crate::trash::TrashEntry;
use crate::wall;
use crate::workspace::{Board, BoardId, Workspace};
use std::collections::{BTreeSet, HashMap, HashSet};

/// One thing that can change on its own.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Unit {
    Item {
        board: BoardId,
        item: Id,
    },
    Link {
        board: BoardId,
        link: Id,
    },
    /// A board's own fields: everything but its items and links.
    Board(BoardId),
    People,
    Trash(TrashId),
}

/// The value of a unit. Boards hold their own fields only (`doc.items` and `doc.links` are empty).
#[derive(Clone, Debug, PartialEq)]
pub enum UnitValue {
    Item(Box<Item>),
    Link(Box<Link>),
    Board(Box<Board>),
    People(Vec<Person>),
    Trash(Box<TrashEntry>),
}

/// A unit before and after. `None` = it didn't exist.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub unit: Unit,
    pub before: Option<UnitValue>,
    pub after: Option<UnitValue>,
}

/// A change of order: a board's draw order, or the projects in the sidebar (`board: None`).
#[derive(Clone, Debug, PartialEq)]
pub struct OrderChange {
    pub board: Option<BoardId>,
    pub before: Vec<Id>,
    pub after: Vec<Id>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    pub units: Vec<Change>,
    pub orders: Vec<OrderChange>,
}

/// A unit an undo or redo left alone because it changed since, and why.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct Kept {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<BoardId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<Id>,
    /// "Note 12 on “Moodboard” was changed later".
    pub reason: String,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.units.is_empty() && self.orders.is_empty()
    }

    /// How much memory the changes hold, in items: an item, link or board counts 1, a trash entry its items.
    pub fn weight(&self) -> usize {
        let unit_weight = |value: &Option<UnitValue>| match value {
            Some(UnitValue::Trash(entry)) => crate::trash::item_count(entry).max(1),
            Some(_) => 1,
            None => 0,
        };
        let units: usize =
            self.units.iter().map(|change| unit_weight(&change.before) + unit_weight(&change.after)).sum();
        units + self.orders.len()
    }

    /// Boards whose items, links or own fields changed.
    pub fn boards(&self) -> BTreeSet<BoardId> {
        self.units
            .iter()
            .filter_map(|change| match change.unit {
                Unit::Item { board, .. } | Unit::Link { board, .. } | Unit::Board(board) => Some(board),
                Unit::People | Unit::Trash(_) => None,
            })
            .chain(self.orders.iter().filter_map(|order| order.board))
            .collect()
    }
}

// ------------------------------------------------------------------ diff

/// What changed from `old` to `new`.
pub fn diff(old: &Workspace, new: &Workspace) -> Changes {
    let mut changes = Changes::default();
    let board_ids: BTreeSet<BoardId> = old.boards.keys().chain(new.boards.keys()).copied().collect();
    for board in board_ids {
        diff_board(&mut changes, board, old.boards.get(&board), new.boards.get(&board));
    }
    if old.people != new.people {
        let before = Some(UnitValue::People(old.people.clone()));
        let after = Some(UnitValue::People(new.people.clone()));
        changes.units.push(Change { unit: Unit::People, before, after });
    }
    if old.projects != new.projects {
        let order = OrderChange { board: None, before: old.projects.clone(), after: new.projects.clone() };
        changes.orders.push(order);
    }
    diff_trash(&mut changes, &old.trash, &new.trash);
    changes
}

fn diff_board(changes: &mut Changes, board: BoardId, old: Option<&Board>, new: Option<&Board>) {
    if let (Some(old), Some(new)) = (old, new)
        && old == new
    {
        return;
    }
    let is_same_meta = match (old, new) {
        (Some(old), Some(new)) => is_same_board_meta(old, new),
        (None, None) => true,
        _ => false,
    };
    if !is_same_meta {
        let before = old.map(|found| UnitValue::Board(Box::new(board_meta(found))));
        let after = new.map(|found| UnitValue::Board(Box::new(board_meta(found))));
        changes.units.push(Change { unit: Unit::Board(board), before, after });
    }
    let empty = Document::default();
    let old_doc = old.map_or(&empty, |found| &found.doc);
    let new_doc = new.map_or(&empty, |found| &found.doc);
    diff_by_id(
        &mut changes.units,
        &old_doc.items,
        &new_doc.items,
        |item| item.id,
        |item| Unit::Item { board, item },
        |item| UnitValue::Item(Box::new(item.clone())),
    );
    diff_by_id(
        &mut changes.units,
        &old_doc.links,
        &new_doc.links,
        |link| link.id,
        |link| Unit::Link { board, link },
        |link| UnitValue::Link(Box::new(link.clone())),
    );
    let old_order: Vec<Id> = old_doc.items.iter().map(|item| item.id).collect();
    let new_order: Vec<Id> = new_doc.items.iter().map(|item| item.id).collect();
    if old_order != new_order {
        changes.orders.push(OrderChange { board: Some(board), before: old_order, after: new_order });
    }
}

/// Adds a change for each id whose value differs between `old` and `new` (added, removed or edited).
fn diff_by_id<T: PartialEq>(
    units: &mut Vec<Change>,
    old: &[T],
    new: &[T],
    id_of: impl Fn(&T) -> Id,
    unit_of: impl Fn(Id) -> Unit,
    value_of: impl Fn(&T) -> UnitValue,
) {
    let old_by_id: HashMap<Id, &T> = old.iter().map(|value| (id_of(value), value)).collect();
    let new_ids: HashSet<Id> = new.iter().map(&id_of).collect();
    for value in new {
        let id = id_of(value);
        match old_by_id.get(&id) {
            Some(before) if *before == value => {}
            before => {
                let before = before.map(|before| value_of(before));
                units.push(Change { unit: unit_of(id), before, after: Some(value_of(value)) });
            }
        }
    }
    for value in old.iter().filter(|value| !new_ids.contains(&id_of(value))) {
        units.push(Change { unit: unit_of(id_of(value)), before: Some(value_of(value)), after: None });
    }
}

fn diff_trash(changes: &mut Changes, old: &[TrashEntry], new: &[TrashEntry]) {
    let old_by_id: HashMap<TrashId, &TrashEntry> = old.iter().map(|entry| (entry.id, entry)).collect();
    let new_ids: HashSet<TrashId> = new.iter().map(|entry| entry.id).collect();
    let value = |entry: &TrashEntry| UnitValue::Trash(Box::new(entry.clone()));
    for entry in new {
        match old_by_id.get(&entry.id) {
            Some(before) if *before == entry => {}
            before => {
                let before = before.map(|before| value(before));
                changes.units.push(Change { unit: Unit::Trash(entry.id), before, after: Some(value(entry)) });
            }
        }
    }
    for entry in old.iter().filter(|entry| !new_ids.contains(&entry.id)) {
        changes.units.push(Change { unit: Unit::Trash(entry.id), before: Some(value(entry)), after: None });
    }
}

/// A board's own fields: the board without its items and links.
pub(crate) fn board_meta(board: &Board) -> Board {
    let doc = Document {
        version: board.doc.version,
        items: Vec::new(),
        links: Vec::new(),
        timeline: board.doc.timeline.clone(),
        next_id: board.doc.next_id,
        // The Unsorted tray is board-level state: a send or a place changes it together with the items.
        tray: board.doc.tray.clone(),
    };
    Board {
        id: board.id,
        name: board.name.clone(),
        kind: board.kind,
        parent: board.parent,
        doc,
        settings: board.settings.clone(),
        project: board.project.clone(),
        created: board.created.clone(),
        changed: board.changed.clone(),
        branch: board.branch.clone(),
    }
}

/// Whether two boards have the same own fields, leaving out the derived `changed` stamp and id counter.
fn is_same_board_meta(a: &Board, b: &Board) -> bool {
    a.id == b.id
        && a.name == b.name
        && a.kind == b.kind
        && a.parent == b.parent
        && a.settings == b.settings
        && a.project == b.project
        && a.branch == b.branch
        && a.created == b.created
        && a.doc.timeline == b.doc.timeline
        && a.doc.tray == b.doc.tray
}

/// Whether two values of a unit are the same for an undo, leaving out what `wall::layout` and the id counters
/// derive.
fn is_same_value(a: &UnitValue, b: &UnitValue) -> bool {
    match (a, b) {
        (UnitValue::Item(a), UnitValue::Item(b)) => a == b || without_layout(a) == without_layout(b),
        (UnitValue::Board(a), UnitValue::Board(b)) => is_same_board_meta(a, b),
        _ => a == b,
    }
}

pub(crate) fn without_layout(item: &Item) -> Item {
    let mut copy = item.clone();
    if copy.parent.is_some() {
        copy.transform.pos = crate::math::V2::ZERO;
        copy.transform.size = crate::math::V2::ZERO;
    }
    // A wall grows downwards from its top edge as cards come in: its height and centre are derived, its top isn't.
    if matches!(copy.kind, ItemKind::Wall { .. }) {
        copy.transform.pos.y -= copy.transform.size.y * 0.5;
        copy.transform.size.y = 0.0;
    }
    copy
}

// ------------------------------------------------------------------ applying

/// Which side of each change to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    /// Write `before` where the unit still holds `after` (undo).
    Revert,
    /// Write `after` where the unit still holds `before` (redo).
    Reapply,
}

/// What an undo or redo did: the changes it made (in the step's terms, so the opposite move can use them) and the
/// units it left alone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Applied {
    pub changes: Changes,
    pub kept: Vec<Kept>,
}

/// Puts back the `before` side of `changes` where nobody changed the unit since.
pub fn revert(ws: &mut Workspace, changes: &Changes) -> Applied {
    apply(ws, changes, Direction::Revert)
}

/// Writes the `after` side of `changes` again where the unit still holds `before`.
pub fn reapply(ws: &mut Workspace, changes: &Changes) -> Applied {
    apply(ws, changes, Direction::Reapply)
}

/// A change seen from the side being written: what must be there now, and what goes there.
struct Move<'a> {
    change: &'a Change,
    expected: Option<&'a UnitValue>,
    wanted: Option<&'a UnitValue>,
}

fn apply(ws: &mut Workspace, changes: &Changes, direction: Direction) -> Applied {
    let moves: Vec<Move> = changes
        .units
        .iter()
        .map(|change| match direction {
            Direction::Revert => Move { change, expected: change.after.as_ref(), wanted: change.before.as_ref() },
            Direction::Reapply => Move { change, expected: change.before.as_ref(), wanted: change.after.as_ref() },
        })
        .collect();
    let mut applied = Applied::default();
    let (ready, kept) = check_moves(ws, &moves);
    applied.kept = kept;
    let removed_boards = write_moves(ws, &ready);
    applied.changes.units = ready.iter().map(|ready| ready.change.clone()).collect();
    for order in &changes.orders {
        let (expected, wanted) = match direction {
            Direction::Revert => (&order.after, &order.before),
            Direction::Reapply => (&order.before, &order.after),
        };
        if merge_order(ws, order.board, expected, wanted) {
            applied.changes.orders.push(order.clone());
        }
    }
    for board in applied.changes.boards() {
        if let Some(found) = ws.board_mut(board).filter(|_| !removed_boards.contains(&board)) {
            wall::layout(&mut found.doc);
            // An item that went back (or forward) takes its comment threads along.
            crate::kinds::comment::follow_anchors(&mut found.doc);
        }
    }
    applied
}

/// Units an undo or redo leaves alone, and why.
#[derive(Default)]
struct Verdicts<'a> {
    kept: Vec<Kept>,
    is_kept: HashSet<&'a Unit>,
}

impl<'a> Verdicts<'a> {
    fn keep(&mut self, ws: &Workspace, unit: &'a Unit, reason: String) {
        if self.is_kept.insert(unit) {
            self.kept.push(kept_for(ws, unit, reason));
        }
    }

    fn is_kept(&self, unit: &Unit) -> bool {
        self.is_kept.contains(unit)
    }
}

/// Splits the moves into those that can be written and those kept because the unit changed since, or because
/// writing it would break something someone else made (a card left in a removed wall, a link to a removed item).
fn check_moves<'a>(ws: &Workspace, moves: &'a [Move<'a>]) -> (Vec<&'a Move<'a>>, Vec<Kept>) {
    let mut verdicts = Verdicts::default();
    check_values(ws, moves, &mut verdicts);
    let removals: Vec<&Move> = moves
        .iter()
        .filter(|unit_move| unit_move.wanted.is_none() && !verdicts.is_kept(&unit_move.change.unit))
        .collect();
    check_left_pointing(ws, &removals, &mut verdicts);
    check_boards_and_cards(ws, moves, &removals, &mut verdicts);
    let ready = moves.iter().filter(|unit_move| !verdicts.is_kept(&unit_move.change.unit)).collect();
    (ready, verdicts.kept)
}

/// Keeps every unit that no longer holds what the step left there. Boards first: items and links can only come
/// back onto a board that exists or comes back too.
fn check_values<'a>(ws: &Workspace, moves: &'a [Move<'a>], verdicts: &mut Verdicts<'a>) {
    let is_board = |unit_move: &&Move| matches!(unit_move.change.unit, Unit::Board(_));
    for unit_move in moves.iter().filter(is_board) {
        if let Some(reason) = conflict(ws, unit_move, &HashSet::new()) {
            verdicts.keep(ws, &unit_move.change.unit, reason);
        }
    }
    let boards_back: HashSet<BoardId> = moves
        .iter()
        .filter(|unit_move| unit_move.wanted.is_some() && !verdicts.is_kept(&unit_move.change.unit))
        .filter_map(|unit_move| match unit_move.change.unit {
            Unit::Board(board) => Some(board),
            _ => None,
        })
        .collect();
    for unit_move in moves.iter().filter(|unit_move| !is_board(unit_move)) {
        if let Some(reason) = conflict(ws, unit_move, &boards_back) {
            verdicts.keep(ws, &unit_move.change.unit, reason);
        }
    }
}

/// Keeps a removed item when a card in it or a link to it stays.
fn check_left_pointing<'a>(ws: &Workspace, removals: &[&'a Move<'a>], verdicts: &mut Verdicts<'a>) {
    let removed_items: HashSet<(BoardId, Id)> = removals
        .iter()
        .filter_map(|unit_move| match unit_move.change.unit {
            Unit::Item { board, item } => Some((board, item)),
            _ => None,
        })
        .collect();
    let removed_links: HashSet<(BoardId, Id)> = removals
        .iter()
        .filter_map(|unit_move| match unit_move.change.unit {
            Unit::Link { board, link } => Some((board, link)),
            _ => None,
        })
        .collect();
    for unit_move in removals {
        let Unit::Item { board, item } = unit_move.change.unit else { continue };
        if let Some(reason) = left_pointing_at(ws, board, item, &removed_items, &removed_links) {
            verdicts.keep(ws, &unit_move.change.unit, reason);
        }
    }
}

/// A removed board stays while anything of it stays (its card, or items nobody removes), and a removed board card
/// stays while its board stays.
fn check_boards_and_cards<'a>(
    ws: &Workspace,
    moves: &'a [Move<'a>],
    removals: &[&'a Move<'a>],
    verdicts: &mut Verdicts<'a>,
) {
    let removed_items: HashSet<(BoardId, Id)> = removals
        .iter()
        .filter(|unit_move| !verdicts.is_kept(&unit_move.change.unit))
        .filter_map(|unit_move| match unit_move.change.unit {
            Unit::Item { board, item } => Some((board, item)),
            _ => None,
        })
        .collect();
    for unit_move in removals {
        let Unit::Board(board) = unit_move.change.unit else { continue };
        let is_card_kept = moves
            .iter()
            .any(|other| verdicts.is_kept(&other.change.unit) && is_card_of(other.expected.or(other.wanted), board));
        let has_other_items = ws
            .board(board)
            .is_some_and(|found| found.doc.items.iter().any(|item| !removed_items.contains(&(board, item.id))));
        if is_card_kept || has_other_items {
            let reason = "it still holds cards made since, or its card was changed".to_owned();
            verdicts.keep(ws, &unit_move.change.unit, reason);
        }
    }
    for unit_move in removals {
        let Some(UnitValue::Item(item)) = unit_move.expected else { continue };
        let ItemKind::BoardRef { board } = item.kind else { continue };
        let board_unit = Unit::Board(board);
        let is_board_removed =
            moves.iter().any(|other| other.change.unit == board_unit) && !verdicts.is_kept(&board_unit);
        if !is_board_removed && ws.board(board).is_some() {
            verdicts.keep(ws, &unit_move.change.unit, "its board stays".to_owned());
        }
    }
}

fn is_card_of(value: Option<&UnitValue>, board: BoardId) -> bool {
    matches!(value, Some(UnitValue::Item(item)) if item.kind == (ItemKind::BoardRef { board }))
}

/// Why the unit can't be written, if it can't: it no longer holds what the step left there, or its board is gone
/// (and isn't in `boards_back`, the boards this undo brings back).
fn conflict(ws: &Workspace, unit_move: &Move, boards_back: &HashSet<BoardId>) -> Option<String> {
    let now = current(ws, &unit_move.change.unit);
    let is_unchanged = match (&now, unit_move.expected) {
        (None, None) => true,
        (Some(now), Some(expected)) => is_same_value(now, expected),
        _ => false,
    };
    if !is_unchanged {
        return Some(match (now, unit_move.expected) {
            (None, Some(_)) => "it was deleted later".to_owned(),
            (Some(_), None) => "it was made again later".to_owned(),
            _ => "it was changed later".to_owned(),
        });
    }
    let board = match unit_move.change.unit {
        Unit::Item { board, .. } | Unit::Link { board, .. } => board,
        Unit::Board(_) | Unit::People | Unit::Trash(_) => return None,
    };
    let is_board_there = ws.board(board).is_some() || boards_back.contains(&board);
    if unit_move.wanted.is_some() && !is_board_there {
        return Some("its board is gone".to_owned());
    }
    None
}

/// Why removing `item` would leave something pointing at it: a card in it or a link to it that stays.
fn left_pointing_at(
    ws: &Workspace,
    board: BoardId,
    item: Id,
    removed_items: &HashSet<(BoardId, Id)>,
    removed_links: &HashSet<(BoardId, Id)>,
) -> Option<String> {
    let doc = &ws.board(board)?.doc;
    let has_staying_card =
        doc.items.iter().any(|card| card.parent == Some(item) && !removed_items.contains(&(board, card.id)));
    if has_staying_card {
        return Some("cards were put in it later".to_owned());
    }
    let has_staying_link =
        doc.links.iter().any(|link| link.touches(item) && !removed_links.contains(&(board, link.id)));
    if has_staying_link {
        return Some("it was connected to something later".to_owned());
    }
    None
}

fn kept_for(ws: &Workspace, unit: &Unit, reason: String) -> Kept {
    let board_name = |board: BoardId| ws.board(board).map(|found| format!(" on “{}”", found.name)).unwrap_or_default();
    match unit {
        Unit::Item { board, item } => {
            let kind =
                ws.board(*board).and_then(|found| found.doc.item(*item)).map_or("Item", |found| found.kind.label());
            let reason = format!("{kind} {item}{}: {reason}", board_name(*board));
            Kept { board: Some(*board), item: Some(*item), reason }
        }
        Unit::Link { board, link } => {
            let reason = format!("Link {link}{}: {reason}", board_name(*board));
            Kept { board: Some(*board), item: None, reason }
        }
        Unit::Board(board) => {
            let name = ws.board(*board).map(|found| format!(" “{}”", found.name)).unwrap_or_default();
            Kept { board: Some(*board), item: None, reason: format!("Board{name}: {reason}") }
        }
        Unit::People => Kept { board: None, item: None, reason: format!("The people list: {reason}") },
        Unit::Trash(entry) => Kept { board: None, item: None, reason: format!("Trash entry {entry}: {reason}") },
    }
}

/// The unit's value in `ws` now.
fn current(ws: &Workspace, unit: &Unit) -> Option<UnitValue> {
    match unit {
        Unit::Item { board, item } => {
            let found = ws.board(*board)?.doc.item(*item)?;
            Some(UnitValue::Item(Box::new(found.clone())))
        }
        Unit::Link { board, link } => {
            let found = ws.board(*board)?.doc.links.iter().find(|found| found.id == *link)?;
            Some(UnitValue::Link(Box::new(found.clone())))
        }
        Unit::Board(board) => ws.board(*board).map(|found| UnitValue::Board(Box::new(board_meta(found)))),
        Unit::People => Some(UnitValue::People(ws.people.clone())),
        Unit::Trash(entry) => {
            ws.trash.iter().find(|found| found.id == *entry).map(|found| UnitValue::Trash(Box::new(found.clone())))
        }
    }
}

/// Writes the moves: boards that come back first, then items and links per board in one pass each, then the boards
/// that go. Returns the removed boards.
fn write_moves(ws: &mut Workspace, moves: &[&Move]) -> HashSet<BoardId> {
    let mut removed_boards = HashSet::new();
    for unit_move in moves {
        if let (Unit::Board(board), Some(UnitValue::Board(meta))) = (&unit_move.change.unit, unit_move.wanted) {
            write_board_meta(ws, *board, meta);
        }
    }
    let mut item_writes: HashMap<BoardId, Vec<(Id, Option<&Item>)>> = HashMap::new();
    let mut link_writes: HashMap<BoardId, Vec<(Id, Option<&Link>)>> = HashMap::new();
    for unit_move in moves {
        match (&unit_move.change.unit, unit_move.wanted) {
            (Unit::Item { board, item }, Some(UnitValue::Item(value))) => {
                item_writes.entry(*board).or_default().push((*item, Some(value)));
            }
            (Unit::Item { board, item }, None) => item_writes.entry(*board).or_default().push((*item, None)),
            (Unit::Link { board, link }, Some(UnitValue::Link(value))) => {
                link_writes.entry(*board).or_default().push((*link, Some(value)));
            }
            (Unit::Link { board, link }, None) => link_writes.entry(*board).or_default().push((*link, None)),
            (Unit::People, Some(UnitValue::People(people))) => ws.people = people.clone(),
            (Unit::Trash(entry), wanted) => write_trash(ws, *entry, wanted),
            _ => {}
        }
    }
    for (board, writes) in item_writes {
        if let Some(found) = ws.board_mut(board) {
            write_by_id(&mut found.doc.items, &writes, |item| item.id);
            let max_id = found.doc.items.iter().map(|item| item.id).max().unwrap_or(0);
            found.doc.next_id = found.doc.next_id.max(max_id + 1);
        }
    }
    for (board, writes) in link_writes {
        if let Some(found) = ws.board_mut(board) {
            write_by_id(&mut found.doc.links, &writes, |link| link.id);
            let max_id = found.doc.links.iter().map(|link| link.id).max().unwrap_or(0);
            found.doc.next_id = found.doc.next_id.max(max_id + 1);
        }
    }
    for unit_move in moves {
        if let (Unit::Board(board), None) = (&unit_move.change.unit, unit_move.wanted) {
            ws.boards.remove(board);
            removed_boards.insert(*board);
        }
    }
    removed_boards
}

/// Replaces, removes or adds values by id in one pass. Added values go at the end; the order merge places them.
fn write_by_id<T: Clone>(values: &mut Vec<T>, writes: &[(Id, Option<&T>)], id_of: impl Fn(&T) -> Id) {
    let mut pending: HashMap<Id, Option<&T>> = writes.iter().map(|(id, value)| (*id, *value)).collect();
    values.retain_mut(|value| match pending.remove(&id_of(value)) {
        Some(Some(new_value)) => {
            *value = new_value.clone();
            true
        }
        Some(None) => false,
        None => true,
    });
    for (id, _) in writes {
        if let Some(Some(new_value)) = pending.remove(id) {
            values.push(new_value.clone());
        }
    }
}

/// Writes a board's own fields, keeping its items, links, `changed` stamp and the larger id counter.
fn write_board_meta(ws: &mut Workspace, board: BoardId, meta: &Board) {
    ws.next_id = ws.next_id.max(board + 1);
    let Some(found) = ws.board_mut(board) else {
        ws.boards.insert(board, meta.clone());
        return;
    };
    found.name = meta.name.clone();
    found.kind = meta.kind;
    found.parent = meta.parent;
    found.settings = meta.settings.clone();
    found.project = meta.project.clone();
    found.branch = meta.branch.clone();
    found.created = meta.created.clone();
    found.doc.timeline = meta.doc.timeline.clone();
    found.doc.tray = meta.doc.tray.clone();
    found.doc.next_id = found.doc.next_id.max(meta.doc.next_id);
}

fn write_trash(ws: &mut Workspace, entry: TrashId, wanted: Option<&UnitValue>) {
    let index = ws.trash.iter().position(|found| found.id == entry);
    match (index, wanted) {
        (Some(index), Some(UnitValue::Trash(value))) => ws.trash[index] = (**value).clone(),
        (Some(index), None) => {
            ws.trash.remove(index);
        }
        (None, Some(UnitValue::Trash(value))) => {
            // Keep the trash oldest first.
            let at =
                ws.trash.iter().position(|found| found.deleted.at_ms > value.deleted.at_ms).unwrap_or(ws.trash.len());
            ws.trash.insert(at, (**value).clone());
        }
        _ => {}
    }
}

/// Puts the board's draw order (or the projects' order) towards `wanted`. When nobody reordered since (the order
/// still reads as `expected` for the ids both have), the whole order becomes `wanted`; otherwise only the ids that
/// come back move, to their place in `wanted`. Returns whether the order changed.
fn merge_order(ws: &mut Workspace, board: Option<BoardId>, expected: &[Id], wanted: &[Id]) -> bool {
    let current: Vec<Id> = match board {
        Some(board) => match ws.board(board) {
            Some(found) => found.doc.items.iter().map(|item| item.id).collect(),
            None => return false,
        },
        None => {
            // The project list is also which boards are projects: a project brought back by the board writes joins
            // it, and one they removed leaves it.
            let mut projects = ws.projects.clone();
            projects.extend(wanted.iter().copied().filter(|id| !ws.projects.contains(id) && is_top_level(ws, *id)));
            projects
        }
    };
    let mut merged = merged_order(&current, expected, wanted);
    if board.is_none() {
        merged.retain(|id| is_top_level(ws, *id));
    }
    let is_unchanged = match board {
        Some(_) => merged == current,
        None => merged == ws.projects,
    };
    if is_unchanged {
        return false;
    }
    match board {
        Some(board) => {
            let rank: HashMap<Id, usize> = merged.iter().enumerate().map(|(index, id)| (*id, index)).collect();
            if let Some(found) = ws.board_mut(board) {
                found.doc.items.sort_by_key(|item| rank.get(&item.id).copied().unwrap_or(usize::MAX));
            }
        }
        None => ws.projects = merged,
    }
    true
}

fn is_top_level(ws: &Workspace, board: BoardId) -> bool {
    ws.board(board).is_some_and(|found| found.parent.is_none())
}

fn merged_order(current: &[Id], expected: &[Id], wanted: &[Id]) -> Vec<Id> {
    let in_current: HashSet<Id> = current.iter().copied().collect();
    let in_expected: HashSet<Id> = expected.iter().copied().collect();
    let shared_now: Vec<Id> = current.iter().copied().filter(|id| in_expected.contains(id)).collect();
    let shared_expected: Vec<Id> = expected.iter().copied().filter(|id| in_current.contains(id)).collect();
    if shared_now == shared_expected {
        let in_wanted: HashSet<Id> = wanted.iter().copied().collect();
        let mut merged: Vec<Id> = wanted.iter().copied().filter(|id| in_current.contains(id)).collect();
        merged.extend(current.iter().copied().filter(|id| !in_wanted.contains(id)));
        return merged;
    }
    let in_wanted: HashSet<Id> = wanted.iter().copied().collect();
    let is_coming_back = |id: &Id| in_wanted.contains(id) && !in_expected.contains(id);
    let mut merged: Vec<Id> = current.iter().copied().filter(|id| !is_coming_back(id)).collect();
    for (index, id) in wanted.iter().enumerate() {
        if in_current.contains(id) && is_coming_back(id) {
            merged.insert(index.min(merged.len()), *id);
        }
    }
    merged
}

#[cfg(test)]
mod tests;
