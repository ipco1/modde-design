//! Design space cards on Draft boards (DR5.21). A design space is a `BoardKind::Design` board. Its own card is the
//! `BoardRef` on its parent board; more cards of the same space are `BoardShortcut`s on any board (DR5.21.2, "Create
//! shortcut", `item_create` with `{"BoardShortcut": {"board": <space>}}`), so one space can have cards on several
//! boards and outlives any of them.
//!
//! - [`BoardCardRemove`] (DR5.21.9) takes cards off a board and keeps the boards they open, so removing a design
//!   space's card leaves the space itself and its other cards. The project tree follows the cards, so a space whose
//!   last card went is out of the sidebar and out of `workspace_tree`'s `children`; [`spaces_of_project`] still lists
//!   it (cards: 0), and `workspace_tree` lists it under its project's `cardless_spaces`. `items_delete` on a board
//!   card still trashes its board: that is the app's "also trash the space" answer.
//! - [`BoardCopyItems`] (DR5.21.12) puts copies of cards in another board's Unsorted tray and leaves the originals:
//!   images, colours and fonts dropped on a design space card reach the space by reference (the copies name the
//!   same asset files and project colours and fonts).
//! - [`card_count`] counts a space's cards, so the app knows when the last one goes.
//! - [`preview_content`] (DR5.21.4) is what a space's cards picture: its cover frame, else all its visible top-level
//!   layers. [`preview_version`] names that picture's content, so a stored picture and an agent can tell whether the
//!   space changed since.
//! - [`spaces_of_project`] (DR5.21.15) lists a project's spaces, each with a [`SpaceSummary`]: the mode switcher's
//!   list, `workspace_tree` and `space_list` read the same facts (how many Draft cards show it, whether it is empty,
//!   its screens and its cover). A space's other pages are not spaces: they have no card.

use crate::author::Stamp;
use crate::command::{CommandError, Outcome};
use crate::items::Clip;
use crate::kinds::frame::{self, FrameRole};
use crate::model::{Document, Id, ItemKind};
use crate::workspace::{BoardId, BoardKind, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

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
/// space has one (`frame_update` `is_cover`), else every visible top-level layer framed together.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewContent {
    /// The layers drawn (their children come with them).
    pub items: Vec<Id>,
    /// The world box drawn: the cover frame's box, or `None` to frame the layers' own bounds.
    pub area: Option<crate::math::Aabb>,
    /// The cover frame, when the preview shows one.
    pub cover: Option<Id>,
}

/// The preview of a design space's board, `None` for an empty space (its card shows the empty tile): one with no
/// layers, or whose top-level layers are all hidden.
pub fn preview_content(doc: &Document) -> Option<PreviewContent> {
    if let Some(cover) = frame::cover(doc)
        && let Some(cover_frame) = doc.item(cover)
    {
        let area = Some(cover_frame.transform.aabb());
        return Some(PreviewContent { items: vec![cover], area, cover: Some(cover) });
    }
    let is_visible_top_level = |item: &&crate::model::Item| {
        !item.is_hidden && item.parent.is_none() && crate::design_tree::tree_parent(item).is_none()
    };
    let items: Vec<Id> = doc.items.iter().filter(is_visible_top_level).map(|item| item.id).collect();
    if items.is_empty() {
        return None;
    }
    Some(PreviewContent { items, area: None, cover: None })
}

/// How many hex digits of the content hash [`preview_version`] keeps (16 digits: 64 bits, enough that two versions
/// of one space never collide in practice).
const PREVIEW_VERSION_DIGITS: usize = 16;

/// Names what a space's picture is made from: the same string for the same layers, another one as soon as any
/// layer, its place or its look changes (or the cover moves). The app keeps a space's picture on disk under this
/// version and draws it again only when it changes; `space_preview_read` returns it, so an agent can tell whether
/// the space changed since it last looked. Hashes the whole board's layers, so call it off the UI thread.
pub fn preview_version(doc: &Document) -> String {
    let layers = serde_json::to_vec(&doc.items).expect("a board's items are always serializable");
    let hash = blake3::hash(&layers).to_hex();
    hash[..PREVIEW_VERSION_DIGITS].to_owned()
}

