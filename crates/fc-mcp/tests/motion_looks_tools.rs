//! Morph, trim path, gradient stops, property links and saved styles over MCP (Motion MO17, MO19.1, MO15.3-4):
//! each is a tool, `timeline_read` shows them, and `composition_pose_read`/`composition_frame_render` draw them.


use crate::common::Session;
use serde_json::{Value, json};

/// A design space with a 400 × 300 stage holding an ellipse, a gradient rectangle and two plain ones.
fn stage(session: &mut Session) -> u64 {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "Looks", "kind": "Design" }));
    let board = space["boards"][0].as_u64().unwrap();
    let gradient = json!([{ "kind": { "type": "linear", "angle_degrees": 0, "stops": [
        { "at": 0, "color": [255, 0, 0, 255] }, { "at": 1, "color": [0, 0, 255, 255] }] } }]);
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "stage", "name": "Stage", "width": 400,
        "height": 300, "fill": "#FFFFFF", "children": [
        { "type": "ellipse", "key": "dot", "name": "Dot", "x": 50, "y": 50, "width": 100, "height": 100, "stroke": "#000000",
          "stroke_width": 4 },
        { "type": "rect", "key": "box", "name": "Box", "x": 200, "y": 50, "width": 100, "height": 100, "fills": gradient },
        { "type": "rect", "key": "a", "name": "A", "x": 10, "y": 200, "width": 40, "height": 40, "fill": "#2563EB" },
        { "type": "rect", "key": "b", "name": "B", "x": 100, "y": 200, "width": 40, "height": 40, "fill": "#2563EB" }] } }]);
    session.ok("design_apply", json!({ "board": board, "ops": ops }));
    session.ok("history_checkpoint", json!({}));
    session.ok("composition_create", json!({ "board": board, "frame": "@stage", "duration_ms": 1000, "fps": 30 }));
    board
}

fn layer<'a>(read: &'a Value, node: &str) -> &'a Value {
    read["compositions"][0]["layers"]
        .as_array()
        .and_then(|layers| layers.iter().find(|layer| layer["name"] == node))
        .unwrap_or_else(|| panic!("no layer {node} in {read}"))
}

#[test]
fn trim_path_is_three_properties_keyed_like_any_other() {
    let mut session = Session::new();
    let board = stage(&mut session);
    let keys = json!([{ "time_ms": 0, "value": 0 }, { "time_ms": 800, "value": 100 }]);
    session.ok("keys_set", json!({ "board": board, "nodes": ["@dot"], "property": "trim_end", "keys": keys }));
    let read = session.ok("timeline_read", json!({ "board": board, "nodes": ["@dot"] }));
    assert_eq!(layer(&read, "Dot")["tracks"][0]["property"], "trim_end");
    let refused = session.fail(
        "keys_set",
        json!({ "board": board, "nodes": ["@dot"], "property": "trim_start", "keys": [{ "time_ms": 0, "value": 120 }] }),
    );
    assert!(refused.contains("0 to 100"), "{refused}");
}

#[test]
fn shape_and_gradient_keys_are_listed_and_removed() {
    let mut session = Session::new();
    let board = stage(&mut session);
    session.ok("shape_key_set", json!({ "board": board, "node": "@box", "time_ms": 0 }));
    session.ok(
        "shape_key_set",
        json!({ "board": board, "node": "@box", "time_ms": 600, "from": "@dot" }),
    );
    session.ok("stops_key_set", json!({ "board": board, "node": "@box", "time_ms": 0 }));
    session.ok(
        "stops_key_set",
        json!({ "board": board, "node": "@box", "time_ms": 600,
                "stops": [{ "at": 0, "color": "#00FF00" }, { "at": 1, "color": "#FFFFFF" }] }),
    );
    let read = session.ok("timeline_read", json!({ "board": board, "nodes": ["@box"] }));
    let box_layer = layer(&read, "Box");
    assert_eq!(box_layer["shape_key_times"], json!([0.0, 600.0]));
    assert_eq!(box_layer["stop_key_times"], json!([0.0, 600.0]));
    let refused = session.fail("stops_key_set", json!({ "board": board, "node": "@a", "time_ms": 0 }));
    assert!(refused.contains("gradient"), "{refused}");
    session.ok("shape_keys_remove", json!({ "board": board, "node": "@box", "time_ms": 600 }));
    session.ok("stops_keys_remove", json!({ "board": board, "node": "@box" }));
    let read = session.ok("timeline_read", json!({ "board": board, "nodes": ["@box"] }));
    let box_layer = layer(&read, "Box");
    assert_eq!(box_layer["shape_key_times"], json!([0.0]));
    assert!(box_layer.get("stop_key_times").is_none());
}

