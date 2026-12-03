//! Design space cards on Draft boards (DR5.21). A design space is a `BoardKind::Design` board. Its own card is the
//! `BoardRef` on its parent board; more cards of the same space are `BoardShortcut`s on any board (DR5.21.2, "Create
//! shortcut", `item_create` with `{"BoardShortcut": {"board": <space>}}`), so one space can have cards on several
//! boards and outlives any of them.
//!
//! - [`BoardCardRemove`] (DR5.21.9) takes cards off a board and keeps the boards they open, so removing a design
//!   space's card leaves the space in the project tree and on its other cards. `items_delete` on a board card still
//!   trashes its board: that is the app's "also trash the space" answer.
//! - [`BoardCopyItems`] (DR5.21.12) puts copies of cards in another board's Unsorted tray and leaves the originals:
//!   images, colours and fonts dropped on a design space card reach the space by reference (the copies name the
//!   same asset files and project colours and fonts).
//! - [`card_count`] counts a space's cards, so the app knows when the last one goes.
//! - [`preview_content`] (DR5.21.4) is what a space's cards picture: its cover frame, else all its top-level layers.
//! - [`spaces_of_project`] (DR5.21.15) lists a project's spaces and whether any Draft board has a card for each.

use crate::author::Stamp;
use crate::command::{CommandError, Outcome};
use crate::items::Clip;
use crate::model::{Id, ItemKind};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Takes board cards and shortcuts off a board into the trash and keeps the boards they open (deleting a design
/// space's card, which keeps the space). Other kinds of items are refused; delete them with `items_delete`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardCardRemove {
    pub board: BoardId,
    /// Board cards or board shortcuts on `board`.
    pub items: Vec<Id>,
}

/// Puts copies of items in another board's Unsorted tray and keeps the originals where they are (images, colours
/// or fonts dropped on a design space card, DR5.21.12). The copies point at the same files, colours and fonts.
/// Board cards are left out. Returns the copies, in the target's tray.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardCopyItems {
    /// The board the items are on.
    pub from: BoardId,
    pub items: Vec<Id>,
    /// The board that gets the copies.
    pub to: BoardId,
}

pub(crate) fn card_remove(
    ws: &mut Workspace,
    remove: &BoardCardRemove,
    stamp: &Stamp,
) -> Result<Outcome, CommandError> {
    let doc = crate::items::doc(ws, remove.board)?;
    for id in &remove.items {
        match doc.item(*id).map(|item| &item.kind) {
            Some(ItemKind::BoardRef { .. } | ItemKind::BoardShortcut { .. }) => {}
            Some(other) => {
                let label = other.label().to_lowercase();
                return Err(CommandError(format!("item {id} is a {label}, not a board card; use items_delete")));
            }
            None => return Err(CommandError(format!("item {id} does not exist on board {}", remove.board))),
        }
    }
    crate::trash::delete_cards_keeping_boards(ws, remove.board, &remove.items, stamp)
}

pub(crate) fn copy_items(ws: &mut Workspace, copy: &BoardCopyItems) -> Result<Outcome, CommandError> {
    if copy.from == copy.to {
        return Err(CommandError("copy the items to another board".into()));
    }
    crate::items::doc(ws, copy.to)?;
    let from = crate::items::doc(ws, copy.from)?;
    crate::items::check_exist(from, &copy.items)?;
    let mut clip = Clip::copy(from, &copy.items);
    for item in &mut clip.items {
        item.reactions.clear();
        item.synced = None;
    }
    let target = crate::items::doc_mut(ws, copy.to)?;
    let items = crate::tray::add_clip(target, &clip);
    Ok(Outcome { items, ..Default::default() })
}

/// How many cards show `space` on any board: its own board card and every shortcut to it.
pub fn card_count(ws: &Workspace, space: BoardId) -> usize {
    let shows_space =
        |kind: &ItemKind| {
            matches!(kind, ItemKind::BoardRef { board } | ItemKind::BoardShortcut { board } if *board == space)
        };
    ws.boards.values().flat_map(|board| &board.doc.items).filter(|item| shows_space(&item.kind)).count()
}

