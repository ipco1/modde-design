//! Headless tests of the anchor tool, the scale and resize handles, the held tool key, the creation tools and the
//! new panel rows (MO2.1, MO2.2, MO4.2, MO6.3, MO9.1, MO1.4).

use super::edit::{self, Change};
use super::handles::{self, Handle};
use super::tests::Harness;
use super::viewer::CreateTool;
use super::{MotionTool, bars};
use eframe::egui::{self, Key, Modifiers, PointerButton, Pos2, vec2};
use fc_core::motion::composition::{KeyValue, Property};
use fc_core::{Id, ItemKind, V2, v2};

fn key_event(key: Key, pressed: bool) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }
}

/// A quick press and release of `key`.
fn tap(harness: &mut Harness, key: Key) {
    harness.frame(vec![key_event(key, true)]);
    harness.frame(vec![key_event(key, false)]);
}

/// `key` held down for `frames` frames, then let go.
fn hold(harness: &mut Harness, key: Key, frames: usize) {
    harness.frame(vec![key_event(key, true)]);
    for _ in 0..frames {
        harness.frame(vec![]);
    }
    harness.frame(vec![key_event(key, false)]);
    harness.frame(vec![]);
}

fn click(harness: &mut Harness, at: Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    harness.frame(vec![button(true)]);
    harness.frame(vec![button(false)]);
}

/// Two quick clicks in one place: egui reads them as a double-click.
fn double_click(harness: &mut Harness, at: Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    for _ in 0..2 {
        harness.frame(vec![button(true)]);
        harness.frame(vec![button(false)]);
    }
}

fn number(value: KeyValue) -> f32 {
    match value {
        KeyValue::Number(number) => number,
        KeyValue::Color(_) => f32::NAN,
    }
}

fn key_values(harness: &Harness, node: Id, property: Property) -> Vec<(f32, f32)> {
    let Some(layer) = harness.composition().layer(node) else { return Vec::new() };
    let Some(track) = layer.track(property) else { return Vec::new() };
    track.keys.iter().map(|key| (key.time_ms, number(key.value))).collect()
}

fn posed_centre(harness: &Harness, node: Id) -> V2 {
    harness.app.motion_ui.posed.doc.item(node).unwrap().transform.pos
}

fn zoom(harness: &Harness) -> f32 {
    harness.app.motion_ui.viewer.cam.zoom
}

fn assert_near(actual: V2, expected: V2) {
    assert!((actual.x - expected.x).abs() < 0.6 && (actual.y - expected.y).abs() < 0.6, "{actual:?} != {expected:?}");
}

// ------------------------------------------------------------------ MO2.1: the tool keys

#[test]
fn y_picks_the_anchor_tool_and_a_quick_tap_keeps_it() {
    let mut harness = Harness::new("anchor-key");
    tap(&mut harness, Key::Y);
    assert_eq!(harness.app.motion_ui.tool, MotionTool::Anchor);
    harness.frame(vec![]);
    assert_eq!(harness.app.motion_ui.tool, MotionTool::Anchor, "a tap leaves the tool active");
}

#[test]
fn holding_a_tool_key_activates_it_only_while_it_is_down() {
    let mut harness = Harness::new("held-key");
    tap(&mut harness, Key::Y);
    harness.frame(vec![key_event(Key::H, true)]);
    assert_eq!(harness.app.motion_ui.tool, MotionTool::Hand);
    for _ in 0..30 {
        harness.frame(vec![]);
    }
    assert_eq!(harness.app.motion_ui.tool, MotionTool::Hand, "still down");
    harness.frame(vec![key_event(Key::H, false)]);
    harness.frame(vec![]);
    assert_eq!(harness.app.motion_ui.tool, MotionTool::Anchor, "letting go brings back the tool before");
    hold(&mut harness, Key::Z, 2);
    assert_eq!(harness.app.motion_ui.tool, MotionTool::Zoom, "a short press stays");
}

