//! Navigation over MCP: documents outside any board in the project tree (`project_page_create`, DR5.3.8) and
//! `fc://` links (`link_open`, DR2.3.5). Opening a link or a window needs the running app, so offline it says so.

mod common;

use common::Session;
use fc_core::{BoardKind, ItemKind, project};
use fc_mcp::NOT_RUNNING;
use serde_json::{Value, json};

fn tree(session: &mut Session) -> Value {
    session.ok("workspace_tree", json!({}))
}

fn project_node(tree: &Value, project: u64) -> Value {
    let nodes = tree["result"].as_array().expect("a list of projects");
    nodes.iter().find(|node| node["id"] == project).expect("the project is in the tree").clone()
}

#[test]
fn a_document_is_made_in_the_project_and_listed_in_the_tree_with_its_link() {
    let mut session = Session::new();
    let project = session.project();
    let made = session.ok(
        "project_page_create",
        json!({ "project": project, "title": "Story bible", "content": "# Act I\nThe fog **rolls** in." }),
    );
    let (pages, item) = (made["boards"][0].as_u64().unwrap(), made["items"][0].as_u64().unwrap());

    let node = project_node(&tree(&mut session), project);
    let documents = node["documents"].as_array().expect("the project lists its documents");
    assert_eq!(documents.len(), 1);
    assert_eq!(documents[0]["title"], "Story bible");
    assert_eq!(documents[0]["board"], pages);
    assert_eq!(documents[0]["item"], item);
    assert_eq!(documents[0]["link"], format!("fc://page/{pages}/{item}"));
    assert_eq!(documents[0]["words"], 6);
    assert!(node["children"].as_array().unwrap().is_empty(), "the documents board is not a board in the tree");
}

#[test]
fn the_page_commands_edit_and_read_a_document_by_its_hidden_board() {
    let mut session = Session::new();
    let project = session.project();
    let made = session.ok("project_page_create", json!({ "project": project, "title": "Plot" }));
    let (pages, item) = (made["boards"][0].as_u64().unwrap(), made["items"][0].as_u64().unwrap());
    session.ok("page_update", json!({ "board": pages, "item": item, "content": "Chapter one." }));
    let read = session.ok("page_read", json!({ "board": pages, "item": item }));
    assert_eq!(read["title"], "Plot");
    assert_eq!(read["word_count"], 2);
    assert_eq!(read["link"], format!("fc://item/{pages}/{item}"));
    assert!(matches!(session.item(pages, item).kind, ItemKind::Page(ref page) if page.content == "Chapter one."));
}

#[test]
fn a_second_document_reuses_the_projects_documents_board_and_each_project_has_its_own() {
    let mut session = Session::new();
    let manor = session.project();
    let crypt = session.ok("project_create", json!({ "name": "Crypt" }))["boards"][0].as_u64().unwrap();
    let first = session.ok("project_page_create", json!({ "project": manor, "title": "A" }));
    let second = session.ok("project_page_create", json!({ "project": manor, "title": "B" }));
    let other = session.ok("project_page_create", json!({ "project": crypt, "title": "C" }));
    assert_eq!(first["boards"], second["boards"]);
    assert_ne!(first["boards"], other["boards"]);
    let documents = project_node(&tree(&mut session), manor)["documents"].clone();
    assert_eq!(documents.as_array().unwrap().len(), 2);
}

#[test]
fn only_a_project_takes_a_document_and_the_documents_board_is_not_made_by_hand() {
    let mut session = Session::new();
    let project = session.project();
    let cellar = session.ok("board_create", json!({ "parent": project, "name": "Cellar" }))["boards"][0].as_u64().unwrap();
    assert!(session.fail("project_page_create", json!({ "project": cellar })).contains("not a project"));
    assert!(session.fail("project_page_create", json!({ "project": 9999 })).contains("not a project"));
    assert!(session.fail("project_page_create", json!({ "project": project, "title": "a\nb" })).contains("one line"));
    let by_hand = session.fail("board_create", json!({ "parent": project, "name": "Docs", "kind": "Pages" }));
    assert!(by_hand.contains("project_page_create"), "{by_hand}");
}

#[test]
fn deleting_the_project_deletes_its_documents_and_undo_brings_them_back() {
    let mut session = Session::new();
    let project = session.project();
    let made = session.ok("project_page_create", json!({ "project": project, "title": "Plot" }));
    let pages = made["boards"][0].as_u64().unwrap();
    session.ok("history_checkpoint", json!({}));
    session.ok("board_delete", json!({ "board": project }));
    let ws = project::load(session.root()).unwrap().unwrap();
    assert!(ws.board(pages).is_none(), "the documents board went with its project");
    session.ok("history_checkpoint", json!({}));
    session.ok("history_undo", json!({}));
    let ws = project::load(session.root()).unwrap().unwrap();
    assert_eq!(ws.board(pages).map(|board| board.kind), Some(BoardKind::Pages));
}

#[test]
fn opening_a_link_needs_the_running_app() {
    let mut session = Session::new();
    let project = session.project();
    assert_eq!(session.fail("link_open", json!({ "link": format!("fc://board/{project}") })), NOT_RUNNING);
    assert_eq!(session.fail("board_open", json!({ "board": project, "in_new_window": true })), NOT_RUNNING);
}

#[test]
fn a_link_that_is_not_a_link_of_the_app_is_a_tool_error_not_a_crash() {
    let mut session = Session::new();
    session.project();
    let error = session.fail("link_open", json!({}));
    assert!(error.contains("invalid arguments"), "{error}");
}

#[test]
fn the_documents_board_cannot_be_moved_copied_renamed_deleted_or_given_other_things() {
    let mut session = Session::new();
    let project = session.project();
    let cellar = session.ok("board_create", json!({ "parent": project, "name": "Cellar" }))["boards"][0].as_u64().unwrap();
    let made = session.ok("project_page_create", json!({ "project": project, "title": "Plot" }));
    let (pages, item) = (made["boards"][0].as_u64().unwrap(), made["items"][0].as_u64().unwrap());

    let refusals = [
        session.fail("board_move", json!({ "board": pages, "parent": cellar })),
        session.fail("board_move", json!({ "board": cellar, "parent": pages })),
        session.fail("board_duplicate", json!({ "board": pages })),
        session.fail("board_rename", json!({ "board": pages, "name": "Mine" })),
        session.fail("board_delete", json!({ "board": pages })),
        session.fail("board_create", json!({ "parent": pages, "name": "Inside" })),
        session.fail("item_create", json!({ "board": pages, "kind": { "Note": { "text": "stray" } } })),
    ];
    for refusal in &refusals {
        assert!(refusal.contains("holds the project's documents"), "{refusal}");
    }

    let documents = project_node(&tree(&mut session), project)["documents"].clone();
    assert_eq!(documents.as_array().unwrap().len(), 1, "the document is still listed");
    let again = session.ok("project_page_create", json!({ "project": project, "title": "Cast" }));
    assert_eq!(again["boards"][0], pages, "the next document reuses the same board");
    assert!(matches!(session.item(pages, item).kind, ItemKind::Page(_)), "no stray card landed on the board");
}