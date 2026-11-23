//! Favourites (DR7.7): boards and items the user marks to find them again from a quick list (the sidebar's
//! Favourites section). They are stored on the workspace (`Workspace::favourites`), newest last.
//!
//! A favourite whose board or item is gone (deleted, or moved to another board, which gives an item a new id) stays
//! in the list but [`list`] leaves it out, so undoing the delete brings it back.
//!
//! [`FavouriteCommand`] is wrapped by `Command::Favourite` and serialized as `{"type": "favourite", "op": "add", ...}`;
//! the MCP tools are `favourite_add`, `favourite_remove` and the read `favourite_list`.
// ponytail: one list for the local user; per-person favourites come with accounts (DR10).

use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most favourites kept; adding one more drops the oldest. A quick list longer than this isn't quick.
const MAX_FAVOURITES: usize = 200;

/// What a favourite points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FavouriteTarget {
    /// A board, folder or project.
    Board { board: BoardId },
    /// An item on a board.
    Item { board: BoardId, item: Id },
}

impl FavouriteTarget {
    pub fn board(self) -> BoardId {
        match self {
            FavouriteTarget::Board { board } | FavouriteTarget::Item { board, .. } => board,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum FavouriteCommand {
    Add(FavouriteAdd),
    Remove(FavouriteRemove),
}

/// Marks a board or an item as a favourite (the star on a sidebar row, or "Add to favourites" on a card). Marking
/// one that is already a favourite changes nothing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FavouriteAdd {
    pub target: FavouriteTarget,
}

/// Takes a board or an item off the favourites (the star again, or "Remove from favourites").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FavouriteRemove {
    pub target: FavouriteTarget,
}

/// Applies a favourites command. On error nothing is changed.
pub(crate) fn apply(ws: &mut Workspace, command: &FavouriteCommand) -> Result<Outcome, CommandError> {
    match command {
        FavouriteCommand::Add(add) => {
            check_exists(ws, add.target)?;
            if !ws.favourites.contains(&add.target) {
                ws.favourites.push(add.target);
            }
            if ws.favourites.len() > MAX_FAVOURITES {
                let extra = ws.favourites.len() - MAX_FAVOURITES;
                ws.favourites.drain(..extra);
            }
            Ok(Outcome::default())
        }
        FavouriteCommand::Remove(remove) => {
            if !ws.favourites.contains(&remove.target) {
                return Err(CommandError("that is not a favourite".into()));
            }
            ws.favourites.retain(|target| *target != remove.target);
            Ok(Outcome::default())
        }
    }
}

fn check_exists(ws: &Workspace, target: FavouriteTarget) -> Result<(), CommandError> {
    let Some(board) = ws.board(target.board()) else {
        return Err(CommandError(format!("board {} does not exist", target.board())));
    };
    if let FavouriteTarget::Item { item, .. } = target
        && board.doc.item(item).is_none()
    {
        return Err(CommandError(format!("item {item} does not exist on board {}", board.id)));
    }
    Ok(())
}

/// One row of the favourites list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Favourite {
    pub target: FavouriteTarget,
    /// The board's name, or the item's name.
    pub name: String,
    /// The board the target is on or is, by name, so items on boards of the same name can be told apart.
    pub board_name: String,
    /// An item's kind ("Note", "Image"...). Empty for a board.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
}

/// The favourites that still exist, oldest first. `open` is a newer copy of the open board's document.
pub fn list(ws: &Workspace, open: Option<(BoardId, &Document)>) -> Vec<Favourite> {
    let mut rows = Vec::new();
    for target in &ws.favourites {
        let Some(board) = ws.board(target.board()) else { continue };
        let doc = match open {
            Some((open_board, open_doc)) if open_board == board.id => open_doc,
            _ => &board.doc,
        };
        let row = match *target {
            FavouriteTarget::Board { .. } => Favourite {
                target: *target,
                name: board.name.clone(),
                board_name: board.name.clone(),
                kind: String::new(),
            },
            FavouriteTarget::Item { item, .. } => {
                let Some(found) = doc.item(item) else { continue };
                let kind = found.kind.label().to_owned();
                Favourite { target: *target, name: found.name.clone(), board_name: board.name.clone(), kind }
            }
        };
        rows.push(row);
    }
    rows
}

/// Whether `target` is a favourite.
pub fn is_favourite(ws: &Workspace, target: FavouriteTarget) -> bool {
    ws.favourites.contains(&target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate};
    use crate::model::ItemKind;

    fn run(ws: &mut Workspace, command: FavouriteCommand) -> Result<Outcome, CommandError> {
        command::apply(ws, &Command::Favourite(command), &Stamp::new(Author::User, 1))
    }

    fn note(ws: &mut Workspace, board: BoardId) -> Id {
        let kind = ItemKind::Note { text: "fog".into() };
        let create = ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None };
        command::apply(ws, &Command::ItemCreate(create), &Stamp::new(Author::User, 1)).unwrap().items[0]
    }

    #[test]
    fn boards_and_items_are_listed_once_with_their_names() {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let item = note(&mut ws, board);
        let item_target = FavouriteTarget::Item { board, item };
        run(&mut ws, FavouriteCommand::Add(FavouriteAdd { target: FavouriteTarget::Board { board } })).unwrap();
        run(&mut ws, FavouriteCommand::Add(FavouriteAdd { target: item_target })).unwrap();
        run(&mut ws, FavouriteCommand::Add(FavouriteAdd { target: item_target })).unwrap();
        let rows = list(&ws, None);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].name.as_str(), rows[1].kind.as_str()), ("Manor", "Note"));
        assert!(is_favourite(&ws, item_target));
        run(&mut ws, FavouriteCommand::Remove(FavouriteRemove { target: item_target })).unwrap();
        assert!(!is_favourite(&ws, item_target));
        assert!(run(&mut ws, FavouriteCommand::Remove(FavouriteRemove { target: item_target })).is_err());
    }

    #[test]
    fn missing_targets_are_refused_and_a_deleted_item_drops_out_of_the_list() {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let missing_board = FavouriteTarget::Board { board: 99 };
        assert!(run(&mut ws, FavouriteCommand::Add(FavouriteAdd { target: missing_board })).is_err());
        let missing = FavouriteTarget::Item { board, item: 99 };
        assert!(run(&mut ws, FavouriteCommand::Add(FavouriteAdd { target: missing })).is_err());
        let item = note(&mut ws, board);
        run(&mut ws, FavouriteCommand::Add(FavouriteAdd { target: FavouriteTarget::Item { board, item } })).unwrap();
        ws.board_mut(board).unwrap().doc.remove(&[item]);
        assert!(list(&ws, None).is_empty());
        assert_eq!(ws.favourites.len(), 1, "kept, so an undo brings it back");
    }

    #[test]
    fn old_workspace_files_load_without_favourites() {
        let ws = Workspace::default();
        let mut json: serde_json::Value = serde_json::from_str(&ws.to_json()).unwrap();
        json.as_object_mut().unwrap().remove("favourites");
        let loaded = Workspace::from_json(&json.to_string()).unwrap();
        assert!(loaded.favourites.is_empty());
    }
}
