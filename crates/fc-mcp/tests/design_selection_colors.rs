//! MCP parity for the Design properties panel's Selection colors: `selection_colors_read` lists what a frame paints
//! with, `paint_replace_color` swaps one colour everywhere in it (one undo step).

use crate::common::Session;
use serde_json::{Value, json};

fn design_space(session: &mut Session) -> u64 {
    let parent = session.project();
    session.ok("board_create", json!({ "parent": parent, "name": "Design", "kind": "Design" }))["boards"][0]
        .as_u64()
        .unwrap()
}

fn colors(session: &mut Session, board: u64, frame: u64) -> Vec<(String, u64)> {
    let read = session.ok("selection_colors_read", json!({ "board": board, "items": [frame] }));
    let list: &Vec<Value> = read["colors"].as_array().unwrap();
    list.iter().map(|entry| (entry["hex"].as_str().unwrap().to_owned(), entry["uses"].as_u64().unwrap())).collect()
}

#[test]
fn a_frames_colours_are_listed_and_one_can_be_replaced_in_a_single_step() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let ops = json!([
        { "op": "insert", "node": { "type": "frame", "key": "page", "fill": "#FFFFFF", "children": [
            { "type": "rect", "key": "a", "fill": "#D9D9D9", "stroke": "#FF0000", "stroke_width": 2 },
            { "type": "ellipse", "key": "b", "fill": "#D9D9D9" }
        ] } },
        { "op": "insert", "node": { "type": "rect", "key": "outside", "fill": "#D9D9D9", "x": 900 } }
    ]);
    let names = session.ok("design_apply", json!({ "board": board, "ops": ops }))["names"].clone();
    let frame = names["page"].as_u64().unwrap();

    let before = colors(&mut session, board, frame);
    assert_eq!(
        before,
        vec![("#FFFFFF".to_owned(), 1), ("#D9D9D9".to_owned(), 2), ("#FF0000".to_owned(), 1)],
        "{before:?}"
    );

    let replace = json!({ "board": board, "items": [frame], "from": [217, 217, 217, 255], "to": [0, 102, 187, 255] });
    session.ok("history_checkpoint", json!({}));
    session.ok("paint_replace_color", replace);
    session.ok("history_checkpoint", json!({}));
    let after = colors(&mut session, board, frame);
    assert_eq!(after[1], ("#0066BB".to_owned(), 2), "{after:?}");
    let outside = session.ok("selection_colors_read", json!({ "board": board, "items": [names["outside"]] }));
    assert_eq!(outside["colors"][0]["hex"], "#D9D9D9", "a layer outside the selection is untouched");

    session.ok("history_undo", json!({}));
    assert_eq!(colors(&mut session, board, frame), before, "one undo restores every layer");

    let missing = json!({ "board": board, "items": [frame], "from": [1, 2, 3, 255], "to": [0, 0, 0, 255] });
    assert!(session.fail("paint_replace_color", missing).contains("paints nothing"));
}
