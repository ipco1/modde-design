//! Documents outside any board (DR5.3.8): pages that live in the project, not on a canvas. The project tree lists
//! them under their project, and `fc://page/<item>` opens one in the large page editor.
//!
//! A project keeps them in one hidden board of kind [`BoardKind::Pages`], made the first time a document is
//! created. A document is a normal page item on that board, so every page command (`page_update`, `page_export`,
//! `items_delete`, ...) already works on it with the address `(board, item)`, and undo, history, trash, search and
//! duplicating the project treat it like any other page. The board is a child of the project: its card on the
//! project canvas is hidden and locked, so nobody sees or moves it, and [`workspace_tree`](crate::query) leaves
//! the board out and lists its pages as [`DocumentNode`]s instead.

use crate::author::Stamp;
use crate::board::BoardCommand;
use crate::command::{Command, CommandError, Outcome, apply_unstamped, free_spot};
use crate::kinds::page::Page;
use crate::math::V2;
use crate::model::{Id, ItemKind};
use crate::workspace::{BoardId, BoardKind, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Name of the hidden board that holds a project's documents.
pub const PAGES_BOARD_NAME: &str = "Documents";
/// Longest title a new document takes (characters), the same cap a card title has in the editor.
const MAX_TITLE_CHARS: usize = 200;

/// Creates a document outside any board, in a project's documents (the project tree's "New document"). The first
/// one also makes the project's hidden documents board. Open it with `page_open` on the returned board and item,
/// edit it with `page_update`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectPageCreate {
    /// The project (a top-level board).
    pub project: BoardId,
    /// One line. Left out, the document is untitled.
    #[serde(default)]
    pub title: Option<String>,
    /// The text, as Markdown.
    #[serde(default)]
    pub content: Option<String>,
}

/// One document in the project tree, as `workspace_tree` lists it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DocumentNode {
    /// The hidden board that holds it: the `board` of every page command on this document.
    pub board: BoardId,
    pub item: Id,
    pub title: String,
    /// Words in the text.
    pub words: usize,
    /// `fc://page/<board>/<item>`: opens the document in the page editor.
    pub link: String,
}

/// The hidden documents board of `project`, if it has one. Found by its parent, not through the project canvas's
/// cards: the app holds the open board's canvas outside the workspace.
pub fn pages_board(ws: &Workspace, project: BoardId) -> Option<BoardId> {
    let is_documents_of_project =
        |board: &&crate::workspace::Board| board.kind == BoardKind::Pages && board.parent == Some(project);
    ws.boards.values().find(is_documents_of_project).map(|board| board.id)
}

/// Whether `board` is a project's hidden documents board.
pub fn is_documents_board(ws: &Workspace, board: BoardId) -> bool {
    ws.board(board).is_some_and(|found| found.kind == BoardKind::Pages)
}

/// Refuses the commands that would break a project's hidden documents board. The board is made and kept by
/// `project_page_create`: moving it out of its project, copying it, renaming it, putting boards or anything but
/// pages on it, or deleting it whole would lose the documents from the project tree, or make a second documents
/// board the next time a document is created. A document is deleted on its own (`items_delete`); the board goes
/// with its project. Checked before every command, whoever sends it (the app or an agent).
pub(crate) fn check_documents_board(ws: &Workspace, cmd: &Command) -> Result<(), CommandError> {
    match cmd {
        Command::BoardRename(rename) => refuse_on(ws, rename.board, "renamed"),
        Command::BoardDelete(delete) => refuse_on(ws, delete.board, "deleted whole"),
        Command::BoardMove(move_board) => {
            refuse_on(ws, move_board.board, "moved")?;
            move_board.parent.map_or(Ok(()), |parent| refuse_on(ws, parent, "given other boards"))
        }
        Command::BoardCreate(create) => refuse_on(ws, create.parent, "given other boards"),
        Command::Board(BoardCommand::Duplicate(duplicate)) => refuse_on(ws, duplicate.board, "duplicated"),
        Command::ItemCreate(create) if !matches!(create.kind, ItemKind::Page(_)) => {
            refuse_on(ws, create.board, "given anything but pages")
        }
        // A board card's name is the board's name, so renaming the card renames the board.
        Command::ItemUpdate(update) if update.name.is_some() => {
            let card = ws.board(update.board).and_then(|found| found.doc.item(update.item));
            match card.map(|card| &card.kind) {
                Some(ItemKind::BoardRef { board }) => refuse_on(ws, *board, "renamed"),
                _ => Ok(()),
            }
        }
        _ => Ok(()),
    }
}

fn refuse_on(ws: &Workspace, board: BoardId, action: &str) -> Result<(), CommandError> {
    if !is_documents_board(ws, board) {
        return Ok(());
    }
    Err(CommandError(format!(
        "board {board} holds the project's documents and can't be {action}; delete a document with items_delete"
    )))
}

