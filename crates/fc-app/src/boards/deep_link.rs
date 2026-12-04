//! Deep links in the running app (DR2.3.5, DR5.3.3, DR12.1.5): what `fc://board/..`, `fc://item/..`, `fc://page/..`
//! and `fc://search?q=..` do when the app gets one, from the command line at start, from a second launch delivered
//! through the workspace's live pipe, or from the `link_open` tool.
//!
//! Parsing is `fc_core::deep_link` (strict: see its module doc). This file opens what a parsed link points at, through
//! the same entry points the UI uses (`open_board`, `page_editor::open`, `search::open_with`), and says in plain words
//! when it can't. Nothing changes until the whole destination has been checked.

use crate::app::FrankApp;
use fc_core::board_info::LinkOpen;
use fc_core::deep_link::{DeepLink, shortened};
use fc_core::project_pages::find_document;
use fc_core::{BoardId, BoardKind, Document, Id, ItemKind};

/// Opens the destination of `link` in the main window, never by opening a path from the URL. Home is closed when the
/// link opens something, so a link that arrives while Home is up is seen. The error is for the status line, or for
/// the agent's tool call.
pub fn open_link(app: &mut FrankApp, link: &LinkOpen) -> Result<(), String> {
    let destination =
        link.destination().map_err(|reason| format!("{reason}: `{}`", shortened(&link.url)))?;
    match destination {
        DeepLink::Board { .. } | DeepLink::Item { .. } => {
            open_board_or_item(app, link)?;
            crate::search::close_panel(app);
        }
        DeepLink::Page { board, item } => {
            open_page(app, board, item)?;
            crate::search::close_panel(app);
        }
        DeepLink::Search(args) => crate::search::open_with(app, *args),
        // An invite link asks for a name and a colour first (collab-server.md §10); nothing is joined by the link.
        DeepLink::Join(join) => crate::collab::ui::prompt_join(app, join),
    }
    app.dashboard_ui.is_open = false;
    Ok(())
}

/// A board, or a board with an item selected and in view. A page also opens in the large editor, and anything on the
/// project's documents board is a page, which has no canvas to show.
fn open_board_or_item(app: &mut FrankApp, link: &LinkOpen) -> Result<(), String> {
    let (board, item) = app.read_workspace(|ws| link.resolve(ws))?;
    let is_documents = app.ws.board(board).is_some_and(|found| found.kind == BoardKind::Pages);
    match (is_documents, item) {
        (true, None) => return Err("the documents board has no canvas; open one of its documents".to_owned()),
        (true, Some(item)) => return open_page(app, Some(board), item),
        (false, _) => {}
    }
    app.open_board(board);
    let Some(item) = item else { return Ok(()) };
    app.sel.set(item);
    // A subsequent startup fit must not undo the requested focus.
    app.canvas.startup_frames = 0;
    app.canvas.view.fit_selection_requested = true;
    if matches!(item_in(app, board, item), Some(ItemKind::Page(_))) {
        crate::page_editor::open(app, board, item);
    }
    Ok(())
}
/// The page in the large editor. Without a board it is a document outside any board, looked up in the open
/// project's documents first.
fn open_page(app: &mut FrankApp, board: Option<BoardId>, item: Id) -> Result<(), String> {
    let (board, item) = match board {
        Some(board) => (board, item),
        None => find_document(&app.ws, Some(app.current), item).ok_or_else(|| format!("document {item} does not exist"))?,
    };
    match item_in(app, board, item) {
        Some(ItemKind::Page(_)) => {}
        Some(other) => return Err(format!("item {item} is a {}, not a page", other.label())),
        None => return Err(format!("page {item} does not exist on board {board}")),
    }
    let is_canvas = app.ws.board(board).is_some_and(|found| found.kind != BoardKind::Pages);
    if is_canvas {
        app.open_board(board);
    }
    crate::page_editor::open(app, board, item);
    Ok(())
}

