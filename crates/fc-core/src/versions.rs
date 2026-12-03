//! Version history (DR11.3): named and automatic snapshots of the project folder, kept in `<root>/.history/`.
//!
//! ```text
//! <root>/.history/
//!   index.json         every version's VersionInfo, oldest first
//!   <id>.json          the whole workspace as it was (compact JSON)
//! ```
//!
//! - A version holds the whole workspace, or one board (`VersionInfo::board`; `board_snapshot`): a workspace with just
//!   that board's canvas and settings, so a board's history stays small and `restore_board` puts only it back.
//! - The user names a version ("Save version"), and the app takes automatic ones: at most every
//!   [`AUTO_EVERY_MS`] while the user edits, before an agent's big turn ([`wants_snapshot_before_turn`]) and before
//!   a restore. Automatic versions are pruned to [`MAX_AUTO_VERSIONS`] and [`MAX_AUTO_BYTES`]; named ones stay until
//!   the user deletes them.
//! - [`compare`] lists what differs between a version and now; [`restore_project`] and [`restore_item`] put a whole
//!   project or one item back. They change the workspace directly, so callers run them through
//!   `Journal::apply_change`, and they undo like any other step.
//!
//! The file functions do blocking I/O: the app calls them from a worker thread.
// ponytail: restoring isn't a `Command` because the snapshot lives on disk, not in the workspace; it has MCP tools
// (`version_restore`) like `history_undo`, which isn't a command either.

use crate::author::{Author, Stamp};
use crate::command::{Command, CommandError};
use crate::history::{self, UnitValue};
use crate::ids::VersionId;
use crate::journal::Journal;
use crate::model::{Id, ItemKind};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const HISTORY_DIR: &str = ".history";
const INDEX_FILE: &str = "index.json";
/// An automatic version is taken at most this often while the user edits (one hour).
pub const AUTO_EVERY_MS: u64 = 60 * 60 * 1_000;
/// Automatic versions kept at most: two days of hourly versions while editing.
pub const MAX_AUTO_VERSIONS: usize = 48;
/// Bytes of automatic versions kept at most. A heavy project (1 000 cards) is ~1–2 MB of JSON, so this holds the
/// 48 versions with room; a project past ~4 MB keeps fewer.
pub const MAX_AUTO_BYTES: u64 = 200 * 1024 * 1024;
/// An agent turn this long is big: a version of the project as it was before the turn is taken.
pub const BIG_TURN_OPERATIONS: usize = 20;

/// Why a version was taken.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VersionReason {
    /// The user saved it with a name.
    Named,
    /// Taken while editing, at most hourly.
    Hourly,
    /// The project as it was before an agent's big turn (many changes, or a delete).
    BeforeAgentTurn { client: String },
    /// The project as it was before a version was restored.
    BeforeRestore,
}

impl VersionReason {
    pub fn is_automatic(&self) -> bool {
        !matches!(self, VersionReason::Named)
    }
}

/// One saved version, as the history window and `version_list` show it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VersionInfo {
    pub id: VersionId,
    /// The user's name for it; empty for automatic versions.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub reason: VersionReason,
    /// Who took it and when.
    pub saved: Stamp,
    /// Size of its file.
    pub bytes: u64,
    /// Projects it holds and how many items, to tell versions apart. A board's version lists the board's name.
    pub project_names: Vec<String>,
    pub item_count: usize,
    /// The board it holds, for a version of one board (DR11.3); None for a version of the whole workspace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<BoardId>,
}

impl VersionInfo {
    /// "Before the restore", "Before kiro's turn", "Hourly", or the user's name.
    pub fn title(&self) -> String {
        match &self.reason {
            VersionReason::Named => self.name.clone(),
            VersionReason::Hourly => "Automatic".to_owned(),
            VersionReason::BeforeAgentTurn { client } => format!("Before {client}'s turn"),
            VersionReason::BeforeRestore => "Before a restore".to_owned(),
        }
    }
}

