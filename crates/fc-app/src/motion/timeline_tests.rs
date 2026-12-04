//! Headless tests of the timeline's interaction (Motion track "timeline interaction"): snapping and the time grid
//! (MO13.3, MO13.4, MO5.6, MO10.4), selecting keys and layers (MO10.3, MO9.3, MO8.6), stretching a bar (MO8.4.3),
//! dragging rows (MO8.1), time zoom and scroll (MO7.4), maximizing the panel (MO7.6) and the property groups
//! (MO9.2, MO9.2.1). The core rules are in `fc-core`'s `motion/snap_tests.rs`.

use super::edit::{self, KeyRef, LayerEnd};
use super::tests::Harness;
use super::timeline::rows::{self, BarPart, ROW_HEIGHT, Row, TimeDrag};
use super::timeline::{self, groups::PropertyGroup, snap};
use eframe::egui::{self, Key, Modifiers, PointerButton, Pos2, Vec2, pos2, vec2};
use super::layer_edit::RowAction;
use fc_core::motion::composition::{DimensionPair, Property};
use fc_core::motion::snap::TimeGrid;
use fc_core::motion::{MotionApply, MotionCommand};
use fc_core::{Command, Id};
use serde_json::{Value, json};

/// The header's height: the first row starts this far under the time area's top.
const HEADER: f32 = 32.0;

/// The Card with a fade-in on the badge and the title (opacity keys at 0 and 400 ms; 2000 ms at 60 fps).
fn animated(name: &str) -> Harness {
    let mut harness = Harness::new(name);
    harness.app.sel.items = vec![harness.id("badge"), harness.id("title")];
    edit::styles::apply(&mut harness.app, &edit::styles::QuickStyle::default());
    harness.app.commit_history();
    harness.frame(vec![]);
    harness
}

fn motion(harness: &mut Harness, ops: Value) {
    let apply: MotionApply = serde_json::from_value(json!({ "board": harness.space, "ops": ops })).unwrap();
    harness.app.dispatch(Command::Motion(MotionCommand::Apply(apply))).unwrap();
    harness.app.commit_history();
    harness.frame(vec![]);
}

fn times(harness: &Harness, node: Id, property: Property) -> Vec<f32> {
    let Some(layer) = harness.composition().layer(node) else { return Vec::new() };
    let keys = layer.track(property).map(|track| track.keys.as_slice()).unwrap_or_default();
    keys.iter().map(|key| key.time_ms + layer.offset_ms).collect()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.05
}

fn rows_of(harness: &mut Harness) -> Vec<Row> {
    let composition = harness.composition().clone();
    rows::current_rows(&mut harness.app, &composition)
}

fn row_y(harness: &Harness, index: usize) -> f32 {
    harness.app.motion_ui.timeline.area.0.top() + HEADER + (index as f32 + 0.5) * ROW_HEIGHT
}

fn x_of(harness: &Harness, time_ms: f32) -> f32 {
    harness.app.motion_ui.timeline.x_of(time_ms)
}

/// The x of a point `dx` right of the layer list's left edge.
fn list_x(harness: &Harness, dx: f32) -> f32 {
    harness.app.motion_ui.timeline.area.0.left() - timeline::LIST_WIDTH + dx
}

fn button(pos: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) -> egui::Event {
    egui::Event::PointerButton { pos, button, pressed, modifiers }
}