/// The item's kind, whichever board holds it. The open board's document lives in `app.doc`, not in the workspace.
fn item_in(app: &FrankApp, board: BoardId, item: Id) -> Option<&ItemKind> {
    let doc: Option<&Document> = if board == app.current { Some(&app.doc) } else { app.ws.board(board).map(|b| &b.doc) };
    doc.and_then(|doc| doc.item(item)).map(|found| &found.kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::command::{BoardCreate, ItemCreate};
    use fc_core::kinds::page::Page;
    use fc_core::{Command, v2};

    fn open_text(app: &mut FrankApp, url: &str) -> Result<(), String> {
        open_link(app, &LinkOpen { url: url.to_owned() })
    }

    fn app(name: &str) -> FrankApp {
        let dir = std::env::temp_dir().join(format!("fc-deep-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        FrankApp::new(Some(dir))
    }

    fn child(app: &mut FrankApp, name: &str) -> BoardId {
        let create = BoardCreate {
            parent: app.current,
            name: name.into(),
            kind: BoardKind::Board,
            at: Some(v2(5000.0, 0.0)),
            wall: None,
            index: None,
        };
        app.dispatch(Command::BoardCreate(create)).unwrap().boards[0]
    }

    fn page_on_open_board(app: &mut FrankApp) -> Id {
        let create = ItemCreate {
            board: app.current,
            kind: ItemKind::Page(Page { title: "Plot".into(), ..Page::default() }),
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
    }

    fn document(app: &mut FrankApp) -> (BoardId, Id) {
        let project = app.ws.project_of(app.current);
        let create = fc_core::project_pages::ProjectPageCreate { project, title: Some("Notes".into()), content: None };
        let outcome = app
            .dispatch(Command::Project(fc_core::project_info::ProjectCommand::PageCreate(create)))
            .unwrap();
        (outcome.boards[0], outcome.items[0])
    }

    #[test]
    fn an_invite_link_opens_the_join_window_and_joins_nothing_by_itself() {
        let mut app = app("join");
        let link = "fc://join?server=http%3A%2F%2F127.0.0.1%3A9&room=r1&invite=tok";
        open_text(&mut app, link).unwrap();
        let prompt = app.collab.join.prompt.as_ref().expect("the window asks for a name");
        assert_eq!((prompt.link.room.as_str(), prompt.link.invite.as_str()), ("r1", "tok"));
        assert!(!app.collab.is_in_room() && !app.collab.join.is_running());
    }

    #[test]
    fn a_board_link_opens_the_board_and_a_missing_one_says_so() {
        let mut app = app("board");
        let cellar = child(&mut app, "Cellar");
        open_text(&mut app, &format!("fc://board/{cellar}/cellar")).unwrap();
        assert_eq!(app.current, cellar);
        let error = open_text(&mut app, "fc://board/987654").unwrap_err();
        assert!(error.contains("does not exist"), "{error}");
        assert_eq!(app.current, cellar, "a refused link changes nothing");
    }

    #[test]
    fn a_link_that_arrives_while_home_is_open_closes_home_and_a_refused_one_leaves_it() {
        let mut app = app("home");
        let cellar = child(&mut app, "Cellar");
        app.dashboard_ui.is_open = true;
        open_text(&mut app, "fc://board/987654").unwrap_err();
        assert!(app.dashboard_ui.is_open, "a refused link shows its reason over Home");
        open_text(&mut app, &format!("fc://board/{cellar}")).unwrap();
        assert!(!app.dashboard_ui.is_open);
        assert_eq!(app.current, cellar);
    }

    #[test]
    fn an_item_link_to_a_page_opens_its_board_and_the_editor() {
        let mut app = app("item");
        let project = app.current;
        let cellar = child(&mut app, "Cellar");
        app.open_board(cellar);
        let page = page_on_open_board(&mut app);
        app.open_board(project);
        open_text(&mut app, &format!("fc://item/{cellar}/{page}")).unwrap();
        assert_eq!(app.current, cellar);
        assert!(crate::page_editor::is_open(&app));
        assert_eq!(app.sel.single(), Some(page));
    }

    #[test]
    fn a_page_link_without_a_board_opens_a_document_outside_any_board() {
        let mut app = app("document");
        let (pages, item) = document(&mut app);
        let main_board = app.current;
        open_text(&mut app, &format!("fc://page/{item}")).unwrap();
        assert_eq!(app.current, main_board, "the documents board is never opened as a canvas");
        assert!(crate::page_editor::is_open(&app));
        open_text(&mut app, &format!("fc://page/{pages}/{item}")).unwrap();
        assert!(open_text(&mut app, "fc://page/987654").unwrap_err().contains("does not exist"));
    }

    #[test]
    fn a_board_or_page_link_closes_the_search_box_and_a_search_link_opens_it() {
        let mut app = app("search-box");
        let cellar = child(&mut app, "Cellar");
        let (_, item) = document(&mut app);
        open_text(&mut app, "fc://search?q=fog").unwrap();
        assert!(crate::search::covers_canvas(&app));
        open_text(&mut app, &format!("fc://board/{cellar}")).unwrap();
        assert!(!crate::search::covers_canvas(&app), "the board is not left under the search box");
        open_text(&mut app, "fc://search?q=fog").unwrap();
        open_text(&mut app, &format!("fc://page/{item}")).unwrap();
        assert!(!crate::search::covers_canvas(&app), "the page editor is not left under the search box");
        assert!(crate::page_editor::is_open(&app));
        open_text(&mut app, "fc://search?q=fog").unwrap();
        open_text(&mut app, "fc://board/987654").unwrap_err();
        assert!(crate::search::covers_canvas(&app), "a refused link leaves the search box as it was");
    }

    #[test]
    fn a_page_link_to_a_note_says_it_is_not_a_page() {
        let mut app = app("not-a-page");
        let create = ItemCreate {
            board: app.current,
            kind: ItemKind::Note { text: "boo".into() },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let note = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        let board = app.current;
        let error = open_text(&mut app, &format!("fc://page/{board}/{note}")).unwrap_err();
        assert!(error.contains("not a page"), "{error}");
    }

    #[test]
    fn a_search_link_opens_the_search_box_with_the_query() {
        let mut app = app("search");
        open_text(&mut app, "fc://search?q=fog").unwrap();
        assert!(crate::search::covers_canvas(&app), "the search box is open");
    }

    #[test]
    fn text_that_is_not_a_link_is_refused_with_a_short_message() {
        let mut app = app("hostile");
        let long = "x".repeat(500);
        let error = open_text(&mut app, &long).unwrap_err();
        assert!(error.len() < 150, "{error}");
        assert!(open_text(&mut app, "https://example.com").is_err());
        assert!(open_text(&mut app, "").is_err());
    }
}
