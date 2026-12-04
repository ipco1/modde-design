//! The trash (DR11.4): deleting items, boards and projects moves them here instead of removing them for good.
//!
//! - Every delete (`items_delete`, `board_delete`, deleting a project) adds one [`TrashEntry`] to
//!   `Workspace::trash` with what it removed and where it was: the board, each item's place in the draw order
//!   (which is also its place in its wall), the links that touched it, and for a board card the whole subtree of
//!   boards inside. Deletes made over MCP go to the trash too (DR16.6).
//! - Deleting a Motion composition (`composition_delete`, MO1.5) adds a [`Trashed::Composition`] entry with its
//!   layers, keys, markers and settings; deleting a Design frame takes the frame's compositions along in its
//!   [`TrashedItems`]. A composition comes back with the same id at its place in the board's list, and only on its
//!   frame: if the frame is gone, restore is refused until the frame is back.
//! - [`TrashCommand::Restore`] puts an entry back with the same ids, at the same place. If the board it was on is
//!   gone, it lands on the project's root board instead (DR11.4.4). A project comes back at its place in the
//!   sidebar. Items deleted from a board's Unsorted tray (`tray_delete`, DR7.3) come back to that tray.
//! - Entries stay for the project's retention (`ProjectInfo::trash_retention_days`, 30 days by default) and
//!   [`expire`] drops older ones when a project folder is loaded. Emptying is explicit (`trash_empty`).
//! - Undo still works as before: undoing a delete takes the entry back out of the trash.
//!
//! [`TrashCommand`] is wrapped by `Command::Trash` and serialized as `{"type": "trash", "op": "restore", ...}`. The
//! MCP tool of an op is `trash_<op>`; `trash_list` reads the trash.
// ponytail: "deleted by others" (DR11.4.2) holds what agents deleted; other people come with DR10, and so does
// "only the owner empties other people's" (DR11.4.5): locally the user owns everything.

use crate::author::{Author, Stamp};
use crate::command::{CommandError, Outcome};
use crate::ids::TrashId;
use crate::items::Clip;
use crate::items::clip::OutsideWall;
use crate::link::Link;
use crate::model::{Document, Id, Item, ItemKind};
use crate::motion::Track;
use crate::motion::composition::{Composition, TimeLayer};
use crate::motion::markers::Marker;
use crate::wall;
use crate::workspace::{Board, BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Days an entry stays in the trash when its project doesn't say (DR11.4.6). Milanote keeps 7 days on its free plan
/// and 3 months paid, Storyflow 7 days; a month is the middle.
pub const DEFAULT_RETENTION_DAYS: u32 = 30;
/// Longest retention a project can ask for (about ten years).
pub const MAX_RETENTION_DAYS: u32 = 3_650;
const DAY_MS: u64 = 24 * 60 * 60 * 1_000;
/// Items the trash keeps at most, counting the items on trashed boards. Past it the oldest entries go for good.
/// At ~1 KB of JSON per item this caps the trash at ~5 MB of `workspace.json`, which is saved after every edit.
// ponytail: a count, not bytes; a trash full of big tables can be larger. Measure once real projects exist.
pub const MAX_TRASH_ITEMS: usize = 5_000;
/// Characters of an item's text shown in a trash row.
const PREVIEW_CHARS: usize = 60;

/// What one delete removed, and when and by whom.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrashEntry {
    pub id: TrashId,
    pub deleted: Stamp,
    /// The project it belonged to. For a deleted project, the project itself.
    pub project: BoardId,
    /// The project's name when it was deleted, for rows whose project is gone.
    pub project_name: String,
    pub content: Trashed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Trashed {
    /// Items removed from a board (a delete, or a board deleted through its card).
    Items(TrashedItems),
    /// A top-level project with every board inside it.
    Project(TrashedProject),
    /// A Motion composition deleted on its own (MO1.5); its Design frame stayed.
    Composition(TrashedComposition),
}

/// A composition with its place in its board's list of compositions (`Timeline::compositions`) before the delete.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlacedComposition {
    pub index: usize,
    pub composition: Composition,
}

/// A composition deleted from `board`, with every layer, key, marker and setting it had.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrashedComposition {
    pub board: BoardId,
    /// The board's name when it was deleted, for rows whose board is gone.
    pub board_name: String,
    /// The frame's name when it was deleted ("Button" in "Composition “Hover” of “Button”").
    pub frame_name: String,
    /// Place in the board's list of compositions before the delete.
    pub index: usize,
    pub composition: Composition,
}

/// Items removed from `board`, with the cards of deleted walls and the drawings stuck to deleted items.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TrashedItems {
    pub board: BoardId,
    /// The board's name when they were deleted, for rows whose board is gone.
    pub board_name: String,
    /// In draw order, each with its index in the board's draw order before the delete.
    pub items: Vec<TrashedItem>,
    /// Every link that touched a deleted item. On restore, a link comes back when its other end still exists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<Track>,
    /// The Motion compositions of deleted Design frames.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compositions: Vec<PlacedComposition>,
    /// The time layers of deleted nodes in compositions that stayed (a layer deleted from Motion's rows).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<TrashedLayers>,
    /// The boards of deleted board cards and every board inside them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boards: Vec<Board>,
    /// The items were waiting in the board's Unsorted tray (`tray_delete`), so a restore puts them back there and
    /// `TrashedItem::index` is their place in the tray.
    #[serde(default, skip_serializing_if = "is_false")]
    pub from_tray: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// The layers (with their keys and timing) and layer markers a composition had for nodes that were deleted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrashedLayers {
    /// `Composition::id` of the composition they belonged to.
    pub composition: Id,
    pub layers: Vec<TimeLayer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<Marker>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrashedItem {
    /// Place in the board's draw order (back to front) before the delete, or in its tray for `from_tray`.
    pub index: usize,
    pub item: Item,
}

