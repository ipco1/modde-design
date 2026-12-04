//! Headless tests of the graph editor's curve tools in Motion (MO12.1.2, MO12.2, MO12.3, MO12.4.1, MO11.3.1):
//! the speed graph's handles, joined and broken handles, the Keyframe Velocity dialog and Copy as CSS.

use super::edit::keys::{self as key_edit, KeyVelocity};
use super::edit::{self, KeyRef};
use super::tests::Harness;
use super::timeline::graph::GraphKind;
use eframe::egui::{self, Key, Modifiers, Pos2, pos2};
use fc_core::Id;
use fc_core::design_tree::NodeRef;
use fc_core::motion::MotionOp;
use fc_core::motion::apply::{KeyInput, KeysSet, ValueInput};
use fc_core::motion::composition::Property;
use fc_core::motion::easing::{EasingPreset, Interpolation};
use fc_core::motion::velocity::{HandleMode, Velocity};

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.02 * b.abs().max(1.0)
}

/// The badge's x runs 0 → 100 over the first second, then 100 → 40 over the next: a speed of 100 units/s coming
/// into the middle key and −60 units/s leaving it (both linear). The graph editor is open, the middle key selected.
fn graph_with_three_keys(name: &str) -> (Harness, Id, KeyRef) {
    let mut harness = Harness::new(name);
    let badge = harness.id("badge");
    let keys = [(0.0, 0.0), (1_000.0, 100.0), (2_000.0, 40.0)]
        .iter()
        .map(|(time_ms, value)| KeyInput {
            time_ms: *time_ms,
            value: ValueInput::Number(*value),
            easing: None,
            length_ms: None,
            path_in: None,
            path_out: None,
        })
        .collect();
    let composition = harness.app.motion_ui.active.map(NodeRef::Id);
    let set = KeysSet { composition, nodes: vec![NodeRef::Id(badge)], property: Property::X, keys, stagger_ms: None };
    assert!(edit::run(&mut harness.app, vec![MotionOp::KeysSet(set)]));
    harness.app.commit_history();
    let middle = KeyRef { node: badge, property: Property::X, time_ms: 1_000.0 };
    harness.app.sel.set(badge);
    harness.app.motion_ui.timeline.shows_graph = true;
    harness.app.motion_ui.timeline.selected_keys = vec![middle];
    for _ in 0..3 {
        harness.frame(vec![]);
    }
    (harness, badge, middle)
}

fn velocity(harness: &Harness, key: &KeyRef) -> KeyVelocity {
    key_edit::velocity_of(harness.composition(), key).expect("a number key")
}

/// Where `value` of the graph being shown at `time_ms` is on screen.
fn on_graph(harness: &Harness, time_ms: f32, value: f32) -> Pos2 {
    let timeline = &harness.app.motion_ui.timeline;
    let (area, low, high) = timeline.graph.last_plot.expect("the graph was drawn");
    pos2(timeline.x_of(time_ms), area.bottom() - (value - low) / (high - low) * area.height())
}

/// A drag like `Harness::drag` with one more frame at the end spot before the release: a widget sees the pointer a
/// frame late, so without it the drag lets go one step short of `to`.
fn drag_and_settle(harness: &mut Harness, from: Pos2, to: Pos2) {
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.frame(vec![egui::Event::PointerMoved(from)]);
    harness.frame(vec![button(from, true)]);
    for step in 1..=6 {
        harness.frame(vec![egui::Event::PointerMoved(from + (to - from) * (step as f32 / 6.0))]);
    }
    harness.frame(vec![egui::Event::PointerMoved(to)]);
    harness.frame(vec![button(to, false)]);
    harness.frame(vec![egui::Event::PointerMoved(to)]);
    harness.app.commit_history();
}

#[test]
fn dragging_a_speed_handle_sets_speed_and_influence_and_a_joined_key_keeps_one_speed() {
    let (mut harness, _, middle) = graph_with_three_keys("speed-drag");
    harness.app.motion_ui.timeline.graph.kind = GraphKind::Speed;
    harness.frame(vec![]);
    let before = velocity(&harness, &middle);
    assert!(close(before.velocity_in.unwrap().speed, 100.0) && close(before.velocity_out.unwrap().speed, -60.0));
    // The out handle sits a third of the way into the next segment, at the out speed.
    let handle = on_graph(&harness, 1_000.0 + 1_000.0 / 3.0, -60.0);
    // Drag it to half the segment and a quarter up from the bottom of the graph (a handle dragged out of the plot
    // stops following the pointer, so the aim stays inside it).
    let (_, low, high) = harness.app.motion_ui.timeline.graph.last_plot.unwrap();
    let wanted = low + 0.25 * (high - low);
    let target = on_graph(&harness, 1_500.0, wanted);
    drag_and_settle(&mut harness, handle, target);
    let after = velocity(&harness, &middle);
    let out = after.velocity_out.unwrap();
    assert!(close(out.speed, wanted) && (out.influence - 50.0).abs() < 4.0, "{out:?} should be near {wanted}");
    // Joined (the default): the in side took the same speed and kept its own influence.
    let into = after.velocity_in.unwrap();
    assert!(close(into.speed, wanted), "{into:?}");
    assert!((into.influence - 100.0 / 3.0).abs() < 1.0, "{into:?}");
    assert!(!after.is_broken);
}

