//! The rules of project timing: keys bound to a duration or an easing variable follow it, in their frame's mode,
//! and say which variable they follow.

use crate::author::{Author, Stamp};
use crate::command::{self, Command, Outcome};
use crate::design_tree::{DesignApply, DesignCommand, NodeRef};
use crate::model::{Document, Id};
use crate::motion::easing::{Easing, EasingPreset, Interpolation};
use crate::motion::read::{self, TimelineRead};
use crate::motion::timing::{easing_text, parse_easing};
use crate::motion::{MotionApply, MotionCommand};
use crate::variables::{VariableKind, VariablesCommand, VariablesSet};
use crate::workspace::{BoardId, Workspace};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

fn variables(ws: &mut Workspace, board: BoardId, set: Value) -> Result<Outcome, String> {
    let mut set = set;
    set["board"] = json!(board);
    let set: VariablesSet = serde_json::from_value(set).map_err(|error| error.to_string())?;
    command::apply(ws, &Command::Variables(VariablesCommand::Set(set)), &stamp()).map_err(|error| error.0)
}

/// A board with a `Motion` collection (modes `standard` and `reduced`), `fast` 150 / 75 ms and `smooth`, and two
/// frames.
fn board() -> (Workspace, BoardId, BTreeMap<String, Id>) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Timing");
    variables(&mut ws, board, json!({ "collections": [{ "name": "motion", "modes": ["standard", "reduced"] }],
        "variables": [
            { "name": "fast", "kind": "duration", "collection": "motion",
              "values": { "standard": 150, "reduced": 75 } },
            { "name": "smooth", "kind": "easing", "collection": "motion", "value": "cubic-bezier(0.2, 0, 0, 1)" }] }))
    .unwrap();
    let ops = json!([
        { "op": "insert", "node": { "type": "frame", "key": "card", "name": "Card", "width": 200, "height": 100,
          "fill": "#FFFFFF",
          "children": [{ "type": "frame", "key": "dot", "name": "Dot", "width": 20, "height": 20 }] } },
        { "op": "insert", "node": { "type": "frame", "key": "toast", "name": "Toast", "y": 300, "width": 200,
          "height": 60, "fill": "#FFFFFF" } }
    ]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    (ws, board, outcome.names)
}

fn motion(ws: &mut Workspace, board: BoardId, ops: Value) -> Result<Outcome, String> {
    let apply: MotionApply = serde_json::from_value(json!({ "board": board, "ops": ops })).map_err(|e| e.to_string())?;
    command::apply(ws, &Command::Motion(MotionCommand::Apply(apply)), &stamp()).map_err(|error| error.0)
}

fn doc(ws: &Workspace, board: BoardId) -> &Document {
    &ws.board(board).unwrap().doc
}

/// Card: an `x` move 0 → fast, then an `opacity` key 100 ms after it; Toast: a fade in of `fast` with `smooth`.
fn animate(ws: &mut Workspace, board: BoardId) {
    motion(ws, board, json!([
        { "op": "composition_create", "frame": "@card", "duration_ms": 150 },
        { "op": "keys_set", "nodes": ["@dot"], "property": "x", "keys": [
            { "time_ms": 0, "value": -40, "easing": "$smooth", "length_ms": "$fast" }, { "time_ms": 999, "value": 0 },
            { "time_ms": 1100, "value": 10 }] },
        { "op": "composition_create", "frame": "@toast", "duration_ms": 1000 },
        { "op": "animate", "nodes": ["@toast"], "style": "fade_in", "duration_ms": "$fast", "easing": "$smooth" }
    ]))
    .unwrap();
}

fn key_times(doc: &Document, frame: Id) -> Vec<f32> {
    let composition = doc.timeline.composition(frame).unwrap();
    let keys = composition.layers.iter().flat_map(|layer| &layer.tracks).flat_map(|track| &track.keys);
    keys.map(|key| key.time_ms).collect()
}

#[test]
fn a_bound_length_moves_the_next_key_where_the_variable_says() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board);
    // The key typed at 999 lands at 0 + fast; the one after keeps its 101 ms distance.
    assert_eq!(key_times(doc(&ws, board), names["card"]), [0.0, 150.0, 251.0]);
    assert_eq!(key_times(doc(&ws, board), names["toast"]), [0.0, 150.0]);
}

