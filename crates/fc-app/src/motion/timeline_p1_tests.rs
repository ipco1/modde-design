//! Timeline and layers, P1: split layer (MO8.4.6), preserve transparency (MO8.8), expand all (MO9.2.3), visibility
//! with hold (MO9.1.1), paste reversed and the clipboard events (MO10.6.3), and the provisional tab (MO7.1.1).

use super::edit::{self, KeyRef, LayerSwitch};
use super::edit::keys as key_edit;
use super::tests::Harness;
use super::timeline::columns::Column;
use super::timeline::groups::PropertyGroup;
use eframe::egui::{self, Key, Modifiers};
use fc_core::Id;
use fc_core::design_tree::NodeRef;
use fc_core::motion::MotionOp;
use fc_core::motion::apply::{KeyInput, KeysSet, ValueInput};
use fc_core::motion::composition::{KeyValue, Property};

const COMMAND_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

fn opacity_keys(harness: &Harness, node: Id) -> Vec<(f32, f32)> {
    let Some(layer) = harness.composition().layer(node) else { return Vec::new() };
    let Some(track) = layer.track(Property::Opacity) else { return Vec::new() };
    let number = |value: KeyValue| if let KeyValue::Number(number) = value { number } else { f32::NAN };
    track.keys.iter().map(|key| (key.time_ms + layer.offset_ms, number(key.value))).collect()
}

/// The badge with opacity keys 0 → 1 → 0.5 at 0, 400 and 1000 ms, the playhead at `playhead_ms`.
fn badge_with_keys(name: &str, playhead_ms: f32) -> (Harness, Id) {
    let mut harness = Harness::new(name);
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    let keys = [(0.0, 0.0), (400.0, 1.0), (1_000.0, 0.5)]
        .into_iter()
        .map(|(time_ms, value)| KeyInput {
            time_ms,
            value: ValueInput::Number(value),
            easing: None,
            length_ms: None,
            path_in: None,
            path_out: None,
        })
        .collect();
    let set = KeysSet {
        composition: harness.app.motion_ui.active.map(NodeRef::Id),
        nodes: vec![NodeRef::Id(badge)],
        property: Property::Opacity,
        keys,
        stagger_ms: None,
    };
    assert!(edit::run(&mut harness.app, vec![MotionOp::KeysSet(set)]));
    harness.app.commit_history();
    super::seek(&mut harness.app, playhead_ms);
    harness.frame(vec![]);
    (harness, badge)
}

#[test]
fn ctrl_shift_d_splits_the_selected_layer_at_the_playhead_and_selects_the_second_half() {
    let (mut harness, badge) = badge_with_keys("split", 800.0);
    harness.press(Key::D, COMMAND_SHIFT);
    let composition = harness.composition();
    let first = composition.layer(badge).unwrap();
    assert_eq!(first.out_ms, Some(800.0));
    let second = *harness.app.sel.items.first().expect("the second half is selected");
    assert_ne!(second, badge);
    let second = composition.layer(second).unwrap();
    assert_eq!(second.in_ms, Some(800.0));
    assert_eq!(second.tracks, first.tracks, "the animation goes on across the cut");
    // At the cut's edge there is nothing to split: the status line says so and nothing changes.
    let count = harness.composition().layers.len();
    super::seek(&mut harness.app, 0.0);
    harness.app.sel.set(badge);
    harness.press(Key::D, COMMAND_SHIFT);
    assert_eq!(harness.composition().layers.len(), count);
}

#[test]
fn the_preserve_transparency_switch_is_a_column_the_header_menu_brings_back() {
    let mut harness = Harness::new("preserve");
    let badge = harness.id("badge");
    assert!(!harness.app.motion_ui.timeline.columns.is_shown(Column::Preserve), "hidden like Orient, so the kit's list stands");
    harness.app.motion_ui.timeline.columns.set_shown(Column::Preserve, true);
    assert!(harness.app.motion_ui.timeline.columns.layout().center(Column::Preserve).is_some());
    harness.frame(vec![]);
    assert!(edit::update_layers(&mut harness.app, &[badge], LayerSwitch::PreserveTransparency(true)));
    assert!(harness.composition().layer(badge).is_some_and(|layer| layer.preserve_transparency));
    assert!(edit::update_layers(&mut harness.app, &[badge], LayerSwitch::PreserveTransparency(false)));
    assert!(!harness.composition().layer(badge).unwrap().preserve_transparency);
}

#[test]
fn ctrl_backtick_opens_every_group_of_the_selected_layers_and_a_second_press_closes_them() {
    let mut harness = Harness::new("expand-all");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    harness.press(Key::Backtick, Modifiers::COMMAND);
    let timeline = &harness.app.motion_ui.timeline;
    assert!(timeline.expanded.contains(&badge));
    assert!(PropertyGroup::ALL.iter().all(|group| timeline.groups.get(&(badge, *group)) == Some(&true)));
    let rows = super::timeline::rows::build(&harness.app.doc, harness.composition(), timeline);
    let properties = rows.iter().filter(|row| matches!(row, super::timeline::rows::Row::Property { node, .. } if *node == badge));
    // Position, Scale X/Y and Anchor are one row each until separated (MO9.4).
    let every = PropertyGroup::ALL.iter().map(|group| group.properties().len()).sum::<usize>();
    assert_eq!(properties.count(), every - fc_core::motion::DimensionPair::ALL.len());
    harness.press(Key::Backtick, Modifiers::COMMAND);
    assert!(!harness.app.motion_ui.timeline.expanded.contains(&badge));
    assert!(harness.app.motion_ui.timeline.groups.is_empty());
}

