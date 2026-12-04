//! Headless tests of the viewer's view aids (MO4.3.1, MO4.4, MO4.5, MO2.5) and the Motion pen (MO2.3.4).

use super::motion_pen::{self, PenPoint, drawn_points, pen_times};
use super::tests::Harness;
use super::view_aids::{self, snap_point};
use super::viewer::CreateTool;
use eframe::egui::{self, Key, Modifiers, PointerButton, Pos2};
use fc_core::motion::composition::{KeyValue, Property};
use fc_core::motion::viewer_view::{MotionViewerSet, PreviewResolution};
use fc_core::motion::{MotionApply, MotionCommand};
use fc_core::remote::ViewSet;
use fc_core::ruler_guides::{GuideAxis, RulerGuide};
use fc_core::{Command, Id, V2, v2};
use serde_json::json;

fn screen_of(harness: &Harness, world: V2) -> Pos2 {
    harness.app.motion_ui.viewer.cam.to_screen(harness.app.motion_ui.viewer.rect.0, world)
}

/// A click at `at`: the pointer arrives, presses and lets go.
fn click(harness: &mut Harness, at: Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    harness.frame(vec![button(true)]);
    harness.frame(vec![button(false)]);
    harness.frame(vec![]);
}

fn double_click(harness: &mut Harness, at: Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    for _ in 0..2 {
        harness.frame(vec![button(true)]);
        harness.frame(vec![button(false)]);
    }
    harness.frame(vec![]);
}