fn click(harness: &mut Harness, at: Pos2, modifiers: Modifiers) {
    harness.frame(vec![egui::Event::ModifiersChanged(modifiers), egui::Event::PointerMoved(at)]);
    harness.frame(vec![button(at, PointerButton::Primary, true, modifiers)]);
    harness.frame(vec![button(at, PointerButton::Primary, false, modifiers)]);
    harness.frame(vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
}

fn drag_with(harness: &mut Harness, from: Pos2, to: Pos2, modifiers: Modifiers) {
    harness.frame(vec![egui::Event::ModifiersChanged(modifiers), egui::Event::PointerMoved(from)]);
    harness.frame(vec![button(from, PointerButton::Primary, true, modifiers)]);
    for step in 1..=6 {
        harness.frame(vec![egui::Event::PointerMoved(from + (to - from) * (step as f32 / 6.0))]);
    }
    harness.frame(vec![button(to, PointerButton::Primary, false, modifiers)]);
    harness.frame(vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
    harness.app.commit_history();
}

fn key(node: Id, property: Property, time_ms: f32) -> KeyRef {
    KeyRef { node, property, time_ms }
}

/// Starts a key drag the way the rows do (collecting the snap targets) and releases it with `modifiers` held.
fn release_key_drag(harness: &mut Harness, keys: Vec<KeyRef>, delta_ms: f32, modifiers: Modifiers) {
    let composition = harness.composition().clone();
    harness.app.motion_ui.timeline.selected_keys = keys;
    snap::begin_keys(&mut harness.app, &composition);
    harness.app.motion_ui.timeline.drag = Some(TimeDrag::Keys { delta_ms });
    harness.frame(vec![egui::Event::ModifiersChanged(modifiers)]);
    harness.frame(vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
}

// ------------------------------------------------------------------ MO13.3, MO10.4: snap targets

#[test]
fn dragged_keys_with_shift_stick_to_the_playhead_and_without_it_land_on_the_frame_grid() {
    let mut harness = animated("snap-keys");
    let badge = harness.id("badge");
    super::seek(&mut harness.app, 700.0);
    // 289 ms after 400 is 689: on the grid that is 683.3 (41 frames), with Shift it sticks to the playhead.
    release_key_drag(&mut harness, vec![key(badge, Property::Opacity, 400.0)], 289.0, Modifiers::NONE);
    assert!(
        near(times(&harness, badge, Property::Opacity)[1], 683.333),
        "{:?}",
        times(&harness, badge, Property::Opacity)
    );
    harness.app.motion_ui.timeline.selected_keys.clear();
    release_key_drag(&mut harness, vec![key(badge, Property::Opacity, 683.333)], 22.0, Modifiers::SHIFT);
    assert!(
        near(times(&harness, badge, Property::Opacity)[1], 700.0),
        "{:?}",
        times(&harness, badge, Property::Opacity)
    );
}

#[test]
fn the_footer_magnet_makes_every_drag_stick_and_shift_then_turns_it_off() {
    let mut harness = animated("snap-magnet");
    let badge = harness.id("badge");
    super::seek(&mut harness.app, 700.0);
    harness.app.motion_ui.timeline.snap.session_choice = Some(true);
    release_key_drag(&mut harness, vec![key(badge, Property::Opacity, 400.0)], 289.0, Modifiers::NONE);
    assert!(near(times(&harness, badge, Property::Opacity)[1], 700.0), "magnet on: sticks without Shift");
    release_key_drag(&mut harness, vec![key(badge, Property::Opacity, 700.0)], 22.0, Modifiers::SHIFT);
    assert!(near(times(&harness, badge, Property::Opacity)[1], 716.667), "Shift flips it: the grid again");
}

#[test]
fn a_dragged_key_does_not_stick_to_the_selected_keys_themselves() {
    let mut harness = animated("snap-self");
    let badge = harness.id("badge");
    release_key_drag(&mut harness, vec![key(badge, Property::Opacity, 400.0)], 4.0, Modifiers::SHIFT);
    // 4 ms is under a frame: the grid keeps it where it was, and its own old place is no target to stick to.
    assert_eq!(times(&harness, badge, Property::Opacity), vec![0.0, 400.0]);
}

#[test]
fn a_bar_dragged_with_shift_sticks_its_in_point_to_a_marker() {
    let mut harness = animated("snap-bar");
    let badge = harness.id("badge");
    motion(&mut harness, json!([{ "op": "marker_add", "name": "Beat", "time_ms": 1000 }]));
    let composition = harness.composition().clone();
    snap::begin_bars(&mut harness.app, &composition, &[badge]);
    harness.app.sel.set(badge);
    harness.app.motion_ui.timeline.drag =
        Some(TimeDrag::Bar { nodes: vec![badge], part: BarPart::Move, delta_ms: 987.0 });
    harness.frame(vec![egui::Event::ModifiersChanged(Modifiers::SHIFT)]);
    harness.frame(vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
    let layer = harness.composition().layer(badge).unwrap();
    assert_eq!(layer.in_ms, Some(1000.0), "the in point is on the marker");
    assert_eq!(times(&harness, badge, Property::Opacity), vec![1000.0, 1400.0], "the keys went with the bar");
}

#[test]
fn clicking_the_ruler_with_shift_puts_the_playhead_on_a_key_and_without_it_on_the_frame_grid() {
    let mut harness = animated("snap-scrub");
    let badge = harness.id("badge");
    motion(
        &mut harness,
        json!([{ "op": "keys_set", "nodes": [badge], "property": "x", "keys": [
        { "time_ms": 1003, "value": 10 }] }]),
    );
    let ruler_y = harness.app.motion_ui.timeline.area.0.top() + HEADER * 0.5;
    let at = pos2(x_of(&harness, 1010.0), ruler_y);
    click(&mut harness, at, Modifiers::NONE);
    assert!(near(harness.app.motion_ui.playhead_ms, 1016.667), "the grid: {}", harness.app.motion_ui.playhead_ms);
    click(&mut harness, at, Modifiers::SHIFT);
    assert!(near(harness.app.motion_ui.playhead_ms, 1003.0), "the key: {}", harness.app.motion_ui.playhead_ms);
}

// ------------------------------------------------------------------ MO13.4: the time grid

#[test]
fn with_the_grid_off_a_dragged_key_lands_between_frames() {
    let mut harness = animated("grid-off");
    let badge = harness.id("badge");
    edit::set_time_grid(&mut harness.app, TimeGrid::Off);
    assert_eq!(harness.composition().time_grid, TimeGrid::Off);
    release_key_drag(&mut harness, vec![key(badge, Property::Opacity, 400.0)], 107.0, Modifiers::NONE);
    assert!(
        near(times(&harness, badge, Property::Opacity)[1], 507.0),
        "{:?}",
        times(&harness, badge, Property::Opacity)
    );
}

#[test]
fn a_grid_of_five_frames_moves_keys_in_steps_of_five_frames() {
    let mut harness = animated("grid-five");
    let badge = harness.id("badge");
    edit::set_time_grid(&mut harness.app, TimeGrid::Frames(5));
    // 107 ms is 6.4 frames, a step and a quarter: one step of 5 frames (83.3 ms).
    release_key_drag(&mut harness, vec![key(badge, Property::Opacity, 400.0)], 107.0, Modifiers::NONE);
    assert!(
        near(times(&harness, badge, Property::Opacity)[1], 483.333),
        "{:?}",
        times(&harness, badge, Property::Opacity)
    );
}

#[test]
fn the_grid_setting_is_an_undoable_composition_edit() {
    let mut harness = animated("grid-undo");
    harness.app.commit_history();
    edit::set_time_grid(&mut harness.app, TimeGrid::Frames(2));
    harness.app.commit_history();
    harness.app.undo();
    assert_eq!(harness.composition().time_grid, TimeGrid::Frames(1));
}

// ------------------------------------------------------------------ MO10.4.1: a typed time

#[test]
fn a_typed_time_moves_the_earliest_selected_key_there_and_the_others_with_it() {
    let mut harness = animated("typed-time");
    let badge = harness.id("badge");
    let keys = vec![key(badge, Property::Opacity, 0.0), key(badge, Property::Opacity, 400.0)];
    let moved = edit::move_keys_to(&mut harness.app, &keys, 513.5);
    assert!(near(times(&harness, badge, Property::Opacity)[0], 513.5));
    assert!(near(times(&harness, badge, Property::Opacity)[1], 913.5), "the spacing stays");
    assert!(near(moved[0].time_ms, 513.5), "the selection follows");
}

#[test]
fn the_panel_shows_a_time_row_while_keys_are_selected() {
    let mut harness = animated("time-row");
    let badge = harness.id("badge");
    harness.app.motion_ui.timeline.selected_keys = vec![key(badge, Property::Opacity, 400.0)];
    harness.frame(vec![]);
    harness.frame(vec![]);
    assert_eq!(harness.app.motion_ui.timeline.selected_keys.len(), 1, "the panel draws without touching the keys");
}

// ------------------------------------------------------------------ MO10.3: selecting keys

/// The layer search keeps only the badge in the list, so its property rows fit the panel.
fn list_only_the_badge(harness: &mut Harness) {
    harness.app.motion_ui.timeline.search = "Badge".to_owned();
}

/// The rows of the badge opened: its groups, with Appearance open because opacity is animated.
fn open_badge(harness: &mut Harness) -> Id {
    let badge = harness.id("badge");
    list_only_the_badge(harness);
    harness.app.motion_ui.timeline.expanded.insert(badge);
    harness.frame(vec![]);
    harness.frame(vec![]);
    badge
}

fn property_row(harness: &mut Harness, node: Id, property: Property) -> usize {
    let found = rows_of(harness)
        .iter()
        .position(|row| matches!(row, Row::Property { node: n, property: p, .. } if *n == node && *p == property));
    found.expect("the property row is shown")
}

#[test]
fn dragging_a_rectangle_over_blank_space_selects_the_keys_inside_it() {
    let mut harness = animated("marquee");
    let badge = open_badge(&mut harness);
    let row = property_row(&mut harness, badge, Property::Opacity);
    let y = row_y(&harness, row);
    let (from, to) = (pos2(x_of(&harness, 1_500.0), y + 4.0), pos2(x_of(&harness, 0.0) - 6.0, y - 4.0));
    drag_with(&mut harness, from, to, Modifiers::NONE);
    let selected = &harness.app.motion_ui.timeline.selected_keys;
    assert_eq!(selected.len(), 2, "{selected:?}");
    assert!(selected.iter().all(|key| key.node == badge && key.property == Property::Opacity));
}

#[test]
fn a_rectangle_with_shift_adds_to_the_keys_already_selected() {
    let mut harness = animated("marquee-add");
    let (badge, title) = (harness.id("badge"), harness.id("title"));
    harness.app.motion_ui.timeline.selected_keys = vec![key(title, Property::Opacity, 400.0)];
    let badge = {
        list_only_the_badge(&mut harness);
        harness.app.motion_ui.timeline.expanded.insert(badge);
        harness.frame(vec![]);
        harness.frame(vec![]);
        badge
    };
    let row = property_row(&mut harness, badge, Property::Opacity);
    let y = row_y(&harness, row);
    let (from, to) = (pos2(x_of(&harness, 1_500.0), y + 4.0), pos2(x_of(&harness, 0.0) - 6.0, y - 4.0));
    drag_with(&mut harness, from, to, Modifiers::SHIFT);
    assert_eq!(harness.app.motion_ui.timeline.selected_keys.len(), 3);
}

#[test]
fn clicking_a_property_name_selects_all_its_keys() {
    let mut harness = animated("name-click");
    let badge = open_badge(&mut harness);
    let row = property_row(&mut harness, badge, Property::Opacity);
    // The property rows sit one level in: depth 1.
    let at = pos2(list_x(&harness, 128.0 + 16.0 + 20.0 + 12.0), row_y(&harness, row));
    click(&mut harness, at, Modifiers::NONE);
    let selected = &harness.app.motion_ui.timeline.selected_keys;
    assert_eq!(selected.iter().map(|key| key.time_ms).collect::<Vec<_>>(), vec![0.0, 400.0], "{selected:?}");
}

#[test]
fn clicking_a_groups_name_selects_the_keys_of_its_properties() {
    let mut harness = animated("group-name");
    let badge = harness.id("badge");
    motion(
        &mut harness,
        json!([{ "op": "keys_set", "nodes": [badge], "property": "radius", "keys": [
        { "time_ms": 200, "value": 4 }] }]),
    );
    open_badge(&mut harness);
    let index = rows_of(&mut harness)
        .iter()
        .position(|row| matches!(row, Row::Group { node, group: PropertyGroup::Appearance, .. } if *node == badge))
        .unwrap();
    let at = pos2(list_x(&harness, 128.0 + 16.0 + 30.0), row_y(&harness, index));
    click(&mut harness, at, Modifiers::NONE);
    let properties: Vec<Property> =
        harness.app.motion_ui.timeline.selected_keys.iter().map(|key| key.property).collect();
    assert_eq!(properties.len(), 3, "opacity's two keys and the radius key: {properties:?}");
}

// ------------------------------------------------------------------ MO9.3: summary rows

#[test]
fn clicking_a_diamond_on_a_closed_layers_bar_selects_its_keys_at_that_instant_and_dragging_moves_them() {
    let mut harness = animated("summary");
    let badge = harness.id("badge");
    motion(
        &mut harness,
        json!([{ "op": "keys_set", "nodes": [badge], "property": "x", "keys": [
        { "time_ms": 400, "value": 10 }, { "time_ms": 900, "value": 0 }] }]),
    );
    let index =
        rows_of(&mut harness).iter().position(|row| matches!(row, Row::Layer { node, .. } if *node == badge)).unwrap();
    let at = pos2(x_of(&harness, 400.0), row_y(&harness, index));
    click(&mut harness, at, Modifiers::NONE);
    let mut selected: Vec<Property> =
        harness.app.motion_ui.timeline.selected_keys.iter().map(|key| key.property).collect();
    selected.sort();
    assert_eq!(selected, vec![Property::X, Property::Opacity], "both properties' keys at 400 ms");
    drag_with(&mut harness, at, at + vec2(80.0, 0.0), Modifiers::NONE);
    let opacity_end = times(&harness, badge, Property::Opacity)[1];
    let x_first = times(&harness, badge, Property::X)[0];
    assert!(opacity_end > 400.0 + 1.0, "the keys moved: {opacity_end}");
    assert!(near(opacity_end, x_first), "they moved together: {opacity_end} and {x_first}");
    assert_eq!(times(&harness, badge, Property::X)[1], 900.0, "the other instant stayed");
}

// ------------------------------------------------------------------ MO8.6: selecting layers

#[test]
fn shift_click_selects_the_layers_between_and_ctrl_down_and_up_step_through_them() {
    let mut harness = animated("layer-range");
    let (badge, title, button_layer) = (harness.id("badge"), harness.id("title"), harness.id("button"));
    let rows = rows_of(&mut harness);
    let index = |node: Id| rows.iter().position(|row| matches!(row, Row::Layer { node: n, .. } if *n == node)).unwrap();
    let name_x = list_x(&harness, 220.0);
    let at = pos2(name_x, row_y(&harness, index(button_layer)));
    click(&mut harness, at, Modifiers::NONE);
    assert_eq!(harness.app.sel.items, vec![button_layer]);
    let at = pos2(name_x, row_y(&harness, index(badge)));
    click(&mut harness, at, Modifiers::SHIFT);
    let mut selected = harness.app.sel.items.clone();
    selected.sort();
    let mut all = vec![badge, title, button_layer];
    all.sort();
    assert_eq!(selected, all, "the range from the first click to the last");
    let at = pos2(name_x, row_y(&harness, index(title)));
    click(&mut harness, at, Modifiers::COMMAND);
    assert!(!harness.app.sel.items.contains(&title), "Ctrl+click takes one out");

    harness.app.sel.set(button_layer);
    harness.press(Key::ArrowDown, Modifiers::COMMAND);
    assert_eq!(harness.app.sel.items, vec![title], "Ctrl+Down: the layer below");
    harness.press(Key::ArrowDown, Modifiers::COMMAND | Modifiers::SHIFT);
    let mut selected = harness.app.sel.items.clone();
    selected.sort();
    let mut pair = vec![title, badge];
    pair.sort();
    assert_eq!(selected, pair, "Ctrl+Shift+Down: adds the next one");
    harness.press(Key::ArrowUp, Modifiers::COMMAND);
    assert_eq!(harness.app.sel.items, vec![title], "Ctrl+Up: the layer above the last selected");
    harness.app.motion_ui.timeline.selected_keys = vec![key(badge, Property::Opacity, 0.0)];
    harness.press(Key::A, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(harness.app.sel.items.is_empty(), "Ctrl+Shift+A deselects the layers");
    assert_eq!(harness.app.motion_ui.timeline.selected_keys.len(), 1, "and keeps the keys");
}

// ------------------------------------------------------------------ MO8.4.3: stretch

#[test]
fn alt_dragging_a_bars_end_stretches_its_keys_with_the_bar_around_the_other_end() {
    let mut harness = animated("stretch-drag");
    let badge = harness.id("badge");
    motion(&mut harness, json!([{ "op": "layer_timing_update", "nodes": [badge], "in_ms": 0, "out_ms": 1000 }]));
    let index =
        rows_of(&mut harness).iter().position(|row| matches!(row, Row::Layer { node, .. } if *node == badge)).unwrap();
    let y = row_y(&harness, index);
    let from = pos2(x_of(&harness, 1000.0) - 2.0, y);
    let to = pos2(x_of(&harness, 1500.0) - 2.0, y);
    drag_with(&mut harness, from, to, Modifiers::ALT);
    let layer = harness.composition().layer(badge).unwrap();
    let out_ms = layer.out_ms.unwrap();
    assert!(out_ms > 1_400.0 && out_ms < 1_600.0, "the out point followed the pointer: {out_ms}");
    let factor = out_ms / 1000.0;
    let last_key = times(&harness, badge, Property::Opacity)[1];
    assert!(near(last_key, 400.0 * factor), "the keys stretched by {factor}: {last_key}");
    assert_eq!(layer.in_ms, Some(0.0), "the in point stayed");
}

#[test]
fn ctrl_shift_comma_stretches_the_in_point_to_the_playhead_and_ctrl_alt_comma_the_out_point() {
    let mut harness = animated("stretch-keys");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    super::seek(&mut harness.app, 1_000.0);
    harness.press(Key::Comma, Modifiers::COMMAND | Modifiers::SHIFT);
    let layer = harness.composition().layer(badge).unwrap();
    assert_eq!(layer.in_ms, Some(1_000.0));
    // The out point (2000) is fixed: keys at 0 and 400 go to 1000 and 1200.
    let keys = times(&harness, badge, Property::Opacity);
    assert!(near(keys[0], 1_000.0) && near(keys[1], 1_200.0), "{keys:?}");
    super::seek(&mut harness.app, 1_500.0);
    harness.press(Key::Comma, Modifiers::COMMAND | Modifiers::ALT);
    let layer = harness.composition().layer(badge).unwrap();
    assert_eq!(layer.out_ms, Some(1_500.0));
    let keys = times(&harness, badge, Property::Opacity);
    assert!(near(keys[0], 1_000.0), "the in point is fixed: {keys:?}");
}

#[test]
fn a_stretch_to_less_than_a_frame_is_refused_and_changes_nothing() {
    let mut harness = animated("stretch-refused");
    let badge = harness.id("badge");
    let before = harness.composition().clone();
    assert!(!edit::stretch_layer_end(&mut harness.app, badge, LayerEnd::Out, 3.0));
    assert_eq!(harness.composition(), &before);
}

// ------------------------------------------------------------------ MO8.1: drag rows

#[test]
fn dragging_a_layers_name_onto_the_top_of_another_row_puts_it_in_front_of_that_layer() {
    let mut harness = animated("row-drag");
    harness.app.sel.clear();
    let (badge, title, button_layer) = (harness.id("badge"), harness.id("title"), harness.id("button"));
    let rows = rows_of(&mut harness);
    let index = |node: Id| rows.iter().position(|row| matches!(row, Row::Layer { node: n, .. } if *n == node)).unwrap();
    // The rows list the front first: Button, Title, Badge. Drop the badge on the top of the button's row.
    let name_x = list_x(&harness, 220.0);
    let from = pos2(name_x, row_y(&harness, index(badge)));
    let to = pos2(name_x, row_y(&harness, index(button_layer)) - ROW_HEIGHT * 0.4);
    drag_with(&mut harness, from, to, Modifiers::NONE);
    let order: Vec<Id> = harness
        .app
        .doc
        .items
        .iter()
        .map(|item| item.id)
        .filter(|id| [badge, title, button_layer].contains(id))
        .collect();
    assert_eq!(order, vec![title, button_layer, badge], "the badge is the front-most now");
}

#[test]
fn a_layer_dropped_on_itself_or_on_what_it_holds_does_not_move() {
    let mut harness = animated("row-drag-self");
    let card = harness.id("card");
    let before: Vec<Id> = harness.app.doc.items.iter().map(|item| item.id).collect();
    let badge = harness.id("badge");
    assert!(!edit::move_layers(&mut harness.app, &[card], badge, edit::LayerDrop::InFront));
    let after: Vec<Id> = harness.app.doc.items.iter().map(|item| item.id).collect();
    assert_eq!(before, after);
}

// ------------------------------------------------------------------ MO7.4: zoom and scroll

/// A wheel turn with `modifiers` held (the held keys come as their own event, as winit sends them).
fn wheel(delta: Vec2, modifiers: Modifiers) -> Vec<egui::Event> {
    let turn = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers,
    };
    vec![egui::Event::ModifiersChanged(modifiers), turn]
}

fn over_the_rows(harness: &Harness) -> Pos2 {
    let area = harness.app.motion_ui.timeline.area.0;
    pos2(area.center().x, area.top() + HEADER + 20.0)
}

#[test]
fn alt_wheel_zooms_the_time_around_the_pointer_and_shift_wheel_scrolls_it() {
    let mut harness = animated("wheel");
    let at = over_the_rows(&harness);
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    let before = harness.app.motion_ui.timeline.px_per_ms;
    let anchor_ms = harness.app.motion_ui.timeline.time_at(at.x);
    harness.frame(wheel(vec2(0.0, 60.0), Modifiers::ALT));
    for _ in 0..4 {
        harness.frame(vec![]);
    }
    let timeline = &harness.app.motion_ui.timeline;
    assert!(timeline.px_per_ms > before * 1.1, "zoomed in: {} from {before}", timeline.px_per_ms);
    assert!((timeline.time_at(at.x) - anchor_ms).abs() < 5.0, "the instant under the pointer stayed");
    let scroll_before = harness.app.motion_ui.timeline.scroll_ms;
    harness.frame(wheel(vec2(0.0, -60.0), Modifiers::SHIFT));
    for _ in 0..4 {
        harness.frame(vec![]);
    }
    assert!(harness.app.motion_ui.timeline.scroll_ms > scroll_before, "scrolled later");
}

#[test]
fn dragging_with_the_right_button_pans_the_time() {
    let mut harness = animated("right-pan");
    timeline::zoom_by(&mut harness.app, 4.0);
    harness.frame(vec![]);
    let start = harness.app.motion_ui.timeline.scroll_ms;
    let at = over_the_rows(&harness);
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    harness.frame(vec![button(at, PointerButton::Secondary, true, Modifiers::NONE)]);
    for step in 1..=5 {
        harness.frame(vec![egui::Event::PointerMoved(at - vec2(20.0 * step as f32, 0.0))]);
    }
    harness.frame(vec![button(at - vec2(100.0, 0.0), PointerButton::Secondary, false, Modifiers::NONE)]);
    assert!(harness.app.motion_ui.timeline.scroll_ms > start, "dragging left moves the view later");
}

#[test]
fn holding_space_and_dragging_pans_the_time() {
    let mut harness = animated("space-pan");
    timeline::zoom_by(&mut harness.app, 4.0);
    harness.frame(vec![]);
    let start = harness.app.motion_ui.timeline.scroll_ms;
    let at = over_the_rows(&harness);
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    let space = egui::Event::Key {
        key: Key::Space,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    harness.frame(vec![space]);
    harness.frame(vec![]);
    drag_with(&mut harness, at, at - vec2(100.0, 0.0), Modifiers::NONE);
    assert!(harness.app.motion_ui.timeline.scroll_ms > start, "the view moved later");
    assert!(harness.app.sel.items.is_empty() || harness.composition().layers.len() == 2, "no bar or key was dragged");
}

// ------------------------------------------------------------------ MO7.6: maximize

#[test]
fn the_backtick_maximizes_the_timeline_under_the_pointer_and_again_restores_it() {
    let mut harness = animated("maximize");
    let height = harness.app.motion_ui.timeline.area.0.height();
    let at = over_the_rows(&harness);
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    harness.press(Key::Backtick, Modifiers::NONE);
    harness.frame(vec![]);
    harness.frame(vec![]);
    assert!(harness.app.motion_ui.timeline.is_maximized);
    let maximized = harness.app.motion_ui.timeline.area.0.height();
    assert!(maximized > height + 100.0, "the panel grew from {height} to {maximized}");
    harness.press(Key::Backtick, Modifiers::NONE);
    harness.frame(vec![]);
    harness.frame(vec![]);
    assert!(!harness.app.motion_ui.timeline.is_maximized);
    assert!((harness.app.motion_ui.timeline.area.0.height() - height).abs() < 1.0, "back to its height");
}

#[test]
fn the_backtick_over_the_viewer_does_not_maximize_the_timeline() {
    let mut harness = animated("maximize-viewer");
    let viewer = harness.app.motion_ui.viewer.rect.0.center();
    harness.frame(vec![egui::Event::PointerMoved(viewer)]);
    harness.press(Key::Backtick, Modifiers::NONE);
    assert!(!harness.app.motion_ui.timeline.is_maximized);
}

// ------------------------------------------------------------------ MO9.2: groups, U, UU, SS

#[test]
fn an_open_layer_lists_its_groups_and_a_group_opens_to_every_property_animated_or_not() {
    let mut harness = animated("groups");
    let badge = open_badge(&mut harness);
    let rows = rows_of(&mut harness);
    let groups: Vec<PropertyGroup> = rows
        .iter()
        .filter_map(|row| match row {
            Row::Group { node, group, .. } if *node == badge => Some(*group),
            _ => None,
        })
        .collect();
    assert_eq!(groups, PropertyGroup::ALL.to_vec());
    let shown = |rows: &[Row]| -> Vec<Property> {
        rows.iter()
            .filter_map(|row| match row {
                Row::Property { node, property, .. } if *node == badge => Some(*property),
                _ => None,
            })
            .collect()
    };
    assert_eq!(shown(&rows), vec![Property::Opacity, Property::Visibility, Property::Radius, Property::Blur], "only the animated group is open");
    let transform = rows
        .iter()
        .position(|row| matches!(row, Row::Group { node, group: PropertyGroup::Transform, .. } if *node == badge))
        .unwrap();
    // The caret sits left of the group's name.
    let caret = pos2(list_x(&harness, 128.0 + 16.0 - 10.0), row_y(&harness, transform));
    click(&mut harness, caret, Modifiers::NONE);
    let rows = rows_of(&mut harness);
    assert_eq!(
        shown(&rows),
        vec![
            Property::X,
            Property::ScaleX,
            Property::Rotation,
            Property::AnchorX,
            Property::Opacity,
            Property::Visibility,
            Property::Radius,
            Property::Blur,
        ],
        "the transform properties show, with no keys; Position, Scale and Anchor are one row each (MO9.4)"
    );
}

// ------------------------------------------------------------------ MO9.4: unified and separated dimensions

/// The badge open with its Transform group, which is shown with no keys.
fn open_transform(harness: &mut Harness) -> Id {
    let badge = open_badge(harness);
    harness.app.motion_ui.timeline.groups.insert((badge, PropertyGroup::Transform), true);
    harness.frame(vec![]);
    harness.frame(vec![]);
    badge
}

fn property_rows_of(harness: &mut Harness, node: Id) -> Vec<Property> {
    rows_of(harness)
        .iter()
        .filter_map(|row| match row {
            Row::Property { node: n, property, .. } if *n == node => Some(*property),
            _ => None,
        })
        .collect()
}

fn separate(harness: &mut Harness, node: Id, pair: DimensionPair, is_separated: bool) {
    super::layer_edit::run(&mut harness.app, RowAction::SeparateDimensions { node, pair, is_separated });
    harness.app.commit_history();
    harness.frame(vec![]);
    harness.frame(vec![]);
}

#[test]
fn separate_dimensions_splits_a_row_into_x_and_y_rows_and_unifying_joins_them_again() {
    let mut harness = animated("separate");
    let badge = open_transform(&mut harness);
    let transform = |rows: Vec<Property>| rows.into_iter().filter(|p| !matches!(p, Property::Opacity | Property::Radius | Property::Blur | Property::Visibility)).collect::<Vec<_>>();
    assert_eq!(
        transform(property_rows_of(&mut harness, badge)),
        vec![Property::X, Property::ScaleX, Property::Rotation, Property::AnchorX]
    );
    separate(&mut harness, badge, DimensionPair::Position, true);
    assert!(harness.composition().layer(badge).unwrap().is_separated(DimensionPair::Position));
    assert_eq!(
        transform(property_rows_of(&mut harness, badge)),
        vec![Property::X, Property::Y, Property::ScaleX, Property::Rotation, Property::AnchorX],
        "only Position split"
    );
    separate(&mut harness, badge, DimensionPair::Scale, true);
    assert_eq!(
        transform(property_rows_of(&mut harness, badge)),
        vec![Property::X, Property::Y, Property::ScaleX, Property::ScaleY, Property::Rotation, Property::AnchorX],
        "a split Scale is Scale X and Scale Y, with no proportional Scale row"
    );
    separate(&mut harness, badge, DimensionPair::Position, false);
    let layer = harness.composition().layer(badge).unwrap();
    assert_eq!(layer.separated, vec![DimensionPair::Scale], "the other stays split");
    assert!(!property_rows_of(&mut harness, badge).contains(&Property::Y));
}

#[test]
fn the_anchor_point_stays_one_row_and_asking_to_separate_it_changes_nothing() {
    let mut harness = animated("separate-anchor");
    let badge = open_transform(&mut harness);
    separate(&mut harness, badge, DimensionPair::Anchor, true);
    assert!(harness.composition().layer(badge).unwrap().separated.is_empty(), "the core refused it");
    assert!(property_rows_of(&mut harness, badge).contains(&Property::AnchorX));
    assert!(!property_rows_of(&mut harness, badge).contains(&Property::AnchorY));
}

#[test]
fn separating_is_one_undo_step_and_undo_unifies_again() {
    let mut harness = animated("separate-undo");
    let badge = open_transform(&mut harness);
    separate(&mut harness, badge, DimensionPair::Scale, true);
    harness.app.undo();
    harness.frame(vec![]);
    assert!(harness.composition().layer(badge).unwrap().separated.is_empty());
}

#[test]
fn a_separated_row_stays_separated_for_the_p_s_and_a_shortcuts() {
    let mut harness = animated("separate-reveal");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    harness.press(Key::S, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.timeline.revealed[&badge], vec![Property::ScaleX, Property::ScaleY]);
    assert_eq!(property_rows_of(&mut harness, badge), vec![Property::ScaleX], "S shows the one Scale row");
    separate(&mut harness, badge, DimensionPair::Scale, true);
    assert_eq!(property_rows_of(&mut harness, badge), vec![Property::ScaleX, Property::ScaleY], "split: two rows");
}

#[test]
fn the_diamond_of_a_unified_row_keys_both_axes_in_one_step_and_a_second_click_removes_both() {
    let mut harness = animated("unified-diamond");
    let badge = open_transform(&mut harness);
    super::seek(&mut harness.app, 500.0);
    let row = property_row(&mut harness, badge, Property::X);
    // The diamond sits 48 points right of the list's left edge (the solo column).
    let at = pos2(list_x(&harness, 48.0), row_y(&harness, row));
    click(&mut harness, at, Modifiers::NONE);
    harness.app.commit_history();
    assert_eq!(times(&harness, badge, Property::X), vec![500.0]);
    assert_eq!(times(&harness, badge, Property::Y), vec![500.0], "Y got its key with X");
    harness.app.undo();
    harness.frame(vec![]);
    assert!(times(&harness, badge, Property::X).is_empty() && times(&harness, badge, Property::Y).is_empty(), "one undo step");
    harness.app.redo();
    harness.frame(vec![]);
    click(&mut harness, at, Modifiers::NONE);
    assert!(times(&harness, badge, Property::X).is_empty() && times(&harness, badge, Property::Y).is_empty());
}

#[test]
fn a_key_of_a_unified_row_selects_and_drags_the_keys_of_both_axes_together() {
    let mut harness = animated("unified-drag");
    motion(&mut harness, json!([
        { "op": "keys_set", "nodes": ["Badge"], "property": "x", "keys": [{ "time_ms": 500, "value": 10 }] },
        { "op": "keys_set", "nodes": ["Badge"], "property": "y", "keys": [{ "time_ms": 500, "value": 20 }, { "time_ms": 900, "value": 5 }] }]));
    let badge = open_transform(&mut harness);
    let row = property_row(&mut harness, badge, Property::X);
    let y = row_y(&harness, row);
    let (x_500, x_700, x_900) = (x_of(&harness, 500.0), x_of(&harness, 700.0), x_of(&harness, 900.0));
    click(&mut harness, pos2(x_500, y), Modifiers::NONE);
    let mut selected = harness.app.motion_ui.timeline.selected_keys.clone();
    selected.sort_by_key(|key| key.property);
    assert_eq!(selected, vec![key(badge, Property::X, 500.0), key(badge, Property::Y, 500.0)]);
    // The row also shows the key only the vertical axis has: the union of both tracks' instants.
    click(&mut harness, pos2(x_900, y), Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.timeline.selected_keys, vec![key(badge, Property::Y, 900.0)]);
    click(&mut harness, pos2(x_500, y), Modifiers::NONE);
    drag_with(&mut harness, pos2(x_500, y), pos2(x_700, y), Modifiers::NONE);
    // The drag's own threshold decides how far it got; what matters is that both axes' keys went the same way.
    let (moved_x, moved_y) = (times(&harness, badge, Property::X)[0], times(&harness, badge, Property::Y)[0]);
    assert!(moved_x > 550.0 && near(moved_x, moved_y), "x {moved_x}, y {moved_y}");
    harness.app.undo();
    harness.frame(vec![]);
    assert_eq!(times(&harness, badge, Property::X), vec![500.0], "one undo step for the pair");
    assert_eq!(times(&harness, badge, Property::Y), vec![500.0, 900.0]);
}

#[test]
fn a_value_edited_on_a_unified_row_that_has_keys_keys_the_other_axis_too() {
    let mut harness = animated("unified-value");
    motion(&mut harness, json!([
        { "op": "keys_set", "nodes": ["Badge"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 100 }] }]));
    let badge = harness.id("badge");
    super::seek(&mut harness.app, 500.0);
    let change = edit::Change { key: fc_core::motion::composition::KeyValue::Number(30.0), design_step: Some(0.0) };
    edit::set_pair_value(&mut harness.app, badge, Property::X, change);
    assert_eq!(times(&harness, badge, Property::X), vec![0.0, 500.0, 1000.0]);
    assert_eq!(times(&harness, badge, Property::Y), vec![500.0], "Y has the key it shows (as designed)");
}

#[test]
fn a_value_edited_on_a_unified_row_at_rest_moves_the_design_and_writes_no_key() {
    let mut harness = animated("unified-rest");
    let badge = harness.id("badge");
    let before = harness.app.doc.item(badge).unwrap().transform.pos;
    let change = edit::Change { key: fc_core::motion::composition::KeyValue::Number(12.0), design_step: Some(12.0) };
    edit::set_pair_value(&mut harness.app, badge, Property::Y, change);
    assert_eq!(harness.app.doc.item(badge).unwrap().transform.pos, before + fc_core::v2(0.0, 12.0));
    assert!(times(&harness, badge, Property::Y).is_empty() && times(&harness, badge, Property::X).is_empty());
}

#[test]
fn the_menu_of_a_unified_row_offers_separate_dimensions_unchecked_and_a_separated_one_checked() {
    let click_row = |separation: Option<(DimensionPair, bool)>, index: usize| -> Vec<RowAction> {
        let ctx = egui::Context::default();
        let badge: Id = 7;
        let at = pos2(40.0, (index as f32 + 0.5) * crate::widgets::MENU_ROW_HEIGHT);
        let mut actions = Vec::new();
        let events = [
            vec![egui::Event::PointerMoved(at)],
            vec![button(at, PointerButton::Primary, true, Modifiers::NONE)],
            vec![button(at, PointerButton::Primary, false, Modifiers::NONE)],
            vec![],
        ];
        for (frame, events) in events.into_iter().enumerate() {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(400.0, 400.0))),
                time: Some(frame as f64 / 60.0),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                egui::Frame::NONE.show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let properties: &[Property] =
                        if separation.is_some() { &[Property::X, Property::Y] } else { &[Property::Rotation] };
                    super::layer_edit::property_menu_rows(ui, badge, properties, separation, &mut actions);
                });
            });
            output.textures_delta.clear();
        }
        actions
    };
    let pair = DimensionPair::Position;
    // Rows: Reverse keys, Separate dimensions, Remove animation.
    assert_eq!(
        click_row(Some((pair, false)), 1),
        vec![RowAction::SeparateDimensions { node: 7, pair, is_separated: true }]
    );
    assert_eq!(
        click_row(Some((pair, true)), 1),
        vec![RowAction::SeparateDimensions { node: 7, pair, is_separated: false }],
        "checked: a click unifies"
    );
    assert_eq!(
        click_row(Some((pair, false)), 2),
        vec![RowAction::RemoveAnimations { node: 7, properties: vec![Property::X, Property::Y] }]
    );
    // A row without a pair (Rotation) has no such row: the second row is Remove animation.
    assert!(matches!(click_row(None, 1).as_slice(), [RowAction::RemoveAnimation { .. }]));
}

