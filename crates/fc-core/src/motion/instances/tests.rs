//! The rules of animated components: a main's composition plays in every instance without copying keys, follows
//! the main's changes, and an instance's own layer delays or stretches it.

use crate::author::{Author, Stamp};
use crate::command::{self, Command, Outcome};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::model::{Document, Id, Rgba};
use crate::motion::composition::KeyValue;
use crate::motion::evaluate::frame_at;
use crate::motion::pose_cache::PosedBoard;
use crate::motion::read::{self, TimelineRead};
use crate::motion::{MotionApply, MotionCommand};
use crate::variables::{VariablesCommand, VariablesSet};
use crate::workspace::{BoardId, Workspace};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const INK: Rgba = Rgba([0x0C, 0x0A, 0x09, 0xFF]);
const INK_HOVER: Rgba = Rgba([0x3F, 0x3B, 0x37, 0xFF]);

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

fn variables(ws: &mut Workspace, board: BoardId, hover: &str) {
    let set: VariablesSet = serde_json::from_value(json!({ "board": board, "variables": [
        { "name": "ink", "value": "#0C0A09" }, { "name": "ink-hover", "value": hover }] }))
    .unwrap();
    command::apply(ws, &Command::Variables(VariablesCommand::Set(set)), &stamp()).unwrap();
}

/// A `Button` main and a bar frame with two instances of it.
fn bar() -> (Workspace, BoardId, BTreeMap<String, Id>) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Components");
    variables(&mut ws, board, "#3F3B37");
    let ops = json!([
        { "op": "insert", "node": { "type": "component", "key": "button", "name": "Button", "layout": "horizontal",
          "padding": [8, 12], "fill": "$ink", "children": [{ "type": "text", "key": "label", "text": "Button" }] } },
        { "op": "insert", "node": { "type": "frame", "key": "bar", "name": "Bar", "y": 200, "width": 400,
          "height": 60, "layout": "horizontal", "gap": 16, "padding": 12, "fill": "#FFFFFF", "children": [
            { "type": "instance", "key": "save", "component": "@button" },
            { "type": "instance", "key": "send", "component": "@button" }] } }
    ]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    (ws, board, outcome.names)
}

fn motion(ws: &mut Workspace, board: BoardId, ops: Value) -> Result<Outcome, String> {
    let apply: MotionApply = serde_json::from_value(json!({ "board": board, "ops": ops })).map_err(|e| e.to_string())?;
    command::apply(ws, &Command::Motion(MotionCommand::Apply(apply)), &stamp()).map_err(|error| error.0)
}

/// The hover of MOA4: fill to the hover token and scale 1 → 1.03 in 150 ms, then the bar as a composition.
fn hover() -> Value {
    json!([
        { "op": "composition_create", "frame": "@button", "name": "Hover", "duration_ms": 150 },
        { "op": "keys_set", "nodes": ["@button"], "property": "fill", "keys": [
            { "time_ms": 0, "value": "$ink", "easing": "ease_out" }, { "time_ms": 150, "value": "$ink-hover" }] },
        { "op": "keys_set", "nodes": ["@button"], "property": "scale", "keys": [
            { "time_ms": 0, "value": 1, "easing": "ease_out" }, { "time_ms": 150, "value": 1.03 }] },
        { "op": "composition_create", "frame": "@bar", "duration_ms": 600 }
    ])
}

fn doc(ws: &Workspace, board: BoardId) -> &Document {
    &ws.board(board).unwrap().doc
}

/// An instance's fill and scale in the bar's composition at `time_ms`.
fn look(ws: &Workspace, board: BoardId, names: &BTreeMap<String, Id>, key: &str, time_ms: f32) -> (Rgba, f32) {
    let posed = frame_at(doc(ws, board), names["bar"], time_ms).unwrap();
    let item = posed.item(names[key]).unwrap();
    (item.style.fill, item.transform.scale)
}