/// What a project lists about one design space: the mode switcher's list, `workspace_tree` and `space_list`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SpaceSummary {
    /// Cards that show the space on Draft boards: its own board card and every shortcut to it. 0 is the switcher
    /// list's "No card" mark; the space is still there, in the project tree.
    pub cards: usize,
    /// Nothing visible to draw: its cards show the empty state and `space_preview_read` answers `is_empty`.
    pub is_empty: bool,
    /// The screens it holds: its top-level frames (those inside a section count, those inside another frame don't).
    pub frames: usize,
    /// The cover frame its cards show, when one is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<Id>,
}

/// Whether `board` is a design space. A space's other pages are Design boards too, but they have no card of their
/// own on Draft, so lists of spaces to open or link leave them out.
pub fn is_space(ws: &Workspace, board: BoardId) -> bool {
    crate::design_pages::space_of(ws, board) == Some(board)
}

/// How many cards show each design space on Draft boards (any board that isn't a design space): a space's own
/// board card, or a shortcut to it.
pub fn draft_card_counts(ws: &Workspace) -> HashMap<BoardId, usize> {
    let mut counts = HashMap::new();
    for board in ws.boards.values().filter(|board| board.kind != BoardKind::Design) {
        for item in &board.doc.items {
            if let ItemKind::BoardRef { board } | ItemKind::BoardShortcut { board } = item.kind {
                *counts.entry(board).or_insert(0) += 1;
            }
        }
    }
    counts
}

/// What `space`'s summary says, `None` when `space` isn't a design space. `draft_cards` is [`draft_card_counts`],
/// taken once for many spaces.
pub fn summary(ws: &Workspace, space: BoardId, draft_cards: &HashMap<BoardId, usize>) -> Option<SpaceSummary> {
    if !is_space(ws, space) {
        return None;
    }
    let doc = &ws.board(space)?.doc;
    let cards = draft_cards.get(&space).copied().unwrap_or(0);
    let is_empty = preview_content(doc).is_none();
    Some(SpaceSummary { cards, is_empty, frames: screens(doc), cover: frame::cover(doc) })
}

/// The top-level frames of a space: the screens (a frame inside a section is one, a frame inside a screen isn't).
fn screens(doc: &Document) -> usize {
    let is_section = |kind: &ItemKind| matches!(kind, ItemKind::Frame(frame) if frame.role == FrameRole::Section);
    let sections: HashSet<Id> = doc.items.iter().filter(|item| is_section(&item.kind)).map(|item| item.id).collect();
    let is_screen = |item: &&crate::model::Item| {
        frame::is_artboard(&item.kind) && item.frame.is_none_or(|holder| sections.contains(&holder))
    };
    doc.items.iter().filter(is_screen).count()
}