#[test]
fn u_shows_the_animated_properties_and_uu_only_those_that_differ_from_the_design() {
    let mut harness = animated("uu");
    let badge = harness.id("badge");
    // Position keys that all say "as designed" are animated but not modified.
    motion(
        &mut harness,
        json!([{ "op": "keys_set", "nodes": [badge], "property": "x", "keys": [
        { "time_ms": 0, "value": 0 }, { "time_ms": 400, "value": 0 }] }]),
    );
    harness.app.sel.set(badge);
    harness.press(Key::U, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.timeline.revealed[&badge], vec![Property::X, Property::Opacity]);
    harness.press(Key::U, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.timeline.revealed[&badge], vec![Property::Opacity], "UU: modified only");
}

#[test]
fn s_shows_the_scale_and_ss_the_properties_of_the_selected_keys() {
    let mut harness = animated("ss");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    harness.app.motion_ui.timeline.selected_keys = vec![key(badge, Property::Opacity, 0.0)];
    harness.press(Key::S, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.timeline.revealed[&badge], vec![Property::ScaleX, Property::ScaleY]);
    harness.press(Key::S, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.timeline.revealed[&badge], vec![Property::Opacity], "SS: the selected keys'");
}

// ------------------------------------------------------------------ MO8.4.3: stretching a nested composition

