//! The connector and drawing tools (DR5.16, DR5.17) over MCP, checked in the saved workspace.

mod common;

use common::Session;
use fc_core::link::Endpoint;
use fc_core::{ItemKind, v2};
use serde_json::json;

fn drawing_strokes(session: &Session, board: u64, item: u64) -> usize {
    match session.item(board, item).kind {
        ItemKind::Drawing(drawing) => drawing.strokes.len(),
        other => panic!("not a drawing: {other:?}"),
    }
}

#[test]
fn link_reconnect_moves_an_end_to_a_free_point_and_onto_another_card() {
    let mut session = Session::new();
    let board = session.project();
    let hall = session.create(board, json!({ "Note": { "text": "hall" } }));
    let attic = session.create(board, json!({ "Note": { "text": "attic" } }));
    let cellar = session.create(board, json!({ "Note": { "text": "cellar" } }));
    let link = session.ok("link_create", json!({ "board": board, "from": hall, "to": attic }))["links"][0].clone();

    let free = json!({ "board": board, "link": link, "end": "end", "to": { "point": { "x": 40, "y": 400 } } });
    session.ok("link_reconnect", free);
    let onto = json!({ "board": board, "link": link, "end": "start", "to": { "item": cellar, "anchor": "left" } });
    session.ok("link_reconnect", onto);
    let view = session.ok("board_read", json!({ "board": board }));
    let saved: fc_core::Link = serde_json::from_value(view["links"][0].clone()).unwrap();
    assert_eq!(saved.from, Endpoint::Item { item: cellar, anchor: fc_core::link::Anchor::Left });
    assert_eq!(saved.to, Endpoint::Point { point: v2(40.0, 400.0) });

    let same = json!({ "board": board, "link": link, "end": "end", "to": { "item": cellar } });
    assert!(session.fail("link_reconnect", same).contains("two different items"));
}

#[test]
fn drawing_erase_cuts_part_of_a_stroke_and_a_hidden_drawing_is_flagged() {
    let mut session = Session::new();
    let board = session.project();
    let drawing = session.create(board, json!({ "Drawing": {} }));
    let points: Vec<_> = (0..=10).map(|step| json!({ "x": step * 10, "y": 0 })).collect();
    let stroke = json!({ "points": points, "color": [0, 0, 0, 255], "width": 2 });
    session.ok("drawing_stroke_add", json!({ "board": board, "item": drawing, "stroke": stroke }));

    let eraser = json!([{ "x": 50, "y": -20 }, { "x": 50, "y": 20 }]);
    let erase = json!({ "board": board, "item": drawing, "path": eraser, "radius": 4, "mode": "part" });
    session.ok("drawing_erase", erase);
    assert_eq!(drawing_strokes(&session, board, drawing), 2, "the stroke is split in two");

    session.ok("drawing_update", json!({ "board": board, "item": drawing, "is_hidden": true }));
    assert!(session.item(board, drawing).is_hidden);

    let everything = json!([{ "x": 0, "y": 0 }, { "x": 100, "y": 0 }]);
    let erase_all = json!({ "board": board, "item": drawing, "path": everything, "radius": 4, "mode": "strokes" });
    session.ok("drawing_erase", erase_all);
    assert_eq!(session.item_count(board), 0, "an emptied drawing is deleted");
}

#[test]
fn a_sketch_is_created_with_a_frame_and_keeps_its_size() {
    let mut session = Session::new();
    let board = session.project();
    let kind = json!({ "Drawing": { "has_frame": true } });
    let create = json!({ "board": board, "kind": kind, "size": { "x": 320, "y": 240 } });
    let sketch = session.ok("item_create", create)["items"][0].as_u64().unwrap();
    let stroke = json!({ "points": [{ "x": 0, "y": 0 }, { "x": 10, "y": 10 }], "color": [0, 0, 0, 255], "width": 2 });
    session.ok("drawing_stroke_add", json!({ "board": board, "item": sketch, "stroke": stroke }));
    assert_eq!(session.item(board, sketch).transform.size, v2(320.0, 240.0));
}
