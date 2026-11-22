//! Edits to the common fields of several items at once (DR4): locking today; hiding, labels and the rest of
//! DR4 add their variants here.
//!
//! [`ItemsCommand`] is wrapped by `Command::Items` and serialized as `{"type": "items", "op": "lock", ...}`. The
//! MCP tool of an op is `items_<op>` (`items_lock`). To add an edit: a variant here, its arms in [`apply`],
//! [`ItemsCommand::board`] and [`ItemsCommand::items`], and its tool in `fc-mcp/src/tools/items.rs`.
//!
//! The locked rule lives here too: [`check_unlocked`] refuses any command that would move, resize, rotate or
//! delete a locked item (DR4.8). Its content stays editable.

use crate::board::BoardCommand;
use crate::command::{Command, CommandError, Outcome};
use crate::model::{Document, Id};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ItemsCommand {
    Lock(ItemsLock),
}

impl ItemsCommand {
    pub fn board(&self) -> BoardId {
        match self {
            ItemsCommand::Lock(lock) => lock.board,
        }
    }

    /// The items the command changes (stamped `edited`).
    pub fn items(&self) -> &[Id] {
        match self {
            ItemsCommand::Lock(lock) => &lock.items,
        }
    }
}

/// Locks or unlocks items (context menu Lock / Unlock). A locked item can't be moved, resized, rotated or
/// deleted until it is unlocked; its content stays editable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsLock {
    pub board: BoardId,
    pub items: Vec<Id>,
    /// `true` locks, `false` unlocks.
    pub is_locked: bool,
}

/// Applies an items command. On error nothing is changed.
pub(crate) fn apply(doc: &mut Document, command: &ItemsCommand) -> Result<Outcome, CommandError> {
    match command {
        ItemsCommand::Lock(lock) => set_locked(doc, lock),
    }
}

fn set_locked(doc: &mut Document, lock: &ItemsLock) -> Result<Outcome, CommandError> {
    check_exist(doc, &lock.items)?;
    let targets: HashSet<Id> = lock.items.iter().copied().collect();
    for item in doc.items.iter_mut().filter(|item| targets.contains(&item.id)) {
        item.is_locked = lock.is_locked;
    }
    Ok(Outcome::default())
}

fn check_exist(doc: &Document, items: &[Id]) -> Result<(), CommandError> {
    match items.iter().find(|id| doc.item(**id).is_none()) {
        Some(missing) => Err(CommandError(format!("item {missing} does not exist on this board"))),
        None => Ok(()),
    }
}

/// Refuses a command that would move, resize, rotate or delete a locked item (DR4.8).
pub(crate) fn check_unlocked(ws: &Workspace, cmd: &Command) -> Result<(), CommandError> {
    let Some((board, items)) = placed_items(cmd) else { return Ok(()) };
    let Some(doc) = ws.board(board).map(|found| &found.doc) else { return Ok(()) };
    let targets: HashSet<Id> = items.into_iter().collect();
    match doc.items.iter().find(|item| item.is_locked && targets.contains(&item.id)) {
        Some(locked) => Err(CommandError(format!("item {} is locked; unlock it first (items_lock)", locked.id))),
        None => Ok(()),
    }
}

