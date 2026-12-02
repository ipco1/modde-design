//! Headless test of the *Variant transition* section (MOA9's app side): on a variant main's composition the
//! section shows, its steps make the same `variant_transition` agents send, and the keys land on the variants.

use super::component_tests::{has_text, painted_texts};
use super::tests::Harness;
use super::transition::{DraftStep, TransitionDraft};
use fc_core::motion::easing::EasingPreset;
use fc_core::motion::evaluate::frame_at;
use serde_json::json;

fn button(state: &str, fill: &str, padding: serde_json::Value) -> serde_json::Value {
    json!({ "type": "component", "key": state, "variant": { "state": state }, "layout": "horizontal",
        "padding": padding, "fill": fill, "children": [{ "type": "text", "key": "label", "text": "Save" }] })
}

#[test]
fn the_section_writes_keys_that_land_on_each_variant() {
    let children = json!([{ "type": "component_set", "key": "set", "name": "Button", "children": [
        button("default", "#0C0A09", json!([8, 12])), button("hover", "#3F3B37", json!([8, 12])),
        button("pressed", "#262626", json!([10, 12, 6, 12]))] }]);
    let mut harness = Harness::with_children("transition", children);
    let (start, hover, pressed) = (harness.id("default"), harness.id("hover"), harness.id("pressed"));
    harness.app.motion_ui.transition = TransitionDraft {
        main: Some(start),
        steps: vec![
            DraftStep { target: hover, duration_ms: 150.0, easing: EasingPreset::EaseOut },
            DraftStep { target: pressed, duration_ms: 100.0, easing: EasingPreset::EaseOut },
        ],
        notes: Vec::new(),
    };
    assert!(super::transition::write_keys(&mut harness.app, start));
    let doc = &harness.app.doc;
    let composition = doc.timeline.composition(start).expect("the main got a composition");
    assert_eq!(composition.duration_ms, 250.0);
    let fill_at = |time_ms: f32| frame_at(doc, start, time_ms).unwrap().item(start).unwrap().style.fill;
    assert_eq!(fill_at(150.0), doc.item(hover).unwrap().style.fill, "the hover at 150 ms");
    assert_eq!(fill_at(250.0), doc.item(pressed).unwrap().style.fill, "pressed at 250 ms");
    let label = doc.items.iter().find(|item| item.frame == Some(start)).map(|item| item.id).unwrap();
    let label_y = |time_ms: f32| frame_at(doc, start, time_ms).unwrap().item(label).unwrap().transform.pos.y;
    assert_eq!(label_y(250.0) - label_y(0.0), 2.0, "the label sits 2 px lower when pressed");

    super::open_composition(&mut harness.app, start);
    let texts = painted_texts(&mut harness);
    assert!(has_text(&texts, "Variant transition") && has_text(&texts, "Write keys"), "the section shows");
}

#[test]
fn the_browser_s_pick_names_each_variant_by_what_differs_and_writes_one_step() {
    let children = json!([{ "type": "component_set", "key": "set", "name": "Button", "children": [
        button("default", "#0C0A09", json!([8, 12])), button("hover", "#3F3B37", json!([8, 12])),
        button("pressed", "#262626", json!([10, 12, 6, 12]))] }]);
    let mut harness = Harness::with_children("transition-pick", children);
    let (start, hover) = (harness.id("default"), harness.id("hover"));
    let targets = super::transition::targets(&harness.app.doc, start);
    let labels: Vec<&str> = targets.iter().map(|(_, label)| label.as_str()).collect();
    assert_eq!(labels, ["state = hover", "state = pressed"]);
    assert!(super::transition::write_one_step(&mut harness.app, start, hover));
    let doc = &harness.app.doc;
    let composition = doc.timeline.composition(start).expect("the pick made the main's composition");
    assert_eq!((composition.name.as_str(), composition.duration_ms), ("default → hover", 150.0));
    let fill_at = |time_ms: f32| frame_at(doc, start, time_ms).unwrap().item(start).unwrap().style.fill;
    assert_eq!(fill_at(150.0), doc.item(hover).unwrap().style.fill, "the hover at 150 ms");
    assert_eq!(harness.app.motion_ui.transition.steps.len(), 1, "the section shows the step it wrote");
}

#[test]
fn the_section_on_a_mains_second_composition_writes_its_keys_there() {
    let children = json!([{ "type": "component_set", "key": "set", "name": "Button", "children": [
        button("default", "#0C0A09", json!([8, 12])), button("hover", "#3F3B37", json!([8, 12]))] }]);
    let mut harness = Harness::with_children("transition-second", children);
    let (start, hover) = (harness.id("default"), harness.id("hover"));
    assert!(super::edit::create_composition(&mut harness.app, start), "the default composition");
    let second = super::edit::add_composition(&mut harness.app, start).expect("a second composition");
    super::open_tab(&mut harness.app, second);
    let open = super::composition(&harness.app).expect("the second composition is open").clone();
    assert_eq!(open.id(), second);
    harness.app.motion_ui.transition = TransitionDraft {
        main: Some(start),
        steps: vec![DraftStep { target: hover, duration_ms: 150.0, easing: EasingPreset::EaseOut }],
        notes: Vec::new(),
    };
    assert!(super::transition::write_keys(&mut harness.app, open.id()));
    let doc = &harness.app.doc;
    assert!(doc.timeline.composition_by_id(second).unwrap().layer(start).is_some(), "the keys went to the open one");
    assert!(doc.timeline.composition(start).unwrap().layers.is_empty(), "the main's default got none");
    let fill_at = |time_ms: f32| frame_at(doc, second, time_ms).unwrap().item(start).unwrap().style.fill;
    assert_eq!(fill_at(150.0), doc.item(hover).unwrap().style.fill, "the hover at 150 ms");
}