pub fn history_dir(root: &Path) -> PathBuf {
    root.join(HISTORY_DIR)
}

fn version_path(root: &Path, id: VersionId) -> PathBuf {
    history_dir(root).join(format!("{id}.json"))
}

/// Saves `ws` as a new version and prunes old automatic ones. `name` is used for named versions.
pub fn save(
    root: &Path,
    ws: &Workspace,
    name: &str,
    reason: VersionReason,
    stamp: &Stamp,
) -> Result<VersionInfo, String> {
    write_version(root, ws, None, name, reason, stamp)
}

/// Saves `ws` as a version: the whole workspace, or `board` alone (`save_board` of its snapshot). A board that doesn't
/// exist is an error.
pub fn save_scoped(
    root: &Path,
    ws: &Workspace,
    board: Option<BoardId>,
    name: &str,
    reason: VersionReason,
    stamp: &Stamp,
) -> Result<VersionInfo, String> {
    let Some(board) = board else { return save(root, ws, name, reason, stamp) };
    let snapshot = board_snapshot(ws, board).ok_or_else(|| format!("board {board} does not exist"))?;
    save_board(root, &snapshot, board, name, reason, stamp)
}

/// Saves one board as a new version (DR11.3): `snapshot` is [`board_snapshot`] of `board`. Pruning and naming work as
/// for [`save`].
pub fn save_board(
    root: &Path,
    snapshot: &Workspace,
    board: BoardId,
    name: &str,
    reason: VersionReason,
    stamp: &Stamp,
) -> Result<VersionInfo, String> {
    write_version(root, snapshot, Some(board), name, reason, stamp)
}

/// A workspace holding only `board`: its canvas, settings and name, and the people list. `None` if the board doesn't
/// exist. It is what a version of one board stores, so it weighs the board and nothing else.
pub fn board_snapshot(ws: &Workspace, board: BoardId) -> Option<Workspace> {
    let found = ws.board(board)?;
    let mut snapshot = Workspace { next_id: ws.next_id, people: ws.people.clone(), ..Workspace::default() };
    if found.parent.is_none() {
        snapshot.projects.push(board);
    }
    snapshot.boards.insert(board, found.clone());
    Some(snapshot)
}

fn write_version(
    root: &Path,
    ws: &Workspace,
    board: Option<BoardId>,
    name: &str,
    reason: VersionReason,
    stamp: &Stamp,
) -> Result<VersionInfo, String> {
    if reason == VersionReason::Named && name.trim().is_empty() {
        return Err("a named version needs a name".into());
    }
    let dir = history_dir(root);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut index = read_index(root)?;
    let mut id = VersionId(stamp.at_ms);
    while index.iter().any(|version| version.id == id) {
        id = VersionId(id.0 + 1);
    }
    let json = serde_json::to_string(ws).expect("workspace is always serializable");
    write_atomically(&version_path(root, id), json.as_bytes())?;
    // A project's version lists the projects in sidebar order; a board's version lists the board.
    let held: Vec<BoardId> = match board {
        Some(board) => vec![board],
        None => ws.projects.clone(),
    };
    let info = VersionInfo {
        id,
        name: name.trim().to_owned(),
        reason,
        saved: stamp.clone(),
        bytes: u64::try_from(json.len()).unwrap_or(u64::MAX),
        project_names: held.iter().filter_map(|id| ws.board(*id)).map(|held| held.name.clone()).collect(),
        item_count: ws.boards.values().map(|board| board.doc.items.len()).sum(),
        board,
    };
    index.push(info.clone());
    let pruned = prune(&mut index, MAX_AUTO_VERSIONS, MAX_AUTO_BYTES);
    write_index(root, &index)?;
    for gone in pruned {
        remove_quietly(&version_path(root, gone));
    }
    Ok(info)
}
/// Every version, newest first. No history folder = no versions.
pub fn list(root: &Path) -> Result<Vec<VersionInfo>, String> {
    let mut index = read_index(root)?;
    index.reverse();
    Ok(index)
}