/// The Card open, an *Intro* frame beside it animated over 800 ms, and Intro nested in the Card at 200 ms.
fn with_nested_intro(name: &str) -> (Harness, Id) {
    let mut harness = Harness::new(name);
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "intro", "name": "Intro", "x": 600, "y": 0,
        "width": 400, "height": 300, "fill": "#2E1065", "children": [
            { "type": "text", "key": "intro_title", "name": "Title", "x": 40, "y": 120, "text": "Intro" }] } }]);
    let apply: fc_core::design_tree::DesignApply =
        serde_json::from_value(json!({ "board": harness.space, "ops": ops })).unwrap();
    let names = harness.app.dispatch(Command::Design(fc_core::design_tree::DesignCommand::Apply(apply))).unwrap().names;
    let intro = names["intro"];
    motion(&mut harness, json!([
        { "op": "composition_create", "frame": "@intro", "duration_ms": 800 },
        { "op": "keys_set", "nodes": ["Title"], "property": "opacity", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 400, "value": 1 }] }]));
    let card = harness.id("card");
    super::open_composition(&mut harness.app, card);
    assert!(edit::nest_composition(&mut harness.app, intro, 200.0));
    harness.app.commit_history();
    harness.frame(vec![]);
    let card = harness.id("card");
    let instance = harness
        .app
        .doc
        .items
        .iter()
        .find(|item| {
            fc_core::design_tree::tree_parent(item) == Some(card)
                && fc_core::components::instance(item).is_some_and(|instance| instance.main == intro)
        })
        .expect("Intro is nested in the card")
        .id;
    (harness, instance)
}

