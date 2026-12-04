//! Comments at an instant (MO24) over MCP: `comment_start` and `comment_anchor` carry a `time`, `comment_list` says
//! it, and replies, resolving and undo are the board comments' own tools. The rules are tested in fc-core
//! (`kinds/comment/time_tests.rs`).


use crate::common::Session;
use serde_json::{Value, json};

/// A design space with a 400 × 300 screen animated for 2 s (the sidebar slides in); returns (board, names).
fn animated(session: &mut Session) -> (u64, Value) {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    let board = space["boards"][0].as_u64().unwrap();
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "screen", "name": "Screen", "width": 400,
        "height": 300, "layout": "horizontal", "fill": "#FAFAF9", "children": [
            { "type": "frame", "key": "sidebar", "name": "Sidebar", "width": 100, "height": "fill", "fill": "#E7E5E4" }
        ]}}]);
    let applied = session.ok("design_apply", json!({ "board": board, "ops": ops }));
    let motion = json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "@screen", "duration_ms": 2000, "fps": 30 },
        { "op": "animate", "nodes": ["@sidebar"], "style": ["fade_in", "slide_in"], "side": "left", "distance": 24,
          "duration_ms": 500 }
    ]});
    session.ok("motion_apply", motion);
    session.ok("history_checkpoint", json!({}));
    (board, applied["names"].clone())
}

fn thread_summary(session: &mut Session, board: u64, card: u64) -> Value {
    let list = session.ok("comment_list", json!({ "board": board }));
    let found = list["threads"].as_array().unwrap().iter().find(|thread| thread["thread"] == card);
    found.unwrap_or_else(|| panic!("no thread {card}: {list}")).clone()
}

#[test]
fn a_comment_at_an_instant_is_listed_with_its_time_point_and_layer_and_takes_replies() {
    let mut session = Session::new();
    let (board, names) = animated(&mut session);
    let (screen, sidebar) = (names["screen"].as_u64().unwrap(), names["sidebar"].as_u64().unwrap());
    let started = session.ok("comment_start", json!({
        "board": board, "item": screen, "text": "Too slow @kiro",
        "spot": { "x": 0.25, "y": 0.5 },
        "time": { "at_ms": 500, "end_ms": 900, "layer": sidebar }
    }));
    let card = started["items"][0].as_u64().unwrap();
    let summary = thread_summary(&mut session, board, card);
    assert_eq!(summary["anchor"], screen);
    assert_eq!(summary["time"], json!({ "composition": screen, "at_ms": 500.0, "end_ms": 900.0, "layer": sidebar }));
    assert_eq!(summary["spot"], json!({ "x": 0.25, "y": 0.5 }));
    assert_eq!(summary["mentions"], json!(["kiro"]));

    session.ok("comment_add", json!({ "board": board, "item": card, "text": "Agreed" }));
    session.ok("comment_resolve", json!({ "board": board, "item": card, "is_resolved": true }));
    let summary = thread_summary(&mut session, board, card);
    assert_eq!((summary["message_count"].as_u64(), summary["is_resolved"].as_bool()), (Some(2), Some(true)));

    // Moving it in time is `comment_anchor` with the same target; leaving `time` out makes it a plain comment.
    session.ok("comment_anchor", json!({ "board": board, "item": card, "target": screen, "time": { "at_ms": 1200 } }));
    assert_eq!(thread_summary(&mut session, board, card)["time"]["at_ms"], 1200.0);
    session.ok("comment_anchor", json!({ "board": board, "item": card, "target": screen }));
    assert!(thread_summary(&mut session, board, card).get("time").is_none());
}

#[test]
fn a_comment_past_the_end_or_on_a_frame_without_a_composition_is_a_tool_error_that_changes_nothing() {
    let mut session = Session::new();
    let (board, names) = animated(&mut session);
    let screen = names["screen"].as_u64().unwrap();
    let past = session.fail("comment_start", json!({
        "board": board, "item": screen, "text": "x", "time": { "at_ms": 5000 } }));
    assert!(past.contains("past its end"), "{past}");
    let sidebar = names["sidebar"].as_u64().unwrap();
    let not_a_composition = session.fail("comment_start", json!({
        "board": board, "item": sidebar, "text": "x", "time": { "at_ms": 100 } }));
    assert!(not_a_composition.contains("composition"), "{not_a_composition}");
    let list = session.ok("comment_list", json!({ "board": board }));
    assert_eq!(list["threads"], json!([]));
}

#[test]
fn a_timed_comment_is_undone_with_one_step() {
    let mut session = Session::new();
    let (board, names) = animated(&mut session);
    let screen = names["screen"].as_u64().unwrap();
    session.ok("comment_start", json!({ "board": board, "item": screen, "text": "x", "time": { "at_ms": 100 } }));
    session.ok("history_checkpoint", json!({}));
    session.ok("history_undo", json!({}));
    assert_eq!(session.ok("comment_list", json!({ "board": board }))["threads"], json!([]));
}