/// The versions of one board, newest first (DR11.3): the ones saved for that board alone.
pub fn list_board(root: &Path, board: BoardId) -> Result<Vec<VersionInfo>, String> {
    let mut found = list(root)?;
    found.retain(|version| version.board == Some(board));
    Ok(found)
}

/// The workspace saved in a version.
pub fn load(root: &Path, id: VersionId) -> Result<Workspace, String> {
    let path = version_path(root, id);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(format!("version {id} does not exist")),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    Workspace::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Deletes a version for good.
pub fn delete(root: &Path, id: VersionId) -> Result<(), String> {
    let mut index = read_index(root)?;
    let before = index.len();
    index.retain(|version| version.id != id);
    if index.len() == before {
        return Err(format!("version {id} does not exist"));
    }
    write_index(root, &index)?;
    remove_quietly(&version_path(root, id));
    Ok(())
}

/// Renames a version; naming an automatic version keeps it from being pruned.
pub fn rename(root: &Path, id: VersionId, name: &str) -> Result<VersionInfo, String> {
    if name.trim().is_empty() {
        return Err("a version's name can't be empty".into());
    }
    let mut index = read_index(root)?;
    let Some(version) = index.iter_mut().find(|version| version.id == id) else {
        return Err(format!("version {id} does not exist"));
    };
    version.name = name.trim().to_owned();
    version.reason = VersionReason::Named;
    let renamed = version.clone();
    write_index(root, &index)?;
    Ok(renamed)
}

/// When the newest automatic version was taken, if any.
pub fn last_automatic_ms(versions: &[VersionInfo]) -> Option<u64> {
    versions.iter().filter(|version| version.reason.is_automatic()).map(|version| version.saved.at_ms).max()
}

/// Drops the oldest automatic versions past `max_count` or `max_bytes`. Returns the dropped ids. Named versions
/// always stay.
fn prune(index: &mut Vec<VersionInfo>, max_count: usize, max_bytes: u64) -> Vec<VersionId> {
    let mut dropped = Vec::new();
    loop {
        let automatic: Vec<&VersionInfo> = index.iter().filter(|version| version.reason.is_automatic()).collect();
        let bytes: u64 = automatic.iter().map(|version| version.bytes).sum();
        let is_over = automatic.len() > max_count || (bytes > max_bytes && automatic.len() > 1);
        let Some(oldest) = automatic.iter().min_by_key(|version| version.saved.at_ms).map(|version| version.id) else {
            break;
        };
        if !is_over {
            break;
        }
        index.retain(|version| version.id != oldest);
        dropped.push(oldest);
    }
    dropped
}

fn read_index(root: &Path) -> Result<Vec<VersionInfo>, String> {
    let path = history_dir(root).join(INDEX_FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn write_index(root: &Path, index: &[VersionInfo]) -> Result<(), String> {
    let json = serde_json::to_string_pretty(index).expect("version infos are always serializable");
    write_atomically(&history_dir(root).join(INDEX_FILE), json.as_bytes())
}

fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("json.tmp");
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        remove_quietly(&tmp);
        format!("{}: {e}", path.display())
    })
}

fn remove_quietly(path: &Path) {
    // A leftover file only takes disk space; the index no longer lists it.
    if let Err(e) = std::fs::remove_file(path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("frankencanvas: could not remove {}: {e}", path.display());
    }
}

// ------------------------------------------------------------------ automatic versions