/// A deleted project: its root board first, then every board inside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrashedProject {
    /// Place in the sidebar's project list before the delete.
    pub index: usize,
    pub boards: Vec<Board>,
}

// ------------------------------------------------------------------ commands

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TrashCommand {
    Restore(TrashRestore),
    Delete(TrashDelete),
    Empty(TrashEmpty),
}

/// Restores deleted things from the trash (the trash window's "Restore"). Each entry goes back to where it was, with
/// the same ids; items whose board is gone land on their project's root board. A project comes back at its place
/// in the sidebar. Restore a deleted project before the things deleted from inside it. Returns the restored items
/// (`items`, only when they are on one board) and boards (`boards`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TrashRestore {
    /// Entry ids from `trash_list`.
    pub entries: Vec<TrashId>,
}

/// Deletes trash entries for good (the trash window's "Delete forever"). This can be undone only with undo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TrashDelete {
    pub entries: Vec<TrashId>,
}

/// Empties the trash for good (the trash window's "Empty trash"), of one project or of every project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TrashEmpty {
    /// Only this project's entries (a deleted project counts as its own). Default: every entry.
    #[serde(default)]
    pub project: Option<BoardId>,
    /// Only what this group deleted (the window's tab). Default: everything.
    #[serde(default)]
    pub deleted_by: Option<DeletedBy>,
}

/// The trash window's tabs (DR11.4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeletedBy {
    /// The person using the app.
    Me,
    /// Anyone else: agents working over MCP (and other people once collaboration exists).
    Others,
}

impl DeletedBy {
    pub fn matches(self, author: &Author) -> bool {
        match (self, author) {
            (DeletedBy::Me, Author::User) => true,
            (DeletedBy::Others, Author::Agent { .. }) => true,
            (DeletedBy::Me, Author::Agent { .. }) | (DeletedBy::Others, Author::User) => false,
            // ponytail: in a live room "me" is this replica's person, which this check doesn't know yet; room
            // members count as others until the trash window takes the replica's person (collab-server.md).
            (DeletedBy::Me, Author::Member { .. } | Author::MemberAgent { .. }) => false,
            (DeletedBy::Others, Author::Member { .. } | Author::MemberAgent { .. }) => true,
        }
    }
}

impl TrashCommand {
    /// Trash commands act on the workspace, not on one board.
    pub fn board(&self) -> Option<BoardId> {
        None
    }
}

pub(crate) fn apply(ws: &mut Workspace, command: &TrashCommand, stamp: &Stamp) -> Result<Outcome, CommandError> {
    match command {
        TrashCommand::Restore(restore) => restore_entries(ws, &restore.entries, stamp),
        TrashCommand::Delete(delete) => delete_entries(ws, &delete.entries),
        TrashCommand::Empty(empty) => {
            ws.trash.retain(|entry| !is_in(entry, empty.project, empty.deleted_by));
            Ok(Outcome::default())
        }
    }
}

/// Refuses a retention outside 1..=[`MAX_RETENTION_DAYS`].
pub(crate) fn check_retention(days: Option<u32>) -> Result<(), CommandError> {
    match days {
        Some(days) if !(1..=MAX_RETENTION_DAYS).contains(&days) => {
            Err(CommandError(format!("trash retention must be 1–{MAX_RETENTION_DAYS} days, not {days}")))
        }
        _ => Ok(()),
    }
}

fn is_in(entry: &TrashEntry, project: Option<BoardId>, deleted_by: Option<DeletedBy>) -> bool {
    let is_project = project.is_none_or(|project| entry.project == project);
    let is_author = deleted_by.is_none_or(|group| group.matches(&entry.deleted.by));
    is_project && is_author
}

fn delete_entries(ws: &mut Workspace, entries: &[TrashId]) -> Result<Outcome, CommandError> {
    check_entries(ws, entries)?;
    let doomed: HashSet<TrashId> = entries.iter().copied().collect();
    ws.trash.retain(|entry| !doomed.contains(&entry.id));
    Ok(Outcome::default())
}

fn check_entries(ws: &Workspace, entries: &[TrashId]) -> Result<(), CommandError> {
    if entries.is_empty() {
        return Err(CommandError("no trash entries given".into()));
    }
    let known: HashSet<TrashId> = ws.trash.iter().map(|entry| entry.id).collect();
    match entries.iter().find(|id| !known.contains(id)) {
        Some(missing) => Err(CommandError(format!("trash entry {missing} does not exist; see trash_list"))),
        None => Ok(()),
    }
}

// ------------------------------------------------------------------ deleting

/// Moves `items` of `board` to the trash, with the cards of deleted walls, the drawings stuck to deleted items,
/// the links that touched them and the boards of deleted board cards. Ids that aren't on the board are ignored.
pub(crate) fn delete_items(
    ws: &mut Workspace,
    board: BoardId,
    items: &[Id],
    stamp: &Stamp,
) -> Result<Outcome, CommandError> {
    delete_items_and(ws, board, items, stamp, CardBoards::Trash)
}

