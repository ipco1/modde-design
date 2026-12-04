//! Speed, influence, joined handles and CSS curves (MO12.1.2, MO12.2, MO12.3, MO11.3.1, MO11.5).

use super::composition::{KeyValue, Property};
use super::easing::{self, Easing, Interpolation, Steps};
use super::read::{self, TimelineRead};
use super::tests::{doc, motion, screen};
use super::velocity::{self, KeysVelocityRead};
use crate::design_tree::NodeRef;
use crate::model::Id;
use crate::workspace::{BoardId, Workspace};
use serde_json::{Value, json};

/// The sidebar's x runs from 0 at 0 ms to 300 at 1000 ms (300 units per second on average), then to 100 at 2000 ms.
fn three_keys() -> Value {
    json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 2500 },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0, "easing": "linear" },
            { "time_ms": 1000, "value": 300, "easing": "linear" },
            { "time_ms": 2000, "value": 100 }] }
    ])
}

fn keys(ws: &Workspace, board: BoardId, node: Id) -> Vec<velocity::KeyVelocityView> {
    let read = KeysVelocityRead {
        board,
        pick: super::apply::KeyPick { nodes: vec![NodeRef::Id(node)], ..Default::default() },
    };
    velocity::read(doc(ws, board), &read).unwrap()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01 * b.abs().max(1.0)
}

#[test]
fn a_velocity_becomes_a_handle_and_reads_back_as_the_same_speed_and_influence() {
    let (mut ws, board, names) = screen();
    let sidebar = names["sidebar"];
    motion(&mut ws, board, three_keys()).unwrap();
    // Linear sides read as the segment's average speed at a third of its length.
    let before = keys(&ws, board, sidebar);
    assert!(close(before[0].velocity_out.unwrap().speed, 300.0));
    assert!(close(before[1].velocity_in.unwrap().speed, 300.0));
    assert!(close(before[1].velocity_out.unwrap().speed, -200.0));
    assert_eq!(before[0].velocity_in, None, "a first key has no in side");
    let set = json!([{ "op": "keys_interpolation_set", "nodes": ["@sidebar"], "property": "x", "start_ms": 0, "end_ms": 0,
        "velocity_out": { "speed": 600, "influence": 50 } }]);
    motion(&mut ws, board, set).unwrap();
    let after = keys(&ws, board, sidebar);
    let out = after[0].velocity_out.unwrap();
    assert!(close(out.speed, 600.0) && close(out.influence, 50.0), "{out:?}");
    // The handle is the unit-square one: x = influence, y = speed · x · seconds / change = 600 · 0.5 · 1 / 300 = 1.
    let layer = doc(&ws, board).timeline.compositions[0].layer(sidebar).unwrap();
    assert_eq!(layer.track(Property::X).unwrap().keys[0].ease_out, Interpolation::Bezier([0.5, 1.0]));
    // And the curve really leaves the key at that speed: 600 units/s is 6 units in the first 10 ms.
    let value = |time_ms: f32| match layer.track(Property::X).unwrap().sample(time_ms) {
        Some(KeyValue::Number(number)) => number,
        other => panic!("{other:?}"),
    };
    assert!((value(10.0) - 6.0).abs() < 0.5, "{}", value(10.0));
}

#[test]
fn a_velocity_that_cannot_shape_the_segment_says_why() {
    let (mut ws, board, _) = screen();
    motion(&mut ws, board, three_keys()).unwrap();
    let influence = json!([{ "op": "keys_interpolation_set", "nodes": ["@sidebar"], "end_ms": 0,
        "velocity_out": { "speed": 10, "influence": 0 } }]);
    assert!(motion(&mut ws, board, influence).unwrap_err().contains("influence goes from 0.1 to 100"));
    let flat = json!([
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "y", "keys": [
            { "time_ms": 0, "value": 5 }, { "time_ms": 1000, "value": 5 }] },
        { "op": "keys_interpolation_set", "nodes": ["@sidebar"], "property": "y", "end_ms": 0,
          "velocity_out": { "speed": 10, "influence": 30 } }
    ]);
    assert!(motion(&mut ws, board, flat).unwrap_err().contains("same value at both keys"));
}

