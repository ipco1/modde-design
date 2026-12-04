//! Headless tests of the app side of shapes, gradient stops, property links and saved styles (MO17, MO19.1, MO15.3,
//! MO15.4): the edits the properties panel and the quick animation menu send, and the Links form's pick whip.

use super::edit::KeyRef;
use super::edit::looks as ops;
use super::tests::Harness;
use fc_core::Id;
use fc_core::motion::MotionOp;
use fc_core::motion::apply::{KeyInput, KeysSet, ValueInput};
use fc_core::motion::composition::Property;
use serde_json::json;

fn ready(name: &str) -> Harness {
    let children = json!([
        { "type": "ellipse", "key": "dot", "name": "Dot", "x": 20, "y": 20, "width": 60, "height": 60, "stroke": "#000000" },
        { "type": "rect", "key": "a", "name": "A", "x": 20, "y": 120, "width": 40, "height": 40, "fill": "#2563EB" },
        { "type": "rect", "key": "b", "name": "B", "x": 120, "y": 120, "width": 40, "height": 40, "fill": "#E0533D" }
    ]);
    // Entering Motion made the frame's composition.
    Harness::with_children(name, children)
}

fn key_opacity(harness: &mut Harness, node: Id, points: &[(f32, f32)]) {
    let keys = points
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
    let set = KeysSet {
        composition: super::edit::active(&harness.app),
        nodes: vec![fc_core::design_tree::NodeRef::Id(node)],
        property: Property::Opacity,
        keys,
        stagger_ms: None,
    };
    assert!(super::edit::run(&mut harness.app, vec![MotionOp::KeysSet(set)]));
}

#[test]
fn the_shape_key_toggle_and_morph_to_send_shape_key_set() {
    let mut harness = ready("shape-keys");
    let (dot, a) = (harness.id("dot"), harness.id("a"));
    harness.app.motion_ui.playhead_ms = 0.0;
    assert!(ops::set_shape_key(&mut harness.app, dot, None));
    harness.app.motion_ui.playhead_ms = 500.0;
    assert!(ops::set_shape_key(&mut harness.app, dot, Some(a)));
    let layer = harness.composition().layer(dot).unwrap();
    assert_eq!(layer.shape_keys.iter().map(|key| key.time_ms).collect::<Vec<_>>(), vec![0.0, 500.0]);
    assert_eq!(layer.shape_keys[1].points.len(), 4, "the rectangle's four corners");
    assert!(ops::remove_shape_keys(&mut harness.app, dot, Some(500.0)));
    assert_eq!(harness.composition().layer(dot).unwrap().shape_keys.len(), 1);
}

#[test]
fn the_links_whip_chooses_the_followed_layer_and_link_set_makes_the_link() {
    let mut harness = ready("link-whip");
    let (a, b) = (harness.id("a"), harness.id("b"));
    harness.app.motion_ui.looks_ui.link = Some(ops::LinkDraft {
        node: b,
        property: Property::Opacity,
        source: None,
        source_property: Property::ScaleX,
        multiplier: 0.5,
        offset: 0.0,
    });
    assert!(!super::saved_style_ui::take_whip(&mut harness.app, b, a), "a drop that isn't the form's is a parent");
    harness.app.motion_ui.looks_ui.is_picking_source = true;
    assert!(super::saved_style_ui::take_whip(&mut harness.app, b, a));
    let draft = harness.app.motion_ui.looks_ui.link.clone().unwrap();
    assert_eq!(draft.source, Some(a));
    assert!(ops::set_link(&mut harness.app, &draft));
    let layer = harness.composition().layer(b).unwrap();
    assert_eq!(layer.links.len(), 1);
    assert_eq!(layer.links[0].multiplier, 0.5);
    // A linked property shows what it follows, and unlinking at the playhead keeps that value as a key.
    assert!(ops::remove_link(&mut harness.app, b, Property::Opacity));
    assert!(harness.composition().layer(b).unwrap().links.is_empty());
    assert_eq!(harness.composition().layer(b).unwrap().track(Property::Opacity).unwrap().keys.len(), 1);
}

#[test]
fn saved_styles_save_from_selected_keys_apply_linked_and_follow_updates() {
    let mut harness = ready("saved-styles");
    let (a, b) = (harness.id("a"), harness.id("b"));
    key_opacity(&mut harness, a, &[(0.0, 0.0), (400.0, 1.0)]);
    assert!(!ops::save_style(&mut harness.app, "Pop", false), "no keys are selected");
    harness.app.motion_ui.timeline.selected_keys = vec![
        KeyRef { node: a, property: Property::Opacity, time_ms: 0.0 },
        KeyRef { node: a, property: Property::Opacity, time_ms: 400.0 },
    ];
    assert!(ops::save_style(&mut harness.app, "Pop", false));
    assert_eq!(harness.app.doc.timeline.saved_styles.len(), 1);
    assert!(!ops::save_style(&mut harness.app, "pop", false), "the name is taken");
    harness.app.sel.items = vec![b];
    harness.app.motion_ui.playhead_ms = 100.0;
    assert!(ops::apply_saved_style(&mut harness.app, "Pop", true));
    let layer = harness.composition().layer(b).unwrap();
    assert_eq!(layer.style_links.len(), 1);
    assert_eq!(layer.track(Property::Opacity).unwrap().keys.iter().map(|key| key.time_ms).collect::<Vec<_>>(), vec![100.0, 500.0]);
    assert!(ops::detach_style(&mut harness.app, b, "Pop"));
    assert!(harness.composition().layer(b).unwrap().style_links.is_empty());
    assert!(ops::delete_saved_style(&mut harness.app, "Pop"));
    assert!(harness.app.doc.timeline.saved_styles.is_empty());
}