/// The items whose place, size, rotation or existence a command changes, and their board.
fn placed_items(cmd: &Command) -> Option<(BoardId, Vec<Id>)> {
    use Command as C;
    match cmd {
        C::ItemTransform(transform) => {
            let changes_place = transform.pos.is_some()
                || transform.size.is_some()
                || transform.rotation.is_some()
                || transform.scale.is_some();
            if !changes_place {
                return None;
            }
            Some((transform.board, vec![transform.item]))
        }
        C::ItemsMove(move_items) => Some((move_items.board, move_items.moves.iter().map(|m| m.item).collect())),
        C::ItemsDelete(delete) => Some((delete.board, delete.items.clone())),
        C::WallInsert(insert) => Some((insert.board, insert.items.clone())),
        C::WallDetach(detach) => Some((detach.board, detach.items.clone())),
        C::Board(BoardCommand::MoveItems(move_items)) => Some((move_items.from, move_items.items.clone())),
        C::Arrange(arrange) => Some((arrange.board(), arrange.items().to_vec())),
        C::ProjectCreate(_)
        | C::BoardCreate(_)
        | C::BoardRename(_)
        | C::BoardDelete(_)
        | C::BoardMove(_)
        | C::ItemCreate(_)
        | C::PathCreate(_)
        | C::ItemUpdate(_)
        | C::ItemStyle(_)
        | C::ItemsDuplicate(_)
        | C::ItemsReorder(_)
        | C::LinkCreate(_)
        | C::LinkUpdate(_)
        | C::LinkDelete(_)
        | C::KeySet(_)
        | C::KeyRemove(_)
        | C::Project(_)
        | C::Board(BoardCommand::Update(_))
        | C::Items(_)
        | C::LineCreate(_)
        | C::LinkStyle(_)
        | C::ImageStackCreate(_)
        | C::ImageStackSplit(_)
        | C::Page(_)
        | C::Bookmark(_)
        | C::Map(_)
        | C::File(_)
        | C::Swatch(_)
        | C::Font(_)
        | C::Todo(_)
        | C::Table(_)
        | C::Kanban(_)
        | C::Drawing(_)
        | C::Comment(_)
        | C::Audio(_)
        | C::Image(_)
        | C::ImageStack(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{ItemCreate, ItemPos, ItemTransform, ItemUpdate, ItemsDelete, ItemsMove, apply};
    use crate::math::{V2, v2};
    use crate::model::ItemKind;

    fn user() -> Stamp {
        Stamp::new(Author::User, 1_000)
    }

    fn locked_note() -> (Workspace, BoardId, Id) {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let create = ItemCreate {
            board,
            kind: ItemKind::Note { text: "fixed".into() },
            pos: Some(V2::ZERO),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let note = apply(&mut ws, &Command::ItemCreate(create), &user()).unwrap().items[0];
        let lock = ItemsCommand::Lock(ItemsLock { board, items: vec![note], is_locked: true });
        apply(&mut ws, &Command::Items(lock), &user()).unwrap();
        (ws, board, note)
    }

    #[test]
    fn a_locked_item_cant_be_moved_resized_or_deleted_but_its_text_changes() {
        let (mut ws, board, note) = locked_note();
        assert!(ws.board(board).unwrap().doc.item(note).unwrap().is_locked);
        let moves = vec![ItemPos { item: note, pos: v2(50.0, 0.0) }];
        let refused = [
            Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false }),
            Command::ItemTransform(ItemTransform { board, item: note, size: Some(v2(10.0, 10.0)), ..Default::default() }),
            Command::ItemsDelete(ItemsDelete { board, items: vec![note] }),
        ];
        for cmd in refused {
            let error = apply(&mut ws, &cmd, &user()).unwrap_err();
            assert!(error.0.contains("locked"), "{cmd:?}: {error}");
        }
        let edit = ItemUpdate { board, item: note, text: Some("still editable".into()), ..Default::default() };
        apply(&mut ws, &Command::ItemUpdate(edit), &user()).unwrap();
    }

    #[test]
    fn an_unlocked_item_moves_again_and_locking_a_missing_item_is_refused() {
        let (mut ws, board, note) = locked_note();
        let unlock = ItemsCommand::Lock(ItemsLock { board, items: vec![note], is_locked: false });
        apply(&mut ws, &Command::Items(unlock), &user()).unwrap();
        let moves = vec![ItemPos { item: note, pos: v2(50.0, 0.0) }];
        apply(&mut ws, &Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false }), &user()).unwrap();
        let missing = ItemsCommand::Lock(ItemsLock { board, items: vec![999], is_locked: true });
        assert!(apply(&mut ws, &Command::Items(missing), &user()).is_err());
    }

    #[test]
    fn locking_stamps_the_items_as_edited() {
        let (ws, board, note) = locked_note();
        assert_eq!(ws.board(board).unwrap().doc.item(note).unwrap().edited, Some(user()));
    }
}