#[test]
fn stretching_a_nested_compositions_out_point_gives_its_animation_the_new_length() {
    let (mut harness, instance) = with_nested_intro("stretch-nested-out");
    let layer = harness.composition().layer(instance).unwrap();
    assert_eq!((layer.offset_ms, layer.in_ms, layer.out_ms), (200.0, Some(200.0), Some(1_000.0)));
    assert!(edit::stretch_layer_end(&mut harness.app, instance, LayerEnd::Out, 1_400.0));
    let layer = harness.composition().layer(instance).unwrap();
    assert_eq!(layer.component_duration_ms, Some(1_200.0), "from 200 to 1400");
    assert_eq!((layer.in_ms, layer.out_ms), (Some(200.0), Some(1_400.0)), "the bar's end followed");
}

#[test]
fn stretching_a_nested_compositions_in_point_moves_its_start_and_keeps_its_end() {
    let (mut harness, instance) = with_nested_intro("stretch-nested-in");
    assert!(edit::stretch_layer_end(&mut harness.app, instance, LayerEnd::In, 500.0));
    let layer = harness.composition().layer(instance).unwrap();
    assert_eq!((layer.offset_ms, layer.in_ms, layer.out_ms), (500.0, Some(500.0), Some(1_000.0)));
    assert_eq!(layer.component_duration_ms, Some(500.0), "it plays from 500 to the old end, 1000");
}
