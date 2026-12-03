//! MCP parity for the Design multi-selection controls.

mod common;

use common::Session;
use fc_core::components;
use fc_core::{ItemKind, Rgba, v2};
use serde_json::{Value, json};

fn design_space(session: &mut Session) -> u64 {
    let parent = session.project();
    session.ok("board_create", json!({ "parent": parent, "name": "Design", "kind": "Design" }))["boards"][0]
        .as_u64().unwrap()
}

fn apply(session: &mut Session, board: u64, ops: Value) -> Value {
    session.ok("design_apply", json!({ "board": board, "ops": ops }))["names"].clone()
}

#[test]
fn design_page_matching_preserves_sibling_scope_and_refuses_unknown_references() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let ids = apply(&mut session, board, json!([
        { "op": "insert", "node": { "type": "frame", "children": [
            { "type": "rect", "key": "a", "fill": "#0066BB" },
            { "type": "rect", "key": "b", "fill": "#0066BB" },
            { "type": "rect", "key": "hidden", "fill": "#0066BB", "visible": false },
            { "type": "ellipse", "key": "other", "fill": "#884466" }
        ] } },
        { "op": "insert", "node": { "type": "rect", "key": "outside", "fill": "#0066BB", "x": 400 } }
    ]));
    let query = |rule| json!({ "board": board, "items": [ids["a"]], "rule": rule });
    let matches = session.ok("design_selection_find", query("matching_objects"));
    assert_eq!(matches["items"], json!([ids["a"], ids["b"]]));
    let page_matches = session.ok("design_selection_find", query("matching_page_objects"));
    assert_eq!(page_matches["items"], json!([ids["a"], ids["b"], ids["outside"]]));
    let inverted = session.ok("design_selection_find", query("invert"));
    assert_eq!(inverted["items"], json!([ids["b"], ids["other"]]));
    let missing = json!({ "board": board, "items": [999_999], "rule": "same_fill" });
    assert!(session.fail("design_selection_find", missing).contains("does not exist"));
}

#[test]
fn design_bulk_text_and_paint_are_each_one_undo_step() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let ids = apply(&mut session, board, json!([
        { "op": "insert", "node": { "type": "rect", "key": "a", "width": 24 } },
        { "op": "insert", "node": { "type": "rect", "key": "b", "width": 48, "x": 200 } },
        { "op": "insert", "node": { "type": "text", "key": "title", "text": "Trial", "font_size": 14 } },
        { "op": "insert", "node": { "type": "text", "key": "caption", "text": "Paid", "font_size": 18 } }
    ]));
    let id = |key| ids[key].as_u64().unwrap();
    session.ok("history_checkpoint", json!({}));
    apply(&mut session, board, json!(["a", "b"].map(|key| json!({
        "op": "update", "node": id(key), "width": 96, "fill": "#123456", "stroke": "#222222",
    }))));
    session.ok("history_checkpoint", json!({}));
    apply(&mut session, board, json!(["title", "caption"].map(|key| json!({
        "op": "update", "node": id(key), "font_size": 20, "text": "Available",
    }))));
    for key in ["title", "caption"] {
        let ItemKind::Text { text, font_size } = session.item(board, id(key)).kind else { panic!("text layer") };
        assert_eq!((text.as_str(), font_size), ("Available", 20.0));
    }
    session.ok("history_undo", json!({}));
    for (key, expected) in [("title", ("Trial", 14.0)), ("caption", ("Paid", 18.0))] {
        let ItemKind::Text { text, font_size } = session.item(board, id(key)).kind else { panic!("text layer") };
        assert_eq!((text.as_str(), font_size), expected);
    }
    for key in ["a", "b"] {
        let layer = session.item(board, id(key));
        assert_eq!(layer.transform.size.x, 96.0);
        assert_eq!(layer.style.fill, Rgba::rgb(0x12, 0x34, 0x56));
        assert_eq!(layer.style.stroke, Rgba::rgb(0x22, 0x22, 0x22));
    }
    session.ok("history_undo", json!({}));
    assert_eq!(session.item(board, id("a")).transform.size.x, 24.0);
    assert_eq!(session.item(board, id("b")).transform.size.x, 48.0);
}