/// Deletes board cards and keeps the boards they open (`board_card_remove`, DR5.21.9).
pub(crate) fn delete_cards_keeping_boards(
    ws: &mut Workspace,
    board: BoardId,
    items: &[Id],
    stamp: &Stamp,
) -> Result<Outcome, CommandError> {
    delete_items_and(ws, board, items, stamp, CardBoards::Keep)
}

/// What deleting a board card does to the board it opens.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CardBoards {
    Trash,
    Keep,
}

fn delete_items_and(
    ws: &mut Workspace,
    board: BoardId,
    items: &[Id],
    stamp: &Stamp,
    card_boards_rule: CardBoards,
) -> Result<Outcome, CommandError> {
    let doc = crate::items::doc(ws, board)?;
    let deleted = crate::command::with_attached_drawings(doc, &crate::items::with_wall_contents(doc, items));
    let is_deleted: HashSet<Id> = deleted.iter().copied().collect();
    let card_boards: Vec<BoardId> = doc
        .items
        .iter()
        .filter(|item| card_boards_rule == CardBoards::Trash && is_deleted.contains(&item.id))
        .filter_map(|item| match item.kind {
            ItemKind::BoardRef { board } => Some(board),
            _ => None,
        })
        .collect();
    let mut trashed = take_items(crate::items::doc_mut(ws, board)?, &is_deleted);
    if trashed.items.is_empty() {
        return Ok(Outcome::default());
    }
    trashed.board = board;
    trashed.board_name = ws.board(board).map(|found| found.name.clone()).unwrap_or_default();
    for card_board in card_boards {
        trashed.boards.extend(take_subtree(ws, card_board));
    }
    let project = ws.project_of(board);
    push(ws, project, Trashed::Items(trashed), stamp);
    Ok(Outcome::default())
}

/// Adds the entry for items deleted from `board`'s Unsorted tray (`tray_delete`): `trashed` holds the items with
/// their places in the tray and the links that waited for them. A restore puts them back in the tray.
pub(crate) fn trash_tray_items(ws: &mut Workspace, board: BoardId, mut trashed: TrashedItems, stamp: &Stamp) {
    trashed.board = board;
    trashed.board_name = ws.board(board).map(|found| found.name.clone()).unwrap_or_default();
    trashed.from_tray = true;
    let project = ws.project_of(board);
    push(ws, project, Trashed::Items(trashed), stamp);
}

/// Moves compositions that `composition_delete` took off `board` to the trash, one entry each.
pub(crate) fn trash_compositions(ws: &mut Workspace, board: BoardId, deleted: Vec<PlacedComposition>, stamp: &Stamp) {
    let Some(found) = ws.board(board) else { return };
    let board_name = found.name.clone();
    let frame_names: Vec<String> = deleted
        .iter()
        .map(|placed| found.doc.item(placed.composition.frame).map(|frame| frame.name.clone()).unwrap_or_default())
        .collect();
    let project = ws.project_of(board);
    for (placed, frame_name) in deleted.into_iter().zip(frame_names) {
        let PlacedComposition { index, composition } = placed;
        let trashed = TrashedComposition { board, board_name: board_name.clone(), frame_name, index, composition };
        push(ws, project, Trashed::Composition(trashed), stamp);
    }
}

/// Moves a board to the trash: a project with its whole tree, any other board through its card on the parent.
pub(crate) fn delete_board(ws: &mut Workspace, board: BoardId, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let Some(found) = ws.board(board) else {
        return Err(CommandError(format!("board {board} does not exist")));
    };
    let Some(parent) = found.parent else {
        let index = ws.projects.iter().position(|project| *project == board).unwrap_or(ws.projects.len());
        ws.projects.retain(|project| *project != board);
        let boards = take_subtree(ws, board);
        push(ws, board, Trashed::Project(TrashedProject { index, boards }), stamp);
        return Ok(Outcome::default());
    };
    let is_card = |item: &&Item| item.kind == (ItemKind::BoardRef { board });
    let cards: Vec<Id> = crate::items::doc(ws, parent)?.items.iter().filter(is_card).map(|item| item.id).collect();
    if !cards.is_empty() {
        return delete_items(ws, parent, &cards, stamp);
    }
    // A board without a card (a broken file): trash its tree on its own.
    let boards = take_subtree(ws, board);
    let board_name = ws.board(parent).map(|found| found.name.clone()).unwrap_or_default();
    let trashed =
        TrashedItems { board: parent, board_name, boards, ..TrashedItems::default() };
    let project = ws.project_of(parent);
    push(ws, project, Trashed::Items(trashed), stamp);
    Ok(Outcome::default())
}

