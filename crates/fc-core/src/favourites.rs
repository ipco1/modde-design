//! Favourites (DR7.7): boards and items the user marks to find them again from a quick list (the sidebar's
//! Favourites section). They are stored on the workspace (`Workspace::favourites`), new ones last.
//!
//! A favourite whose board or item is gone (deleted, or moved to another board, which gives an item a new id) stays
//! in the list but [`list`] leaves it out, so undoing the delete brings it back.
//!
//! The list is in the user's order: new favourites go last and [`FavouriteMove`] puts one in front of another
//! (dragging a row, DR7.7).
//!
//! [`FavouriteCommand`] is wrapped by `Command::Favourite` and serialized as `{"type": "favourite", "op": "add", ...}`;
//! the MCP tools are `favourite_add`, `favourite_remove`, `favourite_move` and the read `favourite_list`.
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
    Move(FavouriteMove),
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

/// Puts a favourite in another place of the list (dragging a row of the sidebar's Favourites section). It goes in
/// front of `before`, or last when `before` is left out. Names the favourite it goes in front of, not a position, so
/// it lands right even if the list changed since it was read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FavouriteMove {
    /// The favourite to move.
    pub target: FavouriteTarget,
    /// The favourite it goes in front of. Default: last.
    #[serde(default)]
    pub before: Option<FavouriteTarget>,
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
        FavouriteCommand::Move(movement) => {
            move_before(&mut ws.favourites, movement)?;
            Ok(Outcome::default())
        }
    }
}

/// Moves `movement.target` in front of `movement.before` (or last). A favourite put in front of itself stays where
/// it is.
fn move_before(favourites: &mut Vec<FavouriteTarget>, movement: &FavouriteMove) -> Result<(), CommandError> {
    let not_a_favourite = || CommandError("that is not a favourite".into());
    let from = favourites.iter().position(|target| *target == movement.target).ok_or_else(not_a_favourite)?;
    let Some(before) = movement.before else {
        let moved = favourites.remove(from);
        favourites.push(moved);
        return Ok(());
    };
    if !favourites.contains(&before) {
        return Err(not_a_favourite());
    }
    if before == movement.target {
        return Ok(());
    }
    let moved = favourites.remove(from);
    let to = favourites.iter().position(|target| *target == before).ok_or_else(not_a_favourite)?;
    favourites.insert(to, moved);
    Ok(())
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

/// The favourites that still exist, in the user's order. `open` is a newer copy of the open board's document.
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

    fn add_boards(ws: &mut Workspace, names: &[&str]) -> Vec<FavouriteTarget> {
        let mut targets = Vec::new();
        for name in names {
            let board = ws.add_project(name);
            let target = FavouriteTarget::Board { board };
            run(ws, FavouriteCommand::Add(FavouriteAdd { target })).unwrap();
            targets.push(target);
        }
        targets
    }

    fn names(ws: &Workspace) -> Vec<String> {
        list(ws, None).into_iter().map(|row| row.name).collect()
    }

    fn move_to(
        ws: &mut Workspace,
        target: FavouriteTarget,
        before: Option<FavouriteTarget>,
    ) -> Result<(), CommandError> {
        run(ws, FavouriteCommand::Move(FavouriteMove { target, before })).map(|_| ())
    }

    #[test]
    fn a_favourite_moves_in_front_of_another_or_to_the_end() {
        let mut ws = Workspace::default();
        let [manor, cellar, attic, crypt] = add_boards(&mut ws, &["Manor", "Cellar", "Attic", "Crypt"])[..] else {
            panic!("four favourites");
        };
        move_to(&mut ws, crypt, Some(cellar)).unwrap();
        assert_eq!(names(&ws), ["Manor", "Crypt", "Cellar", "Attic"]);
        move_to(&mut ws, manor, None).unwrap();
        assert_eq!(names(&ws), ["Crypt", "Cellar", "Attic", "Manor"]);
        move_to(&mut ws, attic, Some(crypt)).unwrap();
        assert_eq!(names(&ws), ["Attic", "Crypt", "Cellar", "Manor"]);
    }

    #[test]
    fn moving_a_favourite_in_front_of_itself_or_to_the_end_when_last_changes_nothing() {
        let mut ws = Workspace::default();
        let [manor, cellar] = add_boards(&mut ws, &["Manor", "Cellar"])[..] else { panic!("two favourites") };
        move_to(&mut ws, manor, Some(manor)).unwrap();
        move_to(&mut ws, cellar, None).unwrap();
        assert_eq!(names(&ws), ["Manor", "Cellar"]);
    }

    #[test]
    fn moving_something_that_is_not_a_favourite_is_refused_and_changes_nothing() {
        let mut ws = Workspace::default();
        let [manor, cellar] = add_boards(&mut ws, &["Manor", "Cellar"])[..] else { panic!("two favourites") };
        let stranger = FavouriteTarget::Board { board: ws.add_project("Attic") };
        assert!(move_to(&mut ws, stranger, Some(manor)).is_err(), "the moved one");
        assert!(move_to(&mut ws, cellar, Some(stranger)).is_err(), "the one it goes in front of");
        assert_eq!(names(&ws), ["Manor", "Cellar"]);
    }

    #[test]
    fn a_favourite_whose_board_is_gone_keeps_its_place_when_others_move_around_it() {
        let mut ws = Workspace::default();
        let [manor, cellar, attic] = add_boards(&mut ws, &["Manor", "Cellar", "Attic"])[..] else {
            panic!("three favourites");
        };
        // Deleting a board leaves its favourite in the list but out of the rows (an undo brings it back).
        ws.boards.remove(&cellar.board());
        assert_eq!(names(&ws), ["Manor", "Attic"]);
        move_to(&mut ws, attic, Some(manor)).unwrap();
        assert_eq!(names(&ws), ["Attic", "Manor"]);
        assert_eq!(ws.favourites, [attic, manor, cellar], "the hidden one stays last");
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
