//! Layers inside an auto layout, a group or a frame animate like top-level ones: a key on a child is an offset on top
//! of the place the layout gave it, and what the child holds moves with it. The layout is not run again while
//! the composition plays, so siblings stay where the layout put them.

use super::evaluate::frame_at;
use super::tests::{doc, motion, screen};
use crate::command::{self, PathCreate};
use crate::math::v2;
use crate::model::{Id, ItemKind, PathPoint};
use crate::workspace::{BoardId, Workspace};
use crate::{Command, V2};
use serde_json::json;

/// Where `node` sits in the board `composition` shows at `time_ms`.
fn position_at(ws: &Workspace, board: BoardId, node: Id, time_ms: f32) -> V2 {
    let composition = doc(ws, board).timeline.compositions[0].id();
    let posed = frame_at(doc(ws, board), composition, time_ms).unwrap();
    posed.item(node).unwrap().transform.pos
}

/// The only node whose path ends in `path`, such as `Summary/Two`.
fn node_at(ws: &Workspace, board: BoardId, path: &str) -> Id {
    let found = crate::design_tree::find::by_path(doc(ws, board), path, None);
    *found.first().unwrap_or_else(|| panic!("no node at {path}"))
}

fn design_position(ws: &Workspace, board: BoardId, node: Id) -> V2 {
    doc(ws, board).item(node).unwrap().transform.pos
}

#[test]
fn a_key_on_an_auto_layout_child_moves_it_on_top_of_the_place_the_layout_gave_it() {
    let (mut ws, board, _) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000 },
        { "op": "keys_set", "nodes": ["Summary/Two"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 40 }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let two = node_at(&ws, board, "Summary/Two");
    let rest = design_position(&ws, board, two);
    assert_eq!(position_at(&ws, board, two, 0.0), rest, "at its first key the child is where the layout put it");
    assert_eq!(position_at(&ws, board, two, 1000.0), rest + v2(40.0, 0.0));
    assert_eq!(position_at(&ws, board, two, 500.0), rest + v2(20.0, 0.0), "linear in between");
}

#[test]
fn the_siblings_and_the_auto_layout_frame_stay_put_while_one_child_moves() {
    let (mut ws, board, _) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000 },
        { "op": "keys_set", "nodes": ["Summary/Two"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 40 }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    for path in ["Summary/One", "Summary/Three", "Summary"] {
        let node = node_at(&ws, board, path);
        assert_eq!(position_at(&ws, board, node, 1000.0), design_position(&ws, board, node), "{path} did not move");
    }
}

#[test]
fn what_an_auto_layout_child_holds_moves_with_it_and_its_own_keys_add_to_the_childs() {
    let (mut ws, board, _) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000 },
        { "op": "keys_set", "nodes": ["Summary/Two"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 40 }] },
        { "op": "keys_set", "nodes": ["Summary/Two/Two"], "property": "y", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 10 }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let text = node_at(&ws, board, "Summary/Two/Two");
    let rest = design_position(&ws, board, text);
    assert_eq!(
        position_at(&ws, board, text, 1000.0),
        rest + v2(40.0, 10.0),
        "the card's move carries its text, and the text's own key adds to it"
    );
}

#[test]
fn a_child_of_an_auto_layout_can_fade_scale_and_turn_like_a_top_level_layer() {
    let (mut ws, board, _) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000 },
        { "op": "keys_set", "nodes": ["Summary/Three"], "property": "opacity", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 1 }] },
        { "op": "keys_set", "nodes": ["Summary/Three"], "property": "rotation", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 90 }] },
        { "op": "keys_set", "nodes": ["Summary/Three"], "property": "scale", "keys": [
            { "time_ms": 0, "value": 1 }, { "time_ms": 1000, "value": 2 }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let three = node_at(&ws, board, "Summary/Three");
    let composition = doc(&ws, board).timeline.compositions[0].id();
    let posed = frame_at(doc(&ws, board), composition, 0.0).unwrap();
    assert_eq!(posed.item(three).unwrap().transform.opacity, 0.0);
    let posed = frame_at(doc(&ws, board), composition, 1000.0).unwrap();
    let item = posed.item(three).unwrap();
    assert_eq!(item.transform.scale, 2.0 * doc(&ws, board).item(three).unwrap().transform.scale);
    assert!((item.transform.rotation - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
}

#[test]
fn a_pen_path_inside_a_frame_takes_keys_and_moves_with_them() {
    let (mut ws, board, names) = screen();
    let screen_pos = design_position(&ws, board, names["screen"]);
    let points = vec![
        PathPoint { p: screen_pos + v2(-50.0, -20.0), handle: V2::ZERO },
        PathPoint { p: screen_pos + v2(50.0, 20.0), handle: V2::ZERO },
    ];
    let create = PathCreate { board, points, closed: false, name: Some("Path 1".into()) };
    let created = command::apply(&mut ws, &Command::PathCreate(create), &super::tests::stamp()).unwrap();
    let path = created.items[0];
    let into = json!([{ "op": "move", "node": path, "parent": names["screen"] }]);
    let apply = serde_json::from_value(json!({ "board": board, "ops": into })).unwrap();
    command::apply(&mut ws, &Command::Design(crate::design_tree::DesignCommand::Apply(apply)), &super::tests::stamp())
        .unwrap();
    assert!(matches!(doc(&ws, board).item(path).unwrap().kind, ItemKind::Path { .. }));

    let ops = json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000 },
        { "op": "keys_set", "nodes": [path], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 60 }] },
        { "op": "keys_set", "nodes": [path], "property": "trim_end", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 100 }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let rest = design_position(&ws, board, path);
    assert_eq!(position_at(&ws, board, path, 1000.0), rest + v2(60.0, 0.0));
    let layer = doc(&ws, board).timeline.compositions[0].layer(path).unwrap();
    assert_eq!(layer.tracks.len(), 2, "the path has its own position and trim tracks");
}