/// Removes the items in `is_deleted` from `doc` with their tracks and every link that touches them, and returns
/// them. Lays the walls out again.
fn take_items(doc: &mut Document, is_deleted: &HashSet<Id>) -> TrashedItems {
    let items: Vec<TrashedItem> = doc
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| is_deleted.contains(&item.id))
        .map(|(index, item)| TrashedItem { index, item: item.clone() })
        .collect();
    let touches_deleted =
        |link: &Link| [link.from, link.to].iter().any(|end| end.item_id().is_some_and(|id| is_deleted.contains(&id)));
    let links = doc.links.iter().filter(|link| touches_deleted(link)).cloned().collect();
    let tracks = doc.timeline.tracks.iter().filter(|track| is_deleted.contains(&track.item)).cloned().collect();
    let compositions = doc.timeline.compositions.iter().enumerate();
    let compositions = compositions
        .filter(|(_, composition)| is_deleted.contains(&composition.frame))
        .map(|(index, composition)| PlacedComposition { index, composition: composition.clone() })
        .collect();
    let layers = layers_of(doc, is_deleted);
    let ids: Vec<Id> = items.iter().map(|trashed| trashed.item.id).collect();
    doc.remove(&ids);
    for item in doc.items.iter_mut().filter(|item| item.parent.is_some_and(|wall| is_deleted.contains(&wall))) {
        item.parent = None;
    }
    wall::layout(doc);
    TrashedItems { items, links, tracks, compositions, layers, ..TrashedItems::default() }
}

/// The layers and layer markers of deleted nodes, in the compositions that stay (those of a deleted frame go whole).
fn layers_of(doc: &Document, is_deleted: &HashSet<Id>) -> Vec<TrashedLayers> {
    let mut found = Vec::new();
    for composition in doc.timeline.compositions.iter().filter(|composition| !is_deleted.contains(&composition.frame)) {
        let layers: Vec<TimeLayer> =
            composition.layers.iter().filter(|layer| is_deleted.contains(&layer.node)).cloned().collect();
        let is_on_deleted = |marker: &&Marker| marker.layer.is_some_and(|node| is_deleted.contains(&node));
        let markers: Vec<Marker> = composition.markers.iter().filter(is_on_deleted).cloned().collect();
        if !layers.is_empty() || !markers.is_empty() {
            found.push(TrashedLayers { composition: composition.id(), layers, markers });
        }
    }
    found
}

/// Gives restored nodes their time layers back, in compositions that still exist and where the node has no layer
/// yet. A marker whose id was taken meanwhile gets the next free one.
fn restore_layers(doc: &mut Document, trashed: &[TrashedLayers]) {
    for entry in trashed {
        let Some(composition) =
            doc.timeline.compositions.iter_mut().find(|composition| composition.id() == entry.composition)
        else {
            continue;
        };
        for layer in &entry.layers {
            if composition.layer(layer.node).is_none() {
                composition.layers.push(layer.clone());
            }
        }
        for marker in &entry.markers {
            let mut marker = marker.clone();
            if composition.markers.iter().any(|other| other.id == marker.id) {
                marker.id = composition.markers.iter().map(|other| other.id).max().map_or(1, |id| id + 1);
            }
            composition.markers.push(marker);
        }
    }
}

/// Removes `board` and every board inside it from the workspace and returns them, `board` first.
fn take_subtree(ws: &mut Workspace, board: BoardId) -> Vec<Board> {
    let mut stack = vec![board];
    let mut order = Vec::new();
    let mut is_seen = HashSet::new();
    while let Some(next) = stack.pop() {
        if !is_seen.insert(next) {
            continue; // a corrupt file's cycle
        }
        order.push(next);
        stack.extend(ws.children(next));
    }
    order.into_iter().filter_map(|id| ws.boards.remove(&id)).collect()
}

fn push(ws: &mut Workspace, project: BoardId, content: Trashed, stamp: &Stamp) {
    let project_name = match &content {
        Trashed::Project(trashed) => trashed.boards.first().map(|root| root.name.clone()),
        Trashed::Items(_) | Trashed::Composition(_) => ws.board(project).map(|root| root.name.clone()),
    };
    let id = TrashId(ws.alloc_id());
    let entry =
        TrashEntry { id, deleted: stamp.clone(), project, project_name: project_name.unwrap_or_default(), content };
    ws.trash.push(entry);
    keep_within_budget(&mut ws.trash, MAX_TRASH_ITEMS);
}

/// Drops the oldest entries while the trash holds more than `max_items` items. The newest entry always stays.
fn keep_within_budget(trash: &mut Vec<TrashEntry>, max_items: usize) {
    let mut total: usize = trash.iter().map(item_count).sum();
    while trash.len() > 1 && total > max_items {
        total -= item_count(&trash.remove(0));
    }
}

/// Items in an entry, counting the items on its boards.
pub fn item_count(entry: &TrashEntry) -> usize {
    let on_boards = |boards: &[Board]| boards.iter().map(|board| board.doc.items.len()).sum::<usize>();
    match &entry.content {
        Trashed::Items(trashed) => trashed.items.len() + on_boards(&trashed.boards),
        Trashed::Project(trashed) => on_boards(&trashed.boards),
        Trashed::Composition(_) => 1,
    }
}

// ------------------------------------------------------------------ retention

/// Days `entry` stays in the trash: its project's setting, or the trashed project's own for a deleted project.
pub fn retention_days(ws: &Workspace, entry: &TrashEntry) -> u32 {
    let own = match &entry.content {
        Trashed::Project(trashed) => trashed.boards.first().and_then(|root| root.project.as_ref()),
        Trashed::Items(_) | Trashed::Composition(_) => None,
    };
    let live = ws.board(entry.project).and_then(|root| root.project.as_ref());
    live.or(own).and_then(|info| info.trash_retention_days).unwrap_or(DEFAULT_RETENTION_DAYS)
}

/// When `entry` goes for good (ms since the Unix epoch).
pub fn expires_at_ms(ws: &Workspace, entry: &TrashEntry) -> u64 {
    entry.deleted.at_ms.saturating_add(u64::from(retention_days(ws, entry)) * DAY_MS)
}

