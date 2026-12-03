//! The anchor, axis scale and the composition's pixel size (MO2.1.4, MO9.1, MO1.4).

use super::evaluate;
use super::pose_cache::PosedBoard;
use super::tests::{doc, motion, stamp};
use crate::command::{self, Command};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::math::V2;
use crate::model::{Document, Id, Item};
use crate::workspace::{BoardId, Workspace};
use serde_json::json;
use std::collections::BTreeMap;

/// An 800 × 400 stage at the board's origin with a 40 × 20 plane centred on (400, 200).
fn stage() -> (Workspace, BoardId, BTreeMap<String, Id>) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Anchor");
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "stage", "name": "Stage", "width": 800,
        "height": 400, "fill": "#000000", "children": [
            { "type": "rect", "key": "plane", "name": "Plane", "x": 380, "y": 190, "width": 40, "height": 20 },
            { "type": "rect", "key": "other", "name": "Other", "x": 100, "y": 100, "width": 40, "height": 40 }] } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    (ws, board, outcome.names)
}

fn posed_item(doc: &Document, frame: Id, node: Id, time_ms: f32) -> Item {
    evaluate::frame_at(doc, frame, time_ms).unwrap().item(node).unwrap().clone()
}

fn assert_near(actual: V2, expected: V2) {
    assert!((actual.x - expected.x).abs() < 0.01 && (actual.y - expected.y).abs() < 0.01, "{actual:?} != {expected:?}");
}