/// The documents of `project`, in the order they were made.
pub fn documents(ws: &Workspace, project: BoardId) -> Vec<DocumentNode> {
    let Some(board) = pages_board(ws, project) else { return Vec::new() };
    let Some(found) = ws.board(board) else { return Vec::new() };
    let page_items = found.doc.items.iter().filter_map(|item| match &item.kind {
        ItemKind::Page(page) => Some((item.id, page)),
        _ => None,
    });
    page_items.map(|(item, page)| document_node(board, item, page)).collect()
}

fn document_node(board: BoardId, item: Id, page: &Page) -> DocumentNode {
    DocumentNode {
        board,
        item,
        title: page.title.clone(),
        words: page.word_count(),
        link: crate::deep_link::DeepLink::Page { board: Some(board), item }.to_link(),
    }
}

/// The board and item a `fc://page/<item>` link without a board points at: the document with that item id in the
/// documents of `near` (a project, or a board inside it) first, then in the other projects in sidebar order. Best
/// effort: item ids repeat from one board to the next, so two projects can each have a document with this id and the
/// first one found wins. The app writes `fc://page/<board>/<item>` instead.
pub fn find_document(ws: &Workspace, near: Option<BoardId>, item: Id) -> Option<(BoardId, Id)> {
    let near_project = near.filter(|board| ws.board(*board).is_some()).map(|board| ws.project_of(board));
    let projects = near_project.into_iter().chain(ws.projects.iter().copied());
    for project in projects {
        let Some(board) = pages_board(ws, project) else { continue };
        let is_page = ws.board(board).and_then(|found| found.doc.item(item)).is_some_and(|found| {
            matches!(found.kind, ItemKind::Page(_))
        });
        if is_page {
            return Some((board, item));
        }
    }
    None
}

