//! The anchor point, squash and stretch and the composition's size over MCP (MO2.1.4, MO9.1, MO1.4). The rules are
//! tested in fc-core (`motion/anchor_tests.rs`).

mod common;

use common::Session;
use serde_json::{Value, json};

/// A design space with an 800 × 400 stage holding a 40 × 20 plane centred on (400, 200).
fn stage(session: &mut Session) -> u64 {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    let board = space["boards"][0].as_u64().unwrap();
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "stage", "name": "Stage", "width": 800,
        "height": 400, "fill": "#000000", "children": [
            { "type": "rect", "key": "plane", "name": "Plane", "x": 380, "y": 190, "width": 40, "height": 20 }] } }]);
    session.ok("design_apply", json!({ "board": board, "ops": ops }));
    session.ok("history_checkpoint", json!({}));
    board
}

fn centre(read: &Value, frame: usize) -> (f64, f64) {
    let node = &read["frames"][frame]["nodes"][0];
    (node["x"].as_f64().unwrap(), node["y"].as_f64().unwrap())
}

#[test]
fn layer_anchor_set_makes_a_node_turn_around_the_point_and_timeline_read_shows_it() {
    let mut session = Session::new();
    let board = stage(&mut session);
    session.ok("motion_apply", json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "@stage", "duration_ms": 1000, "fps": 30 },
        { "op": "keys_set", "nodes": ["@plane"], "property": "rotation", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 90 }] }] }));
    session.ok("layer_anchor_set", json!({ "board": board, "nodes": ["@plane"], "x": 420, "y": 200 }));
    let read = session.ok("composition_pose_read", json!({ "board": board, "time_ms": [0, 1000] }));
    assert_eq!(centre(&read, 0), (400.0, 200.0), "the node doesn't move where it isn't turned");
    assert_eq!(centre(&read, 1), (420.0, 180.0), "a quarter turn around its right edge");
    let timeline = session.ok("timeline_read", json!({ "board": board, "include_keys": false }));
    let layer = &timeline["compositions"][0]["layers"][0];
    assert_eq!(layer["anchor_x"], 20.0);
    assert!(layer.get("anchor_y").is_none(), "an anchor on the centre line is left out");
    session.ok("layer_anchor_set", json!({ "board": board, "nodes": ["@plane"], "is_centered": true }));
    let read = session.ok("composition_pose_read", json!({ "board": board, "time_ms": [1000] }));
    assert_eq!(centre(&read, 0), (400.0, 200.0));
}

#[test]
fn layer_anchor_set_keeps_a_turned_node_in_place_with_offset_keys_and_refuses_bad_calls() {
    let mut session = Session::new();
    let board = stage(&mut session);
    session.ok("motion_apply", json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "@stage", "duration_ms": 1000, "fps": 30 },
        { "op": "keys_set", "nodes": ["@plane"], "property": "rotation", "keys": [
            { "time_ms": 0, "value": 90 }] }] }));
    session.ok("layer_anchor_set", json!({ "board": board, "nodes": ["@plane"], "x": 450, "y": 260 }));
    let read = session.ok("composition_pose_read", json!({ "board": board, "time_ms": [0] }));
    assert_eq!(centre(&read, 0), (400.0, 200.0), "the node stays where it showed");
    let timeline = session.ok("timeline_read", json!({ "board": board, "include_keys": false }));
    let properties = &timeline["compositions"][0]["layers"][0]["properties"];
    assert!(properties.as_array().unwrap().contains(&json!("x")), "{properties}");
    let error = session.fail("layer_anchor_set", json!({ "board": board, "nodes": ["@plane"] }));
    assert!(error.contains("give x and y"), "{error}");
}

#[test]
fn the_new_properties_are_keyable_and_checked_and_the_composition_resizes_its_frame() {
    let mut session = Session::new();
    let board = stage(&mut session);
    session.ok("composition_create", json!({ "board": board, "frame": "@stage" }));
    for property in ["scale_x", "scale_y", "anchor_x", "anchor_y"] {
        let value = if property.starts_with("scale") { 2.0 } else { 5.0 };
        session.ok("keys_set", json!({ "board": board, "nodes": ["@plane"], "property": property,
            "keys": [{ "time_ms": 0, "value": value }] }));
    }
    let timeline = session.ok("timeline_read", json!({ "board": board, "include_keys": false }));
    let properties = &timeline["compositions"][0]["layers"][0]["properties"];
    assert_eq!(properties, &json!(["scale_x", "scale_y", "anchor_x", "anchor_y"]));
    let error = session.fail("keys_set", json!({ "board": board, "nodes": ["@plane"], "property": "scale_x",
        "keys": [{ "time_ms": 0, "value": -1 }] }));
    assert!(error.contains("scale_x keys go from 0 to"), "{error}");
    session.ok("composition_update", json!({ "board": board, "width": 1280, "height": 720 }));
    let design = session.ok("design_read", json!({ "board": board, "node": "@stage" }));
    let text = design.to_string();
    assert!(text.contains("1280") && text.contains("720"), "{text}");
}
