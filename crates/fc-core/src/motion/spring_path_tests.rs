//! Springs (MO11.4) and motion paths (MO14.2): MOA5's rules.

use super::composition::{KeyValue, Property};
use super::easing::{self, Easing, EasingPreset, Interpolation, Spring};
use super::read::{self, KeysCopy, TimelineRead};
use super::tests::{doc, motion, screen};
use crate::model::Id;
use crate::workspace::{BoardId, Workspace};
use serde_json::{Value, json};

/// The sidebar's position at composition time `time_ms`, relative to its design.
fn offset(ws: &Workspace, board: BoardId, node: Id, time_ms: f32) -> (f32, f32) {
    let composition = &doc(ws, board).timeline.compositions[0];
    let layer = composition.layer(node).unwrap();
    let axis = |property| match layer.track(property).unwrap().sample(time_ms - layer.offset_ms) {
        Some(KeyValue::Number(number)) => number,
        other => panic!("{other:?}"),
    };
    (axis(Property::X), axis(Property::Y))
}

/// The sidebar flies in from 300 px left and 200 px below in a straight line, 0 to 1000 ms.
fn flight(easing: &str) -> Value {
    json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1500 },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "x", "keys": [
            { "time_ms": 0, "value": -300, "easing": easing }, { "time_ms": 1000, "value": 0 }] },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "y", "keys": [
            { "time_ms": 0, "value": 200, "easing": easing }, { "time_ms": 1000, "value": 0 }] }
    ])
}

fn bend() -> Value {
    json!([{ "op": "motion_path_set", "nodes": ["@sidebar"], "points": [
        { "time_ms": 0, "path_out": [0, -240] }, { "time_ms": 1000, "path_in": [-160, 0] }] }])
}

fn close(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01
}

#[test]
fn a_spring_overshoots_swings_back_and_settles_exactly_on_the_next_key() {
    let spring = |bounce| Interpolation::Spring(Spring { bounce });
    let samples = |bounce| -> Vec<f32> {
        (0..=200).map(|step| easing::progress(spring(bounce), Interpolation::Linear, step as f32 / 200.0)).collect()
    };
    let bouncy = samples(0.5);
    let peak_at = (0..bouncy.len()).max_by(|a, b| bouncy[*a].total_cmp(&bouncy[*b])).unwrap();
    let peak = bouncy[peak_at];
    assert!(peak > 1.12 && peak < 1.2, "bounce 0.5 overshoots about 16 %, not {peak}");
    assert!(bouncy[peak_at..].iter().any(|progress| *progress < 0.99), "and swings back");
    assert_eq!(bouncy[200], 1.0);
    assert!((bouncy[199] - 1.0).abs() < 0.02, "settled before the key, no jump at the end");
    let soft = samples(0.0);
    assert!(soft.windows(2).all(|pair| pair[1] >= pair[0] - 1e-6), "bounce 0 never goes back");
    assert!(soft.iter().all(|progress| *progress <= 1.0 + 1e-6), "and never overshoots");
}

#[test]
fn spring_easings_read_as_names_or_a_bounce_and_bad_ones_say_what_an_easing_is() {
    let preset: Easing = serde_json::from_value(json!("spring_bouncy")).unwrap();
    assert_eq!(preset, Easing::Preset(EasingPreset::SpringBouncy));
    let custom: Easing = serde_json::from_value(json!({ "spring": { "bounce": 0.4 } })).unwrap();
    let (out, into) = custom.sides().unwrap();
    assert_eq!((out, into), (Interpolation::Spring(Spring { bounce: 0.4 }), Interpolation::Linear));
    assert_eq!(Easing::of_sides(out, into), custom);
    let (out, into) = preset.sides().unwrap();
    assert_eq!(Easing::of_sides(out, into), preset, "a preset's spring reads back as its name");
    let too_bouncy: Easing = serde_json::from_value(json!({ "spring": { "bounce": 1.5 } })).unwrap();
    assert!(too_bouncy.sides().unwrap_err().contains("from 0 to 0.9"));
    let unknown = serde_json::from_value::<Easing>(json!("boing")).unwrap_err().to_string();
    assert!(unknown.contains("spring_bouncy") && unknown.contains("[x1, y1, x2, y2]"), "{unknown}");
}

#[test]
fn keys_take_a_spring_and_timeline_read_names_it() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, flight("spring_bouncy")).unwrap();
    let past = offset(&ws, board, names["sidebar"], 300.0);
    assert!(past.0 > 0.0 && past.1 < 0.0, "the bounce carries the sidebar past its design at 300 ms: {past:?}");
    assert!(close(offset(&ws, board, names["sidebar"], 1000.0), (0.0, 0.0)));
    let read = TimelineRead { board, properties: Some(vec![Property::X]), ..Default::default() };
    let view = read::timeline(doc(&ws, board), &read).unwrap();
    let keys = serde_json::to_value(&view.compositions[0].layers[0].tracks[0].keys).unwrap();
    assert_eq!(keys[0]["easing"], "spring_bouncy");
    let interpolation = json!([{ "op": "keys_interpolation_set", "nodes": ["@sidebar"], "end_ms": 0,
        "ease_out": { "spring": { "bounce": 3 } } }]);
    assert!(motion(&mut ws, board, interpolation).unwrap_err().contains("bounce goes from 0"));
}