/// What a design space's cards on Draft show (DR5.21.4) and `space_preview_read` returns: the cover frame when the
/// space has one (`frame_update` `is_cover`), else every top-level layer framed together.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewContent {
    /// The layers drawn (their children come with them).
    pub items: Vec<Id>,
    /// The world box drawn: the cover frame's box, or `None` to frame the layers' own bounds.
    pub area: Option<crate::math::Aabb>,
    /// The cover frame, when the preview shows one.
    pub cover: Option<Id>,
}

/// The preview of a design space's board, `None` for an empty space (its card shows the empty tile).
pub fn preview_content(doc: &crate::model::Document) -> Option<PreviewContent> {
    if let Some(cover) = crate::kinds::frame::cover(doc)
        && let Some(frame) = doc.item(cover)
    {
        let area = Some(frame.transform.aabb());
        return Some(PreviewContent { items: vec![cover], area, cover: Some(cover) });
    }
    let items: Vec<Id> = doc
        .items
        .iter()
        .filter(|item| item.parent.is_none() && crate::design_tree::tree_parent(item).is_none())
        .map(|item| item.id)
        .collect();
    if items.is_empty() {
        return None;
    }
    Some(PreviewContent { items, area: None, cover: None })
}

/// The design spaces of `project`, in board order, each with whether some Draft board shows it on a card (its own
/// board card or a shortcut). The mode switcher lists them when a Draft board doesn't say which one to open
/// (DR5.21.15); a space without a card is only reachable from the project tree otherwise.
pub fn spaces_of_project(ws: &Workspace, project: BoardId) -> Vec<(BoardId, bool)> {
    let mut shown = std::collections::HashSet::new();
    for board in ws.boards.values().filter(|board| board.kind != crate::workspace::BoardKind::Design) {
        for item in &board.doc.items {
            if let ItemKind::BoardRef { board } | ItemKind::BoardShortcut { board } = item.kind {
                shown.insert(board);
            }
        }
    }
    ws.boards
        .values()
        .filter(|board| board.kind == crate::workspace::BoardKind::Design)
        .filter(|board| ws.project_of(board.id) == project)
        .map(|board| (board.id, shown.contains(&board.id)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::Author;
    use crate::board::BoardCommand;
    use crate::command::{self, BoardCreate, Command, ItemCreate, ItemTransform};
    use crate::math::v2;
    use crate::workspace::BoardKind;

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    fn run(workspace: &mut Workspace, cmd: Command) -> Result<Outcome, CommandError> {
        command::apply(workspace, &cmd, &stamp())
    }

    /// A project with a design space on it: (workspace, project, space, the space's card).
    fn project_with_a_space() -> (Workspace, BoardId, BoardId, Id) {
        let mut workspace = Workspace::default();
        let project = workspace.add_project("Brand");
        let create =
            BoardCreate {
                parent: project,
                name: "Logo".into(),
                kind: BoardKind::Design,
                at: None,
                wall: None,
                index: None,
            };
        let outcome = run(&mut workspace, Command::BoardCreate(create)).unwrap();
        (workspace, project, outcome.boards[0], outcome.items[0])
    }

    #[test]
    fn removing_a_space_card_keeps_the_space_and_items_delete_trashes_it() {
        let (mut workspace, project, space, card) = project_with_a_space();
        assert_eq!(card_count(&workspace, space), 1);
        let remove = BoardCardRemove { board: project, items: vec![card] };
        run(&mut workspace, Command::Board(BoardCommand::CardRemove(remove))).unwrap();
        assert!(workspace.board(space).is_some(), "the space stays");
        assert_eq!(card_count(&workspace, space), 0);
        assert_eq!(workspace.trash.len(), 1, "the card is in the trash");
    }

    #[test]
    fn a_shortcut_on_another_board_is_another_card_of_the_same_space() {
        let (mut workspace, project, space, _) = project_with_a_space();
        let other = workspace.add_child(project, "Moodboard", BoardKind::Board, v2(500.0, 0.0)).unwrap();
        let shortcut = ItemCreate {
            board: other,
            kind: ItemKind::BoardShortcut { board: space },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        run(&mut workspace, Command::ItemCreate(shortcut)).unwrap();
        assert_eq!(card_count(&workspace, space), 2);
    }

    #[test]
    fn removing_a_note_as_a_card_is_refused() {
        let (mut workspace, project, _, _) = project_with_a_space();
        let note = ItemCreate {
            board: project,
            kind: ItemKind::Note { text: String::new() },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let note = run(&mut workspace, Command::ItemCreate(note)).unwrap().items[0];
        let remove = BoardCardRemove { board: project, items: vec![note] };
        assert!(run(&mut workspace, Command::Board(BoardCommand::CardRemove(remove))).is_err());
    }

    #[test]
    fn copying_items_to_a_space_puts_copies_in_its_tray_and_keeps_the_originals() {
        let (mut workspace, project, space, _) = project_with_a_space();
        let swatch = ItemCreate {
            board: project,
            kind: ItemKind::Note { text: "#ff7518".into() },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let note = run(&mut workspace, Command::ItemCreate(swatch)).unwrap().items[0];
        let copy = BoardCopyItems { from: project, items: vec![note], to: space };
        let outcome = run(&mut workspace, Command::Board(BoardCommand::CopyItems(copy))).unwrap();
        assert_eq!(outcome.items.len(), 1);
        assert!(workspace.board(project).unwrap().doc.item(note).is_some(), "the original stays");
        assert_eq!(workspace.board(space).unwrap().doc.tray.count(), 1);
    }

    #[test]
    fn resizing_a_space_card_changes_nothing_in_the_space() {
        let (mut workspace, project, space, card) = project_with_a_space();
        let before = workspace.board(space).unwrap().doc.clone();
        let resize = ItemTransform { board: project, item: card, size: Some(v2(600.0, 200.0)), ..Default::default() };
        run(&mut workspace, Command::ItemTransform(resize)).unwrap();
        assert_eq!(workspace.board(space).unwrap().doc, before);
    }

    fn add_frame(workspace: &mut Workspace, space: BoardId) -> Id {
        let create =
            crate::kinds::frame::FrameCreate { board: space, preset: Some("Phone".into()), ..Default::default() };
        run(workspace, Command::FrameCreate(create)).unwrap().items[0]
    }

    #[test]
    fn a_space_preview_shows_every_top_level_layer_until_a_cover_is_chosen() {
        let (mut workspace, _, space, _) = project_with_a_space();
        assert_eq!(preview_content(&workspace.board(space).unwrap().doc), None, "an empty space has no preview");
        let first = add_frame(&mut workspace, space);
        let second = add_frame(&mut workspace, space);
        let preview = preview_content(&workspace.board(space).unwrap().doc).unwrap();
        assert_eq!(preview.items, vec![first, second]);
        assert_eq!((preview.area, preview.cover), (None, None));
        let cover = crate::kinds::frame::FrameUpdate {
            board: space,
            item: second,
            is_cover: Some(true),
            ..Default::default()
        };
        run(&mut workspace, Command::Frame(crate::kinds::FrameCommand::Update(cover))).unwrap();
        let doc = &workspace.board(space).unwrap().doc;
        let preview = preview_content(doc).unwrap();
        assert_eq!(preview.items, vec![second]);
        assert_eq!(preview.cover, Some(second));
        assert_eq!(preview.area, Some(doc.item(second).unwrap().transform.aabb()));
    }

    #[test]
    fn the_space_list_marks_spaces_whose_cards_were_all_removed() {
        let (mut workspace, project, space, card) = project_with_a_space();
        assert_eq!(spaces_of_project(&workspace, project), vec![(space, true)]);
        let remove = BoardCardRemove { board: project, items: vec![card] };
        run(&mut workspace, Command::Board(BoardCommand::CardRemove(remove))).unwrap();
        assert_eq!(spaces_of_project(&workspace, project), vec![(space, false)], "no card in Draft any more");
        let other = workspace.add_project("Other");
        assert!(spaces_of_project(&workspace, other).is_empty(), "only the project's own spaces");
    }
}