#[test]
fn design_bulk_variant_switch_changes_only_the_selected_instances() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let ids = apply(&mut session, board, json!([
        { "op": "insert", "node": { "type": "component", "key": "ready", "variant": { "state": "ready" },
            "children": [{ "type": "text", "key": "ready_label", "name": "Label", "text": "Ready" }] } },
        { "op": "insert", "node": { "type": "component", "key": "busy", "variant": { "state": "busy" },
            "children": [{ "type": "text", "key": "busy_label", "name": "Label", "text": "Busy" }] } },
        { "op": "component_combine", "nodes": ["@ready", "@busy"], "key": "set" },
        { "op": "insert", "node": { "type": "instance", "key": "a", "component": "@ready" } },
        { "op": "insert", "node": { "type": "instance", "key": "b", "component": "@ready", "x": 400 } },
        { "op": "insert", "node": { "type": "instance", "key": "c", "component": "@ready", "x": 800 } }
    ]));
    let id = |key| ids[key].as_u64().unwrap();
    let matched = session.ok("design_selection_find", json!({
        "board": board, "items": [id("ready/ready_label")], "rule": "matching_objects"
    }));
    assert_eq!(matched["items"], json!([id("ready/ready_label"), id("busy/busy_label")]));
    let labels = ["ready/ready_label", "busy/busy_label"];
    apply(&mut session, board, json!(labels.map(|key| json!({
        "op": "update", "node": id(key), "font_size": 24,
    }))));
    for key in labels {
        assert!(matches!(session.item(board, id(key)).kind, ItemKind::Text { font_size: 24.0, .. }));
    }
    session.ok("history_checkpoint", json!({}));
    apply(&mut session, board, json!(["a", "b"].map(|key| json!({
        "op": "instance_set", "node": id(key), "component": id("busy"),
    }))));
    let main = |session: &Session, key| components::instance(&session.item(board, id(key))).unwrap().main;
    assert_eq!(main(&session, "a"), id("busy"));
    assert_eq!(main(&session, "b"), id("busy"));
    assert_eq!(main(&session, "c"), id("ready"));
    session.ok("history_undo", json!({}));
    assert_eq!(main(&session, "a"), id("ready"));
    assert_eq!(main(&session, "b"), id("ready"));
}

#[test]
fn arrange_tidy_infers_the_row_then_adjusts_smart_spacing() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let ids = apply(&mut session, board, json!([
        { "op": "insert", "node": { "type": "rect", "key": "a", "x": 100, "y": 20, "width": 24, "height": 40 } },
        { "op": "insert", "node": { "type": "rect", "key": "b", "x": 200, "y": 22, "width": 48, "height": 40 } },
        { "op": "insert", "node": { "type": "rect", "key": "c", "x": 400, "y": 24, "width": 24, "height": 40 } }
    ]));
    let items = ["c", "b", "a"].map(|key| ids[key].as_u64().unwrap());
    session.ok("arrange_tidy", json!({ "board": board, "items": items }));
    let corner = |session: &Session, key| session.item(board, ids[key].as_u64().unwrap()).transform.aabb().min;
    assert_eq!(corner(&session, "c"), v2(204.0, 20.0));
    session.ok("arrange_tidy", json!({ "board": board, "items": items, "gap": 8 }));
    assert_eq!(corner(&session, "a"), v2(100.0, 20.0));
    assert_eq!(corner(&session, "b"), v2(132.0, 20.0));
    assert_eq!(corner(&session, "c"), v2(188.0, 20.0));
    let smart = session.ok("arrange_smart_read", json!({ "board": board, "items": items }));
    assert_eq!(smart["smart"], json!({ "gap": 8.0, "order": [ids["a"], ids["b"], ids["c"]] }));

    session.ok("history_checkpoint", json!({}));
    session.ok("arrange_tidy", json!({ "board": board, "items": items, "reorder": {
        "item": ids["c"], "before": ids["a"]
    }}));
    assert_eq!(corner(&session, "c"), v2(100.0, 20.0));
    assert_eq!(corner(&session, "a"), v2(132.0, 20.0));
    assert_eq!(corner(&session, "b"), v2(164.0, 20.0));
    session.ok("history_undo", json!({}));
    assert_eq!(corner(&session, "c"), v2(188.0, 20.0));
}
