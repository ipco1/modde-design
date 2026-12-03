//! The timeline's gestures over MCP (Motion, track "timeline interaction"): the time grid, typing a key's time,
//! stretching a layer bar's end and dragging a layer row are operations an agent sends (`time_grid_set`,
//! `keys_move`, `keys_scale` with `layer_timing_update`, `design_move`).

mod common;

use common::Session;
use serde_json::{Value, json};

/// A design space with a 400 × 300 screen holding three rectangles, animated for 2000 ms at 30 fps.
fn screen(session: &mut Session) -> (u64, Value) {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    let board = space["boards"][0].as_u64().unwrap();
    let rect = |key: &str, y: u32| {
        json!({ "type": "rect", "key": key, "name": key, "x": 10, "y": y, "width": 50,
        "height": 20, "fill": "#2563EB" })
    };
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "screen", "name": "Screen", "width": 400,
        "height": 300, "fill": "#FAFAF9", "children": [rect("a", 10), rect("b", 60), rect("c", 110)] } }]);
    let applied = session.ok("design_apply", json!({ "board": board, "ops": ops }));
    session.ok("history_checkpoint", json!({}));
    session.ok("composition_create", json!({ "board": board, "frame": "@screen", "duration_ms": 2000, "fps": 30 }));
    (board, applied["names"].clone())
}

fn keys_of(session: &mut Session, board: u64, node: &str) -> Vec<f64> {
    let read = session.ok("timeline_read", json!({ "board": board, "nodes": [node], "properties": ["opacity"] }));
    let keys = read["compositions"][0]["layers"][0]["tracks"][0]["keys"].as_array().cloned();
    let keys = keys.unwrap_or_else(|| panic!("no keys in {read}"));
    keys.iter().map(|key| key["time_ms"].as_f64().unwrap()).collect()
}

#[test]
fn time_grid_set_chooses_the_step_or_turns_the_grid_off_and_timeline_read_shows_it() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    let read = session.ok("timeline_read", json!({ "board": board, "include_keys": false }));
    assert!(read["compositions"][0].get("time_grid").is_none(), "the default grid is not listed");
    session.ok("time_grid_set", json!({ "board": board, "grid": { "frames": 5 } }));
    let read = session.ok("timeline_read", json!({ "board": board, "include_keys": false }));
    assert_eq!(read["compositions"][0]["time_grid"], json!({ "frames": 5 }));
    session.ok("time_grid_set", json!({ "board": board, "grid": "off" }));
    let read = session.ok("composition_list", json!({ "board": board }));
    assert_eq!(read["compositions"][0]["time_grid"], "off");
    let refused = session.fail("time_grid_set", json!({ "board": board, "grid": { "frames": 0 } }));
    assert!(refused.contains("grid step"), "{refused}");
}

#[test]
fn a_key_moves_to_a_time_between_frames_whatever_the_grid_says() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    session.ok(
        "keys_set",
        json!({ "board": board, "nodes": ["@a"], "property": "opacity", "keys": [
        { "time_ms": 0, "value": 0 }, { "time_ms": 400, "value": 1 }] }),
    );
    session.ok("time_grid_set", json!({ "board": board, "grid": "off" }));
    session.ok(
        "keys_move",
        json!({ "board": board, "nodes": ["@a"], "property": "opacity", "start_ms": 399,
        "end_ms": 401, "by_ms": 12.5 }),
    );
    assert_eq!(keys_of(&mut session, board, "@a"), [0.0, 412.5]);
}

#[test]
fn stretching_a_bars_end_scales_its_keys_and_moves_the_out_point_in_one_undo_step() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    session.ok(
        "keys_set",
        json!({ "board": board, "nodes": ["@a"], "property": "opacity", "keys": [
        { "time_ms": 200, "value": 0 }, { "time_ms": 600, "value": 1 }] }),
    );
    session.ok("layer_timing_update", json!({ "board": board, "nodes": ["@a"], "in_ms": 200, "out_ms": 600 }));
    session.ok("history_checkpoint", json!({}));
    // Alt+drag the out end from 600 to 1000: the in point stays, the keys stretch by 2.
    session.ok(
        "motion_apply",
        json!({ "board": board, "ops": [
        { "op": "keys_scale", "nodes": ["@a"], "factor": 2, "anchor": 200 },
        { "op": "layer_timing_update", "nodes": ["@a"], "out_ms": 1000 }] }),
    );
    assert_eq!(keys_of(&mut session, board, "@a"), [200.0, 1000.0]);
    let read = session.ok("timeline_read", json!({ "board": board, "nodes": ["@a"] }));
    let layer = &read["compositions"][0]["layers"][0];
    assert_eq!((layer["in_ms"].as_f64(), layer["out_ms"].as_f64()), (Some(200.0), Some(1000.0)), "{layer}");
    session.ok("history_undo", json!({}));
    assert_eq!(keys_of(&mut session, board, "@a"), [200.0, 600.0]);
}

#[test]
fn dragging_a_layer_row_over_another_reorders_it_with_design_move() {
    let mut session = Session::new();
    let (board, names) = screen(&mut session);
    let order = |session: &mut Session| -> Vec<u64> {
        let read = session.ok("design_read", json!({ "board": board, "node": "@screen", "depth": 1 }));
        let children = read["nodes"][0]["children"].as_array().unwrap_or_else(|| panic!("no children in {read}"));
        children.iter().map(|child| child.as_u64().unwrap()).collect()
    };
    let (a, b, c) = (names["a"].as_u64().unwrap(), names["b"].as_u64().unwrap(), names["c"].as_u64().unwrap());
    assert_eq!(order(&mut session), [a, b, c]);
    session.ok("design_move", json!({ "board": board, "items": [a], "slot": { "in_front_of": c } }));
    assert_eq!(order(&mut session), [b, c, a]);
}
