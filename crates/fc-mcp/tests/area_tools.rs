//! The tools of the area command families (`board_*`, `items_*`, `arrange_*`), called over MCP with the result
//! checked in the saved workspace. Their rules are tested in fc-core (`board.rs`, `items.rs`, `arrange.rs`).

mod common;

use common::Session;
use serde_json::json;

#[test]
fn board_move_items_moves_a_note_into_a_child_board() {
    let mut session = Session::new();
    let board = session.project();
    let cellar = session.ok("board_create", json!({ "parent": board, "name": "Cellar" }))["boards"][0].clone();
    let note = session.create(board, json!({ "Note": { "text": "bones" } }));
    let before = session.item_count(board);

    let outcome = session.ok("board_move_items", json!({ "from": board, "items": [note], "to": cellar }));

    assert_eq!(session.item_count(board), before - 1);
    let moved = outcome["items"][0].as_u64().unwrap();
    let cellar = cellar.as_u64().unwrap();
    assert!(matches!(session.item(cellar, moved).kind, fc_core::ItemKind::Note { text } if text == "bones"));
    let error = session.fail("board_move_items", json!({ "from": board, "items": [note], "to": cellar }));
    assert!(error.contains("does not exist"), "{error}");
}

#[test]
fn items_lock_locks_and_a_locked_item_refuses_to_move() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "fixed" } }));
    session.ok("items_lock", json!({ "board": board, "items": [note], "is_locked": true }));
    assert!(session.item(board, note).is_locked);
    let moves = json!([{ "item": note, "pos": { "x": 50, "y": 0 } }]);
    let error = session.fail("items_move", json!({ "board": board, "moves": moves }));
    assert!(error.contains("locked"), "{error}");
    session.ok("items_lock", json!({ "board": board, "items": [note], "is_locked": false }));
    session.ok("items_move", json!({ "board": board, "moves": moves }));
}

#[test]
fn arrange_align_lines_up_top_edges() {
    let mut session = Session::new();
    let board = session.project();
    let create = |pos: serde_json::Value| json!({ "board": board, "kind": { "Note": { "text": "" } }, "pos": pos });
    let high = session.ok("item_create", create(json!({ "x": 0, "y": 0 })))["items"][0].clone();
    let low = session.ok("item_create", create(json!({ "x": 400, "y": 300 })))["items"][0].clone();
    session.ok("arrange_align", json!({ "board": board, "items": [high, low], "edge": "top" }));
    let top = |session: &Session, id: &serde_json::Value| session.item(board, id.as_u64().unwrap()).transform.aabb().min.y;
    assert_eq!(top(&session, &high), top(&session, &low));
}