/// Applies [`ProjectPageCreate`]. On error nothing changes.
pub(crate) fn create(ws: &mut Workspace, create: &ProjectPageCreate, stamp: &Stamp) -> Result<Outcome, CommandError> {
    if !ws.projects.contains(&create.project) {
        return Err(CommandError(format!("board {} is not a project", create.project)));
    }
    let title = create.title.as_deref().unwrap_or_default().trim();
    if title.contains('\n') {
        return Err(CommandError("a page title is one line".to_owned()));
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(CommandError(format!("a page title has at most {MAX_TITLE_CHARS} characters")));
    }
    let board = match pages_board(ws, create.project) {
        Some(board) => board,
        None => add_pages_board(ws, create.project, stamp)?,
    };
    let page = Page {
        title: title.to_owned(),
        content: create.content.clone().unwrap_or_default(),
        ..Page::default()
    };
    let new_page = crate::command::ItemCreate {
        board,
        kind: ItemKind::Page(page),
        pos: None,
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    let created = apply_unstamped(ws, &Command::ItemCreate(new_page), stamp)?;
    let Some(item) = created.items.first().copied() else { return Err(CommandError("no page was made".to_owned())) };
    if let Some(page) = ws.board_mut(board).and_then(|found| found.doc.item_mut(item)) {
        page.created = Some(stamp.clone());
        page.edited = Some(stamp.clone());
    }
    Ok(Outcome { boards: vec![board], items: vec![item], ..Outcome::default() })
}

/// The project's documents board, with its card hidden and locked on the project canvas.
fn add_pages_board(ws: &mut Workspace, project: BoardId, stamp: &Stamp) -> Result<BoardId, CommandError> {
    let at = ws.board(project).map_or(V2::ZERO, |found| free_spot(&found.doc));
    let Some(board) = ws.add_child(project, PAGES_BOARD_NAME, BoardKind::Pages, at) else {
        return Err(CommandError(format!("board {project} does not exist")));
    };
    if let Some(found) = ws.board_mut(board) {
        found.created = Some(stamp.clone());
        found.changed = Some(stamp.clone());
    }
    let card = ws.board_mut(project).and_then(|found| {
        found.doc.items.iter_mut().find(|item| item.kind == (ItemKind::BoardRef { board }))
    });
    if let Some(card) = card {
        card.is_hidden = true;
        card.is_locked = true;
    }
    Ok(board)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::Author;
    use crate::command::{Command, apply};
    use crate::project_info::ProjectCommand;

    fn stamp() -> Stamp {
        Stamp::new(Author::User, 1_000)
    }

    fn create_document(ws: &mut Workspace, project: BoardId, title: &str) -> Result<Outcome, CommandError> {
        let create = ProjectPageCreate { project, title: Some(title.into()), content: Some("Fog **rolls** in.".into()) };
        apply(ws, &Command::Project(ProjectCommand::PageCreate(create)), &stamp())
    }

    #[test]
    fn the_first_document_makes_a_hidden_board_and_the_next_ones_reuse_it() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let first = create_document(&mut ws, project, "Plot").unwrap();
        let second = create_document(&mut ws, project, "Cast").unwrap();
        let board = first.boards[0];
        assert_eq!(second.boards, vec![board], "one documents board per project");
        assert_eq!(ws.board(board).unwrap().kind, BoardKind::Pages);
        assert_eq!(pages_board(&ws, project), Some(board));
        let titles: Vec<String> = documents(&ws, project).into_iter().map(|document| document.title).collect();
        assert_eq!(titles, ["Plot", "Cast"]);
    }

    #[test]
    fn the_documents_board_has_a_hidden_locked_card_so_nobody_sees_or_moves_it() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let board = create_document(&mut ws, project, "Plot").unwrap().boards[0];
        let card = ws.board(project).unwrap().doc.items.iter().find(|item| item.kind == (ItemKind::BoardRef { board }));
        let card = card.expect("the project keeps the board as a child");
        assert!(card.is_hidden && card.is_locked);
        assert!(ws.board(project).unwrap().doc.items.iter().all(|item| item.id == card.id));
    }

    #[test]
    fn a_document_is_a_normal_page_with_its_author_and_the_page_commands_edit_it() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let outcome = create_document(&mut ws, project, "Plot").unwrap();
        let (board, item) = (outcome.boards[0], outcome.items[0]);
        let update = crate::kinds::page::PageUpdate { board, item, title: Some("Act I".into()), ..Default::default() };
        apply(&mut ws, &Command::Page(crate::kinds::page::PageCommand::Update(update)), &stamp()).unwrap();
        let found = ws.board(board).unwrap().doc.item(item).unwrap();
        assert!(matches!(&found.kind, ItemKind::Page(page) if page.title == "Act I" && page.content.contains("Fog")));
        assert_eq!(found.created.as_ref().map(|stamp| &stamp.by), Some(&Author::User));
        assert_eq!(documents(&ws, project)[0].words, 3);
        assert_eq!(documents(&ws, project)[0].link, format!("fc://page/{board}/{item}"));
    }

    #[test]
    fn a_title_with_a_line_break_or_too_long_is_refused_and_changes_nothing() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let before = ws.clone();
        assert!(create_document(&mut ws, project, "two\nlines").is_err());
        assert!(create_document(&mut ws, project, &"x".repeat(MAX_TITLE_CHARS + 1)).is_err());
        assert_eq!(ws, before);
    }

    #[test]
    fn only_a_project_can_hold_documents() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let cellar = ws.add_child(project, "Cellar", BoardKind::Board, crate::math::V2::ZERO).unwrap();
        assert!(create_document(&mut ws, cellar, "Plot").is_err());
        assert!(create_document(&mut ws, 999, "Plot").is_err());
    }

    #[test]
    fn the_documents_board_refuses_the_commands_that_would_lose_or_double_it_and_changes_nothing() {
        use crate::command::{BoardDelete, BoardMove, BoardRename, ItemCreate};
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let cellar = ws.add_child(project, "Cellar", BoardKind::Board, crate::math::V2::ZERO).unwrap();
        let pages = create_document(&mut ws, project, "Plot").unwrap().boards[0];
        let before = ws.clone();
        let note = ItemCreate {
            board: pages,
            kind: ItemKind::Note { text: "stray".into() },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let duplicate = crate::board::BoardDuplicate { board: pages, at: None };
        let commands = [
            Command::BoardMove(BoardMove { board: pages, parent: Some(cellar), at: None }),
            Command::BoardMove(BoardMove { board: pages, parent: None, at: None }),
            Command::BoardRename(BoardRename { board: pages, name: "Mine".into() }),
            Command::BoardDelete(BoardDelete { board: pages }),
            Command::ItemCreate(note),
            Command::Board(BoardCommand::Duplicate(duplicate)),
        ];
        for command in &commands {
            let refusal = apply(&mut ws, command, &stamp()).unwrap_err();
            assert!(refusal.0.contains("holds the project's documents"), "{command:?}: {refusal}");
        }
        assert_eq!(ws, before);
    }

    #[test]
    fn a_page_link_without_a_board_finds_the_document_near_the_open_board_first() {
        let mut ws = Workspace::default();
        let manor = ws.add_project("Manor");
        let crypt = ws.add_project("Crypt");
        let manor_doc = create_document(&mut ws, manor, "Manor plot").unwrap();
        let crypt_doc = create_document(&mut ws, crypt, "Crypt plot").unwrap();
        assert_eq!(manor_doc.items, crypt_doc.items, "both are the first item of their board");
        let item = manor_doc.items[0];
        assert_eq!(find_document(&ws, Some(crypt), item), Some((crypt_doc.boards[0], item)));
        assert_eq!(find_document(&ws, Some(manor), item), Some((manor_doc.boards[0], item)));
        assert_eq!(find_document(&ws, None, item), Some((manor_doc.boards[0], item)), "sidebar order");
        assert_eq!(find_document(&ws, Some(manor), 4040), None);
    }

    #[test]
    fn deleting_the_project_deletes_its_documents() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let board = create_document(&mut ws, project, "Plot").unwrap().boards[0];
        ws.delete(project);
        assert!(ws.board(board).is_none());
    }
}