/// The agent whose open turn is big enough for a version of the project as it was before it: at least
/// [`BIG_TURN_OPERATIONS`] operations, or a delete. `None` for the user's gestures and small turns.
pub fn wants_snapshot_before_turn(journal: &Journal) -> Option<String> {
    let open = journal.open_transaction()?;
    let mut operations = journal.operations().rev().take_while(|operation| operation.transaction == open).peekable();
    let Author::Agent { client } = operations.peek().map(|operation| operation.stamp.by.clone())? else {
        return None;
    };
    let is_delete = |command: &Command| matches!(command, Command::ItemsDelete(_) | Command::BoardDelete(_));
    let mut count = 0;
    let mut has_delete = false;
    for operation in operations {
        count += 1;
        has_delete |= is_delete(&operation.command);
    }
    if count >= BIG_TURN_OPERATIONS || has_delete { Some(client) } else { None }
}

// ------------------------------------------------------------------ compare

/// What differs between a version and now, as the history window lists it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VersionDiff {
    /// Boards that exist now but not in the version.
    pub boards_added: Vec<BoardRow>,
    /// Boards the version has and now are gone.
    pub boards_removed: Vec<BoardRow>,
    /// Boards whose name or settings differ.
    pub boards_changed: Vec<BoardRow>,
    pub items_added: Vec<ItemRow>,
    /// Items the version has and now are gone: `version_restore` with `item` brings one back.
    pub items_removed: Vec<ItemRow>,
    pub items_changed: Vec<ItemRow>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardRow {
    pub board: BoardId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemRow {
    pub board: BoardId,
    pub board_name: String,
    pub item: Id,
    /// "Note “Buy candles”".
    pub label: String,
}

impl VersionDiff {
    pub fn is_empty(&self) -> bool {
        self.boards_added.is_empty()
            && self.boards_removed.is_empty()
            && self.boards_changed.is_empty()
            && self.items_added.is_empty()
            && self.items_removed.is_empty()
            && self.items_changed.is_empty()
    }
}

/// What changed from `version` to `now`, in `project` only (a top-level board in either) or everywhere.
pub fn compare(version: &Workspace, now: &Workspace, project: Option<BoardId>) -> VersionDiff {
    let in_project = |board: BoardId| match project {
        None => true,
        Some(project) => is_in_project(version, board, project) || is_in_project(now, board, project),
    };
    compare_where(version, now, &in_project)
}

/// What changed from a version of one board (or any version holding it) to now, on that board only (DR11.3).
pub fn compare_board(version: &Workspace, now: &Workspace, board: BoardId) -> VersionDiff {
    compare_where(version, now, &|candidate| candidate == board)
}

fn compare_where(version: &Workspace, now: &Workspace, in_scope: &dyn Fn(BoardId) -> bool) -> VersionDiff {
    let in_project = in_scope;
    let changes = history::diff(version, now);
    let mut result = VersionDiff::default();
    let name_in = |ws: &Workspace, board: BoardId| ws.board(board).map(|found| found.name.clone());
    for change in &changes.units {
        match (&change.unit, &change.before, &change.after) {
            (history::Unit::Board(board), before, after) if in_project(*board) => {
                let name = name_in(now, *board).or_else(|| name_in(version, *board)).unwrap_or_default();
                let row = BoardRow { board: *board, name };
                match (before, after) {
                    (None, Some(_)) => result.boards_added.push(row),
                    (Some(_), None) => result.boards_removed.push(row),
                    _ => result.boards_changed.push(row),
                }
            }
            (history::Unit::Item { board, item }, before, after) if in_project(*board) => {
                let Some(UnitValue::Item(shown)) = after.as_ref().or(before.as_ref()) else { continue };
                let board_name = name_in(now, *board).or_else(|| name_in(version, *board)).unwrap_or_default();
                let row = ItemRow { board: *board, board_name, item: *item, label: crate::trash::item_label(shown) };
                match (before, after) {
                    (None, Some(_)) => result.items_added.push(row),
                    (Some(_), None) => result.items_removed.push(row),
                    _ => result.items_changed.push(row),
                }
            }
            _ => {}
        }
    }
    result
}

fn is_in_project(ws: &Workspace, board: BoardId, project: BoardId) -> bool {
    ws.board(board).is_some() && ws.project_of(board) == project
}

// ------------------------------------------------------------------ restore

/// Whether a board of `boards` in `version` has a card for a board the version doesn't hold: the version was taken of
/// one board only, not of the whole project.
pub(crate) fn refers_to_missing_board(version: &Workspace, boards: &[BoardId]) -> bool {
    boards.iter().filter_map(|id| version.board(*id)).any(|held| {
        let refers_to_missing = |item: &crate::model::Item| {
            matches!(&item.kind, ItemKind::BoardRef { board } if version.board(*board).is_none())
        };
        held.doc.items.iter().any(refers_to_missing)
    })
}

/// Puts a whole project back as it was in `version`: every board inside it now is replaced by the version's
/// boards, and a project that was deleted since comes back at its place in the sidebar. People the version
/// mentions are added back to the people list. Returns the restored boards.
pub fn restore_project(
    ws: &mut Workspace,
    version: &Workspace,
    project: BoardId,
) -> Result<Vec<BoardId>, CommandError> {
    let is_project = version.board(project).is_some_and(|root| root.parent.is_none());
    if !is_project {
        return Err(CommandError(format!("board {project} isn't a project in that version")));
    }
    let restored = subtree(version, project);
    if refers_to_missing_board(version, &restored) {
        return Err(CommandError("that version holds one board only; restore the board instead".into()));
    }
    let mut doomed: HashSet<BoardId> =
        if ws.board(project).is_some() { subtree(ws, project).into_iter().collect() } else { HashSet::new() };
    // Boards of this project that were moved to another project since come back here.
    doomed.extend(restored.iter().copied().filter(|board| ws.boards.contains_key(board)));
    for board in &doomed {
        remove_card_on_parent(ws, *board, &doomed);
    }
    ws.boards.retain(|id, _| !doomed.contains(id));
    for board in &restored {
        if let Some(found) = version.board(*board) {
            ws.boards.insert(*board, found.clone());
        }
        if let Some(inserted) = ws.board_mut(*board) {
            crate::kinds::comment::follow_anchors(&mut inserted.doc);
        }
    }
    if !ws.projects.contains(&project) {
        let index = version.projects.iter().position(|id| *id == project).unwrap_or(ws.projects.len());
        ws.projects.insert(index.min(ws.projects.len()), project);
    }
    ws.next_id = ws.next_id.max(version.next_id);
    for person in &version.people {
        if !ws.people.iter().any(|known| known.id == person.id) {
            ws.people.push(person.clone());
        }
    }
    Ok(restored)
}

/// Puts one board back as it was in `version` (DR11.3): its canvas and settings are replaced by the version's, and
/// the board keeps its name, place in the tree and kind. Cards of boards that were deleted since go; cards of boards
/// inside it that the version didn't have stay, so no board is left without its card. New items take ids after the
/// ones in use now.
pub fn restore_board(ws: &mut Workspace, version: &Workspace, board: BoardId) -> Result<(), CommandError> {
    let Some(source) = version.board(board) else {
        return Err(CommandError(format!("board {board} isn't in that version")));
    };
    if ws.board(board).is_none() {
        return Err(CommandError(format!("board {board} is gone now; restore its project first")));
    }
    let exists: HashSet<BoardId> = ws.boards.keys().copied().collect();
    let mut doc = source.doc.clone();
    doc.items.retain(|item| match &item.kind {
        ItemKind::BoardRef { board } => exists.contains(board),
        _ => true,
    });
    let Some(current) = ws.board_mut(board) else {
        return Err(CommandError(format!("board {board} is gone now; restore its project first")));
    };
    let has_card = |doc: &crate::model::Document, child: BoardId| {
        doc.items.iter().any(|item| item.kind == (ItemKind::BoardRef { board: child }))
    };
    let kept_cards: Vec<_> = current
        .doc
        .items
        .iter()
        .filter(|item| matches!(&item.kind, ItemKind::BoardRef { board: child } if !has_card(&doc, *child)))
        .cloned()
        .collect();
    doc.items.extend(kept_cards);
    doc.next_id = doc.next_id.max(current.doc.next_id);
    current.doc = doc;
    current.settings = source.settings.clone();
    crate::wall::layout(&mut current.doc);
    crate::kinds::comment::follow_anchors(&mut current.doc);
    ws.next_id = ws.next_id.max(version.next_id);
    Ok(())
}

/// Puts one item back as it was in `version`, on the same board, with the same id: replaced if it exists, added at
/// its old place in the draw order if it was deleted. Links of the version between it and items that exist come
/// back too. Board cards are restored with their project instead.
pub fn restore_item(ws: &mut Workspace, version: &Workspace, board: BoardId, item: Id) -> Result<(), CommandError> {
    let Some(source_doc) = version.board(board).map(|found| &found.doc) else {
        return Err(CommandError(format!("board {board} isn't in that version")));
    };
    let Some(index) = source_doc.items.iter().position(|found| found.id == item) else {
        return Err(CommandError(format!("item {item} isn't on board {board} in that version")));
    };
    let mut restored = source_doc.items[index].clone();
    if matches!(restored.kind, ItemKind::BoardRef { .. }) {
        return Err(CommandError("a board card comes back with its project (restore the project)".into()));
    }
    let Some(doc) = ws.board_mut(board).map(|found| &mut found.doc) else {
        return Err(CommandError(format!("board {board} is gone now; restore its project first")));
    };
    restored.parent = restored.parent.filter(|wall| crate::wall::is_wall(doc, *wall));
    match doc.items.iter().position(|found| found.id == item) {
        Some(current) => doc.items[current] = restored,
        None => doc.items.insert(index.min(doc.items.len()), restored),
    }
    let existing: HashSet<Id> = doc.items.iter().map(|found| found.id).collect();
    let ends_exist = |link: &&crate::link::Link| {
        link.touches(item)
            && [link.from, link.to].iter().all(|end| end.item_id().is_none_or(|id| existing.contains(&id)))
    };
    let known_links: HashSet<Id> = doc.links.iter().map(|link| link.id).collect();
    for link in source_doc.links.iter().filter(ends_exist).filter(|link| !known_links.contains(&link.id)) {
        doc.links.push(link.clone());
    }
    let max_id = doc.items.iter().map(|found| found.id).chain(doc.links.iter().map(|link| link.id)).max().unwrap_or(0);
    doc.next_id = doc.next_id.max(max_id + 1);
    crate::wall::layout(doc);
    // The item may sit elsewhere than the threads about it (or the thread than its item) now.
    crate::kinds::comment::follow_anchors(doc);
    Ok(())
}

/// `board` and every board inside it, through their cards.
fn subtree(ws: &Workspace, board: BoardId) -> Vec<BoardId> {
    let mut stack = vec![board];
    let mut order = Vec::new();
    let mut is_seen = HashSet::new();
    while let Some(next) = stack.pop() {
        if is_seen.insert(next) {
            order.push(next);
            stack.extend(ws.children(next));
        }
    }
    order
}

/// Removes the card of `board` from its parent, unless the parent goes too.
fn remove_card_on_parent(ws: &mut Workspace, board: BoardId, doomed: &HashSet<BoardId>) {
    let Some(parent) = ws.board(board).and_then(|found| found.parent).filter(|parent| !doomed.contains(parent)) else {
        return;
    };
    if let Some(found) = ws.board_mut(parent) {
        let cards: Vec<Id> = found
            .doc
            .items
            .iter()
            .filter(|item| item.kind == (ItemKind::BoardRef { board }))
            .map(|item| item.id)
            .collect();
        found.doc.remove(&cards);
    }
}

// ------------------------------------------------------------------ MCP arguments

/// Saves the project folder as a named version (History window, "Save version"), or just one board with `board`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VersionSave {
    pub name: String,
    /// Save only this board (its canvas and settings, not the boards inside it), so its history stays small and
    /// `version_restore` can put just it back. Leave out to save the whole project folder.
    #[serde(default)]
    pub board: Option<BoardId>,
}