#[test]
fn a_toolbar_pick_is_never_handed_back_and_q_goes_through_the_shapes_and_g_is_the_pen() {
    let mut harness = Harness::new("shapes");
    bars::set_tool(&mut harness.app, MotionTool::Rotate);
    for _ in 0..40 {
        harness.frame(vec![]);
    }
    assert_eq!(harness.app.motion_ui.tool, MotionTool::Rotate);
    let mut seen = Vec::new();
    for _ in 0..6 {
        tap(&mut harness, Key::Q);
        seen.push(harness.app.motion_ui.viewer.create_tool);
    }
    let expected = [
        CreateTool::Rectangle,
        CreateTool::Ellipse,
        CreateTool::Polygon,
        CreateTool::Star,
        CreateTool::Line,
        CreateTool::Rectangle,
    ];
    assert_eq!(seen, expected);
    tap(&mut harness, Key::G);
    assert_eq!(harness.app.motion_ui.viewer.create_tool, CreateTool::Pen);
}

// ------------------------------------------------------------------ MO2.1.4: the anchor tool

#[test]
fn dragging_with_the_anchor_tool_moves_the_pivot_not_the_layer_and_a_turn_then_swings_around_it() {
    let mut harness = Harness::new("anchor-drag");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    bars::set_tool(&mut harness.app, MotionTool::Anchor);
    harness.frame(vec![]);
    let centre = posed_centre(&harness, badge);
    let from = harness.on_screen(badge);
    // The badge is 60 wide: 30 px right of its centre is the middle of its right edge, where the anchor snaps.
    harness.drag(from, from + vec2(31.0 * zoom(&harness), 0.0));
    let layer = harness.composition().layer(badge).expect("the anchor made a layer").clone();
    assert!((layer.anchor_x - 30.0).abs() < 0.01 && layer.anchor_y.abs() < 0.01, "{layer:?}");
    assert!(layer.track(Property::X).is_none(), "nothing is turned yet, so no offset keys");
    assert_near(posed_centre(&harness, badge), centre);
    // Now turn it a quarter: it swings around its right edge.
    super::seek(&mut harness.app, 0.0);
    edit::set_value(&mut harness.app, badge, Property::Rotation, Change { key: KeyValue::Number(90.0), design_step: None });
    harness.frame(vec![]);
    assert_near(posed_centre(&harness, badge), centre + v2(30.0, -30.0));
    // The anchor shows at the edge's middle while the layer is selected.
    let anchor = harness.app.motion_ui.posed.anchor_of(badge).unwrap();
    assert_near(anchor, centre + v2(30.0, 0.0));
}

#[test]
fn moving_the_anchor_of_a_turned_layer_leaves_it_on_screen_and_a_double_click_resets_it() {
    let mut harness = Harness::new("anchor-turned");
    let badge = harness.id("badge");
    edit::set_value(&mut harness.app, badge, Property::Rotation, Change { key: KeyValue::Number(30.0), design_step: None });
    harness.app.sel.set(badge);
    bars::set_tool(&mut harness.app, MotionTool::Anchor);
    harness.frame(vec![]);
    let centre = posed_centre(&harness, badge);
    let rotation = harness.app.motion_ui.posed.doc.item(badge).unwrap().transform.rotation;
    let from = harness.on_screen(badge);
    harness.drag(from, from + vec2(40.0, 25.0));
    harness.frame(vec![]);
    assert_near(posed_centre(&harness, badge), centre);
    let turned = harness.app.motion_ui.posed.doc.item(badge).unwrap().transform.rotation;
    assert!((turned - rotation).abs() < 1e-4);
    assert!(!key_values(&harness, badge, Property::X).is_empty(), "the offset that holds it is a key");
    assert!(harness.composition().layer(badge).unwrap().anchor_x != 0.0);
    // The anchor goes back to the middle of the layer.
    assert!(super::anchor_tool::reset(&mut harness.app, &[badge]));
    harness.frame(vec![]);
    let layer = harness.composition().layer(badge).unwrap();
    assert_eq!((layer.anchor_x, layer.anchor_y), (0.0, 0.0));
    assert_near(posed_centre(&harness, badge), centre);
}

