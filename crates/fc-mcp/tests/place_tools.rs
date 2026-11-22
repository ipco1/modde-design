//! The `place_*` tools (create next, scale together, same size) and `items_find`, called over MCP with the result
//! checked in the saved workspace. Their rules are tested in fc-core (`place/tests.rs`, `select.rs`).

mod common;

use common::Session;
use serde_json::{Value, json};

fn note_at(session: &mut Session, board: u64, x: f32, y: f32) -> u64 {
    let create = json!({ "board": board, "kind": { "Note": { "text": "" } }, "pos": { "x": x, "y": y } });
    session.ok("item_create", create)["items"][0].as_u64().unwrap()
}

#[test]
fn place_next_adds_a_linked_note_to_the_right() {
    let mut session = Session::new();
    let board = session.project();
    let source = note_at(&mut session, board, 0.0, 0.0);

    let outcome = session.ok("place_next", json!({ "board": board, "item": source, "connect": true }));

    let created = outcome["items"][0].as_u64().unwrap();
    assert!(matches!(session.item(board, created).kind, fc_core::ItemKind::Note { .. }));
    let source_box = session.item(board, source).transform.aabb();
    let created_box = session.item(board, created).transform.aabb();
    assert!(created_box.min.x > source_box.max.x, "{created_box:?} right of {source_box:?}");
    assert_eq!(created_box.min.y, source_box.min.y);
    assert_eq!(outcome["links"].as_array().map(Vec::len), Some(1));
}

#[test]
fn place_next_refuses_an_image_and_says_to_duplicate() {
    let mut session = Session::new();
    let board = session.project();
    let image = session.create(board, json!({ "Media": { "asset": "a.png", "media": "Image" } }));
    let before = session.item_count(board);
    let error = session.fail("place_next", json!({ "board": board, "item": image }));
    assert!(error.contains("duplicate"), "{error}");
    assert_eq!(session.item_count(board), before);
}

#[test]
fn place_scale_doubles_two_notes_from_the_anchor() {
    let mut session = Session::new();
    let board = session.project();
    let left = note_at(&mut session, board, 100.0, 0.0);
    let right = note_at(&mut session, board, 500.0, 0.0);
    let width_before = session.item(board, right).transform.size.x;

    let scale = json!({ "board": board, "items": [left, right], "scale": 2.0, "anchor": { "x": 0, "y": 0 } });
    session.ok("place_scale", scale);

    assert_eq!(session.item(board, left).transform.pos.x, 200.0);
    assert_eq!(session.item(board, right).transform.pos.x, 1000.0);
    assert_eq!(session.item(board, right).transform.size.x, width_before * 2.0);
}

#[test]
fn place_match_size_gives_two_shapes_the_largest_width() {
    let mut session = Session::new();
    let board = session.project();
    let shape = |x: f32, width: f32| {
        json!({
            "board": board,
            "kind": "Ellipse",
            "pos": { "x": x, "y": 0 },
            "size": { "x": width, "y": 50 },
        })
    };
    let narrow = session.ok("item_create", shape(0.0, 100.0))["items"][0].as_u64().unwrap();
    let wide = session.ok("item_create", shape(500.0, 300.0))["items"][0].as_u64().unwrap();

    session.ok("place_match_size", json!({ "board": board, "items": [narrow, wide], "dimension": "width" }));

    assert_eq!(session.item(board, narrow).transform.size.x, 300.0);
    assert_eq!(session.item(board, narrow).transform.size.y, 50.0);
}

#[test]
fn items_find_lists_the_notes_of_a_board_by_kind() {
    let mut session = Session::new();
    let board = session.project();
    let first = note_at(&mut session, board, 0.0, 0.0);
    let second = note_at(&mut session, board, 400.0, 0.0);
    session.create(board, json!("Ellipse"));

    let found = session.ok("items_find", json!({ "board": board, "kind": "note" }));

    let ids: Vec<u64> = ids_of(&found);
    assert_eq!(ids, vec![first, second]);
}

/// The ids in a tool's JSON result, whether it is a bare array or wrapped in an object.
fn ids_of(found: &Value) -> Vec<u64> {
    let list = found.as_array().or_else(|| found.as_object().and_then(|object| object.values().next()?.as_array()));
    list.expect("a list of ids").iter().filter_map(Value::as_u64).collect()
}