/// Lists versions (History window, Versions tab). Without `board`, the versions of the whole project folder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VersionList {
    /// Only the versions saved for this board (`version_save` with `board`).
    #[serde(default)]
    pub board: Option<BoardId>,
}

/// Compares a version with the workspace now (History window, selecting a version): boards and items added,
/// removed and changed since.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VersionCompare {
    pub version: VersionId,
    /// Only this project. Default: every project.
    #[serde(default)]
    pub project: Option<BoardId>,
    /// Only this board (a version of one board compares only its board). Wins over `project`.
    #[serde(default)]
    pub board: Option<BoardId>,
}

/// Restores a version (History window, "Restore project", "Restore board" or an item's "Restore"): a whole `project`,
/// one `board`, or just the `item` on `board`. The workspace before the restore is saved as an automatic version
/// first, and the restore undoes like any change. With `duplicate_as` nothing is replaced: the version's project or
/// board comes in as a new one (History window, a version's "Duplicate as a new board").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VersionRestore {
    pub version: VersionId,
    /// The project to restore (a top-level board of the version). Leave it out to restore one item.
    #[serde(default)]
    pub project: Option<BoardId>,
    /// The board to restore, or the board of the item to restore. Without `item`, the board's whole canvas and
    /// settings come back from the version (a version of that board, or any version holding it).
    #[serde(default)]
    pub board: Option<BoardId>,
    /// The item to restore, from `version_compare`.
    #[serde(default)]
    pub item: Option<Id>,
    /// Put the version's `project` or `board` in as a new project or board with this name, next to the current one,
    /// and leave everything as it is now. An empty name takes "<name> (earlier version)". Not for a single `item`.
    #[serde(default)]
    pub duplicate_as: Option<String>,
}