#[test]
fn links_follow_refuse_loops_and_unlink() {
    let mut session = Session::new();
    let board = stage(&mut session);
    let keys = json!([{ "time_ms": 0, "value": 1 }, { "time_ms": 1000, "value": 2 }]);
    session.ok("keys_set", json!({ "board": board, "nodes": ["@a"], "property": "scale_x", "keys": keys }));
    session.ok(
        "link_set",
        json!({ "board": board, "node": "@b", "property": "opacity", "source": "@a", "source_property": "scale_x",
                "multiplier": 0.5 }),
    );
    let read = session.ok("timeline_read", json!({ "board": board, "nodes": ["@b"] }));
    let links = &layer(&read, "B")["links"];
    assert_eq!(links[0]["property"], "opacity");
    assert_eq!(links[0]["source_property"], "scale_x");
    assert_eq!(links[0]["multiplier"], 0.5);
    let looped = session.fail(
        "link_set",
        json!({ "board": board, "node": "@a", "property": "scale_x", "source": "@b", "source_property": "opacity" }),
    );
    assert!(looped.contains("chase"), "{looped}");
    let proportional = session.fail(
        "link_set",
        json!({ "board": board, "node": "@b", "property": "scale", "source": "@a", "source_property": "scale_x" }),
    );
    assert!(proportional.contains("scale_x and scale_y"), "{proportional}");
    let keyed = session.fail(
        "keys_set",
        json!({ "board": board, "nodes": ["@b"], "property": "opacity", "keys": [{ "time_ms": 0, "value": 1 }] }),
    );
    assert!(keyed.contains("link_remove"), "{keyed}");
    session.ok("link_remove", json!({ "board": board, "node": "@b", "property": "opacity", "time_ms": 1000 }));
    let read = session.ok("timeline_read", json!({ "board": board, "nodes": ["@b"] }));
    let b = layer(&read, "B");
    assert!(b.get("links").is_none());
    assert_eq!(b["tracks"][0]["keys"][0]["value"], 1.0, "scale 2 × 0.5 stays as a key");
}

#[test]
fn a_saved_style_is_applied_linked_updated_and_detached() {
    let mut session = Session::new();
    let board = stage(&mut session);
    let rise = json!([{ "time_ms": 0, "value": 0 }, { "time_ms": 400, "value": 1 }]);
    session.ok("keys_set", json!({ "board": board, "nodes": ["@a"], "property": "opacity", "keys": rise }));
    session.ok("saved_style_save", json!({ "board": board, "node": "@a", "name": "Pop" }));
    session.ok(
        "saved_style_apply",
        json!({ "board": board, "nodes": ["@b"], "name": "Pop", "start_ms": 100, "linked": true }),
    );
    let read = session.ok("timeline_read", json!({ "board": board, "nodes": ["@b"] }));
    assert_eq!(read["saved_styles"][0]["name"], "Pop");
    assert_eq!(layer(&read, "B")["style_links"][0]["style"], "Pop");
    let refused = session.fail("saved_style_save", json!({ "board": board, "node": "@a", "name": "Pop" }));
    assert!(refused.contains("replace"), "{refused}");
    session.ok("saved_style_detach", json!({ "board": board, "nodes": ["@b"] }));
    let read = session.ok("timeline_read", json!({ "board": board, "nodes": ["@b"] }));
    assert!(layer(&read, "B").get("style_links").is_none());
    session.ok("saved_style_delete", json!({ "board": board, "name": "Pop" }));
    let read = session.ok("composition_list", json!({ "board": board }));
    assert!(read.get("saved_styles").is_none());
}
