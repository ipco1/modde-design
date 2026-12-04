//! The properties panel at the pen's width: whatever it shows, nothing is wider than its column and the panel stays
//! 240 points (a row too wide used to widen it into the viewer, which then painted over its left side).

use super::transform_rows::{self, ANCHOR_ROWS, Link, SCALE_ROWS, SIZE_ROWS};
use super::{DiamondState, Row, ROWS, line_state, output_open_id, seconds_label};
use crate::motion::edit;
use crate::motion::tests::Harness;
use eframe::egui;
use fc_core::motion::apply::CompositionUpdate;
use fc_core::motion::composition::{DimensionPair, KeyValue, Property};
use fc_core::motion::output::{FitMode, FixedSize};
use fc_core::ItemKind;
use serde_json::json;

const SCREEN_WIDTH: f32 = 1440.0;
const PANEL_WIDTH: f32 = 240.0;

/// Runs a few frames and returns the sections that went past their column.
fn overflows(harness: &mut Harness) -> Vec<(String, f32)> {
    for _ in 0..3 {
        crate::widgets::panel::overflow::clear(&harness.ctx);
        harness.frame(vec![]);
    }
    crate::widgets::panel::overflow::found(&harness.ctx)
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

/// What `show` reports while testing: the panel's bottom edge, the scroll area's visible rect, how far it is
/// scrolled and how tall its content is.
#[derive(Clone, Copy, Debug)]
pub(super) struct ScrollNote {
    panel_bottom: f32,
    visible: egui::Rect,
    offset_y: f32,
    content_height: f32,
}

pub(super) fn note_scroll(ctx: &egui::Context, panel_bottom: f32, scrolled: &egui::scroll_area::ScrollAreaOutput<()>) {
    let note = ScrollNote {
        panel_bottom,
        visible: scrolled.inner_rect,
        offset_y: scrolled.state.clamped_offset().y,
        content_height: scrolled.content_size.y,
    };
    ctx.data_mut(|data| data.insert_temp(scroll_note_id(), note));
}

type SectionNote = (String, egui::Rect, egui::Rect);

/// One frame of the whole Motion screen at `screen_height`, with `events`; returns what `show` and
/// `inset_column_at` noted that frame.
fn frame_at(harness: &mut Harness, screen_height: f32, frame: u32, events: Vec<egui::Event>) -> (Option<ScrollNote>, Vec<SectionNote>) {
    crate::widgets::panel::overflow::clear(&harness.ctx);
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(SCREEN_WIDTH, screen_height))),
        time: Some(10.0 + f64::from(frame) / 60.0),
        events,
        ..Default::default()
    };
    let app = &mut harness.app;
    let mut output = harness.ctx.run_ui(input, |ui| {
        crate::motion::shell(app, ui);
    });
    output.textures_delta.clear();
    let note = harness.ctx.data(|data| data.get_temp(scroll_note_id()));
    (note, crate::widgets::panel::overflow::clips(&harness.ctx))
}

/// Scrolled to the bottom, the last section is whole and has its padding under it: the panel's scroll area used to
/// clip each section to a rect that shrank with the scroll offset, so the bottom was cut off mid-row.
#[test]
fn scrolled_to_the_bottom_the_last_section_is_whole() {
    for (screen_height, is_maximized) in [(900.0, false), (600.0, false), (1200.0, false), (900.0, true)] {
        let mut harness = Harness::new("props-scroll");
        harness.app.sel.items = vec![harness.id("badge")];
        harness.app.motion_ui.timeline.is_maximized = is_maximized;
        open_output(&mut harness, true);
        let mut frame = 0;
        let mut run = |harness: &mut Harness, events: Vec<egui::Event>| {
            frame += 1;
            frame_at(harness, screen_height, frame, events)
        };
        for _ in 0..4 {
            run(&mut harness, vec![]);
        }
        run(&mut harness, vec![egui::Event::PointerMoved(egui::pos2(1300.0, 150.0))]);
        let wheel = || egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -4000.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        };
        for _ in 0..3 {
            run(&mut harness, vec![wheel()]);
        }
        let (note, sections) = run(&mut harness, vec![]);
        let note = note.expect("the panel's scroll area ran");
        let case = format!("screen {screen_height}, maximized {is_maximized}: {note:?}");
        assert!(note.content_height > note.visible.height(), "the panel has to scroll for this test: {case}");
        assert!(note.offset_y > 0.0, "scrolled: {case}");
        assert!(note.visible.bottom() <= note.panel_bottom + 0.5, "{case}");
        let shown: Vec<&SectionNote> = sections.iter().filter(|(_, content, _)| content.height() > 0.0).collect();
        for (name, content, clip) in &shown {
            assert!(content.bottom() <= clip.bottom() + 0.5, "section {name} is cut off at {}: {case}", clip.bottom());
        }
        let last = shown.last().expect("sections are drawn");
        assert!(
            last.1.bottom() + super::SECTION_PADDING_BOTTOM <= note.visible.bottom() + 0.5,
            "the last section {} ends at {}, past the panel's bottom: {case}",
            last.0,
            last.1.bottom()
        );
    }
}

fn scroll_note_id() -> egui::Id {
    egui::Id::unique("motion-props-scroll")
}

fn number_at(harness: &Harness, node: fc_core::Id, property: Property) -> f32 {
    match edit::current_value(&harness.app, harness.composition(), node, property, 0.0) {
        KeyValue::Number(number) => number,
        KeyValue::Color(_) => panic!("{property:?} is a number"),
    }
}

fn link_of(harness: &Harness, node: fc_core::Id, pair: DimensionPair) -> Link {
    Link::of(harness.composition(), node, pair)
}