#[test]
fn every_instance_plays_its_mains_animation_and_no_key_is_copied() {
    let (mut ws, board, names) = bar();
    motion(&mut ws, board, hover()).unwrap();
    let main = doc(&ws, board).timeline.composition(names["button"]).unwrap();
    assert_eq!(main.repeat, crate::motion::composition::Repeat::Once, "a component's animation plays once");
    for key in ["save", "send"] {
        assert_eq!(look(&ws, board, &names, key, 0.0), (INK, 1.0));
        let (fill, scale) = look(&ws, board, &names, key, 150.0);
        assert_eq!(fill, INK_HOVER);
        assert!((scale - 1.03).abs() < 1e-4, "{scale}");
    }
    let host = doc(&ws, board).timeline.composition(names["bar"]).unwrap();
    assert!(host.layers.is_empty(), "the bar holds no copied keys");
}

#[test]
fn changing_the_mains_timing_changes_every_instance() {
    let (mut ws, board, names) = bar();
    motion(&mut ws, board, hover()).unwrap();
    let longer = json!([
        { "op": "keys_scale", "composition": "@button", "nodes": ["@button"], "duration_ms": 250 },
        { "op": "composition_update", "duration_ms": 250 }]);
    motion(&mut ws, board, longer).unwrap();
    for key in ["save", "send"] {
        let (fill, _) = look(&ws, board, &names, key, 150.0);
        assert!(fill != INK && fill != INK_HOVER, "halfway at 150 ms: {fill:?}");
        assert_eq!(look(&ws, board, &names, key, 250.0).0, INK_HOVER);
    }
}

#[test]
fn an_instances_offset_and_own_duration_override_the_main() {
    let (mut ws, board, names) = bar();
    motion(&mut ws, board, hover()).unwrap();
    motion(&mut ws, board, json!([{ "op": "layer_timing_update", "composition": "@bar", "nodes": ["@send"],
        "shift_ms": 300, "component_duration_ms": 200 }]))
    .unwrap();
    assert_eq!(look(&ws, board, &names, "save", 150.0).0, INK_HOVER);
    assert_eq!(look(&ws, board, &names, "send", 150.0).0, INK, "send starts at 300 ms");
    let (halfway, _) = look(&ws, board, &names, "send", 450.0);
    assert!(halfway != INK && halfway != INK_HOVER, "{halfway:?}");
    assert_eq!(look(&ws, board, &names, "send", 500.0).0, INK_HOVER, "300 + its own 200 ms");
    let read = TimelineRead { board, composition: None, ..Default::default() };
    let timeline = read::timeline(doc(&ws, board), &read).unwrap();
    let bar = timeline.compositions.iter().find(|composition| composition.frame == names["bar"]).unwrap();
    let plays: Vec<(Id, f32, f32)> =
        bar.instances.iter().map(|play| (play.node, play.start_ms, play.end_ms)).collect();
    assert_eq!(plays, [(names["save"], 0.0, 150.0), (names["send"], 300.0, 500.0)]);
    assert_eq!(bar.instances[0].animation, "Hover");
    let button = timeline.compositions.iter().find(|composition| composition.frame == names["button"]).unwrap();
    assert_eq!(button.instance_count, 2);
}

#[test]
fn component_duration_ms_is_only_for_instances_of_animated_components() {
    let (mut ws, board, _) = bar();
    motion(&mut ws, board, hover()).unwrap();
    let on_the_frame = json!([{ "op": "layer_timing_update", "composition": "@bar", "nodes": ["@bar"],
        "component_duration_ms": 200 }]);
    assert!(motion(&mut ws, board, on_the_frame).unwrap_err().contains("not an instance"));
}

