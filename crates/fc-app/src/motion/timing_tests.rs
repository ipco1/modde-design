//! Headless tests of project timing in the Motion screen (MOA12's app side): the key menu's Length and Saved
//! easings rows send the same `keys_length_set` / `keys_interpolation_set` agents use, a changed variable moves
//! the keys, and the Keyframe section shows for the selected keys.

use super::component_tests::{has_text, painted_texts};
use super::edit::KeyRef;
use super::tests::Harness;
use super::timing;
use fc_core::motion::MotionOp;
use fc_core::motion::composition::Property;
use fc_core::variables::{VariablesCommand, VariablesSet};
use fc_core::{Command, Id};
use serde_json::json;

/// The harness's Card open in Motion with a badge `x` move 0 → 400 ms, `fast` = 150 ms and `smooth`.
fn timed() -> (Harness, Id, Vec<KeyRef>) {
    let mut harness = Harness::new("timing");
    let (card, badge) = (harness.id("card"), harness.id("badge"));
    set_variables(&mut harness, json!([
        { "name": "fast", "kind": "duration", "value": 150 },
        { "name": "smooth", "kind": "easing", "value": "cubic-bezier(0.2, 0, 0, 1)" }]));
    super::open_composition(&mut harness.app, card);
    let keys = json!({ "op": "keys_set", "nodes": [badge], "property": "x",
        "keys": [{ "time_ms": 0, "value": -40 }, { "time_ms": 400, "value": 0 }] });
    let op: MotionOp = serde_json::from_value(keys).unwrap();
    assert!(super::edit::run(&mut harness.app, vec![op]));
    let first = KeyRef { node: badge, property: Property::X, time_ms: 0.0 };
    (harness, badge, vec![first])
}

fn set_variables(harness: &mut Harness, variables: serde_json::Value) {
    let set = json!({ "board": harness.app.current, "variables": variables });
    let set: VariablesSet = serde_json::from_value(set).unwrap();
    harness.app.dispatch(Command::Variables(VariablesCommand::Set(set))).unwrap();
}

fn x_times(harness: &Harness, badge: Id) -> Vec<f32> {
    let composition = super::composition(&harness.app).unwrap();
    let track = composition.layer(badge).unwrap().track(Property::X).unwrap();
    track.keys.iter().map(|key| key.time_ms).collect()
}

#[test]
fn binding_a_length_moves_the_next_key_and_the_variable_moves_it_again() {
    let (mut harness, badge, keys) = timed();
    timing::bind_length(&mut harness.app, &keys, Some("fast"));
    assert_eq!(x_times(&harness, badge), [0.0, 150.0]);
    assert_eq!(timing::bound_length(&harness.app, &keys).as_deref(), Some("fast"));
    set_variables(&mut harness, json!([{ "name": "fast", "value": 200 }]));
    assert_eq!(x_times(&harness, badge), [0.0, 200.0], "the variables window's change moves the key");
    timing::bind_length(&mut harness.app, &keys, None);
    assert_eq!(timing::bound_length(&harness.app, &keys), None);
    assert_eq!(x_times(&harness, badge), [0.0, 200.0], "detaching keeps the key where it is");
}

#[test]
fn a_saved_easing_binds_and_detach_keeps_its_curve() {
    let (mut harness, _, keys) = timed();
    timing::bind_easing(&mut harness.app, &keys, "smooth");
    assert_eq!(timing::bound_easing(&harness.app, &keys).as_deref(), Some("smooth"));
    timing::detach_easing(&mut harness.app, &keys);
    assert_eq!(timing::bound_easing(&harness.app, &keys), None);
    let read = fc_core::motion::read::TimelineRead { board: harness.app.current, ..Default::default() };
    let view = fc_core::motion::read::timeline(&harness.app.doc, &read);
    let key = serde_json::to_value(&view.unwrap().compositions[0].layers[0].tracks[0].keys[0]).unwrap();
    let curve: Vec<f64> = key["easing"].as_array().expect("a plain curve").iter().filter_map(|n| n.as_f64()).collect();
    let expected = [0.2, 0.0, 0.0, 1.0];
    let is_same = curve.len() == 4 && curve.iter().zip(expected).all(|(got, want)| (got - want).abs() < 1e-6);
    assert!(is_same, "the curve stays, unbound: {curve:?}");
}

#[test]
fn save_as_easing_and_new_duration_variable_make_a_variable_the_keys_follow() {
    let (mut harness, _, keys) = timed();
    timing::save_easing(&mut harness.app, &keys);
    assert_eq!(timing::bound_easing(&harness.app, &keys).as_deref(), Some("easing"));
    timing::new_duration_variable(&mut harness.app, &keys);
    assert_eq!(timing::bound_length(&harness.app, &keys).as_deref(), Some("duration"));
    let palette = crate::design::variables::palette(&mut harness.app);
    assert_eq!(timing::duration_label(&palette, "duration"), "400 ms", "as long as the segment was");
}

#[test]
fn the_keyframe_section_shows_for_the_selected_keys() {
    let (mut harness, _, keys) = timed();
    harness.app.motion_ui.timeline.selected_keys = keys;
    let texts = painted_texts(&mut harness);
    assert!(has_text(&texts, "Keyframe · x"), "the section's title names the property");
    assert!(has_text(&texts, "The segment lasts 400 ms"), "and the segment's length");
}