fn rotate_plane(ws: &mut Workspace, board: BoardId, degrees: f32) {
    let ops = json!([
        { "op": "composition_create", "frame": "@stage", "duration_ms": 1000, "fps": 30 },
        { "op": "keys_set", "nodes": ["@plane"], "property": "rotation", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": degrees }] }]);
    motion(ws, board, ops).unwrap();
}

#[test]
fn a_still_anchor_changes_nothing_until_the_node_turns_and_then_it_is_the_pivot() {
    let (mut ws, board, names) = stage();
    rotate_plane(&mut ws, board, 90.0);
    let before = posed_item(doc(&ws, board), names["stage"], names["plane"], 1_000.0);
    assert_near(before.transform.pos, V2 { x: 400.0, y: 200.0 });
    // The anchor goes to the plane's right edge, (420, 200): at the start, where it isn't turned, nothing moves.
    let set = json!([{ "op": "layer_anchor_set", "nodes": ["@plane"], "x": 420, "y": 200, "at_ms": 0 }]);
    motion(&mut ws, board, set).unwrap();
    let layer = doc(&ws, board).timeline.composition(names["stage"]).unwrap().layer(names["plane"]).unwrap().clone();
    assert_eq!((layer.anchor_x, layer.anchor_y), (20.0, 0.0));
    assert!(layer.track(super::Property::X).is_none(), "no offset is needed where the node isn't turned");
    let start = posed_item(doc(&ws, board), names["stage"], names["plane"], 0.0);
    assert_near(start.transform.pos, V2 { x: 400.0, y: 200.0 });
    // A quarter turn clockwise around the right edge lifts the centre 20 px above it.
    let end = posed_item(doc(&ws, board), names["stage"], names["plane"], 1_000.0);
    assert_near(end.transform.pos, V2 { x: 420.0, y: 180.0 });
}

#[test]
fn anchor_keys_add_to_the_still_anchor_and_move_the_pivot_in_time() {
    let (mut ws, board, names) = stage();
    rotate_plane(&mut ws, board, 90.0);
    let ops = json!([
        { "op": "layer_anchor_set", "nodes": ["@plane"], "x": 380, "y": 200 },
        { "op": "keys_set", "nodes": ["@plane"], "property": "anchor_x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 40 }] }]);
    motion(&mut ws, board, ops).unwrap();
    // Still anchor -20 (the left edge) plus the key's 40: at the end the pivot is the right edge, (420, 200).
    let end = posed_item(doc(&ws, board), names["stage"], names["plane"], 1_000.0);
    assert_near(end.transform.pos, V2 { x: 420.0, y: 180.0 });
}

#[test]
fn moving_the_anchor_of_a_turned_node_keeps_it_where_it_shows() {
    let (mut ws, board, names) = stage();
    rotate_plane(&mut ws, board, 90.0);
    let before = posed_item(doc(&ws, board), names["stage"], names["plane"], 500.0);
    let set = json!([{ "op": "layer_anchor_set", "nodes": ["@plane"], "x": 450, "y": 260, "at_ms": 500 }]);
    motion(&mut ws, board, set).unwrap();
    let after = posed_item(doc(&ws, board), names["stage"], names["plane"], 500.0);
    assert_near(after.transform.pos, before.transform.pos);
    assert!((after.transform.rotation - before.transform.rotation).abs() < 1e-5);
    let composition = doc(&ws, board).timeline.composition(names["stage"]).unwrap();
    let layer = composition.layer(names["plane"]).unwrap();
    assert!(layer.track(super::Property::X).is_some(), "the offset that makes up for the pivot is a key");
    // The anchor shows where it was asked for: the pivot's place plus the offset.
    let carry_anchor = V2 { x: layer.anchor_x, y: layer.anchor_y };
    assert!(carry_anchor.length() > 1.0);
}

#[test]
fn keeps_in_place_false_moves_only_the_anchor() {
    let (mut ws, board, names) = stage();
    rotate_plane(&mut ws, board, 90.0);
    let set = json!([{ "op": "layer_anchor_set", "nodes": ["@plane"], "x": 450, "y": 260, "at_ms": 500,
        "keeps_in_place": false }]);
    motion(&mut ws, board, set).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["stage"]).unwrap();
    let layer = composition.layer(names["plane"]).unwrap();
    assert!(layer.track(super::Property::X).is_none() && layer.track(super::Property::Y).is_none());
    // The pivot is where it was asked for at that instant.
    let item = doc(&ws, board).item(names["plane"]).unwrap();
    let pivot = item.transform.local_to_world(V2 { x: layer.anchor_x, y: layer.anchor_y });
    assert_near(pivot, V2 { x: 450.0, y: 260.0 });
}

#[test]
fn is_centered_puts_the_anchor_back() {
    let (mut ws, board, names) = stage();
    rotate_plane(&mut ws, board, 90.0);
    motion(&mut ws, board, json!([{ "op": "layer_anchor_set", "nodes": ["@plane"], "x": 420, "y": 200 }])).unwrap();
    motion(&mut ws, board, json!([{ "op": "layer_anchor_set", "nodes": ["@plane"], "is_centered": true }])).unwrap();
    let layer = doc(&ws, board).timeline.composition(names["stage"]).unwrap().layer(names["plane"]).unwrap();
    assert_eq!((layer.anchor_x, layer.anchor_y), (0.0, 0.0));
    let end = posed_item(doc(&ws, board), names["stage"], names["plane"], 1_000.0);
    assert_near(end.transform.pos, V2 { x: 400.0, y: 200.0 });
}

#[test]
fn layer_anchor_set_refuses_what_it_cannot_do() {
    let (mut ws, board, _) = stage();
    rotate_plane(&mut ws, board, 90.0);
    let nothing = motion(&mut ws, board, json!([{ "op": "layer_anchor_set", "nodes": ["@plane"] }]));
    assert!(nothing.unwrap_err().contains("give x and y"));
    let both = json!([{ "op": "layer_anchor_set", "nodes": ["@plane"], "x": 1, "is_centered": true }]);
    assert!(motion(&mut ws, board, both).unwrap_err().contains("leave out x and y"));
    let flat = json!([
        { "op": "keys_set", "nodes": ["@plane"], "property": "scale", "keys": [{ "time_ms": 0, "value": 0 }] },
        { "op": "layer_anchor_set", "nodes": ["@plane"], "x": 10, "y": 10 }]);
    assert!(motion(&mut ws, board, flat).unwrap_err().contains("scaled to nothing"));
}

#[test]
fn scale_x_and_y_stretch_the_node_around_its_anchor() {
    let (mut ws, board, names) = stage();
    let ops = json!([
        { "op": "composition_create", "frame": "@stage", "duration_ms": 1000 },
        { "op": "keys_set", "nodes": ["@plane"], "property": "scale_x", "keys": [{ "time_ms": 0, "value": 2 }] },
        { "op": "keys_set", "nodes": ["@plane"], "property": "scale_y", "keys": [{ "time_ms": 0, "value": 3 }] }]);
    motion(&mut ws, board, ops).unwrap();
    let centred = posed_item(doc(&ws, board), names["stage"], names["plane"], 0.0);
    assert_near(centred.transform.size, V2 { x: 80.0, y: 60.0 });
    assert_near(centred.transform.pos, V2 { x: 400.0, y: 200.0 });
    // With the anchor on the left edge (and the node not held in place) the box grows to the right.
    let set = json!([{ "op": "layer_anchor_set", "nodes": ["@plane"], "x": 380, "y": 200, "keeps_in_place": false }]);
    motion(&mut ws, board, set).unwrap();
    let grown = posed_item(doc(&ws, board), names["stage"], names["plane"], 0.0);
    assert_near(grown.transform.size, V2 { x: 80.0, y: 60.0 });
    assert_near(grown.transform.pos, V2 { x: 420.0, y: 200.0 });
}

#[test]
fn axis_scale_follows_the_nodes_own_axes_when_it_is_turned_in_design() {
    let (mut ws, board, names) = stage();
    let turn = json!({ "board": board, "ops": [{ "op": "update", "node": names["plane"], "rotation": 90 }] });
    let apply: DesignApply = serde_json::from_value(turn).unwrap();
    command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    let ops = json!([
        { "op": "composition_create", "frame": "@stage", "duration_ms": 1000 },
        { "op": "keys_set", "nodes": ["@plane"], "property": "scale_x", "keys": [{ "time_ms": 0, "value": 2 }] }]);
    motion(&mut ws, board, ops).unwrap();
    let item = posed_item(doc(&ws, board), names["stage"], names["plane"], 0.0);
    // Its own x axis points down on the board: its width doubles, it doesn't get wider on the board's x.
    assert_near(item.transform.size, V2 { x: 80.0, y: 20.0 });
}

#[test]
fn a_posed_board_reused_across_frames_equals_frame_at_with_anchors_and_axis_scale() {
    let (mut ws, board, names) = stage();
    let ops = json!([
        { "op": "composition_create", "frame": "@stage", "duration_ms": 1000, "fps": 30 },
        { "op": "keys_set", "nodes": ["@plane"], "property": "rotation", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 120 }] },
        { "op": "keys_set", "nodes": ["@plane"], "property": "scale_x", "keys": [
            { "time_ms": 0, "value": 1 }, { "time_ms": 1000, "value": 2.5 }] },
        { "op": "keys_set", "nodes": ["@plane"], "property": "anchor_y", "keys": [
            { "time_ms": 0, "value": -5 }, { "time_ms": 1000, "value": 15 }] },
        { "op": "layer_anchor_set", "nodes": ["@plane"], "x": 430, "y": 195, "at_ms": 400 }]);
    motion(&mut ws, board, ops).unwrap();
    let doc = doc(&ws, board);
    let composition = doc.timeline.composition(names["stage"]).unwrap().clone();
    let mut posed = PosedBoard::default();
    for time_ms in [0.0, 250.0, 1_000.0, 600.0, 0.0] {
        posed.pose_at(doc, 1, &composition, time_ms);
        let expected = evaluate::frame_at(doc, names["stage"], time_ms).unwrap();
        assert_eq!(posed.doc.items, expected.items, "at {time_ms} ms");
    }
    // The anchor shows where `layer_anchor_set` was told to put it, at that instant.
    posed.pose_at(doc, 1, &composition, 400.0);
    assert_near(posed.anchor_of(names["plane"]).unwrap(), V2 { x: 430.0, y: 195.0 });
    assert!(posed.anchor_of(names["other"]).is_none());
}

#[test]
fn an_anchor_alone_leaves_the_pose_at_rest_and_the_file_round_trips() {
    let (mut ws, board, names) = stage();
    let ops = json!([
        { "op": "composition_create", "frame": "@stage" },
        { "op": "layer_anchor_set", "nodes": ["@plane"], "x": 420, "y": 200 }]);
    motion(&mut ws, board, ops).unwrap();
    let doc = doc(&ws, board);
    let composition = doc.timeline.composition(names["stage"]).unwrap();
    assert!(evaluate::pose_at(doc, composition, 0.0).is_at_rest());
    let text = serde_json::to_string(composition).unwrap();
    let again: super::Composition = serde_json::from_str(&text).unwrap();
    assert_eq!(&again, composition);
    let other = composition.layer(names["other"]);
    assert!(other.is_none());
}

#[test]
fn the_new_properties_check_their_values() {
    let (mut ws, board, _) = stage();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@stage" }])).unwrap();
    let negative = json!([{ "op": "keys_set", "nodes": ["@plane"], "property": "scale_x",
        "keys": [{ "time_ms": 0, "value": -1 }] }]);
    assert!(motion(&mut ws, board, negative).unwrap_err().contains("scale_x keys go from 0 to"));
    let far = json!([{ "op": "keys_set", "nodes": ["@plane"], "property": "anchor_y",
        "keys": [{ "time_ms": 0, "value": 1e12 }] }]);
    assert!(motion(&mut ws, board, far).unwrap_err().contains("anchor_y keys go from"));
}

#[test]
fn changing_the_compositions_size_resizes_its_design_frame() {
    let (mut ws, board, names) = stage();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@stage" }])).unwrap();
    let corner_before = doc(&ws, board).item(names["stage"]).unwrap().transform.aabb().min;
    motion(&mut ws, board, json!([{ "op": "composition_update", "width": 1280, "height": 720 }])).unwrap();
    let frame = doc(&ws, board).item(names["stage"]).unwrap();
    assert_near(frame.transform.size, V2 { x: 1280.0, y: 720.0 });
    assert_near(frame.transform.aabb().min, corner_before);
    // One side alone keeps the other.
    motion(&mut ws, board, json!([{ "op": "composition_update", "width": 1000 }])).unwrap();
    let frame = doc(&ws, board).item(names["stage"]).unwrap();
    assert_near(frame.transform.size, V2 { x: 1000.0, y: 720.0 });
    let bad = motion(&mut ws, board, json!([{ "op": "composition_update", "height": 0 }]));
    assert!(bad.unwrap_err().contains("height goes from"));
    assert_near(doc(&ws, board).item(names["stage"]).unwrap().transform.size, V2 { x: 1000.0, y: 720.0 });
}

#[test]
fn the_svg_export_of_a_posed_frame_turns_the_node_around_its_anchor() {
    let (mut ws, board, names) = stage();
    rotate_plane(&mut ws, board, 90.0);
    motion(&mut ws, board, json!([{ "op": "layer_anchor_set", "nodes": ["@plane"], "x": 420, "y": 200 }])).unwrap();
    let svg_of = |time_ms: f32, ws: &Workspace| {
        let posed = evaluate::frame_at(doc(ws, board), names["stage"], time_ms).unwrap();
        let frame = posed.item(names["stage"]).unwrap().transform.aabb();
        let framing = crate::export::svg::Framing { area: Some(frame), ..Default::default() };
        crate::export::svg::export_framed(&posed, &[names["stage"]], &|_| None, framing).unwrap().svg
    };
    assert!(svg_of(0.0, &ws).contains(r#"<g transform="translate(400 200)"><rect x="-20" y="-10" width="40""#));
    // A quarter turn around the right edge, (420, 200): the centre is 20 above it and the box is turned.
    assert!(svg_of(1_000.0, &ws).contains(r#"transform="translate(420 180) rotate(90)""#));
}