#[test]
fn fill_keys_follow_their_variable_when_it_changes() {
    let (mut ws, board, names) = bar();
    motion(&mut ws, board, hover()).unwrap();
    variables(&mut ws, board, "#2563EB");
    assert_eq!(look(&ws, board, &names, "save", 150.0).0, Rgba([0x25, 0x63, 0xEB, 0xFF]));
    let read = TimelineRead { board, nodes: None, ..Default::default() };
    let timeline = read::timeline(doc(&ws, board), &read).unwrap();
    let text = serde_json::to_string(&timeline).unwrap();
    assert!(text.contains("\"$ink-hover\""), "the key reads back as its variable");
    let unknown = json!([{ "op": "keys_set", "composition": "@button", "nodes": ["@button"], "property": "fill",
        "keys": [{ "time_ms": 0, "value": "$nope" }] }]);
    assert!(motion(&mut ws, board, unknown).unwrap_err().contains("no variable"));
}

#[test]
fn a_posed_board_with_instances_equals_frame_at() {
    let (mut ws, board, names) = bar();
    motion(&mut ws, board, hover()).unwrap();
    let doc = doc(&ws, board).clone();
    let composition = doc.timeline.composition(names["bar"]).unwrap().clone();
    let mut posed = PosedBoard::default();
    for time_ms in [0.0, 75.0, 150.0, 40.0] {
        posed.pose_at(&doc, 1, &composition, time_ms);
        assert_eq!(posed.doc.items, frame_at(&doc, names["bar"], time_ms).unwrap().items, "at {time_ms} ms");
    }
}

const INK_HOVER_DARK: Rgba = Rgba([0xD6, 0xD3, 0xD1, 0xFF]);

/// The `Button` main of [`bar`] with light and dark tokens, its hover, and a second bar in dark mode with one
/// instance (`night`).
fn light_and_dark_bars() -> (Workspace, BoardId, BTreeMap<String, Id>) {
    let (mut ws, board, mut names) = bar();
    let set: VariablesSet = serde_json::from_value(json!({ "board": board, "variables": [
        { "name": "ink", "values": { "light": "#0C0A09", "dark": "#FAFAF9" } },
        { "name": "ink-hover", "values": { "light": "#3F3B37", "dark": "#D6D3D1" } }] }))
    .unwrap();
    command::apply(&mut ws, &Command::Variables(VariablesCommand::Set(set)), &stamp()).unwrap();
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "night_bar", "name": "Night bar", "y": 400,
        "width": 400, "height": 60, "mode": "dark", "layout": "horizontal", "padding": 12, "fill": "#000000",
        "children": [{ "type": "instance", "key": "night", "component": names["button"] }] } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    names.extend(outcome.names);
    (ws, board, names)
}

#[test]
fn an_instance_in_another_mode_plays_its_variables_in_that_mode() {
    let (mut ws, board, names) = light_and_dark_bars();
    motion(&mut ws, board, hover()).unwrap();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@night_bar", "duration_ms": 600 }])).unwrap();
    assert_eq!(look(&ws, board, &names, "save", 150.0).0, INK_HOVER, "the light bar plays the light hover");
    let night = frame_at(doc(&ws, board), names["night_bar"], 150.0).unwrap();
    assert_eq!(night.item(names["night"]).unwrap().style.fill, INK_HOVER_DARK, "the dark bar plays the dark hover");
    let main = doc(&ws, board).timeline.composition(names["button"]).unwrap();
    let mut main_keys = main.layers[0].tracks.iter().flat_map(|track| &track.keys);
    assert!(main_keys.all(|key| key.value != KeyValue::Color(INK_HOVER_DARK)), "the main's own keys keep its mode");
}

#[test]
fn an_instance_moved_into_another_mode_follows_on_the_next_command() {
    let (mut ws, board, names) = light_and_dark_bars();
    motion(&mut ws, board, hover()).unwrap();
    let darken = json!([{ "op": "update", "node": names["bar"], "mode": "dark" }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": darken })).unwrap();
    command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    for key in ["save", "send"] {
        assert_eq!(look(&ws, board, &names, key, 150.0).0, INK_HOVER_DARK, "{key}");
    }
}
