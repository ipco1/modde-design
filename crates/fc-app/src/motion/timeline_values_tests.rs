//! The value cells of the timeline's property rows: dragging a number changes it, whatever the row (a plain
//! property, a unified pair or a separated one), and a value outside what a property accepts is clamped before it
//! is sent, so no refusal shows as a toast.

use super::layer_edit::RowAction;
use super::tests::Harness;
use super::timeline::dimensions::{CELL_GAP, CELL_WIDTH};
use super::timeline::groups::PropertyGroup;
use super::timeline::rows::{self, INDENT, ROW_HEIGHT, Row};
use super::timeline::{self, columns::NAME_X};
use eframe::egui::{self, Modifiers, PointerButton, Pos2, pos2, vec2};
use fc_core::Id;
use fc_core::motion::composition::{DimensionPair, KeyValue, Property};

/// The header's height: the first row starts this far under the time area's top.
const HEADER: f32 = 32.0;
/// Where a row's first value starts, right of its name column (`rows::property_list`: the name plus the label gap).
const VALUE_OFFSET: f32 = 20.0 + 72.0;

/// The badge alone in the list, open, with its Transform group showing.
fn open_transform(name: &str) -> (Harness, Id) {
    let mut harness = Harness::new(name);
    let badge = harness.id("badge");
    harness.app.motion_ui.timeline.search = "Badge".to_owned();
    harness.app.motion_ui.timeline.expanded.insert(badge);
    harness.app.motion_ui.timeline.groups.insert((badge, PropertyGroup::Transform), true);
    harness.app.motion_ui.timeline.groups.insert((badge, PropertyGroup::Appearance), true);
    harness.frame(vec![]);
    harness.frame(vec![]);
    (harness, badge)
}

fn separate(harness: &mut Harness, badge: Id, pair: DimensionPair) {
    super::layer_edit::run(&mut harness.app, RowAction::SeparateDimensions { node: badge, pair, is_separated: true });
    harness.frame(vec![]);
    harness.frame(vec![]);
}

/// The middle of value cell `index` of `property`'s row.
fn cell(harness: &mut Harness, badge: Id, property: Property, index: usize) -> Pos2 {
    let composition = harness.composition().clone();
    let rows = rows::current_rows(&mut harness.app, &composition);
    let (position, depth) = rows
        .iter()
        .enumerate()
        .find_map(|(position, row)| match row {
            Row::Property { node, depth, property: shown } if *node == badge && *shown == property => {
                Some((position, *depth))
            }
            _ => None,
        })
        .expect("the property row is shown");
    let list_left = harness.app.motion_ui.timeline.area.0.left() - timeline::LIST_WIDTH;
    let left = list_left + NAME_X + depth as f32 * INDENT + VALUE_OFFSET + index as f32 * (CELL_WIDTH + CELL_GAP);
    let y = harness.app.motion_ui.timeline.area.0.top() + HEADER + (position as f32 + 0.5) * ROW_HEIGHT;
    pos2(left + CELL_WIDTH * 0.5, y)
}

fn drag_by(harness: &mut Harness, from: Pos2, delta_x: f32) {
    let button = |at, pressed| egui::Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let to = from + vec2(delta_x, 0.0);
    harness.frame(vec![egui::Event::PointerMoved(from)]);
    harness.frame(vec![button(from, true)]);
    for step in 1..=8 {
        harness.frame(vec![egui::Event::PointerMoved(from + (to - from) * (step as f32 / 8.0))]);
    }
    harness.frame(vec![button(to, false)]);
    harness.frame(vec![]);
    harness.app.commit_history();
}

fn number(harness: &Harness, badge: Id, property: Property) -> f32 {
    let composition = harness.composition();
    match super::edit::current_value(&harness.app, composition, badge, property, harness.app.motion_ui.playhead_ms) {
        KeyValue::Number(number) => number,
        KeyValue::Color(_) => f32::NAN,
    }
}

#[test]
fn dragging_a_unified_scale_value_changes_it_and_keys_both_axes() {
    let (mut harness, badge) = open_transform("scrub-unified");
    let from = cell(&mut harness, badge, Property::ScaleX, 0);
    drag_by(&mut harness, from, 40.0);
    assert!(number(&harness, badge, Property::ScaleX) > 1.05, "x grew: {}", number(&harness, badge, Property::ScaleX));
    assert_eq!(number(&harness, badge, Property::ScaleY), 1.0, "y keeps its value but takes a key with it");
    let layer = harness.composition().layer(badge).unwrap();
    assert!(layer.track(Property::ScaleY).is_some_and(|track| !track.keys.is_empty()));
}

#[test]
fn dragging_the_second_value_of_a_unified_scale_row_changes_y() {
    let (mut harness, badge) = open_transform("scrub-unified-y");
    let from = cell(&mut harness, badge, Property::ScaleX, 1);
    drag_by(&mut harness, from, -20.0);
    assert!(number(&harness, badge, Property::ScaleY) < 0.95);
    assert_eq!(number(&harness, badge, Property::ScaleX), 1.0);
}

#[test]
fn dragging_a_value_of_a_separated_row_changes_that_axis_only() {
    let (mut harness, badge) = open_transform("scrub-separated");
    separate(&mut harness, badge, DimensionPair::Scale);
    let from = cell(&mut harness, badge, Property::ScaleY, 0);
    drag_by(&mut harness, from, 30.0);
    assert!(number(&harness, badge, Property::ScaleY) > 1.05);
    assert_eq!(number(&harness, badge, Property::ScaleX), 1.0);
    assert!(harness.composition().layer(badge).unwrap().track(Property::ScaleX).is_none_or(|track| track.keys.is_empty()));
}