fn numbers(harness: &Harness, node: Id, property: Property) -> Vec<(f32, f32)> {
    let layer = harness.composition().layer(node).unwrap();
    layer
        .track(property)
        .unwrap()
        .keys
        .iter()
        .map(|key| match key.value {
            KeyValue::Number(number) => (key.time_ms + layer.offset_ms, number),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn set(harness: &mut Harness, change: serde_json::Value) {
    let change: MotionViewerSet = serde_json::from_value(change).unwrap();
    let set = ViewSet { motion_viewer: Some(change), ..Default::default() };
    super::view_set::apply(&mut harness.app, &set).unwrap();
}

#[test]
fn view_set_changes_the_viewer_aids_only_while_motion_is_open_and_refuses_bad_values() {
    let mut harness = Harness::new("aids-view-set");
    set(&mut harness, json!({ "safe_areas": true, "grid": true, "grid_size": 40, "onion_skin": true }));
    let aids = &harness.app.motion_ui.viewer.aids;
    assert!(aids.safe_areas && aids.grid && aids.onion.is_on && aids.guides, "the rest stays at its default");
    assert_eq!(aids.grid_size, 40.0);
    let bad = ViewSet {
        motion_viewer: Some(MotionViewerSet { grid_size: Some(0.0), grid: Some(false), ..Default::default() }),
        ..Default::default()
    };
    assert!(super::view_set::apply(&mut harness.app, &bad).unwrap_err().contains("grid_size"));
    assert!(harness.app.motion_ui.viewer.aids.grid, "a refused change changes nothing");
    super::leave(&mut harness.app);
    let set = ViewSet { motion_viewer: Some(MotionViewerSet { grid: Some(true), ..Default::default() }), ..Default::default() };
    assert!(super::view_set::apply(&mut harness.app, &set).unwrap_err().contains("Motion is not open"));
}

#[test]
fn the_aids_have_the_after_effects_keys() {
    let mut harness = Harness::new("aids-keys");
    harness.press(Key::Quote, Modifiers::NONE);
    assert!(harness.app.motion_ui.viewer.aids.safe_areas, "' shows the safe areas");
    harness.press(Key::Quote, Modifiers::COMMAND);
    assert!(harness.app.motion_ui.viewer.aids.grid, "Ctrl+' shows the grid");
    harness.press(Key::R, Modifiers::COMMAND);
    assert!(harness.app.motion_ui.viewer.aids.rulers, "Ctrl+R shows the rulers");
    harness.press(Key::Semicolon, Modifiers::COMMAND);
    assert!(!harness.app.motion_ui.viewer.aids.guides, "Ctrl+; hides the guides, which start shown");
    harness.press(Key::H, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(!harness.app.motion_ui.viewer.aids.show_paths, "Ctrl+Shift+H hides the motion paths");
    harness.press(Key::J, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(harness.app.motion_ui.viewer.aids.preview_resolution, PreviewResolution::Half);
    harness.press(Key::J, Modifiers::COMMAND);
    assert_eq!(harness.app.motion_ui.viewer.aids.preview_resolution, PreviewResolution::Full);
}

#[test]
fn playback_draws_at_the_preview_resolution_and_a_paused_viewer_redraws_full() {
    let mut harness = Harness::new("aids-resolution");
    set(&mut harness, json!({ "preview_resolution": "half" }));
    harness.frame(vec![]);
    assert_eq!(harness.app.motion_ui.viewer.preview_scale, 1.0, "paused: full");
    super::toggle_playback(&mut harness.app);
    harness.frame(vec![]);
    assert_eq!(harness.app.motion_ui.viewer.preview_scale, 0.5, "playing: half");
    super::toggle_playback(&mut harness.app);
    set(&mut harness, json!({ "full_when_paused": false }));
    harness.frame(vec![]);
    assert_eq!(harness.app.motion_ui.viewer.preview_scale, 0.5, "kept while paused when asked");
    set(&mut harness, json!({ "preview_resolution": "full" }));
    harness.frame(vec![]);
    assert_eq!(harness.app.motion_ui.viewer.preview_scale, 1.0);
}

#[test]
fn a_dragged_layer_lands_on_the_grid() {
    let mut harness = Harness::new("aids-snap-grid");
    let badge = harness.id("badge");
    let frame = harness.app.doc.items.iter().find(|item| fc_core::kinds::frame::is_top_artboard(&harness.app.doc, item)).unwrap();
    let origin = frame.transform.aabb().min;
    set(&mut harness, json!({ "snap_to_grid": true, "grid_size": 25 }));
    let before = harness.app.doc.item(badge).unwrap().transform.pos;
    let from = harness.on_screen(badge);
    harness.drag(from, from + egui::vec2(37.0, 23.0));
    let after = harness.app.doc.item(badge).unwrap().transform.pos;
    assert_ne!(after, before, "the layer moved");
    for (value, origin) in [(after.x, origin.x), (after.y, origin.y)] {
        let cells = (value - origin) / 25.0;
        assert!((cells - cells.round()).abs() < 1e-3, "{value} is on the 25 px grid from {origin}");
    }
}

#[test]
fn snapping_takes_the_grid_and_a_nearer_guide() {
    let guide = RulerGuide { id: 1, axis: GuideAxis::Vertical, at: 99.0 };
    let origin = v2(0.0, 0.0);
    assert_eq!(snap_point(v2(48.0, 52.0), origin, Some(50.0), &[], 5.0), v2(50.0, 50.0));
    assert_eq!(snap_point(v2(98.0, 52.0), origin, Some(50.0), &[guide], 6.0), v2(99.0, 50.0), "the guide is nearer than the grid line");
    assert_eq!(snap_point(v2(60.0, 52.0), origin, None, &[guide], 6.0), v2(60.0, 52.0), "out of reach: free");
}

#[test]
fn the_onion_skin_draws_faint_copies_of_the_layer_at_the_instants_around_the_playhead() {
    let mut harness = Harness::new("aids-onion");
    let badge = harness.id("badge");
    let ops = json!([{ "op": "keys_set", "nodes": ["@badge"], "property": "x", "keys": [
        { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 200 }] }]);
    let apply: MotionApply = serde_json::from_value(json!({ "board": harness.space, "ops": ops })).unwrap();
    harness.app.dispatch(Command::Motion(MotionCommand::Apply(apply))).unwrap();
    harness.app.sel.items = vec![badge];
    super::seek(&mut harness.app, 500.0);
    set(&mut harness, json!({ "onion_skin": true, "onion_before": 2, "onion_after": 2, "onion_step_frames": 10 }));
    harness.frame(vec![]);
    harness.frame(vec![]);
    let design = harness.app.doc.item(badge).unwrap().transform.pos;
    let skin = harness.app.motion_ui.viewer.aids.onion.clone();
    let copies = harness.app.motion_ui.viewer.onion.copies(&skin);
    assert_eq!(copies.len(), 4);
    // 60 fps and 10 frames apart: 166.7 ms. Farthest first: 2 before, 1 before, 2 after, 1 after.
    let expected_x = [500.0 - 333.3, 500.0 - 166.7, 500.0 + 333.3, 500.0 + 166.7].map(|time_ms| design.x + 200.0 * time_ms / 1000.0);
    for (copy, expected) in copies.iter().zip(expected_x) {
        let x = copy.doc.item(badge).unwrap().transform.pos.x;
        assert!((x - expected).abs() < 1.0, "a copy shows the badge at {x}, not {expected}");
    }
    assert!(copies[1].opacity > copies[0].opacity && copies[3].opacity > copies[2].opacity, "nearer is stronger");
    set(&mut harness, json!({ "onion_skin": false }));
    harness.frame(vec![]);
    let skin = harness.app.motion_ui.viewer.aids.onion.clone();
    assert!(harness.app.motion_ui.viewer.onion.copies(&skin).is_empty(), "off: nothing is kept");
}

#[test]
fn hidden_motion_paths_cannot_be_grabbed() {
    let (mut harness, badge) = super::path_tests::flying_badge("aids-paths-hidden");
    let design = harness.app.doc.item(badge).unwrap().transform.pos;
    let handle = design + v2(-200.0, 120.0) + v2(200.0 / 3.0, -40.0);
    let at = super::path_tests::screen(&harness, handle);
    let rect = harness.app.motion_ui.viewer.rect.0;
    assert!(super::path::handle_at(&harness.app, rect, at).is_some());
    set(&mut harness, json!({ "show_paths": false }));
    assert!(super::path::handle_at(&harness.app, rect, at).is_none());
}

#[test]
fn the_motion_pen_turns_clicks_into_position_keys_and_a_double_click_ends_it() {
    let mut harness = Harness::new("pen-clicks");
    let badge = harness.id("badge");
    harness.app.sel.items = vec![badge];
    harness.frame(vec![]);
    let design = harness.app.doc.item(badge).unwrap().transform.pos;
    motion_pen::start(&mut harness.app);
    assert_eq!(harness.app.motion_ui.viewer.create_tool, CreateTool::MotionPath);
    // Below the floating toolbar, which a click on would pick a tool.
    let offsets = [v2(0.0, 0.0), v2(90.0, 60.0), v2(170.0, 100.0)];
    let at = |harness: &Harness, offset: V2| screen_of(harness, design + offset);
    let point = at(&harness, offsets[0]);
    click(&mut harness, point);
    let point = at(&harness, offsets[1]);
    click(&mut harness, point);
    let viewer = &harness.app.motion_ui.viewer;
    assert_eq!(
        viewer.pen.points.len(),
        2,
        "each click adds a point (tool {:?}, node {:?}, zoom {}, rect {:?}, clicks {:?})",
        viewer.create_tool,
        viewer.pen.node,
        viewer.cam.zoom,
        viewer.rect.0,
        offsets.map(|offset| screen_of(&harness, design + offset)),
    );
    let point = at(&harness, offsets[2]);
    double_click(&mut harness, point);
    assert_eq!(harness.app.motion_ui.viewer.create_tool, CreateTool::None, "the double-click ends the path");
    // The clicks went through screen pixels, so the values carry float noise.
    let near = |keys: Vec<(f32, f32)>, expected: [(f32, f32); 3]| {
        keys.len() == 3 && keys.iter().zip(expected).all(|(key, want)| key.0 == want.0 && (key.1 - want.1).abs() < 0.01)
    };
    let (x, y) = (numbers(&harness, badge, Property::X), numbers(&harness, badge, Property::Y));
    assert!(near(x.clone(), [(0.0, 0.0), (500.0, 90.0), (1000.0, 170.0)]), "{x:?}");
    assert!(near(y.clone(), [(0.0, 0.0), (500.0, 60.0), (1000.0, 100.0)]), "{y:?}");
    assert_eq!(harness.app.sel.items, vec![badge], "the layer stays selected, its path showing");
    // One undo step takes the whole path back.
    harness.app.commit_history();
    harness.app.undo();
    assert!(harness.composition().layer(badge).is_none_or(|layer| layer.track(Property::X).is_none()));
}

#[test]
fn a_drag_with_the_motion_pen_bends_the_path_at_that_point() {
    let mut harness = Harness::new("pen-bend");
    let badge = harness.id("badge");
    harness.app.sel.items = vec![badge];
    harness.frame(vec![]);
    let design = harness.app.doc.item(badge).unwrap().transform.pos;
    motion_pen::start(&mut harness.app);
    let point = screen_of(&harness, design);
    click(&mut harness, point);
    let second = screen_of(&harness, design + v2(100.0, 50.0));
    harness.drag(second, second + egui::vec2(60.0, 0.0));
    motion_pen::start(&mut harness.app);
    let zoom = harness.app.motion_ui.viewer.cam.zoom;
    let layer = harness.composition().layer(badge).unwrap();
    let keys = &layer.track(Property::X).unwrap().keys;
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0].path_out, None, "a point that was only clicked is a corner");
    let arriving = keys[1].path_in.unwrap();
    assert!((arriving + 60.0 / zoom).abs() < 0.5, "the handle mirrors the drag: {arriving}");
}

#[test]
fn the_motion_pen_needs_a_layer_and_two_points() {
    let mut harness = Harness::new("pen-needs");
    motion_pen::start(&mut harness.app);
    assert_eq!(harness.app.motion_ui.viewer.create_tool, CreateTool::None, "nothing selected, no pen");
    assert!(harness.app.status.contains("Select a layer"), "{}", harness.app.status);
    let badge = harness.id("badge");
    harness.app.sel.items = vec![badge];
    harness.frame(vec![]);
    motion_pen::start(&mut harness.app);
    let design = harness.app.doc.item(badge).unwrap().transform.pos;
    let point = screen_of(&harness, design);
    click(&mut harness, point);
    motion_pen::start(&mut harness.app);
    assert!(harness.composition().layer(badge).is_none_or(|layer| layer.track(Property::X).is_none()), "one point is no path");
}

#[test]
fn pen_times_start_at_the_playhead_and_squeeze_into_the_composition() {
    assert_eq!(pen_times(0.0, 2000.0, 3), [0.0, 500.0, 1000.0]);
    assert_eq!(pen_times(1500.0, 2000.0, 3), [1500.0, 1750.0, 2000.0], "squeezed to end with the composition");
    assert_eq!(pen_times(2000.0, 2000.0, 2), [0.0, 500.0], "from the start when the playhead is at the end");
    let points = [PenPoint { at: v2(1.0, 2.0), handle: v2(10.0, 0.0) }, PenPoint { at: v2(3.0, 4.0), handle: V2::ZERO }];
    let drawn = drawn_points(&points, &[0.0, 500.0]);
    assert_eq!((drawn[0].path_out, drawn[0].path_in), (Some([10.0, 0.0]), Some([-10.0, 0.0])));
    assert_eq!((drawn[1].path_out, drawn[1].path_in), (None, None), "no handle, a corner");
}

#[test]
fn the_transparency_grid_and_the_outside_colour_follow_the_aids() {
    let mut harness = Harness::new("aids-colours");
    let theme = view_aids::background(&harness.app);
    set(&mut harness, json!({ "outside_color": "#102030" }));
    assert_eq!(view_aids::background(&harness.app), egui::Color32::from_rgb(0x10, 0x20, 0x30));
    set(&mut harness, json!({ "outside_color": null }));
    assert_eq!(view_aids::background(&harness.app), theme);
    // Drawing them runs without a panic with everything on.
    set(&mut harness, json!({ "transparency_grid": true, "show_outside_frame": true, "safe_areas": true, "grid": true, "rulers": true }));
    harness.frame(vec![]);
}
