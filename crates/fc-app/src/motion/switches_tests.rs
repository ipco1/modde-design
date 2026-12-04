//! Headless tests of MOA10's and MOA11's app side: the layer row's Orient switch and pick whip, the switches the
//! properties panel and the menus send (`edit::update_layers`), and the viewer leaving a matte source out of its
//! drawing and its clicks.

use super::edit::{self, LayerSwitch};
use super::tests::Harness;
use super::timeline::rows::{ROW_HEIGHT, Row};
use eframe::egui::{self, Modifiers, PointerButton, Pos2, pos2};
use fc_core::Id;
use fc_core::design_tree::NodeRef;
use fc_core::motion::apply::MatteInput;
use fc_core::motion::composition::MatteMode;

/// The height of the timeline's ruler and column titles: the first row starts this far under `timeline.area`'s top.
const HEADER_HEIGHT: f32 = 32.0;
/// Where the Orient switch (once the header's menu shows its column, after Shy) and the pick whip sit in a row, from
/// the list's left edge (`rows.rs`, `switches.rs`).
const ORIENT_X: f32 = 618.0;
const WHIP_X: f32 = 486.0;

/// The centre line of `node`'s layer row, and the list's left edge.
fn row_y(harness: &Harness, node: Id) -> (f32, f32) {
    let timeline = &harness.app.motion_ui.timeline;
    let index = timeline.rows.rows.iter().position(|row| matches!(row, Row::Layer { node: id, .. } if *id == node));
    let index = index.expect("the layer has a row");
    let area = timeline.area.0;
    let top = area.top() + HEADER_HEIGHT;
    (top + ROW_HEIGHT * index as f32 + ROW_HEIGHT * 0.5, area.left() - timeline.columns.layout().width)
}

fn click(harness: &mut Harness, at: Pos2) {
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    harness.frame(vec![button(true)]);
    harness.frame(vec![button(false)]);
    harness.frame(vec![]);
}

fn name(harness: &Harness, node: Id) -> String {
    harness.app.doc.item(node).map(|item| item.name.clone()).expect("the node exists")
}

fn ready(name: &str) -> Harness {
    let mut harness = Harness::new(name);
    harness.frame(vec![]);
    harness.frame(vec![]);
    harness
}

#[test]
fn the_rows_compass_turns_orient_along_path_on_and_off() {
    let mut harness = ready("orient-switch");
    let badge = harness.id("badge");
    harness.app.motion_ui.timeline.columns.set_shown(super::timeline::columns::Column::Orient, true);
    harness.frame(vec![]);
    harness.frame(vec![]);
    let (y, left) = row_y(&harness, badge);
    click(&mut harness, pos2(left + ORIENT_X, y));
    assert!(harness.composition().layer(badge).is_some_and(|layer| layer.orient_along_path));
    click(&mut harness, pos2(left + ORIENT_X, y));
    assert!(!harness.composition().layer(badge).unwrap().orient_along_path);
}

#[test]
fn dragging_a_rows_pick_whip_onto_another_row_links_it_as_its_parent() {
    let mut harness = ready("pick-whip");
    let (badge, title) = (harness.id("badge"), harness.id("title"));
    let (badge_y, left) = row_y(&harness, badge);
    let (title_y, _) = row_y(&harness, title);
    harness.drag(pos2(left + WHIP_X, badge_y), pos2(left + 200.0, title_y));
    assert_eq!(harness.composition().layer(badge).and_then(|layer| layer.parent), Some(title));
}

#[test]
fn a_switch_that_would_make_a_loop_is_refused_and_changes_nothing() {
    let mut harness = ready("parent-loop");
    let (badge, title) = (harness.id("badge"), harness.id("title"));
    assert!(edit::update_layers(&mut harness.app, &[badge], LayerSwitch::Parent(Some(title))));
    assert!(!edit::update_layers(&mut harness.app, &[title], LayerSwitch::Parent(Some(badge))));
    assert_eq!(harness.composition().layer(title).and_then(|layer| layer.parent), None);
    let matte = MatteInput { source: NodeRef::Id(title), mode: MatteMode::LumaInverted, is_source_shown: false };
    assert!(edit::update_layers(&mut harness.app, &[badge], LayerSwitch::Matte(Some(matte))));
    let read = harness.composition().layer(badge).and_then(|layer| layer.matte).unwrap();
    assert_eq!((read.source, read.mode), (title, MatteMode::LumaInverted));
}

