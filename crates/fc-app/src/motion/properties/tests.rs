//! The properties panel at the pen's width: whatever it shows, nothing is wider than its column and the panel stays
//! 240 points (a row too wide used to widen it into the viewer, which then painted over its left side).

use super::{DiamondState, Row, ROWS, line_state, output_open_id, seconds_label};
use crate::motion::edit;
use crate::motion::tests::Harness;
use eframe::egui;
use fc_core::motion::apply::CompositionUpdate;
use fc_core::motion::composition::Property;
use fc_core::motion::output::{FitMode, FixedSize};
use fc_core::ItemKind;
use serde_json::json;

const SCREEN_WIDTH: f32 = 1440.0;
const PANEL_WIDTH: f32 = 240.0;

fn overflow_id() -> egui::Id {
    egui::Id::unique("motion-props-overflow")
}

/// Called by `inset_column_at` while testing: how far a section's content goes past its column (points).
pub(super) fn note_overflow(ctx: &egui::Context, section: &str, over: f32) {
    ctx.data_mut(|data| data.get_temp_mut_or_default::<Vec<(String, f32)>>(overflow_id()).push((section.to_owned(), over)));
}

/// Runs a few frames and returns the sections that went past their column.
fn overflows(harness: &mut Harness) -> Vec<(String, f32)> {
    for _ in 0..3 {
        harness.ctx.data_mut(|data| data.remove::<Vec<(String, f32)>>(overflow_id()));
        harness.frame(vec![]);
    }
    let notes: Vec<(String, f32)> = harness.ctx.data(|data| data.get_temp(overflow_id())).unwrap_or_default();
    notes.into_iter().filter(|(_, over)| *over > 0.5).collect()
}

fn viewer_right(harness: &Harness) -> f32 {
    harness.app.motion_ui.viewer.rect.0.right()
}

/// Settings that make the panel's rows as wide as they get: a fixed size, a custom frame rate, a background, a speed
/// that is none of the choices.
fn stress_settings(harness: &mut Harness) {
    let fixed = FixedSize { width: 1080, height: 1350, mode: FitMode::Crop };
    let update = CompositionUpdate {
        fixed_size: Some(Some(fixed)),
        fps: Some(37.0),
        speed: Some(3.3),
        background: Some(Some(fc_core::design_tree::spec::ColorValue::Text("#336699".into()))),
        ..Default::default()
    };
    edit::update_composition(&mut harness.app, update);
}

fn open_output(harness: &mut Harness, has_selection: bool) {
    harness.ctx.data_mut(|data| data.insert_temp(output_open_id(), (has_selection, true)));
}

#[test]
fn the_composition_panel_fits_its_column_and_keeps_its_width() {
    let mut harness = Harness::new("props-composition");
    stress_settings(&mut harness);
    let over = overflows(&mut harness);
    assert!(over.is_empty(), "sections wider than the column: {over:?}");
    assert_eq!(viewer_right(&harness), SCREEN_WIDTH - PANEL_WIDTH, "the panel is 240 wide");
}

#[test]
fn a_selected_layers_panel_fits_its_column_with_every_section_open() {
    let children = json!([
        { "type": "rect", "key": "badge", "name": "Badge", "x": 20, "y": 20, "width": 60, "height": 40, "fill": "#2563EB" },
        { "type": "text", "key": "title", "name": "A title long enough to be cut off in the panel", "x": 20, "y": 100,
          "text": "Lasagna with a very long first line of text", "font_size": 24 }
    ]);
    let mut harness = Harness::with_children("props-layer", children);
    stress_settings(&mut harness);
    for key in ["badge", "title"] {
        harness.app.sel.items = vec![harness.id(key)];
        open_output(&mut harness, true);
        let over = overflows(&mut harness);
        assert!(over.is_empty(), "{key}: sections wider than the column: {over:?}");
        assert_eq!(viewer_right(&harness), SCREEN_WIDTH - PANEL_WIDTH, "{key}: the panel is 240 wide");
    }
}

#[test]
fn several_layers_and_a_key_selection_fit_the_column() {
    let mut harness = Harness::new("props-several");
    let (badge, title) = (harness.id("badge"), harness.id("title"));
    harness.app.sel.items = vec![badge, title];
    let over = overflows(&mut harness);
    assert!(over.is_empty(), "several layers: {over:?}");
    harness.app.sel.items = vec![badge];
    edit::toggle_key(&mut harness.app, badge, Property::X);
    harness.app.motion_ui.timeline.selected_keys =
        vec![edit::KeyRef { node: badge, property: Property::X, time_ms: 0.0 }];
    let over = overflows(&mut harness);
    assert!(over.is_empty(), "a selected key: {over:?}");
    assert_eq!(viewer_right(&harness), SCREEN_WIDTH - PANEL_WIDTH);
}

#[test]
fn hiding_the_panel_gives_its_width_to_the_viewer() {
    let mut harness = Harness::new("props-hide");
    harness.frame(vec![]);
    assert_eq!(viewer_right(&harness), SCREEN_WIDTH - PANEL_WIDTH);
    harness.app.show_inspector = false;
    harness.frame(vec![]);
    harness.frame(vec![]);
    assert_eq!(viewer_right(&harness), SCREEN_WIDTH, "the viewer takes the whole width");
    crate::motion::enter(&mut harness.app);
    harness.frame(vec![]);
    assert!(harness.app.show_inspector, "opening Motion shows the panel");
}

#[test]
fn a_pair_line_has_one_diamond_for_both_properties() {
    let mut harness = Harness::new("props-pair");
    let badge = harness.id("badge");
    assert!(matches!(harness.app.doc.item(badge).map(|item| &item.kind), Some(ItemKind::Rect { .. })));
    let pair: [&Row; 2] = [&ROWS[0], &ROWS[1]];
    let composition = harness.composition().clone();
    assert_eq!(line_state(&composition, badge, &pair, 0.0), DiamondState::NotAnimated);
    edit::toggle_key(&mut harness.app, badge, Property::X);
    let composition = harness.composition().clone();
    assert_eq!(line_state(&composition, badge, &pair, 0.0), DiamondState::Animated, "only X has a key");
    edit::toggle_key(&mut harness.app, badge, Property::Y);
    let composition = harness.composition().clone();
    assert_eq!(line_state(&composition, badge, &pair, 0.0), DiamondState::KeyHere, "X and Y have one");
    assert_eq!(line_state(&composition, badge, &pair, 500.0), DiamondState::Animated, "elsewhere they are animated");
}

#[test]
fn the_summary_says_the_length_in_seconds() {
    assert_eq!(seconds_label(2_000.0), "2 s");
    assert_eq!(seconds_label(3_400.0), "3.4 s");
    assert_eq!(seconds_label(500.0), "0.5 s");
}
