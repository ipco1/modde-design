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

    let at = json!({ "x": 0, "y": 0 });
    let outcome = session.ok("board_move_items", json!({ "from": board, "items": [note], "to": cellar, "at": at }));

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

/// Notes centred at `xs` on one line, 100 × 60 each, their ids in that order.
fn notes_at(session: &mut Session, board: u64, xs: &[f32]) -> Vec<u64> {
    let mut ids = Vec::new();
    for x in xs {
        let args = json!({
            "board": board,
            "kind": { "Note": { "text": "" } },
            "pos": { "x": x, "y": 30.0 },
            "size": { "x": 100.0, "y": 60.0 },
        });
        ids.push(session.ok("item_create", args)["items"][0].as_u64().unwrap());
    }
    ids
}

fn left_edge(session: &Session, board: u64, item: u64) -> f32 {
    session.item(board, item).transform.aabb().min.x
}

#[test]
fn arrange_distribute_spreads_the_middle_item_evenly() {
    let mut session = Session::new();
    let board = session.project();
    let ids = notes_at(&mut session, board, &[50.0, 200.0, 650.0]);
    session.ok("arrange_distribute", json!({ "board": board, "items": ids, "axis": "horizontal" }));
    assert_eq!(left_edge(&session, board, ids[1]), 300.0);
}

#[test]
fn arrange_layout_masonry_gives_every_item_the_column_width() {
    let mut session = Session::new();
    let board = session.project();
    let ids = notes_at(&mut session, board, &[50.0, 400.0, 800.0]);
    let args = json!({ "board": board, "items": ids, "shape": "masonry", "columns": 2, "column_width": 240 });
    session.ok("arrange_layout", args);
    for id in &ids {
        assert_eq!(session.item(board, *id).transform.size.x, 240.0);
    }
    let error = session.fail("arrange_layout", json!({ "board": board, "items": [ids[0]], "shape": "row" }));
    assert!(error.contains("two or more"), "{error}");
}

#[test]
fn arrange_swap_exchanges_two_places() {
    let mut session = Session::new();
    let board = session.project();
    let ids = notes_at(&mut session, board, &[50.0, 650.0]);
    session.ok("arrange_swap", json!({ "board": board, "items": ids }));
    assert_eq!(left_edge(&session, board, ids[0]), 600.0);
    assert_eq!(left_edge(&session, board, ids[1]), 0.0);
}

#[test]
fn arrange_make_room_pushes_an_overlapping_neighbour_aside() {
    let mut session = Session::new();
    let board = session.project();
    let ids = notes_at(&mut session, board, &[50.0, 120.0]);
    session.ok("arrange_make_room", json!({ "board": board, "item": ids[0], "direction": "row", "gap": 10 }));
    assert_eq!(left_edge(&session, board, ids[1]), 110.0);
}

#[test]
fn arrange_wrap_returns_a_new_wall_holding_the_items() {
    let mut session = Session::new();
    let board = session.project();
    let ids = notes_at(&mut session, board, &[50.0, 650.0]);
    let outcome = session.ok("arrange_wrap", json!({ "board": board, "items": ids, "title": "Fog" }));
    let wall = outcome["items"][0].as_u64().unwrap();
    assert!(matches!(session.item(board, wall).kind, fc_core::ItemKind::Wall { .. }));
    assert_eq!(session.item(board, ids[1]).parent, Some(wall));
}

#[test]
fn arrange_connect_and_disconnect_add_and_remove_links() {
    let mut session = Session::new();
    let board = session.project();
    let ids = notes_at(&mut session, board, &[50.0, 300.0, 600.0]);
    let outcome = session.ok("arrange_connect", json!({ "board": board, "items": ids, "pattern": "cycle" }));
    assert_eq!(outcome["links"].as_array().unwrap().len(), 3);
    session.ok("arrange_disconnect", json!({ "board": board, "items": [ids[0]] }));
    let read = session.ok("board_read", json!({ "board": board }));
    assert_eq!(read["links"].as_array().map(Vec::len), Some(1), "{read}");
}

#[test]
fn arrange_convert_turns_a_note_into_a_page() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "# Plot\nOnce upon" } }));
    let outcome = session.ok("arrange_convert", json!({ "board": board, "items": [note], "to": "page" }));
    assert_eq!(outcome["items"][0].as_u64(), Some(note));
    let fc_core::ItemKind::Page(page) = session.item(board, note).kind else { panic!("not a page") };
    assert_eq!((page.title.as_str(), page.content.as_str()), ("Plot", "Once upon"));
    let error = session.fail("arrange_convert", json!({ "board": board, "items": [note], "to": "kanban" }));
    assert!(error.contains("can't convert"), "{error}");
}