/// Drops the entries whose retention ran out by `now_ms`. Returns how many went. Called when a project folder is
/// loaded (`project::load`), so it is not an undo step.
pub fn expire(ws: &mut Workspace, now_ms: u64) -> usize {
    let before = ws.trash.len();
    let expired: HashSet<TrashId> =
        ws.trash.iter().filter(|entry| expires_at_ms(ws, entry) <= now_ms).map(|entry| entry.id).collect();
    ws.trash.retain(|entry| !expired.contains(&entry.id));
    before - ws.trash.len()
}

// ------------------------------------------------------------------ restoring

fn restore_entries(ws: &mut Workspace, entries: &[TrashId], stamp: &Stamp) -> Result<Outcome, CommandError> {
    check_entries(ws, entries)?;
    check_restorable(ws, entries)?;
    let mut outcome = Outcome::default();
    let mut item_boards = HashSet::new();
    for id in entries {
        let index = ws.trash.iter().position(|entry| entry.id == *id).expect("checked above");
        let entry = ws.trash.remove(index);
        let restored = match entry.content {
            Trashed::Project(project) => restore_project(ws, project),
            Trashed::Items(items) => restore_items(ws, entry.project, items),
            Trashed::Composition(trashed) => restore_composition(ws, trashed),
        };
        if let Some(board) = restored.board {
            item_boards.insert(board);
            mark_changed(ws, board, stamp);
        }
        outcome.items.extend(restored.items);
        outcome.boards.extend(restored.boards);
    }
    // Item ids are only unique per board, so they mean nothing without their board.
    if item_boards.len() > 1 {
        outcome.items.clear();
    }
    Ok(outcome)
}

/// What one entry put back.
struct Restored {
    /// The board the items landed on, if any.
    board: Option<BoardId>,
    items: Vec<Id>,
    boards: Vec<BoardId>,
}

/// Refuses the whole restore, before anything changes, when an entry is listed twice, would bring back a board that
/// exists, or has neither its board nor its project to land on. Entries earlier in the list count as restored.
fn check_restorable(ws: &Workspace, entries: &[TrashId]) -> Result<(), CommandError> {
    let mut is_listed = HashSet::new();
    let mut restored_boards: HashSet<BoardId> = HashSet::new();
    // Frames that entries earlier in the list put back on their board (a composition can follow its frame).
    let mut restored_frames: HashSet<(BoardId, Id)> = HashSet::new();
    for id in entries {
        if !is_listed.insert(*id) {
            return Err(CommandError(format!("trash entry {id} is listed twice")));
        }
        let entry = ws.trash.iter().find(|entry| entry.id == *id).expect("checked by check_entries");
        let boards = match &entry.content {
            Trashed::Project(project) => &project.boards,
            Trashed::Items(items) => &items.boards,
            Trashed::Composition(trashed) => {
                check_composition_restorable(ws, trashed, &restored_frames)?;
                continue;
            }
        };
        if let Some(taken) =
            boards.iter().find(|board| ws.boards.contains_key(&board.id) || restored_boards.contains(&board.id))
        {
            return Err(CommandError(format!("board {} already exists", taken.id)));
        }
        let exists = |board: BoardId| ws.boards.contains_key(&board) || restored_boards.contains(&board);
        if let Trashed::Items(items) = &entry.content
            && !exists(items.board)
            && !exists(entry.project)
        {
            let name = &entry.project_name;
            return Err(CommandError(format!("project “{name}” is gone; restore it from the trash first")));
        }
        restored_boards.extend(boards.iter().map(|board| board.id));
        if let Trashed::Items(items) = &entry.content
            && ws.boards.contains_key(&items.board)
        {
            restored_frames.extend(items.items.iter().map(|restored| (items.board, restored.item.id)));
        }
    }
    Ok(())
}

/// A composition comes back only onto its frame, with its own id and a name its frame doesn't use.
fn check_composition_restorable(
    ws: &Workspace,
    trashed: &TrashedComposition,
    restored_frames: &HashSet<(BoardId, Id)>,
) -> Result<(), CommandError> {
    let composition = &trashed.composition;
    let (name, frame_name) = (&composition.name, &trashed.frame_name);
    let Some(board) = ws.board(trashed.board) else {
        return Err(CommandError(format!(
            "the board “{}” of composition “{name}” is gone; restore the board first",
            trashed.board_name
        )));
    };
    let doc = &board.doc;
    let is_frame_back = restored_frames.contains(&(trashed.board, composition.frame));
    if doc.item(composition.frame).is_none() && !is_frame_back {
        return Err(CommandError(format!(
            "the frame “{frame_name}” of composition “{name}” is gone; restore the frame first"
        )));
    }
    let id = composition.id();
    let is_id_taken = doc.timeline.compositions.iter().any(|other| other.id() == id)
        || (composition.id.is_some() && doc.item(id).is_some());
    if is_id_taken {
        return Err(CommandError(format!("composition id {id} is used again on this board; it can't come back")));
    }
    let is_name_taken =
        doc.timeline.compositions.iter().any(|other| other.frame == composition.frame && other.name == *name);
    if is_name_taken {
        return Err(CommandError(format!(
            "frame “{frame_name}” already has a composition named “{name}”; rename that one first"
        )));
    }
    Ok(())
}