#[test]
fn dragging_a_plain_row_changes_the_design_when_the_property_is_not_animated() {
    let (mut harness, badge) = open_transform("scrub-rotation");
    let before = harness.app.doc.item(badge).unwrap().transform.rotation;
    let from = cell(&mut harness, badge, Property::Rotation, 0);
    drag_by(&mut harness, from, 40.0);
    assert!(harness.app.doc.item(badge).unwrap().transform.rotation > before + 0.1);
}

// ------------------------------------------------------------------ values outside the range

/// The badge with opacity keys at 0 (0) and 400 ms (1), the playhead at 200 ms, its Appearance group open.
fn with_fade() -> (Harness, Id) {
    let (mut harness, badge) = open_transform("clamp");
    // Transform closed, so the Appearance rows sit near the top of the panel.
    harness.app.motion_ui.timeline.groups.insert((badge, PropertyGroup::Transform), false);
    let ops = serde_json::json!([{ "op": "keys_set", "nodes": [badge], "property": "opacity",
        "keys": [{ "time_ms": 0, "value": 0 }, { "time_ms": 400, "value": 1 }] }]);
    let apply: fc_core::motion::MotionApply = serde_json::from_value(serde_json::json!({ "board": harness.space, "ops": ops })).unwrap();
    harness.app.dispatch(fc_core::Command::Motion(fc_core::motion::MotionCommand::Apply(apply))).unwrap();
    super::seek(&mut harness.app, 200.0);
    harness.frame(vec![]);
    harness.frame(vec![]);
    (harness, badge)
}

fn key_values_of(harness: &Harness, badge: Id, property: Property) -> Vec<f32> {
    let track = harness.composition().layer(badge).and_then(|layer| layer.track(property));
    let numbers = track.map(|track| track.keys.iter().map(|key| key.value));
    numbers.into_iter().flatten().filter_map(|value| if let KeyValue::Number(n) = value { Some(n) } else { None }).collect()
}

#[test]
fn dragging_opacity_below_zero_stops_at_zero_and_raises_no_error() {
    let (mut harness, badge) = with_fade();
    let from = cell(&mut harness, badge, Property::Opacity, 0);
    drag_by(&mut harness, from, -400.0);
    assert!(!harness.app.status.contains("keys go from"), "{}", harness.app.status);
    let values = key_values_of(&harness, badge, Property::Opacity);
    assert!(values.iter().all(|value| (0.0..=1.0).contains(value)), "{values:?}");
    assert_eq!(values.len(), 3, "the drag keyed 200 ms: {values:?}");
    assert_eq!(values[1], 0.0, "and it stopped at 0 %");
}

#[test]
fn dragging_opacity_above_a_hundred_per_cent_stops_at_the_design() {
    let (mut harness, badge) = with_fade();
    let from = cell(&mut harness, badge, Property::Opacity, 0);
    drag_by(&mut harness, from, 400.0);
    assert!(!harness.app.status.contains("keys go from"), "{}", harness.app.status);
    let values = key_values_of(&harness, badge, Property::Opacity);
    assert_eq!(values.len(), 3, "the drag keyed 200 ms: {values:?}");
    assert_eq!(values[1], 1.0);
}

#[test]
fn dragging_scale_below_zero_stops_at_zero() {
    let (mut harness, badge) = open_transform("clamp-scale");
    let from = cell(&mut harness, badge, Property::ScaleX, 0);
    drag_by(&mut harness, from, -600.0);
    assert!(!harness.app.status.contains("keys go from"), "{}", harness.app.status);
    assert_eq!(key_values_of(&harness, badge, Property::ScaleX), vec![0.0]);
}

#[test]
fn a_value_outside_the_range_from_any_screen_is_clamped_before_it_is_sent() {
    let (mut harness, badge) = with_fade();
    let change = super::edit::Change { key: KeyValue::Number(-1.18), design_step: None };
    super::edit::set_value(&mut harness.app, badge, Property::Opacity, change);
    assert!(!harness.app.status.contains("keys go from"), "{}", harness.app.status);
    assert_eq!(key_values_of(&harness, badge, Property::Opacity)[1], 0.0);
    let change = super::edit::Change { key: KeyValue::Number(f32::NAN), design_step: None };
    super::edit::set_value(&mut harness.app, badge, Property::ScaleX, change);
    assert_eq!(key_values_of(&harness, badge, Property::ScaleX), vec![1.0], "a number that isn't one is the design");
}

// ------------------------------------------------------------------ what the cells show

#[test]
fn a_value_dragged_on_a_layer_without_keys_shows_its_new_number() {
    let (mut harness, badge) = open_transform("shown");
    let base = |harness: &Harness| super::design_base::DesignBase::of(&harness.app, harness.composition(), badge);
    let before = base(&harness).shown(Property::X, 0.0);
    let from = cell(&mut harness, badge, Property::X, 0);
    drag_by(&mut harness, from, 30.0);
    assert!(harness.composition().layer(badge).is_none_or(|layer| layer.track(Property::X).is_none()), "no key");
    let shown = base(&harness).shown(Property::X, number(&harness, badge, Property::X));
    assert!(shown > before + 10.0, "the cell reads {shown}, it was {before}");
}

#[test]
fn what_a_cell_shows_and_what_it_stores_are_inverses() {
    let (harness, badge) = open_transform("cell-inverse");
    let base = super::design_base::DesignBase::of(&harness.app, harness.composition(), badge);
    for property in [Property::X, Property::Y, Property::Rotation, Property::Opacity, Property::Width, Property::AnchorX, Property::ScaleY] {
        let key = 0.6;
        assert!((base.stored(property, base.shown(property, key)) - key).abs() < 1e-4, "{property:?}");
    }
}
