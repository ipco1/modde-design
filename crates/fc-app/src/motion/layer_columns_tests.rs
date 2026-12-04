//! Headless tests of the layer list's columns and the motion blur switches (MO8.2, MO8.3.2, MO18.1, MO7.5.2): the wind
//! switch of a row and of the header, Alt+click solo, Mode cycling, rename, the selected layers' eye, and F4.

use super::edit;
use super::tests::Harness;
use super::timeline::columns::Column;
use super::timeline::rows::{ROW_HEIGHT, Row};
use eframe::egui::{self, Key, Modifiers, PointerButton, Pos2, pos2};
use fc_core::Id;
use fc_core::paint::BlendMode;

/// The height of the timeline's ruler and column titles: the first row starts this far under `timeline.area`'s top.
const HEADER_HEIGHT: f32 = 32.0;
/// Where the solo switch sits in a row, from the list's left edge (`rows.rs`).
const SOLO_X: f32 = 42.0;

fn ready(name: &str) -> Harness {
    let mut harness = Harness::new(name);
    harness.frame(vec![]);
    harness.frame(vec![]);
    harness
}

/// The centre line of `node`'s layer row, and the list's left edge.
fn row_y(harness: &Harness, node: Id) -> (f32, f32) {
    let timeline = &harness.app.motion_ui.timeline;
    let index = timeline.rows.rows.iter().position(|row| matches!(row, Row::Layer { node: id, .. } if *id == node));
    let area = timeline.area.0;
    let top = area.top() + HEADER_HEIGHT;
    let left = area.left() - timeline.columns.layout().width;
    (top + ROW_HEIGHT * index.expect("the layer has a row") as f32 + ROW_HEIGHT * 0.5, left)
}

fn click_with(harness: &mut Harness, at: Pos2, modifiers: Modifiers) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers };
    harness.frame(vec![egui::Event::PointerMoved(at), egui::Event::ModifiersChanged(modifiers)]);
    harness.frame(vec![button(true)]);
    harness.frame(vec![button(false)]);
    harness.frame(vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
}

fn click(harness: &mut Harness, at: Pos2) {
    click_with(harness, at, Modifiers::NONE);
}

fn blend_of(harness: &Harness, node: Id) -> BlendMode {
    harness.app.doc.item(node).and_then(|item| item.paint.as_ref()).map_or(BlendMode::Normal, |paint| paint.blend)
}

#[test]
fn the_wind_switch_of_a_row_and_the_headers_turn_motion_blur_on_for_that_layer_and_the_composition() {
    let mut harness = ready("blur-switches");
    let badge = harness.id("badge");
    let (y, left) = row_y(&harness, badge);
    let x = harness.app.motion_ui.timeline.columns.layout().center(Column::MotionBlur).unwrap();
    click(&mut harness, pos2(left + x, y));
    assert!(harness.composition().layer(badge).is_some_and(|layer| layer.has_motion_blur));
    assert!(!harness.composition().motion_blur.is_on, "the composition's switch is its own");
    // The composition's switch is the motion blur button in the header's top row, over the list.
    let area = harness.app.motion_ui.timeline.area.0;
    let width = harness.app.motion_ui.timeline.columns.layout().width;
    let button = super::timeline::header::button_center(1, left, width, area.top() - HEADER_HEIGHT);
    click(&mut harness, button);
    assert!(harness.composition().motion_blur.is_on);
    assert!(harness.composition().is_blurred(None));
    click(&mut harness, pos2(left + x, y));
    assert!(!harness.composition().layer(badge).unwrap().has_motion_blur, "a second click turns it off");
}

#[test]
fn a_blurred_layer_comes_from_the_preview_picture_and_the_switch_off_draws_it_sharp() {
    let mut harness = ready("blur-viewer");
    let badge = harness.id("badge");
    assert!(edit::update_layers(&mut harness.app, &[badge], edit::LayerSwitch::MotionBlur(true)));
    harness.frame(vec![]);
    let (_, _, blurred) = harness.app.motion_ui.blurred.clone().expect("the viewer read the blurred layers");
    assert!(blurred.is_empty(), "the composition's switch is off");
    super::layer_columns::toggle_composition_blur(&mut harness.app);
    harness.frame(vec![]);
    let (_, _, blurred) = harness.app.motion_ui.blurred.clone().unwrap();
    assert!(blurred.in_picture.contains(&badge));
    super::layer_columns::toggle_composition_blur(&mut harness.app);
    harness.frame(vec![]);
    assert!(harness.app.motion_ui.blurred.clone().unwrap().2.is_empty());
}