/// The design spaces of `project`, in board order, each with its [`SpaceSummary`]. The mode switcher lists them
/// when a Draft board doesn't say which one to open (DR5.21.15): a space whose `cards` is 0 is only reachable from
/// the project tree otherwise.
pub fn spaces_of_project(ws: &Workspace, project: BoardId) -> Vec<(BoardId, SpaceSummary)> {
    let draft_cards = draft_card_counts(ws);
    ws.boards
        .keys()
        .copied()
        .filter(|board| is_space(ws, *board) && ws.project_of(*board) == project)
        .filter_map(|board| Some((board, summary(ws, board, &draft_cards)?)))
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
        let listed = |workspace: &Workspace, project| -> Vec<(BoardId, usize)> {
            let spaces = spaces_of_project(workspace, project);
            spaces.into_iter().map(|(board, summary)| (board, summary.cards)).collect()
        };
        assert_eq!(listed(&workspace, project), vec![(space, 1)]);
        let remove = BoardCardRemove { board: project, items: vec![card] };
        run(&mut workspace, Command::Board(BoardCommand::CardRemove(remove))).unwrap();
        assert_eq!(listed(&workspace, project), vec![(space, 0)], "no card in Draft any more");
        let other = workspace.add_project("Other");
        assert!(spaces_of_project(&workspace, other).is_empty(), "only the project's own spaces");
    }

    #[test]
    fn a_spaces_other_pages_are_not_spaces_so_they_are_never_listed_or_linked() {
        let (mut workspace, project, space, _) = project_with_a_space();
        let create = crate::design_pages::CreatePage { board: space, name: None };
        let pages = crate::design_pages::PagesCommand::Create(create);
        let page = run(&mut workspace, Command::DesignPages(pages)).unwrap().boards[0];
        assert_eq!(workspace.board(page).unwrap().kind, BoardKind::Design, "a page is a Design board");
        assert!(is_space(&workspace, space));
        assert!(!is_space(&workspace, page), "a page has no card of its own");
        assert!(!is_space(&workspace, project), "a Draft board is not a space");
        let spaces = spaces_of_project(&workspace, project);
        assert_eq!(spaces.iter().map(|(board, _)| *board).collect::<Vec<_>>(), vec![space]);
        assert!(summary(&workspace, page, &draft_card_counts(&workspace)).is_none());
    }

    #[test]
    fn a_summary_counts_the_cards_on_draft_boards_the_screens_and_the_cover() {
        let (mut workspace, project, space, _) = project_with_a_space();
        let counts = |workspace: &Workspace| summary(workspace, space, &draft_card_counts(workspace)).unwrap();
        let empty = counts(&workspace);
        assert_eq!((empty.cards, empty.is_empty, empty.frames, empty.cover), (1, true, 0, None));
        add_frame(&mut workspace, space);
        let second = add_frame(&mut workspace, space);
        let other = workspace.add_child(project, "Moodboard", BoardKind::Board, v2(500.0, 0.0)).unwrap();
        let shortcut = ItemKind::BoardShortcut { board: space };
        let create =
            ItemCreate { board: other, kind: shortcut, pos: None, size: None, name: None, wall: None, index: None };
        run(&mut workspace, Command::ItemCreate(create)).unwrap();
        let cover =
            crate::kinds::frame::FrameUpdate { board: space, item: second, is_cover: Some(true), ..Default::default() };
        run(&mut workspace, Command::Frame(crate::kinds::FrameCommand::Update(cover))).unwrap();
        let full = counts(&workspace);
        assert_eq!((full.cards, full.is_empty, full.frames, full.cover), (2, false, 2, Some(second)));
    }

    #[test]
    fn a_space_whose_layers_are_all_hidden_is_empty_and_a_frame_in_a_frame_is_not_a_screen() {
        let (mut workspace, _, space, _) = project_with_a_space();
        let screen = add_frame(&mut workspace, space);
        let inner = add_frame(&mut workspace, space);
        let doc = &mut workspace.board_mut(space).unwrap().doc;
        doc.item_mut(inner).unwrap().frame = Some(screen);
        assert_eq!(screens(doc), 1, "the inner frame belongs to its screen");
        doc.item_mut(screen).unwrap().is_hidden = true;
        doc.item_mut(inner).unwrap().is_hidden = true;
        assert_eq!(preview_content(doc), None, "nothing visible is nothing to picture");
    }

    #[test]
    fn a_previews_version_follows_the_layers_and_nothing_else() {
        let (mut workspace, _, space, _) = project_with_a_space();
        let frame = add_frame(&mut workspace, space);
        let version = |workspace: &Workspace| preview_version(&workspace.board(space).unwrap().doc);
        let before = version(&workspace);
        assert_eq!(before.len(), PREVIEW_VERSION_DIGITS);
        assert!(before.bytes().all(|digit| digit.is_ascii_hexdigit()));
        assert_eq!(version(&workspace), before, "the same layers, the same version");
        workspace.board_mut(space).unwrap().name = "Renamed".into();
        assert_eq!(version(&workspace), before, "a name is not on the picture");
        let moved = ItemTransform { board: space, item: frame, pos: Some(v2(900.0, 40.0)), ..Default::default() };
        run(&mut workspace, Command::ItemTransform(moved)).unwrap();
        assert_ne!(version(&workspace), before, "a moved layer is a new picture");
    }
}
