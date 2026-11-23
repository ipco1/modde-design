//! The trash tools (`trash_*`), called over MCP with the result checked in the saved workspace. Their rules are
//! tested in fc-core (`trash/tests.rs`).

mod common;

use common::Session;
use serde_json::json;

#[test]
fn items_delete_puts_the_note_in_the_trash_and_trash_restore_brings_it_back() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "bones" } }));
    session.ok("items_delete", json!({ "board": board, "items": [note] }));
    assert_eq!(session.item_count(board), 0);

    let rows = session.ok("trash_list", json!({}))["result"].clone();
    assert_eq!(rows[0]["label"], "Note “bones”");
    assert_eq!(rows[0]["deleted"]["by"], json!({ "type": "agent", "client": "kiro" }));
    assert_eq!(rows[0]["restores_to"], "original_place");
    let by_me = session.ok("trash_list", json!({ "deleted_by": "me" }))["result"].clone();
    assert_eq!(by_me, json!([]), "an agent's delete is under `others`");

    let outcome = session.ok("trash_restore", json!({ "entries": [rows[0]["entry"]] }));
    assert_eq!(outcome["items"], json!([note]));
    assert!(matches!(session.item(board, note).kind, fc_core::ItemKind::Note { text } if text == "bones"));
}

#[test]
fn board_delete_of_a_project_can_be_restored_and_trash_empty_forgets_for_good() {
    let mut session = Session::new();
    let project = session.project();
    session.ok("board_delete", json!({ "board": project }));
    let entry = session.ok("trash_list", json!({ "project": project }))["result"][0]["entry"].clone();
    session.ok("trash_restore", json!({ "entries": [entry] }));
    let tree = session.ok("workspace_tree", json!({}));
    assert!(tree.to_string().contains("Manor"), "{tree}");

    session.ok("board_delete", json!({ "board": project }));
    session.ok("trash_empty", json!({ "project": project }));
    assert_eq!(session.ok("trash_list", json!({}))["result"], json!([]));
    let error = session.fail("trash_restore", json!({ "entries": [entry] }));
    assert!(error.contains("does not exist"), "{error}");
}

#[test]
fn trash_delete_removes_one_entry_and_project_update_sets_the_retention() {
    let mut session = Session::new();
    let board = session.project();
    let first = session.create(board, json!({ "Note": { "text": "a" } }));
    let second = session.create(board, json!({ "Note": { "text": "b" } }));
    session.ok("items_delete", json!({ "board": board, "items": [first] }));
    session.ok("items_delete", json!({ "board": board, "items": [second] }));
    let rows = session.ok("trash_list", json!({}))["result"].clone();
    session.ok("trash_delete", json!({ "entries": [rows[0]["entry"]] }));
    assert_eq!(session.ok("trash_list", json!({}))["result"].as_array().unwrap().len(), 1);

    session.ok("project_update", json!({ "project": board, "trash_retention_days": 7 }));
    let row = session.ok("trash_list", json!({}))["result"][0].clone();
    let deleted_at = row["deleted"]["at_ms"].as_u64().unwrap();
    assert_eq!(row["expires_at_ms"].as_u64().unwrap() - deleted_at, 7 * 24 * 60 * 60 * 1_000);
    let error = session.fail("project_update", json!({ "project": board, "trash_retention_days": 0 }));
    assert!(error.contains("retention"), "{error}");
}
