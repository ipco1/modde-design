//! Headless test of animated components in the Motion screen (MOA4's app side): the browser lists the main, an
//! instance in another composition plays its main's animation with a mark and its own start and length in the
//! properties panel, and opening the main shows its own composition.

use super::tests::Harness;
use eframe::egui::{self, Pos2, Rect};
use fc_core::motion::{MotionApply, MotionCommand};
use fc_core::Command;
use serde_json::json;

/// Every text the Motion screen paints in one frame.
pub(super) fn painted_texts(harness: &mut Harness) -> Vec<String> {
    let input = egui::RawInput {
        // Tall enough that the properties panel shows every section without scrolling.
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1440.0, 1600.0))),
        ..Default::default()
    };
    let app = &mut harness.app;
    let mut output = harness.ctx.run_ui(input, |ui| {
        if super::is_active(app) {
            super::shell(app, ui);
        }
    });
    // No painter takes the textures in a test; egui asserts they were taken.
    output.textures_delta.clear();
    let mut texts = Vec::new();
    let mut shapes: Vec<egui::Shape> = output.shapes.into_iter().map(|clipped| clipped.shape).collect();
    while let Some(shape) = shapes.pop() {
        match shape {
            egui::Shape::Text(text) => texts.push(text.galley.text().to_owned()),
            egui::Shape::Vec(inner) => shapes.extend(inner),
            _ => {}
        }
    }
    texts
}

pub(super) fn has_text(texts: &[String], wanted: &str) -> bool {
    texts.iter().any(|text| text.contains(wanted))
}

#[test]
fn an_instance_plays_its_mains_animation_with_its_own_timing_and_the_main_opens_from_the_browser() {
    let children = json!([
        { "type": "component", "key": "btn", "name": "Btn", "x": 20, "y": 20, "width": 80, "height": 30,
          "fill": "#111111" },
        { "type": "instance", "key": "copy", "component": "@btn", "x": 200, "y": 200 }
    ]);
    let mut harness = Harness::with_children("component", children);
    let (button, copy, card) = (harness.id("btn"), harness.id("copy"), harness.id("card"));
    let hover: MotionApply = serde_json::from_value(json!({ "board": harness.space, "ops": [
        { "op": "composition_create", "frame": button, "name": "Hover", "duration_ms": 150 },
        { "op": "keys_set", "nodes": [button], "property": "scale", "keys": [
            { "time_ms": 0, "value": 1, "easing": "ease_out" }, { "time_ms": 150, "value": 1.03 }] }] }))
    .unwrap();
    harness.app.dispatch(Command::Motion(MotionCommand::Apply(hover))).unwrap();
    super::open_composition(&mut harness.app, card);
    harness.app.sel.set(copy);
    super::seek(&mut harness.app, 150.0);
    let texts = painted_texts(&mut harness);
    assert!(has_text(&texts, "COMPONENTS") && has_text(&texts, "150 ms"), "the browser lists the main");
    assert!(has_text(&texts, "Plays \"Hover\" of Btn"), "the properties panel says what the instance plays");
    assert!(has_text(&texts, "Starts at") && has_text(&texts, "Length"), "with its own start and length");
    assert!(!has_text(&texts, "Use the main's"), "it plays at the main's length");
    let posed = harness.app.motion_ui.posed.doc.item(copy).unwrap();
    assert!((posed.transform.scale - 1.03).abs() < 1e-4, "the viewer shows it at the playhead");
    let composition = harness.composition().clone();
    assert!(composition.layers.is_empty(), "the card holds no copied key");
    assert!(super::component::inherited(&harness.app.doc, &composition, copy).is_some(), "its row gets the mark");

    let longer = fc_core::motion::apply::LayerTimingUpdate {
        composition: Some(fc_core::design_tree::NodeRef::Id(card)),
        nodes: vec![fc_core::design_tree::NodeRef::Id(copy)],
        component_duration_ms: Some(Some(300.0)),
        ..Default::default()
    };
    super::edit::run(&mut harness.app, vec![fc_core::motion::MotionOp::LayerTimingUpdate(longer)]);
    let texts = painted_texts(&mut harness);
    assert!(has_text(&texts, "Use the main's 150 ms"), "an own length offers the main's back");
    let inherited = super::component::inherited(&harness.app.doc, harness.composition(), copy).unwrap();
    assert_eq!(inherited.duration_ms, 300.0);

    super::open_composition(&mut harness.app, button);
    let texts = painted_texts(&mut harness);
    assert_eq!(harness.app.motion_ui.active, Some(button));
    assert!(has_text(&texts, "every instance plays it (1 on this board)"));
}