#[test]
fn joined_handles_give_the_other_side_the_same_speed_and_broken_ones_do_not() {
    let (mut ws, board, names) = screen();
    let sidebar = names["sidebar"];
    motion(&mut ws, board, three_keys()).unwrap();
    // The middle key is joined: setting its in speed gives its out side the same speed, keeping its influence.
    let joined = json!([{ "op": "keys_interpolation_set", "nodes": ["@sidebar"], "property": "x",
        "start_ms": 1000, "end_ms": 1000, "velocity_in": { "speed": 400, "influence": 60 }, "handles": "joined" }]);
    motion(&mut ws, board, joined).unwrap();
    let middle = keys(&ws, board, sidebar)[1].clone();
    let (into, out) = (middle.velocity_in.unwrap(), middle.velocity_out.unwrap());
    assert!(close(into.speed, 400.0) && close(into.influence, 60.0), "{into:?}");
    assert!(close(out.speed, 400.0), "the out side follows: {out:?}");
    assert!(close(out.influence, 100.0 / 3.0), "and keeps its own influence: {out:?}");
    assert!(!middle.is_broken);
    // Broken: the in side moves alone.
    let broken = json!([{ "op": "keys_interpolation_set", "nodes": ["@sidebar"], "property": "x",
        "start_ms": 1000, "end_ms": 1000, "velocity_in": { "speed": 100, "influence": 60 }, "handles": "broken" }]);
    motion(&mut ws, board, broken).unwrap();
    let middle = keys(&ws, board, sidebar)[1].clone();
    assert!(close(middle.velocity_in.unwrap().speed, 100.0));
    assert!(close(middle.velocity_out.unwrap().speed, 400.0), "the out side stays");
    assert!(middle.is_broken);
    // Joining a broken key makes it continuous again, the out speed leading.
    let rejoin = json!([{ "op": "keys_interpolation_set", "nodes": ["@sidebar"], "property": "x",
        "start_ms": 1000, "end_ms": 1000, "handles": "joined" }]);
    motion(&mut ws, board, rejoin).unwrap();
    let middle = keys(&ws, board, sidebar)[1].clone();
    assert!(close(middle.velocity_in.unwrap().speed, 400.0) && !middle.is_broken);
}

#[test]
fn a_segment_reads_as_css_and_a_hold_or_spring_has_none() {
    let (mut ws, board, names) = screen();
    let sidebar = names["sidebar"];
    motion(&mut ws, board, three_keys()).unwrap();
    let set = json!([{ "op": "keys_interpolation_set", "nodes": ["@sidebar"], "property": "x", "start_ms": 0, "end_ms": 0,
        "easing": [0.25, 0.1, 0.25, 1.0] },
        { "op": "keys_interpolation_set", "nodes": ["@sidebar"], "property": "x", "start_ms": 1000, "end_ms": 1000,
        "easing": "hold" }]);
    motion(&mut ws, board, set).unwrap();
    let all = keys(&ws, board, sidebar);
    assert_eq!(all[0].css_to_next.as_deref(), Some("cubic-bezier(0.25, 0.1, 0.25, 1)"));
    assert_eq!(all[1].css_to_next, None, "CSS has no hold");
    assert_eq!(all[2].css_to_next, None, "the last key has no segment");
    assert_eq!(easing::css(Interpolation::Linear, Interpolation::Linear).unwrap(), "cubic-bezier(0, 0, 1, 1)");
}

#[test]
fn steps_jump_at_the_end_or_the_start_of_each_step() {
    let steps = |start| Interpolation::Steps(Steps { count: 4, start });
    let end = |fraction| easing::progress(steps(false), Interpolation::Linear, fraction);
    let start = |fraction| easing::progress(steps(true), Interpolation::Linear, fraction);
    assert_eq!((end(0.0), end(0.24), end(0.25), end(0.99), end(1.0)), (0.0, 0.0, 0.25, 0.75, 1.0));
    assert_eq!((start(0.0), start(0.01), start(0.25), start(0.26), start(1.0)), (0.0, 0.25, 0.25, 0.5, 1.0));
    let easing: Easing = serde_json::from_value(json!({ "steps": { "count": 6, "start": true } })).unwrap();
    let (out, into) = easing.sides().unwrap();
    assert_eq!(Easing::of_sides(out, into), easing);
    assert_eq!(easing::css(out, into).unwrap(), "steps(6, start)");
    let too_many: Easing = serde_json::from_value(json!({ "steps": { "count": 500 } })).unwrap();
    assert!(too_many.sides().unwrap_err().contains("1 to 64"));
}

#[test]
fn keys_take_steps_and_timeline_read_names_them() {
    let (mut ws, board, names) = screen();
    let sidebar = names["sidebar"];
    motion(&mut ws, board, three_keys()).unwrap();
    let set = json!([{ "op": "keys_interpolation_set", "nodes": ["@sidebar"], "property": "x", "start_ms": 0, "end_ms": 0,
        "easing": { "steps": { "count": 3 } } }]);
    motion(&mut ws, board, set).unwrap();
    let layer = doc(&ws, board).timeline.compositions[0].layer(sidebar).unwrap();
    let at = |time_ms: f32| match layer.track(Property::X).unwrap().sample(time_ms) {
        Some(KeyValue::Number(number)) => number,
        other => panic!("{other:?}"),
    };
    assert_eq!((at(100.0), at(400.0), at(700.0), at(1000.0)), (0.0, 100.0, 200.0, 300.0));
    let read = TimelineRead { board, properties: Some(vec![Property::X]), ..Default::default() };
    let view = read::timeline(doc(&ws, board), &read).unwrap();
    let written = serde_json::to_value(&view.compositions[0].layers[0].tracks[0].keys).unwrap();
    assert_eq!(written[0]["easing"], json!({ "steps": { "count": 3, "start": false } }));
    assert_eq!(keys(&ws, board, sidebar)[0].velocity_out, None, "a staircase has no speed");
}
