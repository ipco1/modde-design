//! Headless tests of MOA6's app side: a composition dragged from the browser onto the timeline nests at the drop's
//! time, its bar moves like any layer's, a double-click on its row opens it, and the viewer hides it outside its
//! bar.

use super::browser::NestDrag;
use super::tests::Harness;
use super::timeline::rows::{self, BarPart, Row, TimeDrag};
use eframe::egui::{self, Modifiers, PointerButton, Pos2};
use fc_core::design_tree::{DesignApply, DesignCommand};
use fc_core::motion::{MotionApply, MotionCommand};
use fc_core::{Command, Id};
use serde_json::{Value, json};

/// The harness's Card open as a composition (2 s), and an *Intro* frame beside it, animated over 800 ms.
fn with_intro(name: &str) -> (Harness, Id) {
    let mut harness = Harness::new(name);
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "intro", "name": "Intro", "x": 600, "y": 0,
        "width": 400, "height": 300, "fill": "#2E1065", "children": [
            { "type": "text", "key": "intro_title", "name": "Title", "x": 40, "y": 120, "text": "Intro" }] } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": harness.space, "ops": ops })).unwrap();
    let names = harness.app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap().names;
    let intro = names["intro"];
    motion(&mut harness, json!([
        { "op": "composition_create", "frame": "@intro", "duration_ms": 800 },
        { "op": "keys_set", "nodes": ["Title"], "property": "opacity", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 400, "value": 1 }] }]));
    harness.app.commit_history();
    let card = harness.id("card");
    super::open_composition(&mut harness.app, card);
    for _ in 0..3 {
        harness.frame(vec![]);
    }
    (harness, intro)
}

fn motion(harness: &mut Harness, ops: Value) {
    let apply: MotionApply = serde_json::from_value(json!({ "board": harness.space, "ops": ops })).unwrap();
    harness.app.dispatch(Command::Motion(MotionCommand::Apply(apply))).unwrap();
}

/// The nested instance of `intro` inside the open composition's frame.
fn nested(harness: &Harness, intro: Id) -> Id {
    let card = harness.id("card");
    let instance = harness.app.doc.items.iter().find(|item| {
        let is_in_card = fc_core::design_tree::tree_parent(item) == Some(card);
        is_in_card && fc_core::components::instance(item).is_some_and(|instance| instance.main == intro)
    });
    instance.expect("Intro is nested in the card").id
}

fn button(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

#[test]
fn a_composition_dropped_from_the_browser_on_the_timeline_nests_at_the_drops_time() {
    let (mut harness, intro) = with_intro("nest-drop");
    let area = harness.app.motion_ui.timeline.area.0;
    let at = Pos2::new(harness.app.motion_ui.timeline.x_of(300.0), area.bottom() - 12.0);
    egui::DragAndDrop::set_payload(&harness.ctx, NestDrag(intro));
    harness.frame(vec![egui::Event::PointerMoved(at), button(at, true)]);
    harness.frame(vec![button(at, false)]);
    harness.frame(vec![]);
    let instance = nested(&harness, intro);
    let layer = harness.composition().layer(instance).expect("the nested bar");
    assert_eq!((layer.offset_ms, layer.in_ms, layer.out_ms), (300.0, Some(300.0), Some(1_100.0)));
    assert_eq!(harness.app.sel.items, vec![instance], "the new bar is selected");
}

#[test]
fn a_nested_bar_moves_like_any_layer_and_its_scene_hides_outside_it() {
    let (mut harness, intro) = with_intro("nest-bar");
    assert!(super::edit::nest_composition(&mut harness.app, intro, 0.0));
    harness.app.commit_history();
    let instance = nested(&harness, intro);
    let drag = TimeDrag::Bar { nodes: vec![instance], part: BarPart::Move, delta_ms: 500.0 };
    harness.app.motion_ui.timeline.drag = Some(drag);
    harness.frame(vec![]);
    let layer = harness.composition().layer(instance).unwrap();
    assert_eq!((layer.offset_ms, layer.in_ms, layer.out_ms), (500.0, Some(500.0), Some(1_300.0)));
    // At 200 ms the bar hasn't started: the viewer's posed board hides the scene with its title.
    super::seek(&mut harness.app, 200.0);
    harness.frame(vec![]);
    let title = harness.app.doc.items.iter().find(|item| {
        item.name == "Title" && fc_core::design_tree::tree_parent(item) == Some(instance)
    });
    let title = title.expect("the nested title").id;
    assert!(harness.app.motion_ui.posed.doc.item(title).unwrap().is_hidden);
    // At 700 ms the scene is 200 ms in: its title is halfway faded in.
    super::seek(&mut harness.app, 700.0);
    harness.frame(vec![]);
    let posed = harness.app.motion_ui.posed.doc.item(title).unwrap();
    assert!(!posed.is_hidden && (posed.transform.opacity - 0.5).abs() < 0.01, "{}", posed.transform.opacity);
}

#[test]
fn double_clicking_a_nested_rows_name_opens_its_composition() {
    let (mut harness, intro) = with_intro("nest-open");
    assert!(super::edit::nest_composition(&mut harness.app, intro, 0.0));
    harness.app.commit_history();
    harness.frame(vec![]);
    let instance = nested(&harness, intro);
    let composition = harness.composition().clone();
    let rows = rows::current_rows(&mut harness.app, &composition);
    let row = rows.iter().position(|row| matches!(row, Row::Layer { node, .. } if *node == instance)).unwrap();
    let area = harness.app.motion_ui.timeline.area.0;
    let name_x = area.left() - super::timeline::LIST_WIDTH + 220.0;
    let at = Pos2::new(name_x, area.top() + 32.0 + (row as f32 + 0.5) * rows::ROW_HEIGHT);
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    for _ in 0..2 {
        harness.frame(vec![button(at, true)]);
        harness.frame(vec![button(at, false)]);
    }
    harness.frame(vec![]);
    assert_eq!(harness.app.motion_ui.active, Some(intro));
    assert!(harness.app.motion_ui.tabs.contains(&intro));
}
