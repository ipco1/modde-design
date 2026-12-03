//! Tools added with Draft's slides, synced-copy offer, preferences and presenting work: `items_sync` is called over
//! MCP with the result checked in the saved workspace (its rules are tested in fc-core); the live-only `prefs_set`
//! and `present` are checked through their schemas and their offline refusal.

mod common;

use common::Session;
use fc_core::ItemKind;
use fc_mcp::NOT_RUNNING;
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

#[test]
fn items_sync_refuses_items_of_different_kinds() {
    let mut session = Session::new();
    let board = session.project();
    let text = session.create(board, json!({ "Note": { "text": "a" } }));
    let todo = session.create(board, json!({ "Todo": {} }));
    let refusal = session.fail("items_sync", json!({ "board": board, "items": [text], "with": [todo] }));
    assert!(refusal.contains("same kind"), "{refusal}");
    assert!(matches!(session.item(board, text).kind, ItemKind::Note { .. }), "the note stays a note");
    assert!(session.item(board, text).synced.is_none());
}

#[test]
fn items_sync_refuses_frames_zones_and_items_synced_copy_refuses_them_too() {
    let mut session = Session::new();
    let board = session.project();
    for kind in [json!({ "Frame": {} }), json!({ "Zone": {} })] {
        let first = session.create(board, kind.clone());
        let second = session.create(board, kind);
        let sync = session.fail("items_sync", json!({ "board": board, "items": [second], "with": [first] }));
        assert!(sync.contains("can't be synced"), "{sync}");
        let copy = session.fail("items_synced_copy", json!({ "board": board, "items": [first] }));
        assert!(copy.contains("can't have synced copies"), "{copy}");
        assert!(session.item(board, second).synced.is_none());
    }
}

fn schema_of(session: &mut Session, tool: &str) -> String {
    let listed = session.rpc("tools/list", json!({}));
    let found = listed["result"]["tools"].as_array().unwrap().iter().find(|listed| listed["name"] == tool).cloned();
    found.unwrap_or_else(|| panic!("{tool} is not listed"))["inputSchema"].to_string()
}

#[test]
fn prefs_set_offers_the_duplicate_drawing_and_slide_preferences() {
    let mut session = Session::new();
    let schema = schema_of(&mut session, "prefs_set");
    for field in ["offers_synced_copy_on_duplicate", "draws_with_ink_effect", "draws_with_magnet", "slide_transition"] {
        assert!(schema.contains(field), "{field} in {schema}");
    }
    for transition in ["glide", "fade", "cut"] {
        assert!(schema.contains(transition), "{transition} in {schema}");
    }
}

#[test]
fn present_can_present_one_free_wall_and_needs_the_running_app() {
    let mut session = Session::new();
    let schema = schema_of(&mut session, "present");
    assert!(schema.contains("\"wall\""), "the wall mode in {schema}");
    assert!(schema.contains("\"item\""), "the wall to present in {schema}");
    let board = session.project();
    let wall = json!({ "mode": "wall", "item": board });
    assert_eq!(session.fail("present", wall), NOT_RUNNING);
}