// ------------------------------------------------------------------ MO4.2: scale and resize handles

#[test]
fn dragging_an_edge_handle_writes_a_scale_key_on_that_axis_around_the_anchor() {
    let mut harness = Harness::new("handle-scale");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    harness.frame(vec![]);
    let transform = harness.app.motion_ui.posed.doc.item(badge).unwrap().transform;
    let cam = harness.app.motion_ui.viewer.cam;
    let rect = harness.app.motion_ui.viewer.rect.0;
    let handle = cam.to_screen(rect, transform.pos + v2(transform.size.x * 0.5, 0.0));
    harness.drag(handle, handle + vec2(30.0 * zoom(&harness), 0.0));
    // The handle sat 30 from the centre (the anchor) and went to 60: twice as wide.
    let scale_x = key_values(&harness, badge, Property::ScaleX);
    assert_eq!(scale_x.len(), 1, "{scale_x:?}");
    assert!((scale_x[0].1 - 2.0).abs() < 0.05, "{scale_x:?}");
    assert!(key_values(&harness, badge, Property::ScaleY).is_empty());
    harness.frame(vec![]);
    let posed = harness.app.motion_ui.posed.doc.item(badge).unwrap().transform;
    assert!((posed.size.x - 2.0 * transform.size.x).abs() < 3.0 && (posed.size.y - transform.size.y).abs() < 0.01);
    assert_near(posed.pos, transform.pos);
}

#[test]
fn a_proportional_corner_drag_writes_the_same_scale_key_on_both_axes_and_ctrl_resizes_in_design_when_nothing_is_animated() {
    let mut harness = Harness::new("handle-resize");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    harness.frame(vec![]);
    let transform = harness.app.motion_ui.posed.doc.item(badge).unwrap().transform;
    let press = transform.pos + v2(30.0, 20.0);
    // Shift on the bottom-right corner: one Scale key.
    let mut drag = handles::begin(&mut harness.app, Handle { x: 1, y: 1 }, press, false).unwrap();
    handles::update(&mut drag, press + v2(36.0, 24.0), Modifiers::SHIFT);
    handles::finish(&mut harness.app, drag);
    let scale = key_values(&harness, badge, Property::ScaleX);
    assert_eq!(scale.len(), 1);
    assert!(scale[0].1 > 1.5, "{scale:?}");
    assert_eq!(key_values(&harness, badge, Property::ScaleY), scale, "both axes take the same key");
    // Ctrl resizes: on another layer with nothing animated, Design's resize holds the far corner.
    let button = harness.id("button");
    harness.app.sel.set(button);
    harness.frame(vec![]);
    let before = harness.app.doc.item(button).unwrap().transform.aabb();
    let press = v2(before.max.x, (before.min.y + before.max.y) * 0.5);
    let mut drag = handles::begin(&mut harness.app, Handle { x: 1, y: 0 }, press, true).unwrap();
    handles::update(&mut drag, press + v2(20.0, 0.0), Modifiers::NONE);
    handles::finish(&mut harness.app, drag);
    let after = harness.app.doc.item(button).unwrap().transform.aabb();
    assert!((after.max.x - before.max.x - 20.0).abs() < 0.01 && (after.min.x - before.min.x).abs() < 0.01);
    assert!(harness.composition().layer(button).is_none_or(|layer| layer.tracks.is_empty()), "no keys");
}