#[test]
fn only_position_and_scale_have_a_link_button() {
    let position: [&Row; 2] = [&ROWS[0], &ROWS[1]];
    let scale: [&Row; 2] = [&SCALE_ROWS[0], &SCALE_ROWS[1]];
    let anchor: [&Row; 2] = [&ANCHOR_ROWS[0], &ANCHOR_ROWS[1]];
    let size: [&Row; 2] = [&SIZE_ROWS[0], &SIZE_ROWS[1]];
    assert_eq!(transform_rows::linkable_pair(&position), Some(DimensionPair::Position));
    assert_eq!(transform_rows::linkable_pair(&scale), Some(DimensionPair::Scale));
    assert_eq!(transform_rows::linkable_pair(&anchor), None, "the anchor point never separates");
    assert_eq!(transform_rows::linkable_pair(&size), None);
    assert_eq!(transform_rows::linkable_pair(&[&ROWS[2]]), None, "a single field has nothing to link");
    assert_eq!(transform_rows::linkable_pair(&[&ROWS[0], &SCALE_ROWS[1]]), None, "two halves of different pairs");
}

#[test]
fn the_scale_line_writes_the_axes_and_the_proportional_scale_has_no_row() {
    assert_eq!([SCALE_ROWS[0].property, SCALE_ROWS[1].property], [Property::ScaleX, Property::ScaleY]);
    assert!(ROWS.iter().all(|row| row.property != Property::Scale), "no proportional Scale row in the panel");
}

#[test]
fn the_link_button_is_the_timelines_separate_dimensions_flag() {
    let mut harness = Harness::new("props-link");
    let badge = harness.id("badge");
    let link = link_of(&harness, badge, DimensionPair::Scale);
    assert!(link.is_linked, "a layer opens unified, so linked");
    transform_rows::toggle_link(&mut harness.app, badge, link);
    assert!(harness.composition().layer(badge).unwrap().is_separated(DimensionPair::Scale), "unlinked is separated");
    assert!(!link_of(&harness, badge, DimensionPair::Scale).is_linked);
    assert!(link_of(&harness, badge, DimensionPair::Position).is_linked, "the other pairs stay as they were");
    let unlinked = link_of(&harness, badge, DimensionPair::Scale);
    transform_rows::toggle_link(&mut harness.app, badge, unlinked);
    assert!(harness.composition().layer(badge).unwrap().separated.is_empty(), "linking joins the rows again");
}

fn typed(value: f32) -> edit::Change {
    edit::Change { key: KeyValue::Number(value), design_step: None }
}

#[test]
fn a_linked_scale_edit_moves_both_axes_by_the_same_factor() {
    let mut harness = Harness::new("props-scale-linked");
    let badge = harness.id("badge");
    edit::set_value(&mut harness.app, badge, Property::ScaleY, typed(0.5));
    harness.app.commit_history();
    let link = Some(link_of(&harness, badge, DimensionPair::Scale));
    transform_rows::write_change(&mut harness.app, badge, Property::ScaleX, typed(2.0), link);
    assert_eq!(number_at(&harness, badge, Property::ScaleX), 2.0);
    assert_eq!(number_at(&harness, badge, Property::ScaleY), 1.0, "0.5 doubled, so the ratio holds");
    harness.app.commit_history();
    harness.app.undo();
    assert_eq!(number_at(&harness, badge, Property::ScaleX), 1.0);
    assert_eq!(number_at(&harness, badge, Property::ScaleY), 0.5);
}

#[test]
fn an_unlinked_scale_edit_changes_its_own_axis_only() {
    let mut harness = Harness::new("props-scale-unlinked");
    let badge = harness.id("badge");
    let link = link_of(&harness, badge, DimensionPair::Scale);
    transform_rows::toggle_link(&mut harness.app, badge, link);
    let link = Some(link_of(&harness, badge, DimensionPair::Scale));
    transform_rows::write_change(&mut harness.app, badge, Property::ScaleX, typed(2.0), link);
    assert_eq!(number_at(&harness, badge, Property::ScaleX), 2.0);
    assert_eq!(number_at(&harness, badge, Property::ScaleY), 1.0, "Y stays");
}

#[test]
fn a_linked_scale_from_zero_gives_both_axes_the_typed_value_and_stays_within_the_limit() {
    let mut harness = Harness::new("props-scale-zero");
    let badge = harness.id("badge");
    edit::set_value(&mut harness.app, badge, Property::ScaleX, typed(0.0));
    let link = Some(link_of(&harness, badge, DimensionPair::Scale));
    transform_rows::write_change(&mut harness.app, badge, Property::ScaleX, typed(1.5), link);
    assert_eq!(number_at(&harness, badge, Property::ScaleY), 1.5, "no ratio to keep from 0");
    edit::set_value(&mut harness.app, badge, Property::ScaleY, typed(80.0));
    let link = Some(link_of(&harness, badge, DimensionPair::Scale));
    transform_rows::write_change(&mut harness.app, badge, Property::ScaleX, typed(3.0), link);
    assert_eq!(number_at(&harness, badge, Property::ScaleY), fc_core::motion::composition::MAX_SCALE);
}

#[test]
fn a_linked_position_edit_keeps_one_key_at_an_instant_for_both_axes() {
    let mut harness = Harness::new("props-position-linked");
    let badge = harness.id("badge");
    edit::toggle_key(&mut harness.app, badge, Property::X);
    let link = Some(link_of(&harness, badge, DimensionPair::Position));
    transform_rows::write_change(&mut harness.app, badge, Property::X, typed(30.0), link);
    assert!(edit::has_key_at(harness.composition(), badge, Property::Y, 0.0), "Y got its key beside X's");
    assert_eq!(number_at(&harness, badge, Property::X), 30.0);
}