#[test]
fn a_broken_key_moves_one_side_alone_and_joining_it_makes_it_continuous_again() {
    let (mut harness, badge, middle) = graph_with_three_keys("broken");
    // The graph drags send this: the dragged side as a handle and the key's mode.
    let segment = (badge, Property::X, 1_000.0, 2_000.0);
    assert!(key_edit::set_handle(&mut harness.app, segment, key_edit::Handle::Out, [0.4, 0.2], HandleMode::Broken));
    let broken = velocity(&harness, &middle);
    assert!(broken.is_broken);
    assert!(close(broken.velocity_in.unwrap().speed, 100.0), "the in side stays: {broken:?}");
    assert!(!close(broken.velocity_out.unwrap().speed, 100.0));
    assert!(key_edit::set_handle_mode(&mut harness.app, &[middle], HandleMode::Joined));
    let joined = velocity(&harness, &middle);
    assert!(!joined.is_broken);
    assert!(close(joined.velocity_in.unwrap().speed, joined.velocity_out.unwrap().speed), "{joined:?}");
}

#[test]
fn a_value_graph_handle_drag_leaves_the_joined_other_side_at_the_same_speed() {
    let (mut harness, badge, middle) = graph_with_three_keys("joined-value");
    // The in handle of the middle key: a third of the way back along the first segment (linear: 2/3, 2/3).
    let handle = on_graph(&harness, 1_000.0 * 2.0 / 3.0, 100.0 * 2.0 / 3.0);
    let target = on_graph(&harness, 600.0, 100.0);
    harness.drag(handle, target);
    let track = harness.composition().layer(badge).unwrap().track(Property::X).unwrap();
    assert!(matches!(track.keys[1].ease_in, Interpolation::Bezier(_)), "{:?}", track.keys[1].ease_in);
    let key = velocity(&harness, &middle);
    assert!(close(key.velocity_in.unwrap().speed, key.velocity_out.unwrap().speed), "continuous: {key:?}");
}

#[test]
fn keyframe_velocity_opens_on_ctrl_shift_k_with_the_keys_numbers_and_applies_both_sides() {
    let (mut harness, _, middle) = graph_with_three_keys("velocity-dialog");
    harness.press(Key::K, Modifiers::COMMAND | Modifiers::SHIFT);
    let dialog = harness.app.motion_ui.timeline.graph.velocity_dialog.clone().expect("Ctrl+Shift+K opens it");
    assert!(dialog.has_in && dialog.has_out && dialog.is_joined);
    assert!(close(dialog.velocity_in.speed, 100.0) && close(dialog.velocity_out.speed, -60.0));
    // OK sends this one command.
    let broken = Some(HandleMode::Broken);
    let (into, out) = (Velocity { speed: 250.0, influence: 20.0 }, Velocity { speed: -10.0, influence: 70.0 });
    assert!(key_edit::set_velocity(&mut harness.app, &dialog.keys, Some(into), Some(out), broken));
    let after = velocity(&harness, &middle);
    let (got_in, got_out) = (after.velocity_in.unwrap(), after.velocity_out.unwrap());
    assert!(close(got_in.speed, 250.0) && close(got_in.influence, 20.0), "{got_in:?}");
    assert!(close(got_out.speed, -10.0) && close(got_out.influence, 70.0), "{got_out:?}");
    assert!(after.is_broken);
}

#[test]
fn the_keyframe_velocity_dialog_does_not_open_without_a_key_that_has_a_speed() {
    let (mut harness, badge, _) = graph_with_three_keys("velocity-none");
    harness.app.motion_ui.timeline.selected_keys = Vec::new();
    harness.press(Key::K, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(harness.app.motion_ui.timeline.graph.velocity_dialog.is_none());
    // A hold has no speed on either side of its segment's start, and the first key has no in side: only the out.
    let first = KeyRef { node: badge, property: Property::X, time_ms: 0.0 };
    super::velocity_dialog::open(&mut harness.app, &[first]);
    let dialog = harness.app.motion_ui.timeline.graph.velocity_dialog.clone().unwrap();
    assert!(!dialog.has_in && dialog.has_out);
}

#[test]
fn copy_as_css_names_the_segment_a_key_starts() {
    let (mut harness, _, middle) = graph_with_three_keys("css");
    let first = KeyRef { time_ms: 0.0, ..middle };
    edit::set_easing(&mut harness.app, &[first], edit::EasingChoice::Spring(EasingPreset::Spring));
    assert_eq!(key_edit::segment_css(harness.composition(), &first), None, "CSS has no spring");
    edit::set_easing(&mut harness.app, &[first], edit::EasingChoice::Custom([0.25, 0.1, 0.25, 1.0]));
    let css = key_edit::segment_css(harness.composition(), &first);
    assert_eq!(css.as_deref(), Some("cubic-bezier(0.25, 0.1, 0.25, 1)"));
    let last = KeyRef { time_ms: 2_000.0, ..middle };
    assert_eq!(key_edit::segment_css(harness.composition(), &last), None, "the last key starts no segment");
}

#[test]
fn the_reference_graph_and_the_speed_graph_draw_and_frame_around_zero() {
    let (mut harness, _, _) = graph_with_three_keys("reference");
    harness.app.motion_ui.timeline.graph.has_reference = true;
    harness.frame(vec![]);
    let (_, low, high) = harness.app.motion_ui.timeline.graph.last_plot.unwrap();
    assert!(low <= 0.0 && high >= 100.0, "the value graph fits 0 to 100: {low}..{high}");
    harness.app.motion_ui.timeline.graph.kind = GraphKind::Speed;
    harness.frame(vec![]);
    let (_, low, high) = harness.app.motion_ui.timeline.graph.last_plot.unwrap();
    assert!(low < -60.0 && high > 100.0, "the speed graph takes in 100 and −60 units/s: {low}..{high}");
}