fn restore_project(ws: &mut Workspace, project: TrashedProject) -> Restored {
    let boards: Vec<BoardId> = project.boards.iter().map(|board| board.id).collect();
    if let Some(root) = boards.first().copied() {
        let index = project.index.min(ws.projects.len());
        ws.projects.insert(index, root);
    }
    insert_boards(ws, project.boards);
    Restored { board: None, items: Vec::new(), boards }
}

/// Puts a composition back in its board's list, at its old place (or the end), with the same id.
fn restore_composition(ws: &mut Workspace, trashed: TrashedComposition) -> Restored {
    let doc = &mut ws.boards.get_mut(&trashed.board).expect("checked by check_restorable").doc;
    insert_compositions(doc, vec![PlacedComposition { index: trashed.index, composition: trashed.composition }]);
    Restored { board: Some(trashed.board), items: Vec::new(), boards: Vec::new() }
}

/// Inserts compositions at their old places, lowest first, skipping any whose id came back some other way. Moves
/// the board's id counter past them.
fn insert_compositions(doc: &mut Document, mut placed: Vec<PlacedComposition>) {
    placed.sort_by_key(|restored| restored.index);
    for PlacedComposition { index, composition } in placed {
        let id = composition.id();
        if doc.timeline.compositions.iter().any(|other| other.id() == id) {
            continue;
        }
        let index = index.min(doc.timeline.compositions.len());
        doc.timeline.compositions.insert(index, composition);
        doc.next_id = doc.next_id.max(id + 1);
    }
}

fn restore_items(ws: &mut Workspace, project: BoardId, trashed: TrashedItems) -> Restored {
    if ws.board(trashed.board).is_some() {
        return if trashed.from_tray { restore_in_tray(ws, trashed) } else { restore_in_place(ws, trashed) };
    }
    restore_elsewhere(ws, trashed, project)
}

/// Puts items deleted from the Unsorted tray back in it with the same ids, at their old places, with the links whose
/// ends are still there (an end can be on the canvas). Ids that came back some other way wait in the tray as copies.
fn restore_in_tray(ws: &mut Workspace, trashed: TrashedItems) -> Restored {
    let board = trashed.board;
    let doc = &mut ws.boards.get_mut(&board).expect("checked by the caller").doc;
    let is_taken = |doc: &Document, id: Id| doc.item(id).is_some() || doc.tray.items.iter().any(|item| item.id == id);
    let items = if trashed.items.iter().any(|restored| is_taken(doc, restored.item.id)) {
        crate::tray::add_clip(doc, &clip_of(&trashed))
    } else {
        insert_in_tray_at_old_places(doc, &trashed)
    };
    Restored { board: Some(board), items, boards: Vec::new() }
}

fn insert_in_tray_at_old_places(doc: &mut Document, trashed: &TrashedItems) -> Vec<Id> {
    let mut by_index: Vec<&TrashedItem> = trashed.items.iter().collect();
    by_index.sort_by_key(|restored| restored.index);
    let mut ids = Vec::with_capacity(by_index.len());
    for restored in by_index {
        let index = restored.index.min(doc.tray.items.len());
        doc.tray.items.insert(index, restored.item.clone());
        ids.push(restored.item.id);
    }
    let in_tray: HashSet<Id> = doc.tray.items.iter().map(|item| item.id).collect();
    let existing: HashSet<Id> = in_tray.iter().copied().chain(doc.items.iter().map(|item| item.id)).collect();
    let is_restored: HashSet<Id> = ids.iter().copied().collect();
    for item in doc.tray.items.iter_mut().filter(|item| is_restored.contains(&item.id)) {
        // A wall or an item that was deleted on its own stays gone: its cards and drawings stop following it.
        item.parent = item.parent.filter(|wall| in_tray.contains(wall));
        if let ItemKind::Drawing(drawing) = &mut item.kind {
            drawing.attached_to = drawing.attached_to.filter(|target| existing.contains(target));
        }
    }
    let is_end_there = |end: &crate::link::Endpoint| end.item_id().is_none_or(|id| existing.contains(&id));
    for link in trashed.links.iter().filter(|link| is_end_there(&link.from) && is_end_there(&link.to)) {
        let mut link = link.clone();
        if doc.tray.links.iter().chain(&doc.links).any(|other| other.id == link.id) {
            link.id = doc.alloc_id();
        }
        doc.tray.links.push(link);
    }
    let max_id = ids.iter().chain(doc.tray.links.iter().map(|link| &link.id)).copied().max().unwrap_or(0);
    doc.next_id = doc.next_id.max(max_id + 1);
    ids
}

/// Puts the items back on their board with the same ids, at their place in the draw order and in their walls.
fn restore_in_place(ws: &mut Workspace, trashed: TrashedItems) -> Restored {
    let board = trashed.board;
    let boards: Vec<BoardId> = trashed.boards.iter().map(|restored| restored.id).collect();
    let doc = &mut ws.boards.get_mut(&board).expect("checked by the caller").doc;
    let is_taken = trashed.items.iter().any(|restored| doc.item(restored.item.id).is_some());
    let items = if is_taken {
        // An id came back some other way (an older file): paste copies in place instead.
        paste(doc, &clip_of(&trashed), crate::math::V2::ZERO)
    } else {
        insert_at_old_places(doc, &trashed)
    };
    insert_boards(ws, trashed.boards);
    Restored { board: Some(board), items, boards }
}