#[test]
fn ctrl_resize_of_an_animated_layer_writes_width_and_offset_keys_that_hold_the_far_edge() {
    let mut harness = Harness::new("handle-resize-keys");
    let badge = harness.id("badge");
    harness.app.motion_ui.is_recording = true;
    harness.app.sel.set(badge);
    harness.frame(vec![]);
    let transform = harness.app.motion_ui.posed.doc.item(badge).unwrap().transform;
    // Drag the left edge 10 to the left: 10 wider, the centre 5 to the left.
    let press = transform.pos + v2(-30.0, 0.0);
    let mut drag = handles::begin(&mut harness.app, Handle { x: -1, y: 0 }, press, true).unwrap();
    handles::update(&mut drag, press + v2(-10.0, 0.0), Modifiers::NONE);
    handles::finish(&mut harness.app, drag);
    harness.frame(vec![]);
    assert_eq!(key_values(&harness, badge, Property::Width), vec![(0.0, 10.0)]);
    let x = key_values(&harness, badge, Property::X);
    assert!((x[0].1 + 5.0).abs() < 0.01, "{x:?}");
    let posed = harness.app.motion_ui.posed.doc.item(badge).unwrap().transform;
    assert!((posed.size.x - 70.0).abs() < 0.01);
    assert!((posed.pos.x - (transform.pos.x - 5.0)).abs() < 0.01, "the right edge holds");
}

// ------------------------------------------------------------------ MO6.3: the panel's new rows

#[test]
fn width_and_height_edits_resize_the_design_at_rest_and_write_keys_once_animated() {
    let mut harness = Harness::new("size-rows");
    let badge = harness.id("badge");
    let before = harness.app.doc.item(badge).unwrap().transform.aabb();
    edit::set_value(&mut harness.app, badge, Property::Width, Change { key: KeyValue::Number(20.0), design_step: Some(20.0) });
    let after = harness.app.doc.item(badge).unwrap().transform.aabb();
    assert!((after.max.x - after.min.x - 80.0).abs() < 0.01 && (after.min.x - before.min.x).abs() < 0.01);
    assert!(harness.composition().layer(badge).is_none_or(|layer| layer.tracks.is_empty()));
    edit::toggle_key(&mut harness.app, badge, Property::Height);
    edit::set_value(&mut harness.app, badge, Property::Height, Change { key: KeyValue::Number(12.0), design_step: Some(12.0) });
    assert_eq!(key_values(&harness, badge, Property::Height), vec![(0.0, 12.0)], "an animated height takes a key");
    let design = harness.app.doc.item(badge).unwrap().transform.size;
    assert!((design.y - 40.0).abs() < 0.01, "the design height stays");
}

#[test]
fn a_typed_still_anchor_moves_the_layers_anchor_and_reveal_keys_show_the_new_rows() {
    let mut harness = Harness::new("anchor-rows");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    // The panel's Anchor X field: 10 px left of the right edge of a 60 px wide layer is 20 from the centre.
    let world = harness.app.doc.item(badge).unwrap().transform.local_to_world(v2(20.0, 0.0));
    assert!(super::anchor_tool::set_anchor(&mut harness.app, badge, world, false));
    assert_eq!(harness.composition().layer(badge).unwrap().anchor_x, 20.0);
    tap(&mut harness, Key::A);
    assert_eq!(harness.app.motion_ui.timeline.revealed[&badge], vec![Property::AnchorX, Property::AnchorY]);
    tap(&mut harness, Key::E);
    assert_eq!(harness.app.motion_ui.timeline.revealed[&badge], vec![Property::Width, Property::Height]);
    harness.press(Key::A, Modifiers::ALT | Modifiers::SHIFT);
    assert_eq!(key_values(&harness, badge, Property::AnchorX).len(), 1);
    assert_eq!(key_values(&harness, badge, Property::AnchorX)[0].1, 0.0, "a key is relative to the still anchor");
}

