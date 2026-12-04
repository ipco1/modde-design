//! Headless tests of MOA5's app side: the Spring rows of the key easing menu, and the viewer's motion path, whose
//! handles bend the path with `motion_path_set` and whose points straighten with a double-click.

use super::edit::{self, EasingChoice, KeyRef};
use super::tests::Harness;
use eframe::egui::{self, Modifiers, PointerButton, Pos2};
use fc_core::motion::composition::{Key, KeyValue, Property};
use fc_core::motion::easing::{EasingPreset, Interpolation, Spring, SPRING_BOUNCY_BOUNCE};
use fc_core::motion::{MotionApply, MotionCommand};
use fc_core::{Command, Id, V2, v2};
use serde_json::json;

/// The badge flies in from 200 px left and 120 px below, 0 to 1000 ms, selected.
pub(super) fn flying_badge(name: &str) -> (Harness, Id) {
    let mut harness = Harness::new(name);
    let badge = harness.id("badge");
    let ops = json!([
        { "op": "keys_set", "nodes": ["@badge"], "property": "x", "keys": [
            { "time_ms": 0, "value": -200 }, { "time_ms": 1000, "value": 0 }] },
        { "op": "keys_set", "nodes": ["@badge"], "property": "y", "keys": [
            { "time_ms": 0, "value": 120 }, { "time_ms": 1000, "value": 0 }] }]);
    let apply: MotionApply = serde_json::from_value(json!({ "board": harness.space, "ops": ops })).unwrap();
    harness.app.dispatch(Command::Motion(MotionCommand::Apply(apply))).unwrap();
    harness.app.commit_history();
    harness.app.sel.items = vec![badge];
    harness.frame(vec![]);
    harness.frame(vec![]);
    (harness, badge)
}

fn key(harness: &Harness, node: Id, property: Property, index: usize) -> Key {
    harness.composition().layer(node).unwrap().track(property).unwrap().keys[index].clone()
}

/// Where a world point is on screen in the viewer.
pub(super) fn screen(harness: &Harness, world: V2) -> Pos2 {
    harness.app.motion_ui.viewer.cam.to_screen(harness.app.motion_ui.viewer.rect.0, world)
}

#[test]
fn the_easing_menus_spring_rows_put_a_spring_on_the_keys() {
    let (mut harness, badge) = flying_badge("spring-menu");
    let first = KeyRef { node: badge, property: Property::X, time_ms: 0.0 };
    edit::set_easing(&mut harness.app, &[first], EasingChoice::Spring(EasingPreset::SpringBouncy));
    let spring = Interpolation::Spring(Spring { bounce: SPRING_BOUNCY_BOUNCE });
    assert_eq!(key(&harness, badge, Property::X, 0).ease_out, spring);
    edit::set_easing(&mut harness.app, &[first], EasingChoice::Linear);
    assert_eq!(key(&harness, badge, Property::X, 0).ease_out, Interpolation::Linear, "Linear takes it off again");
}

#[test]
fn dragging_a_path_handle_in_the_viewer_bends_the_path_with_motion_path_set() {
    let (mut harness, badge) = flying_badge("path-handle");
    let design = harness.app.doc.item(badge).unwrap().transform.pos;
    let start = design + v2(-200.0, 120.0);
    // The straight handle out of the first point: a third of the way to the end.
    let handle = start + v2(200.0 / 3.0, -40.0);
    let zoom = harness.app.motion_ui.viewer.cam.zoom;
    let from = screen(&harness, handle);
    harness.drag(from, from + egui::vec2(0.0, -60.0));
    let x = key(&harness, badge, Property::X, 0);
    let y = key(&harness, badge, Property::Y, 0);
    assert!((x.path_out.unwrap() - 200.0 / 3.0).abs() < 0.5, "{:?}", x.path_out);
    assert!((y.path_out.unwrap() - (-40.0 - 60.0 / zoom)).abs() < 0.5, "{:?}", y.path_out);
    assert_eq!((x.time_ms, x.value), (0.0, KeyValue::Number(-200.0)), "the key's time and value stay");
    assert!(harness.app.sel.items == vec![badge], "the drag keeps the layer selected");
}

#[test]
fn double_clicking_a_path_point_makes_it_a_corner_again() {
    let (mut harness, badge) = flying_badge("path-corner");
    let bend = json!([{ "op": "motion_path_set", "nodes": ["@badge"], "points": [
        { "time_ms": 0, "path_out": [0, -150] }] }]);
    let apply: MotionApply = serde_json::from_value(json!({ "board": harness.space, "ops": bend })).unwrap();
    harness.app.dispatch(Command::Motion(MotionCommand::Apply(apply))).unwrap();
    harness.frame(vec![]);
    let design = harness.app.doc.item(badge).unwrap().transform.pos;
    let start = design + v2(-200.0, 120.0);
    // The start sits left of the frame, under the browser at the fitted zoom: bring it to the viewer's middle.
    let rect = harness.app.motion_ui.viewer.rect.0;
    harness.app.motion_ui.viewer.cam.center_on(rect, start);
    harness.frame(vec![]);
    let point = screen(&harness, start);
    let button = |pressed| egui::Event::PointerButton {
        pos: point,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.frame(vec![egui::Event::PointerMoved(point)]);
    for _ in 0..2 {
        harness.frame(vec![button(true)]);
        harness.frame(vec![button(false)]);
    }
    harness.frame(vec![]);
    assert_eq!(key(&harness, badge, Property::Y, 0).path_out, None);
    assert_eq!(harness.app.sel.items, vec![badge], "a click on the path keeps the selection");
}