#[test]
fn alt_click_on_solo_leaves_that_layer_alone_and_a_second_alt_click_clears_it() {
    let mut harness = ready("alt-solo");
    let (badge, title) = (harness.id("badge"), harness.id("title"));
    let (badge_y, left) = row_y(&harness, badge);
    let (title_y, _) = row_y(&harness, title);
    click(&mut harness, pos2(left + SOLO_X, badge_y));
    click(&mut harness, pos2(left + SOLO_X, title_y));
    assert_eq!(harness.app.motion_ui.timeline.solo.len(), 2, "a plain click adds to the solo");
    click_with(&mut harness, pos2(left + SOLO_X, badge_y), Modifiers::ALT);
    assert_eq!(harness.app.motion_ui.timeline.solo.iter().copied().collect::<Vec<_>>(), vec![badge]);
    click_with(&mut harness, pos2(left + SOLO_X, badge_y), Modifiers::ALT);
    assert!(harness.app.motion_ui.timeline.solo.is_empty());
}

#[test]
fn shift_equals_and_shift_minus_walk_the_selected_layers_through_the_blend_modes() {
    let mut harness = ready("blend-cycle");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    harness.press(Key::Equals, Modifiers::SHIFT);
    assert_eq!(blend_of(&harness, badge), BlendMode::Multiply);
    harness.press(Key::Equals, Modifiers::SHIFT);
    assert_eq!(blend_of(&harness, badge), BlendMode::Screen);
    harness.press(Key::Minus, Modifiers::SHIFT);
    harness.press(Key::Minus, Modifiers::SHIFT);
    assert_eq!(blend_of(&harness, badge), BlendMode::Normal);
}

#[test]
fn shift_equals_no_longer_zooms_the_time_and_plain_equals_still_does() {
    let mut harness = ready("zoom-keys");
    let before = harness.app.motion_ui.timeline.px_per_ms;
    harness.press(Key::Equals, Modifiers::SHIFT);
    assert_eq!(harness.app.motion_ui.timeline.px_per_ms, before);
    harness.press(Key::Equals, Modifiers::NONE);
    assert!(harness.app.motion_ui.timeline.px_per_ms > before);
}

#[test]
fn enter_renames_the_selected_layer_in_its_row_and_escape_keeps_the_old_name() {
    let mut harness = ready("rename");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    harness.press(Key::Enter, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.timeline.renaming.as_ref().map(|(node, _)| *node), Some(badge));
    harness.frame(vec![]);
    harness.frame(vec![egui::Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    harness.frame(vec![]);
    assert!(harness.app.motion_ui.timeline.renaming.is_none());
    assert_eq!(harness.app.doc.item(badge).unwrap().name, "Badge");

    super::layer_columns::begin_rename(&mut harness.app, badge);
    super::layer_columns::finish_rename(&mut harness.app, badge, "  Hero  ");
    assert_eq!(harness.app.doc.item(badge).unwrap().name, "Hero", "the name is trimmed and set in Design");
    super::layer_columns::finish_rename(&mut harness.app, badge, "   ");
    assert_eq!(harness.app.doc.item(badge).unwrap().name, "Hero", "an empty name changes nothing");
}

#[test]
fn ctrl_alt_shift_v_hides_the_selected_layers_and_a_second_press_shows_them() {
    let mut harness = ready("selected-eyes");
    let (badge, button) = (harness.id("badge"), harness.id("button"));
    harness.app.sel.items = vec![badge, button];
    let modifiers = Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT;
    harness.press(Key::V, modifiers);
    assert!(harness.app.doc.item(badge).unwrap().is_hidden && harness.app.doc.item(button).unwrap().is_hidden);
    harness.press(Key::V, modifiers);
    assert!(!harness.app.doc.item(badge).unwrap().is_hidden && !harness.app.doc.item(button).unwrap().is_hidden);
}

#[test]
fn f4_walks_the_list_through_switches_modes_and_both_and_the_columns_close_ranks() {
    let mut harness = ready("f4");
    let all = harness.app.motion_ui.timeline.columns.layout();
    harness.press(Key::F4, Modifiers::NONE);
    let switches = harness.app.motion_ui.timeline.columns.layout();
    assert_eq!(switches.x(Column::Mode), None);
    assert!(switches.x(Column::MotionBlur).is_some());
    assert!(switches.width < all.width, "the time area gets the room");
    harness.press(Key::F4, Modifiers::NONE);
    let modes = harness.app.motion_ui.timeline.columns.layout();
    assert!(modes.x(Column::Matte).is_some() && modes.x(Column::MotionBlur).is_none());
    harness.press(Key::F4, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.timeline.columns.layout(), all);
}

#[test]
fn a_hidden_switch_column_takes_no_clicks() {
    let mut harness = ready("hidden-column");
    let badge = harness.id("badge");
    let x = harness.app.motion_ui.timeline.columns.layout().center(Column::MotionBlur).unwrap();
    harness.press(Key::F4, Modifiers::NONE);
    harness.press(Key::F4, Modifiers::NONE);
    let (y, left) = row_y(&harness, badge);
    click(&mut harness, pos2(left + x, y));
    assert!(harness.composition().layer(badge).is_none_or(|layer| !layer.has_motion_blur));
}