#[test]
fn the_composition_size_field_resizes_the_design_frame() {
    let mut harness = Harness::new("composition-size");
    let card = harness.id("card");
    let corner = harness.app.doc.item(card).unwrap().transform.aabb().min;
    edit::update_composition(
        &mut harness.app,
        fc_core::motion::apply::CompositionUpdate { width: Some(640.0), height: Some(360.0), ..Default::default() },
    );
    let frame = harness.app.doc.item(card).unwrap();
    assert_eq!((frame.transform.size.x, frame.transform.size.y), (640.0, 360.0));
    assert_eq!(frame.transform.aabb().min, corner);
}

// ------------------------------------------------------------------ MO2.2: creation tools

fn layers_of_kind(harness: &Harness, is_kind: impl Fn(&ItemKind) -> bool) -> Vec<Id> {
    let frame = super::active_frame(&harness.app);
    harness
        .app
        .doc
        .items
        .iter()
        .filter(|item| is_kind(&item.kind) && super::top_frame_of(&harness.app, item.id) == frame)
        .map(|item| item.id)
        .collect()
}

#[test]
fn polygon_and_star_tools_add_a_layer_at_the_click_that_shows_from_the_playhead() {
    let mut harness = Harness::new("polygon-star");
    super::seek(&mut harness.app, 500.0);
    harness.frame(vec![]);
    let at = harness.on_screen(harness.id("button")) + vec2(60.0, 0.0);
    harness.app.motion_ui.viewer.create_tool = CreateTool::Polygon;
    click(&mut harness, at);
    harness.app.motion_ui.viewer.create_tool = CreateTool::Star;
    click(&mut harness, at + vec2(0.0, -60.0));
    let polygons = layers_of_kind(&harness, |kind| matches!(kind, ItemKind::Polygon(_)));
    assert_eq!(polygons.len(), 2);
    let kinds: Vec<bool> = polygons
        .iter()
        .map(|id| matches!(&harness.app.doc.item(*id).unwrap().kind, ItemKind::Polygon(polygon) if polygon.is_star()))
        .collect();
    assert_eq!(kinds, [false, true]);
    for id in polygons {
        let layer = harness.composition().layer(id).expect("it has a layer starting at the playhead");
        assert_eq!(layer.in_ms, Some(500.0));
    }
}

#[test]
fn the_line_tool_draws_with_a_drag_and_the_pen_clicks_points_and_a_double_click_ends_it() {
    let mut harness = Harness::new("line-pen");
    harness.frame(vec![]);
    let origin = harness.on_screen(harness.id("button"));
    harness.app.motion_ui.viewer.create_tool = CreateTool::Line;
    harness.drag(origin, origin + vec2(80.0, 30.0));
    let paths = layers_of_kind(&harness, |kind| matches!(kind, ItemKind::Path { .. }));
    assert_eq!(paths.len(), 1, "the line is a path in the frame");
    assert_eq!(harness.app.motion_ui.viewer.create_tool, CreateTool::None);
    assert_eq!(harness.app.sel.items, paths);

    harness.app.motion_ui.viewer.create_tool = CreateTool::Pen;
    let points = [origin + vec2(0.0, -80.0), origin + vec2(70.0, -90.0), origin + vec2(90.0, -40.0)];
    for point in points {
        click(&mut harness, point);
    }
    assert_eq!(harness.app.motion_ui.viewer.pen_draft.points().len(), 3, "points wait for the end");
    let last = origin + vec2(10.0, -30.0);
    double_click(&mut harness, last);
    harness.frame(vec![]);
    let paths = layers_of_kind(&harness, |kind| matches!(kind, ItemKind::Path { .. }));
    assert_eq!(paths.len(), 2);
    let ItemKind::Path { points, closed } = &harness.app.doc.item(harness.app.sel.items[0]).unwrap().kind else {
        panic!("the pen made a path");
    };
    assert_eq!((points.len(), *closed), (4, false));
    assert!(!harness.app.motion_ui.viewer.pen_draft.is_started());
}
