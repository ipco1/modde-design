//! `item_update`'s `shape`: the selection bar's Shape list turns a rectangle, ellipse, polygon or star into another
//! of them (its rules are tested in fc-core).

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::json;

#[test]
fn item_update_turns_a_rectangle_into_a_star_and_refuses_a_note() {
    let mut session = Session::new();
    let board = session.project();
    let shape = session.create(board, json!({ "Rect": { "radius": 0.0 } }));
    session.ok("item_update", json!({ "board": board, "item": shape, "shape": "star" }));
    assert!(matches!(session.item(board, shape).kind, ItemKind::Polygon(polygon) if polygon.is_star()));

    let note = session.create(board, json!({ "Note": { "text": "a" } }));
    session.fail("item_update", json!({ "board": board, "item": note, "shape": "ellipse" }));
}