#[test]
fn a_visibility_row_keys_the_layer_shown_or_hidden_and_the_key_holds() {
    let mut harness = Harness::new("visibility");
    let badge = harness.id("badge");
    let card = harness.id("card");
    super::seek(&mut harness.app, 0.0);
    assert!(key_edit::set_visibility_key(&mut harness.app, badge, true));
    super::seek(&mut harness.app, 600.0);
    assert!(key_edit::set_visibility_key(&mut harness.app, badge, false));
    super::seek(&mut harness.app, 1_200.0);
    assert!(key_edit::set_visibility_key(&mut harness.app, badge, true));
    let track = harness.composition().layer(badge).unwrap().track(Property::Visibility).unwrap().clone();
    let numbers: Vec<(f32, KeyValue)> = track.keys.iter().map(|key| (key.time_ms, key.value)).collect();
    assert_eq!(numbers, [(0.0, KeyValue::Number(1.0)), (600.0, KeyValue::Number(0.0)), (1_200.0, KeyValue::Number(1.0))]);
    let hidden_at = |harness: &Harness, time_ms: f32| {
        fc_core::motion::evaluate::frame_at(&harness.app.doc, card, time_ms).unwrap().item(badge).unwrap().is_hidden
    };
    assert!(!hidden_at(&harness, 599.0) && hidden_at(&harness, 900.0) && !hidden_at(&harness, 1_300.0));
}

#[test]
fn ctrl_c_and_ctrl_v_events_copy_and_paste_keys_and_ctrl_shift_v_pastes_them_reversed() {
    let (mut harness, badge) = badge_with_keys("paste-keys", 0.0);
    let title = harness.id("title");
    harness.app.motion_ui.timeline.selected_keys = [0.0, 400.0, 1_000.0]
        .into_iter()
        .map(|time_ms| KeyRef { node: badge, property: Property::Opacity, time_ms })
        .collect();
    // egui-winit gives Ctrl+C and Ctrl+V as events, never as key presses.
    harness.frame(vec![egui::Event::Copy]);
    assert!(harness.app.motion_ui.key_clipboard.is_some(), "Ctrl+C copied the selected keys");
    harness.app.sel.set(title);
    super::seek(&mut harness.app, 500.0);
    harness.frame(vec![egui::Event::Paste("clipboard text".into())]);
    assert_eq!(opacity_keys(&harness, title), [(500.0, 0.0), (900.0, 1.0), (1_500.0, 0.5)]);
    // Reversed: the last copied key lands at the playhead.
    let button = harness.id("button");
    harness.app.sel.set(button);
    super::seek(&mut harness.app, 500.0);
    harness.press(Key::V, COMMAND_SHIFT);
    assert_eq!(opacity_keys(&harness, button), [(500.0, 0.5), (1_100.0, 1.0), (1_500.0, 0.0)]);
}

#[test]
fn a_single_click_opens_a_provisional_tab_the_next_single_click_replaces() {
    let mut harness = Harness::new("provisional");
    let card = harness.id("card");
    let second = edit::add_composition(&mut harness.app, card).expect("a second composition");
    let third = edit::add_composition(&mut harness.app, card).expect("a third composition");
    super::close_tab(&mut harness.app, second);
    super::close_tab(&mut harness.app, third);
    assert_eq!(harness.app.motion_ui.tabs, vec![card]);
    super::preview_tab(&mut harness.app, second);
    assert_eq!(harness.app.motion_ui.tabs, vec![card, second]);
    assert_eq!(harness.app.motion_ui.provisional_tab, Some(second));
    assert_eq!(harness.app.motion_ui.active, Some(second));
    super::preview_tab(&mut harness.app, third);
    assert_eq!(harness.app.motion_ui.tabs, vec![card, third], "the provisional tab was replaced where it was");
    assert_eq!(harness.app.motion_ui.provisional_tab, Some(third));
    // Opening it for real (a double-click) keeps it, and the next single click opens another tab beside it.
    super::open_tab(&mut harness.app, third);
    assert_eq!(harness.app.motion_ui.provisional_tab, None);
    super::preview_tab(&mut harness.app, second);
    assert_eq!(harness.app.motion_ui.tabs, vec![card, third, second]);
    // An edit of the composition it shows keeps it too.
    let update = fc_core::motion::apply::CompositionUpdate { fps: Some(30.0), ..Default::default() };
    edit::update_composition(&mut harness.app, update);
    assert_eq!(harness.app.motion_ui.provisional_tab, None);
    harness.frame(vec![]);
}