#[test]
fn changing_the_duration_variable_moves_every_bound_animation_and_longer_compositions_keep_their_length() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board);
    variables(&mut ws, board, json!({ "variables": [{ "name": "fast", "values": { "standard": 200 } }] })).unwrap();
    let doc = doc(&ws, board);
    assert_eq!(key_times(doc, names["card"]), [0.0, 200.0, 301.0]);
    assert_eq!(key_times(doc, names["toast"]), [0.0, 200.0]);
    // The card ended before its content (150 < 301): it keeps its length; so does the toast, which ends later than
    // its keys.
    assert_eq!(doc.timeline.composition(names["card"]).unwrap().duration_ms, 150.0);
    assert_eq!(doc.timeline.composition(names["toast"]).unwrap().duration_ms, 1000.0);
}

#[test]
fn a_composition_that_ends_with_its_keys_follows_them() {
    let (mut ws, board, names) = board();
    motion(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@toast", "duration_ms": 150 },
        { "op": "animate", "nodes": ["@toast"], "style": "fade_in", "duration_ms": "$fast" }])).unwrap();
    variables(&mut ws, board, json!({ "variables": [{ "name": "fast", "values": { "standard": 200 } }] })).unwrap();
    assert_eq!(doc(&ws, board).timeline.composition(names["toast"]).unwrap().duration_ms, 200.0);
}

#[test]
fn a_frame_in_the_reduced_mode_plays_the_reduced_length() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board);
    let mode = json!({ "board": board, "item": names["toast"], "mode": "reduced" });
    let mode: crate::variables::VariableModeSet = serde_json::from_value(mode).unwrap();
    command::apply(&mut ws, &Command::Variables(VariablesCommand::ModeSet(mode)), &stamp()).unwrap();
    assert_eq!(key_times(doc(&ws, board), names["toast"]), [0.0, 75.0], "the toast's mode");
    assert_eq!(key_times(doc(&ws, board), names["card"]), [0.0, 150.0, 251.0], "the card keeps the standard mode");
}

#[test]
fn changing_a_saved_easing_changes_every_key_that_uses_it() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board);
    variables(&mut ws, board, json!({ "variables": [{ "name": "smooth", "value": "ease_in_out" }] })).unwrap();
    let (out, into) = Easing::Preset(EasingPreset::EaseInOut).sides().unwrap();
    for frame in [names["card"], names["toast"]] {
        let composition = doc(&ws, board).timeline.composition(frame).unwrap();
        let track = &composition.layers[0].tracks[0];
        assert_eq!((track.keys[0].ease_out, track.keys[1].ease_in), (out, into));
    }
}

#[test]
fn timeline_read_names_the_variables_a_key_follows() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board);
    let read = TimelineRead { board, composition: Some(NodeRef::Id(names["toast"])), ..Default::default() };
    let view = read::timeline(doc(&ws, board), &read).unwrap();
    let keys = serde_json::to_value(&view.compositions[0].layers[0].tracks[0].keys).unwrap();
    assert_eq!(keys, json!([{ "time_ms": 0.0, "value": 0.0, "easing": "$smooth", "length_ms": "$fast" },
        { "time_ms": 150.0, "value": 1.0 }]));
}

#[test]
fn a_plain_easing_detaches_the_keys_and_keys_length_set_null_detaches_the_length() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board);
    motion(&mut ws, board, json!([
        { "op": "keys_interpolation_set", "composition": "@toast", "nodes": ["@toast"], "easing": "linear" },
        { "op": "keys_length_set", "nodes": ["@toast"], "length_ms": null }])).unwrap();
    variables(&mut ws, board, json!({ "variables": [{ "name": "fast", "values": { "standard": 400 } },
        { "name": "smooth", "value": "ease_in" }] })).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["toast"]).unwrap();
    let keys = &composition.layers[0].tracks[0].keys;
    assert_eq!((keys[1].time_ms, keys[0].ease_out), (150.0, Interpolation::Linear), "neither follows any more");
}

#[test]
fn keys_length_set_binds_existing_keys() {
    let (mut ws, board, names) = board();
    motion(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@toast" },
        { "op": "keys_set", "nodes": ["@toast"], "property": "opacity", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 500, "value": 1 }] },
        { "op": "keys_length_set", "nodes": ["@toast"], "end_ms": 0, "length_ms": "$fast" }])).unwrap();
    assert_eq!(key_times(doc(&ws, board), names["toast"]), [0.0, 150.0]);
}

#[test]
fn a_variable_of_the_wrong_kind_is_refused() {
    let (mut ws, board, _) = board();
    let error = motion(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@toast" },
        { "op": "animate", "nodes": ["@toast"], "style": "fade_in", "duration_ms": "$smooth" }])).unwrap_err();
    assert!(error.contains("not a duration"), "{error}");
}

