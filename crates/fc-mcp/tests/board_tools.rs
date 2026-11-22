//! The board tools (`board_duplicate`, `board_info`, `board_icon_suggest`, `board_icon_upload`) and board shortcuts through
//! `item_create`, called over MCP with the result checked in the saved workspace. Their rules are tested in fc-core
//! (`board.rs`, `board_icon.rs`, `board_info.rs`).

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::json;

/// A 1x1 RGBA PNG as base64.
const PNG_1X1_BASE64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGMAAQAABQABDQottAAAAABJRU5ErkJggg==";

fn child(session: &mut Session, parent: u64, name: &str) -> u64 {
    session.ok("board_create", json!({ "parent": parent, "name": name }))["boards"][0].as_u64().unwrap()
}

#[test]
fn board_duplicate_copies_a_board_next_to_the_original() {
    let mut session = Session::new();
    let project = session.project();
    let cellar = child(&mut session, project, "Cellar");
    session.create(cellar, json!({ "Note": { "text": "bones" } }));

    let outcome = session.ok("board_duplicate", json!({ "board": cellar }));

    let copy = outcome["boards"][0].as_u64().unwrap();
    let read = session.ok("board_read", json!({ "board": copy }));
    assert_eq!(read["name"], "Cellar copy");
    assert_eq!(read["path"][0]["id"], project);
    assert_eq!(session.item_count(copy), 1, "the note was copied");
    let tree = session.ok("workspace_tree", json!({}));
    let children: Vec<u64> = tree["result"][0]["children"].as_array().unwrap().iter().map(|c| c["id"].as_u64().unwrap()).collect();
    assert_eq!(children, vec![cellar, copy]);
    let error = session.fail("board_duplicate", json!({ "board": project }));
    assert!(error.contains("project"), "{error}");
}

#[test]
fn board_info_reports_the_automatic_icon_the_summary_and_the_link() {
    let mut session = Session::new();
    let project = session.project();
    let music = child(&mut session, project, "Music");
    session.create(music, json!({ "Note": { "text": "a" } }));
    session.create(music, json!({ "Note": { "text": "b" } }));

    let info = session.ok("board_info", json!({ "board": music }));

    assert_eq!(info["icon"], json!({ "type": "library", "name": "music-notes" }));
    assert_eq!(info["summary_text"], "2 cards");
    assert_eq!(info["link"], format!("fc://board/{music}/music"));
    assert_eq!(info["path"].as_array().unwrap().len(), 2);
    assert!(session.fail("board_info", json!({ "board": 999 })).contains("does not exist"));
}

#[test]
fn board_icon_suggest_lists_what_the_picker_offers() {
    let mut session = Session::new();
    let project = session.project();
    let cellar = child(&mut session, project, "Haunted cellar 2");

    let choices = session.ok("board_icon_suggest", json!({ "board": cellar, "search": "cat" }));

    assert_eq!(choices["suggested"][0], "ghost");
    assert!(choices["per_word"].as_array().unwrap().iter().any(|row| row["word"] == "cellar"));
    assert!(choices["initials"].as_array().unwrap().contains(&json!("HC")));
    assert!(choices["search_results"].as_array().unwrap().contains(&json!("cat")));
    assert!(session.fail("board_icon_suggest", json!({ "board": 999 })).contains("does not exist"));
}

#[test]
fn board_icon_upload_sets_an_image_icon() {
    let mut session = Session::new();
    let project = session.project();
    let file = json!({ "base64": PNG_1X1_BASE64, "name": "ghost.png" });

    let uploaded = session.ok("board_icon_upload", json!({ "board": project, "file": file }));

    let asset = uploaded["asset"].as_str().unwrap().to_owned();
    let read = session.ok("board_read", json!({ "board": project }));
    assert_eq!(read["settings"]["icon"], json!({ "type": "image", "asset": asset }));
    let folder = tempfile::tempdir().unwrap();
    let text = folder.path().join("notes.txt");
    std::fs::write(&text, "boo").unwrap();
    let not_an_image = json!({ "path": text.to_str().unwrap() });
    session.fail("board_icon_upload", json!({ "board": project, "file": not_an_image }));
}

#[test]
fn a_board_shortcut_is_created_with_item_create_and_refused_for_a_missing_board() {
    let mut session = Session::new();
    let project = session.project();
    let attic = child(&mut session, project, "Attic");
    let cellar = child(&mut session, project, "Cellar");

    let shortcut = session.create(cellar, json!({ "BoardShortcut": { "board": attic } }));

    assert_eq!(session.item(cellar, shortcut).kind, ItemKind::BoardShortcut { board: attic });
    let error = session.fail("item_create", json!({ "board": cellar, "kind": { "BoardShortcut": { "board": 999 } } }));
    assert!(error.contains("does not exist"), "{error}");
}