/// Duplicates a version as a new project or board (`version_restore` with `duplicate_as`; History window, a
/// version's "Duplicate as a new board"). The current board or project stays as it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VersionDuplicate {
    pub version: VersionId,
    /// The project of the version to copy as a new project. Leave out to copy one `board`.
    #[serde(default)]
    pub project: Option<BoardId>,
    /// The board of the version to copy as a new board next to the current one.
    #[serde(default)]
    pub board: Option<BoardId>,
    /// The new board's name. Default: "<name> (earlier version)".
    #[serde(default)]
    pub name: String,
}

/// Renames a version (History window, a version's "Rename"). Naming an automatic version keeps it from being pruned.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VersionRename {
    pub version: VersionId,
    /// Not empty.
    pub name: String,
}

/// Deletes a version for good (History window, a version's "Delete").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VersionDelete {
    pub version: VersionId,
}

/// Restores what `restore` asks from `version` into `ws`, or with `duplicate_as` copies it in as something new.
/// Returns the boards the version's content is in afterwards: the restored ones, or the new copies.
pub fn restore(
    ws: &mut Workspace,
    version: &Workspace,
    restore: &VersionRestore,
) -> Result<Vec<BoardId>, CommandError> {
    if let Some(name) = &restore.duplicate_as {
        return duplicate::duplicate(ws, version, restore, name);
    }
    match (restore.project, restore.board, restore.item) {
        (None, Some(board), Some(item)) => restore_item(ws, version, board, item).map(|()| vec![board]),
        (None, Some(board), None) => restore_board(ws, version, board).map(|()| vec![board]),
        (Some(project), None, None) => restore_project(ws, version, project),
        _ => Err(CommandError("give `project`, or `board` (and `item` for one item)".into())),
    }
}

/// The history's name of a restore.
pub const RESTORE_NAME: &str = "version_restore";

mod duplicate;

#[cfg(test)]
mod tests;