#[test]
fn easing_variables_check_their_text_and_a_curve_is_guessed() {
    let (mut ws, board, _) = board();
    let bad = json!({ "variables": [{ "name": "bad", "kind": "easing", "value": "wobbly" }] });
    let error = variables(&mut ws, board, bad).unwrap_err();
    assert!(error.contains("bad Easing value"), "{error}");
    variables(&mut ws, board, json!({ "variables": [{ "name": "snappy", "value": "cubic-bezier(0.3, 0, 0, 1)" }] }))
        .unwrap();
    let info = ws.project_info(board);
    assert_eq!(info.variables.iter().find(|variable| variable.name == "snappy").unwrap().kind, VariableKind::Easing);
}

#[test]
fn easing_text_reads_back_what_it_wrote() {
    for text in ["ease_out", "cubic-bezier(0.2, 0, 0, 1)", "spring(0.5)", "hold"] {
        assert_eq!(easing_text(parse_easing(text).unwrap()), text);
    }
    assert!(parse_easing("cubic-bezier(2, 0, 0, 1)").is_err(), "x outside 0–1");
    assert!(parse_easing("cubic-bezier(0.2, 0, 0)").is_err());
    assert!(parse_easing("").is_err());
    assert_eq!(parse_easing("ease-in-out").unwrap(), Easing::Preset(EasingPreset::EaseInOut));
}

#[test]
fn a_key_takes_an_easing_in_the_variables_spelling_too() {
    use crate::motion::timing::EasingValue;
    let curve: EasingValue = serde_json::from_value(json!("cubic-bezier(0.2, 0, 0, 1)")).unwrap();
    assert_eq!(curve, EasingValue::Easing(Easing::Curve([0.2, 0.0, 0.0, 1.0])));
    let array: EasingValue = serde_json::from_value(json!([0.2, 0, 0, 1])).unwrap();
    assert_eq!(array, curve, "the array and the text are the same curve");
    let preset: EasingValue = serde_json::from_value(json!("ease-out")).unwrap();
    assert_eq!(preset, EasingValue::Easing(Easing::Preset(EasingPreset::EaseOut)));
    let error = serde_json::from_value::<EasingValue>(json!("wobbly")).unwrap_err().to_string();
    assert!(error.contains("cubic-bezier") && error.contains("$smooth"), "{error}");
}

fn times_in(doc: &Document, name: &str) -> Vec<f32> {
    let composition = doc.timeline.compositions.iter().find(|composition| composition.name == name).unwrap();
    let keys = composition.layers.iter().flat_map(|layer| &layer.tracks).flat_map(|track| &track.keys);
    keys.map(|key| key.time_ms).collect()
}

#[test]
fn a_frames_second_composition_follows_its_timing_variables_and_its_frames_mode() {
    let (mut ws, board, names) = board();
    motion(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@toast", "name": "Enter", "duration_ms": 1000 },
        { "op": "keys_set", "nodes": ["@toast"], "property": "opacity", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 500, "value": 1 }] },
        { "op": "composition_create", "frame": "@toast", "name": "Exit", "duration_ms": 1000 },
        { "op": "keys_set", "nodes": ["@toast"], "property": "opacity", "keys": [
            { "time_ms": 0, "value": 1 }, { "time_ms": 500, "value": 0 }] },
        { "op": "keys_length_set", "composition": "Toast/Exit", "nodes": ["@toast"], "end_ms": 0,
          "length_ms": "$fast" }])).unwrap();
    assert_eq!(times_in(doc(&ws, board), "Exit"), [0.0, 150.0], "the key bound in Exit follows `fast`");
    assert_eq!(times_in(doc(&ws, board), "Enter"), [0.0, 500.0], "the frame's default is not bound");
    variables(&mut ws, board, json!({ "variables": [{ "name": "fast", "values": { "standard": 200 } }] })).unwrap();
    assert_eq!(times_in(doc(&ws, board), "Exit"), [0.0, 200.0]);
    let mode = json!({ "board": board, "item": names["toast"], "mode": "reduced" });
    let mode: crate::variables::VariableModeSet = serde_json::from_value(mode).unwrap();
    command::apply(&mut ws, &Command::Variables(VariablesCommand::ModeSet(mode)), &stamp()).unwrap();
    assert_eq!(times_in(doc(&ws, board), "Exit"), [0.0, 75.0], "the frame's reduced mode");
    assert_eq!(times_in(doc(&ws, board), "Enter"), [0.0, 500.0]);
}