fn insert_at_old_places(doc: &mut Document, trashed: &TrashedItems) -> Vec<Id> {
    let restored_walls: HashSet<Id> = trashed.items.iter().map(|restored| restored.item.id).collect();
    let is_wall_here = |doc: &Document, wall: Id| restored_walls.contains(&wall) || wall::is_wall(doc, wall);
    let mut by_index: Vec<&TrashedItem> = trashed.items.iter().collect();
    by_index.sort_by_key(|restored| restored.index);
    let mut ids = Vec::with_capacity(by_index.len());
    for restored in by_index {
        let mut item = restored.item.clone();
        item.parent = item.parent.filter(|wall| is_wall_here(doc, *wall));
        ids.push(item.id);
        let index = restored.index.min(doc.items.len());
        doc.items.insert(index, item);
    }
    detach_missing_drawings(doc, &ids);
    let existing: HashSet<Id> = doc.items.iter().map(|item| item.id).collect();
    let ends_exist =
        |link: &Link| [link.from, link.to].iter().all(|end| end.item_id().is_none_or(|id| existing.contains(&id)));
    for link in trashed.links.iter().filter(|link| ends_exist(link)) {
        let mut link = link.clone();
        if doc.links.iter().any(|other| other.id == link.id) {
            link.id = doc.alloc_id();
        }
        doc.links.push(link);
    }
    doc.timeline.tracks.extend(trashed.tracks.iter().cloned());
    insert_compositions(doc, trashed.compositions.clone());
    restore_layers(doc, &trashed.layers);
    let max_id = ids.iter().chain(doc.links.iter().map(|link| &link.id)).copied().max().unwrap_or(0);
    doc.next_id = doc.next_id.max(max_id + 1);
    wall::layout(doc);
    ids
}

/// Puts the items in the project's root board's Unsorted tray (their board is gone, DR11.4.4), with new ids. Board
/// cards, which never go to a tray, land at a free spot of the root board.
// ponytail: deleted frames' compositions don't follow them into the tray (their ids change there); remap them
// through `Clip::paste`'s new ids if restoring frames off a deleted board ever matters.
fn restore_elsewhere(ws: &mut Workspace, trashed: TrashedItems, root: BoardId) -> Restored {
    let doc = &mut ws.boards.get_mut(&root).expect("checked by the caller").doc;
    let clip = clip_of(&trashed);
    let items = crate::tray::add_clip(doc, &clip);
    wall::layout(doc);
    let boards: Vec<BoardId> = trashed.boards.iter().map(|restored| restored.id).collect();
    let mut moved = trashed.boards;
    for board in moved.iter_mut().filter(|board| board.parent == Some(trashed.board)) {
        board.parent = Some(root);
    }
    insert_boards(ws, moved);
    Restored { board: Some(root), items, boards }
}

fn clip_of(trashed: &TrashedItems) -> Clip {
    let ids: HashSet<Id> = trashed.items.iter().map(|restored| restored.item.id).collect();
    let ends_in_clip =
        |link: &&Link| [link.from, link.to].iter().all(|end| end.item_id().is_none_or(|id| ids.contains(&id)));
    let mut by_index: Vec<&TrashedItem> = trashed.items.iter().collect();
    by_index.sort_by_key(|restored| restored.index);
    Clip {
        items: by_index.into_iter().map(|restored| restored.item.clone()).collect(),
        links: trashed.links.iter().filter(ends_in_clip).cloned().collect(),
        tracks: trashed.tracks.clone(),
    }
}

fn paste(doc: &mut Document, clip: &Clip, offset: crate::math::V2) -> Vec<Id> {
    let (items, _links) = clip.paste(doc, offset, OutsideWall::Leave);
    wall::layout(doc);
    items
}

/// A restored drawing whose item is gone stops following it.
fn detach_missing_drawings(doc: &mut Document, restored: &[Id]) {
    let existing: HashSet<Id> = doc.items.iter().map(|item| item.id).collect();
    let is_restored: HashSet<Id> = restored.iter().copied().collect();
    for item in doc.items.iter_mut().filter(|item| is_restored.contains(&item.id)) {
        if let ItemKind::Drawing(drawing) = &mut item.kind {
            drawing.attached_to = drawing.attached_to.filter(|target| existing.contains(target));
        }
    }
}

fn insert_boards(ws: &mut Workspace, boards: Vec<Board>) {
    for board in boards {
        ws.next_id = ws.next_id.max(board.id + 1);
        ws.boards.insert(board.id, board);
    }
}

fn mark_changed(ws: &mut Workspace, board: BoardId, stamp: &Stamp) {
    let project = ws.project_of(board);
    for changed in [board, project] {
        if let Some(changed) = ws.board_mut(changed) {
            changed.changed = Some(stamp.clone());
        }
    }
}

// ------------------------------------------------------------------ reading

/// Arguments of `trash_list`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TrashListArgs {
    /// Only this project's entries (a deleted project counts as its own). Default: every project.
    #[serde(default)]
    pub project: Option<BoardId>,
    /// Only what this group deleted (the trash window's tabs). Default: everything.
    #[serde(default)]
    pub deleted_by: Option<DeletedBy>,
}

/// What kind of thing a trash entry holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TrashKind {
    /// Cards deleted from a board.
    Items,
    /// A board deleted with everything inside it (through its card or the project tree).
    Board,
    Project,
    /// A Motion composition (MO1.5).
    Composition,
}

