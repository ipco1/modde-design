//! Tools added with Draft's slides, synced-copy offer and calendar work (`items_sync`, `task_move`...), called over
//! MCP with the result checked in the saved workspace. Their rules are tested in fc-core.

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::json;

fn note_text(session: &Session, board: u64, item: u64) -> String {
    match session.item(board, item).kind {
        ItemKind::Note { text } => text,
        other => panic!("not a note: {other:?}"),
    }
}

#[test]
fn items_sync_makes_a_duplicate_a_synced_copy_of_its_original() {
    let mut session = Session::new();
    let board = session.project();
    let original = session.create(board, json!({ "Note": { "text": "first draft" } }));
    let duplicate = session.ok("items_duplicate", json!({ "board": board, "items": [original] }))["items"][0]
        .as_u64()
        .unwrap();
    assert!(session.item(board, duplicate).synced.is_none());

    session.ok("items_sync", json!({ "board": board, "items": [duplicate], "with": [original] }));
    assert!(session.item(board, duplicate).synced.is_some());
    assert_eq!(session.item(board, duplicate).synced, session.item(board, original).synced);

    session.ok("item_update", json!({ "board": board, "item": duplicate, "text": "final" }));
    assert_eq!(note_text(&session, board, original), "final");
}

#[test]
fn items_sync_refuses_lists_that_do_not_pair_up() {
    let mut session = Session::new();
    let board = session.project();
    let first = session.create(board, json!({ "Note": { "text": "a" } }));
    let second = session.create(board, json!({ "Note": { "text": "b" } }));
    let unequal = session.fail("items_sync", json!({ "board": board, "items": [first, second], "with": [first] }));
    assert!(unequal.contains("same length"), "{unequal}");
    let itself = session.fail("items_sync", json!({ "board": board, "items": [first], "with": [first] }));
    assert!(itself.contains("not with itself"), "{itself}");
    assert!(session.item(board, first).synced.is_none());
}