#[test]
fn the_viewer_leaves_a_matte_source_out_of_its_cards_and_clicks_go_through_it() {
    let mut harness = ready("matte-viewer");
    let (badge, button) = (harness.id("badge"), harness.id("button"));
    let matte = MatteInput { source: NodeRef::Id(button), mode: MatteMode::Alpha, is_source_shown: false };
    assert!(edit::update_layers(&mut harness.app, &[badge], LayerSwitch::Matte(Some(matte))));
    harness.app.sel.items.clear();
    harness.frame(vec![]);
    let matted = harness.app.motion_ui.matted.as_ref().map(|(_, _, matted)| matted.clone()).unwrap();
    assert!(matted.hidden.contains(&button) && matted.in_picture.contains(&badge));
    let at = harness.on_screen(button);
    click(&mut harness, at);
    assert!(!harness.app.sel.items.contains(&button), "the hidden source isn't picked by a click");
}

#[test]
fn a_pick_whip_drop_the_core_refuses_sends_nothing_and_says_why_in_the_layers_names() {
    let mut harness = ready("pick-whip-refused");
    let (badge, title) = (harness.id("badge"), harness.id("title"));
    assert!(edit::update_layers(&mut harness.app, &[badge], LayerSwitch::Parent(Some(title))));
    let (badge_y, left) = row_y(&harness, badge);
    let (title_y, _) = row_y(&harness, title);
    harness.drag(pos2(left + WHIP_X, title_y), pos2(left + 200.0, badge_y));
    assert_eq!(harness.composition().layer(title).and_then(|layer| layer.parent), None);
    let (child, reason) = harness.app.motion_ui.timeline.whip_refusal.clone().expect("the drop is refused");
    let names = (name(&harness, badge), name(&harness, title));
    assert_eq!(child, title);
    assert_eq!(reason, format!("{} already follows {}; parents can't make a loop.", names.0, names.1));
    assert!(edit::update_layers(&mut harness.app, &[title], LayerSwitch::Orient(true)));
    assert_eq!(harness.app.motion_ui.timeline.whip_refusal, None, "the next switch change clears the hint");
}

#[test]
fn a_refused_menu_row_says_how_the_layer_is_tied_to_this_one() {
    let mut harness = ready("menu-refusal");
    let (badge, title) = (harness.id("badge"), harness.id("title"));
    assert!(edit::update_layers(&mut harness.app, &[badge], LayerSwitch::Parent(Some(title))));
    let composition = harness.composition().clone();
    let refusal = super::timeline::switches::parent_refusal(&harness.app, &composition, title, badge);
    assert_eq!(refusal.map(|refusal| refusal.note), Some("follows this layer"));
    let frame = composition.frame;
    let refusal = super::timeline::switches::matte_refusal(&harness.app, &composition, badge, frame);
    assert_eq!(refusal.map(|refusal| refusal.note), Some("holds this layer"));
    assert_eq!(super::timeline::switches::parent_refusal(&harness.app, &composition, badge, frame), None);
}

#[test]
fn the_viewer_chips_name_the_selected_layers_matte_and_parent_and_a_hidden_source() {
    let mut harness = ready("switch-chips");
    let (badge, title, button) = (harness.id("badge"), harness.id("title"), harness.id("button"));
    let matte = MatteInput { source: NodeRef::Id(button), mode: MatteMode::Alpha, is_source_shown: false };
    assert!(edit::update_layers(&mut harness.app, &[badge], LayerSwitch::Matte(Some(matte))));
    assert!(edit::update_layers(&mut harness.app, &[badge], LayerSwitch::Parent(Some(title))));
    let composition = harness.composition().clone();
    let names = (name(&harness, button), name(&harness, title));
    let lines = super::switch_chips::chip_lines(&harness.app, &composition, badge);
    assert_eq!(lines, vec![format!("Parent: {}", names.1), format!("Matte · {} · Alpha", names.0)]);
    let lines = super::switch_chips::chip_lines(&harness.app, &composition, button);
    assert_eq!(lines, vec![format!("{} · matte source (hidden)", names.0)]);
}

#[test]
fn the_viewer_chip_of_an_oriented_layer_gives_its_heading_at_the_playhead() {
    let mut harness = ready("orient-chip");
    let badge = harness.id("badge");
    let ops: Vec<fc_core::motion::MotionOp> = serde_json::from_value(serde_json::json!([
        { "op": "keys_set", "nodes": [badge], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 100 }] },
        { "op": "keys_set", "nodes": [badge], "property": "y", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": -100 }] },
        { "op": "layer_update", "nodes": [badge], "orient_along_path": true }]))
    .unwrap();
    assert!(edit::run(&mut harness.app, ops));
    harness.app.motion_ui.playhead_ms = 500.0;
    let composition = harness.composition().clone();
    let lines = super::switch_chips::chip_lines(&harness.app, &composition, badge);
    assert_eq!(lines, vec!["Orient along path · -45°".to_owned()], "up and to the right is 45° counter-clockwise");
}
