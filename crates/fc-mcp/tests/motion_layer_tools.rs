//! The Motion tools for keys and layers (MO9.5, MO10.7, MO10.5.2, MO15, MO8.5.2, MO8.11): a property keeps a value
//! when its keys go, keys reverse, the new styles and where they start, a stagger's order, duplicated layers, and
//! a deleted layer's keys in the trash. The rules are tested in fc-core (`motion/keys_style_tests.rs`,
//! `layer_edit_tests.rs`).


use crate::common::Session;
use serde_json::{Value, json};

/// A design space with a 400 × 300 screen: a sidebar with a logo, and three cards.
fn screen(session: &mut Session) -> (u64, Value) {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    let board = space["boards"][0].as_u64().unwrap();
    let card = |name: &str| json!({ "type": "frame", "name": name, "width": "fill", "height": 60, "fill": "#FFFFFF" });
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "screen", "name": "Screen", "width": 400,
        "height": 300, "layout": "horizontal", "fill": "#FAFAF9", "children": [
            { "type": "frame", "key": "sidebar", "name": "Sidebar", "width": 100, "height": "fill", "fill": "#E7E5E4",
              "children": [{ "type": "rect", "key": "logo", "width": 20, "height": 20 }] },
            { "type": "frame", "name": "Summary", "width": "fill", "layout": "horizontal", "gap": 8, "padding": 8,
              "fill": "none", "children": [card("One"), card("Two"), card("Three")] }
        ]}}]);
    let applied = session.ok("design_apply", json!({ "board": board, "ops": ops }));
    session.ok("history_checkpoint", json!({}));
    (board, applied["names"].clone())
}

fn keys(session: &mut Session, board: u64, node: &str, property: &str) -> Vec<(f64, f64)> {
    let read = session.ok("timeline_read", json!({ "board": board, "nodes": [node], "properties": [property] }));
    let track = &read["compositions"][0]["layers"][0]["tracks"][0]["keys"];
    track.as_array().unwrap().iter().map(|key| (key["time_ms"].as_f64().unwrap(), key["value"].as_f64().unwrap())).collect()
}

#[test]
fn keys_remove_keeps_a_value_in_the_design_and_keys_reverse_plays_keys_backwards() {
    let mut session = Session::new();
    let (board, names) = screen(&mut session);
    session.ok("composition_create", json!({ "board": board, "frame": "@screen" }));
    let rotation = json!([{ "time_ms": 0, "value": 0 }, { "time_ms": 400, "value": 20 }, { "time_ms": 800, "value": 50 }]);
    session.ok("keys_set", json!({ "board": board, "nodes": ["@sidebar"], "property": "rotation", "keys": rotation }));
    session.ok("keys_reverse", json!({ "board": board, "nodes": ["@sidebar"] }));
    assert_eq!(keys(&mut session, board, "@sidebar", "rotation"), [(0.0, 50.0), (400.0, 20.0), (800.0, 0.0)]);

    session.ok("keys_remove", json!({ "board": board, "nodes": ["@sidebar"], "keep_value_at_ms": 400 }));
    let sidebar = session.item(board, names["sidebar"].as_u64().unwrap());
    assert!((sidebar.transform.rotation.to_degrees() - 20.0).abs() < 0.01, "the value at 400 ms stays");
    let logo = session.item(board, names["logo"].as_u64().unwrap());
    assert!((logo.transform.rotation.to_degrees() - 20.0).abs() < 0.01, "what is inside turns with it");
    let error = session.fail("keys_reverse", json!({ "board": board, "nodes": ["@sidebar"] }));
    assert!(error.contains("no keys"), "{error}");
}