#[test]
fn motion_path_set_bends_the_path_and_keeps_the_ends_and_the_timing() {
    let (mut ws, board, names) = screen();
    let sidebar = names["sidebar"];
    motion(&mut ws, board, flight("linear")).unwrap();
    assert!(close(offset(&ws, board, sidebar, 500.0), (-150.0, 100.0)), "straight before the bend");
    motion(&mut ws, board, bend()).unwrap();
    let middle = offset(&ws, board, sidebar, 500.0);
    let expected_x = 0.125 * -300.0 + 0.375 * -300.0 + 0.375 * -160.0;
    let expected_y = 0.125 * 200.0 + 0.375 * -40.0;
    assert!(close(middle, (expected_x, expected_y)), "on the bezier halfway: {middle:?}");
    assert!(close(offset(&ws, board, sidebar, 0.0), (-300.0, 200.0)));
    assert!(close(offset(&ws, board, sidebar, 1000.0), (0.0, 0.0)));
    // The easing only says how fast the sidebar runs along the same curve: where the eased motion is at a time is
    // where the linear one is at the eased progress.
    let ease = json!([{ "op": "keys_interpolation_set", "nodes": ["@sidebar"], "end_ms": 0, "easing": "ease_out" }]);
    motion(&mut ws, board, ease).unwrap();
    let times: Vec<f32> = (0..=10).map(|step| step as f32 * 100.0).collect();
    let eased: Vec<(f32, f32)> = times.iter().map(|time_ms| offset(&ws, board, sidebar, *time_ms)).collect();
    let linear = json!([{ "op": "keys_interpolation_set", "nodes": ["@sidebar"], "end_ms": 0, "easing": "linear" }]);
    motion(&mut ws, board, linear).unwrap();
    let (out, into) = Easing::Preset(EasingPreset::EaseOut).sides().unwrap();
    for (time_ms, eased) in times.iter().zip(eased) {
        let progress = easing::progress(out, into, time_ms / 1000.0);
        let on_curve = offset(&ws, board, sidebar, progress * 1000.0);
        assert!(close(eased, on_curve), "at {time_ms} ms {eased:?} is off the curve ({on_curve:?})");
    }
}

#[test]
fn a_spring_on_a_bent_path_swings_past_the_end_the_way_the_path_arrives() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, flight("spring_bouncy")).unwrap();
    motion(&mut ws, board, bend()).unwrap();
    // The path arrives from the left (handle [-160, 0]), so the overshoot goes right and stays level.
    let past = offset(&ws, board, names["sidebar"], 400.0);
    assert!(past.0 > 5.0 && past.1.abs() < 0.01, "{past:?}");
}

#[test]
fn motion_path_set_needs_both_position_keys_and_null_straightens_it() {
    let (mut ws, board, names) = screen();
    let only_x = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "x", "keys": [
            { "time_ms": 0, "value": -300 }, { "time_ms": 1000, "value": 0 }] }]);
    motion(&mut ws, board, only_x).unwrap();
    let error = motion(&mut ws, board, bend()).unwrap_err();
    assert!(error.contains("no y key at 0 ms"), "{error}");
    let y = json!([{ "op": "keys_set", "nodes": ["@sidebar"], "property": "y", "keys": [
        { "time_ms": 0, "value": 200 }, { "time_ms": 1000, "value": 0 }] }]);
    motion(&mut ws, board, y).unwrap();
    motion(&mut ws, board, bend()).unwrap();
    let straight = json!([{ "op": "motion_path_set", "nodes": ["@sidebar"], "points": [
        { "time_ms": 0, "path_out": null }, { "time_ms": 1000, "path_in": null }] }]);
    motion(&mut ws, board, straight).unwrap();
    assert!(close(offset(&ws, board, names["sidebar"], 500.0), (-150.0, 100.0)));
    let on_opacity = json!([{ "op": "keys_set", "nodes": ["@sidebar"], "property": "opacity", "keys": [
        { "time_ms": 0, "value": 0, "path_out": 10 }, { "time_ms": 100, "value": 1 }] }]);
    assert!(motion(&mut ws, board, on_opacity).unwrap_err().contains("only x and y keys bend"));
    let huge = json!([{ "op": "motion_path_set", "nodes": ["@sidebar"], "points": [
        { "time_ms": 0, "path_out": [1e30, 0] }] }]);
    assert!(motion(&mut ws, board, huge).unwrap_err().contains("handle"));
}

#[test]
fn an_unknown_field_on_a_key_is_refused_instead_of_dropped() {
    let (mut ws, board, _) = screen();
    let typo = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "x", "keys": [
            { "time_ms": 0, "value": -300, "eassing": "ease_out" }, { "time_ms": 1000, "value": 0 }] }]);
    assert!(motion(&mut ws, board, typo).unwrap_err().contains("eassing"));
}

#[test]
fn path_handles_show_in_timeline_read_and_travel_with_copied_keys() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, flight("linear")).unwrap();
    motion(&mut ws, board, bend()).unwrap();
    let read = TimelineRead { board, properties: Some(vec![Property::Y]), ..Default::default() };
    let view = read::timeline(doc(&ws, board), &read).unwrap();
    let keys = serde_json::to_value(&view.compositions[0].layers[0].tracks[0].keys).unwrap();
    assert_eq!((keys[0]["path_out"].clone(), keys[1]["path_in"].clone()), (json!(-240.0), json!(0.0)));
    let copy = KeysCopy {
        board,
        composition: None,
        node: crate::design_tree::NodeRef::Key("@sidebar".into()),
        properties: None,
        start_ms: None,
        end_ms: None,
    };
    let copied = read::copy(doc(&ws, board), &copy).unwrap();
    let paste = json!([{ "op": "keys_paste", "nodes": ["@logo"], "at_ms": 0, "tracks": copied.tracks }]);
    motion(&mut ws, board, paste).unwrap();
    assert!(close(offset(&ws, board, names["logo"], 500.0), offset(&ws, board, names["sidebar"], 500.0)));
}