/// Where a restore puts an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RestoreTarget {
    /// The board it was on (or the sidebar, for a project).
    OriginalPlace,
    /// Its board is gone: the project's root board's Unsorted tray (board cards land on its canvas).
    ProjectRoot,
    /// Its project is gone too: restore the project first.
    NeedsProject,
    /// A composition whose Design frame is gone: restore the frame (or its board) first.
    NeedsFrame,
}

/// One row of the trash window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TrashRow {
    pub entry: TrashId,
    pub deleted: Stamp,
    pub kind: TrashKind,
    /// "Board “Refs”", "Note “Buy candles”", "4 cards".
    pub label: String,
    pub project: BoardId,
    pub project_name: String,
    /// The board the items were on (`None` for a project).
    pub board: Option<BoardId>,
    pub board_name: String,
    pub restores_to: RestoreTarget,
    /// The items were deleted from the board's Unsorted tray (`tray_delete`), so a restore puts them back in it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub from_tray: bool,
    /// Items in the entry, counting the items on its boards.
    pub item_count: usize,
    /// When it goes for good (ms since the Unix epoch).
    pub expires_at_ms: u64,
}

/// The trash, newest first.
pub fn list(ws: &Workspace, args: &TrashListArgs) -> Vec<TrashRow> {
    let rows = ws.trash.iter().rev().filter(|entry| is_in(entry, args.project, args.deleted_by));
    rows.map(|entry| row(ws, entry)).collect()
}

fn row(ws: &Workspace, entry: &TrashEntry) -> TrashRow {
    let (kind, label, board, board_name) = match &entry.content {
        Trashed::Project(project) => {
            let name = project.boards.first().map(|root| root.name.as_str()).unwrap_or("");
            (TrashKind::Project, format!("Project “{name}”"), None, String::new())
        }
        Trashed::Items(items) => {
            let (kind, label) = items_label(items);
            (kind, label, Some(items.board), items.board_name.clone())
        }
        Trashed::Composition(trashed) => {
            let label = format!("Composition “{}” of “{}”", trashed.composition.name, trashed.frame_name);
            (TrashKind::Composition, label, Some(trashed.board), trashed.board_name.clone())
        }
    };
    let is_frame_gone = |trashed: &TrashedComposition| {
        ws.board(trashed.board).is_none_or(|board| board.doc.item(trashed.composition.frame).is_none())
    };
    let restores_to = match (&entry.content, board) {
        (Trashed::Composition(trashed), _) if is_frame_gone(trashed) => RestoreTarget::NeedsFrame,
        (_, None) => RestoreTarget::OriginalPlace,
        (_, Some(board)) if ws.board(board).is_some() => RestoreTarget::OriginalPlace,
        (_, Some(_)) if ws.board(entry.project).is_some() => RestoreTarget::ProjectRoot,
        (_, Some(_)) => RestoreTarget::NeedsProject,
    };
    TrashRow {
        entry: entry.id,
        deleted: entry.deleted.clone(),
        kind,
        label,
        project: entry.project,
        project_name: entry.project_name.clone(),
        board,
        board_name,
        restores_to,
        from_tray: matches!(&entry.content, Trashed::Items(items) if items.from_tray),
        item_count: item_count(entry),
        expires_at_ms: expires_at_ms(ws, entry),
    }
}

/// The entry's kind and label: a single board card names its board, a single item its kind and words, more items
/// their count. Cards that came along with a deleted wall don't count as separate things.
fn items_label(trashed: &TrashedItems) -> (TrashKind, String) {
    let ids: HashSet<Id> = trashed.items.iter().map(|restored| restored.item.id).collect();
    let followed = |item: &Item| item.parent.is_some_and(|wall| ids.contains(&wall)) || is_stuck_drawing(item, &ids);
    let leaders: Vec<&Item> =
        trashed.items.iter().map(|restored| &restored.item).filter(|item| !followed(item)).collect();
    match leaders.as_slice() {
        [] if !trashed.boards.is_empty() => (TrashKind::Board, format!("Board “{}”", trashed.boards[0].name)),
        [] => (TrashKind::Items, "Nothing".to_owned()),
        [only] => match only.kind {
            ItemKind::BoardRef { board } => {
                let name =
                    trashed.boards.iter().find(|restored| restored.id == board).map_or(only.name.as_str(), |b| &b.name);
                (TrashKind::Board, format!("Board “{name}”"))
            }
            _ => (TrashKind::Items, item_label(only)),
        },
        many => (TrashKind::Items, format!("{} cards", many.len())),
    }
}

fn is_stuck_drawing(item: &Item, ids: &HashSet<Id>) -> bool {
    matches!(&item.kind, ItemKind::Drawing(drawing) if drawing.attached_to.is_some_and(|target| ids.contains(&target)))
}

/// "Note “Buy candles”", or just the kind when the item has no words.
pub(crate) fn item_label(item: &Item) -> String {
    let kind = item.kind.label();
    let words = crate::items::clip::item_plain_text(item).unwrap_or_else(|| item.name.clone());
    let first_line = words.lines().find(|line| !line.trim().is_empty()).unwrap_or("").trim();
    if first_line.is_empty() {
        return kind.to_owned();
    }
    let mut preview: String = first_line.chars().take(PREVIEW_CHARS).collect();
    if first_line.chars().count() > PREVIEW_CHARS {
        preview.push('…');
    }
    format!("{kind} “{preview}”")
}

#[cfg(test)]
mod tests;