#[test]
fn the_rotate_bounce_and_blur_styles_start_at_a_layers_in_point_or_chain() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    let ops = json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "@screen", "duration_ms": 3000 },
        { "op": "layer_timing_update", "nodes": ["@sidebar"], "in_ms": 500 },
        { "op": "animate", "nodes": ["@sidebar"], "style": ["rotate_in", "blur_in"], "angle": -30, "blur": 6,
          "duration_ms": 300, "anchor": "in_point" },
        { "op": "animate", "nodes": ["@sidebar"], "style": "bounce_in", "duration_ms": 400, "chain": true }] });
    session.ok("motion_apply", ops);
    assert_eq!(keys(&mut session, board, "@sidebar", "rotation"), [(500.0, 30.0), (800.0, 0.0)]);
    assert_eq!(keys(&mut session, board, "@sidebar", "blur"), [(500.0, 6.0), (800.0, 0.0)]);
    assert_eq!(keys(&mut session, board, "@sidebar", "scale_x"), [(800.0, 0.5), (1200.0, 1.0)]);
    assert_eq!(keys(&mut session, board, "@sidebar", "scale_y"), [(800.0, 0.5), (1200.0, 1.0)]);
    let error = session.fail("animation_style_apply", json!({ "board": board, "nodes": ["@sidebar"],
        "style": "blur_in", "blur": 5000 }));
    assert!(error.contains("blur"), "{error}");
}

#[test]
fn layers_stagger_takes_an_order_and_layers_duplicate_copies_keys_at_a_time() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    let ops = json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "@screen" },
        { "op": "animate", "nodes": ["Summary/*"], "style": "fade_in", "duration_ms": 200 },
        { "op": "layers_stagger", "nodes": ["Summary/*"], "interval_ms": 100, "order": "right_to_left" }] });
    session.ok("motion_apply", ops);
    let read = session.ok("timeline_read", json!({ "board": board, "include_keys": false }));
    let starts: Vec<f64> =
        read["compositions"][0]["layers"].as_array().unwrap().iter().map(|layer| layer["start_ms"].as_f64().unwrap()).collect();
    assert_eq!(starts, [200.0, 100.0, 0.0]);
    let copied = session.ok("layers_duplicate", json!({ "board": board, "nodes": ["Summary/One"], "at_ms": 900 }));
    let copy = copied["items"][0].as_u64().unwrap();
    let read = session.ok("timeline_read", json!({ "board": board, "nodes": [copy], "include_keys": false }));
    assert_eq!(read["compositions"][0]["layers"][0]["start_ms"], 900.0);
    let error = session.fail("layers_stagger", json!({ "board": board, "nodes": ["Summary/*"], "interval_ms": 50,
        "easing": "hold" }));
    assert!(error.contains("is a curve"), "{error}");
}

#[test]
fn a_deleted_layers_keys_come_back_from_the_trash_with_it() {
    let mut session = Session::new();
    let (board, names) = screen(&mut session);
    let ops = json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "@screen" },
        { "op": "animate", "nodes": ["@sidebar"], "style": "fade_in", "duration_ms": 300 }] });
    session.ok("motion_apply", ops);
    session.ok("items_delete", json!({ "board": board, "items": [names["sidebar"]] }));
    let read = session.ok("timeline_read", json!({ "board": board, "include_keys": false }));
    assert_eq!(read["compositions"][0]["layer_count"], 0, "{read}");
    let rows = session.ok("trash_list", json!({}))["result"].clone();
    session.ok("trash_restore", json!({ "entries": [rows[0]["entry"]] }));
    assert_eq!(keys(&mut session, board, "@sidebar", "opacity"), [(0.0, 0.0), (300.0, 1.0)]);
}

#[test]
fn layers_split_cuts_a_layer_and_the_p1_switches_and_keys_are_tools_too() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    session.ok("composition_create", json!({ "board": board, "frame": "@screen", "duration_ms": 3000 }));
    session.ok("animation_style_apply", json!({ "board": board, "nodes": ["@sidebar"], "style": "fade_in",
        "duration_ms": 300 }));
    // Split at 1200 ms: the answer lists the copy, and the read shows the two bars.
    let split = session.ok("layers_split", json!({ "board": board, "nodes": ["@sidebar"], "at_ms": 1200 }));
    let copy = split["items"][0].as_u64().unwrap();
    let read = session.ok("timeline_read", json!({ "board": board, "include_keys": false }));
    let layers = read["compositions"][0]["layers"].as_array().unwrap();
    let bar_of = |node: u64| layers.iter().find(|layer| layer["node"] == node).map(|layer| (layer["in_ms"].clone(), layer["out_ms"].clone()));
    assert_eq!(bar_of(copy), Some((json!(1200.0), Value::Null)));
    let error = session.fail("layers_split", json!({ "board": board, "nodes": ["@sidebar"], "at_ms": 5000 }));
    assert!(error.contains("split inside"), "{error}");

    // Preserve transparency is a layer switch that timeline_read shows.
    session.ok("layer_update", json!({ "board": board, "nodes": ["@sidebar"], "preserve_transparency": true }));
    let read = session.ok("timeline_read", json!({ "board": board, "nodes": ["@sidebar"], "include_keys": false }));
    assert_eq!(read["compositions"][0]["layers"][0]["preserve_transparency"], true, "{read}");

    // A plain layer has no time of its own to slip.
    let error = session.fail("layer_timing_update", json!({ "board": board, "nodes": ["@sidebar"], "slip_ms": 100 }));
    assert!(error.contains("not an instance of an animated component"), "{error}");

    // Visibility holds: 1, 0, 1 gives three keys and no between.
    let visibility = json!([{ "time_ms": 0, "value": 1 }, { "time_ms": 500, "value": 0 }, { "time_ms": 900, "value": 1 }]);
    session.ok("keys_set", json!({ "board": board, "nodes": ["Summary/One"], "property": "visibility", "keys": visibility }));
    assert_eq!(keys(&mut session, board, "Summary/One", "visibility"), [(0.0, 1.0), (500.0, 0.0), (900.0, 1.0)]);

    // keys_paste reversed: the copied span plays backwards from the playhead.
    let copied = session.ok("keys_copy", json!({ "board": board, "node": "Summary/One", "properties": ["visibility"] }));
    session.ok("keys_paste", json!({ "board": board, "nodes": ["@sidebar"], "at_ms": 1000, "tracks": copied["tracks"],
        "reversed": true }));
    assert_eq!(keys(&mut session, board, "@sidebar", "visibility"), [(1000.0, 1.0), (1400.0, 0.0), (1900.0, 1.0)]);
}

#[test]
fn the_scale_shorthand_keys_both_axes_and_there_is_no_proportional_track() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    session.ok("composition_create", json!({ "board": board, "frame": "@screen" }));
    let keys_in = json!([{ "time_ms": 0, "value": 0.5 }, { "time_ms": 500, "value": 1 }]);
    session.ok("keys_set", json!({ "board": board, "nodes": ["@sidebar"], "property": "scale", "keys": keys_in }));
    assert_eq!(keys(&mut session, board, "@sidebar", "scale_x"), [(0.0, 0.5), (500.0, 1.0)]);
    assert_eq!(keys(&mut session, board, "@sidebar", "scale_y"), [(0.0, 0.5), (500.0, 1.0)]);
    let both = session.ok("timeline_read", json!({ "board": board, "nodes": ["@sidebar"], "properties": ["scale"] }));
    assert_eq!(both["compositions"][0]["layers"][0]["tracks"].as_array().unwrap().len(), 2, "scale reads as both axes");
    let read = session.ok("timeline_read", json!({ "board": board, "nodes": ["@sidebar"] }));
    let tracks = read["compositions"][0]["layers"][0]["tracks"].as_array().unwrap();
    assert!(tracks.iter().all(|track| track["property"] != "scale"), "no proportional track: {tracks:?}");
    let refused = session.fail("keys_set", json!({ "board": board, "nodes": ["@sidebar"], "property": "scale",
        "keys": [{ "time_ms": 0, "value": -1 }] }));
    assert!(refused.contains("keys go from 0"), "{refused}");
    session.ok("keys_remove", json!({ "board": board, "nodes": ["@sidebar"], "property": "scale" }));
    let read = session.ok("timeline_read", json!({ "board": board, "nodes": ["@sidebar"], "properties": ["scale"] }));
    assert!(read["compositions"][0]["layers"][0]["tracks"].as_array().is_none_or(Vec::is_empty), "{read}");
}
