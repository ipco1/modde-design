//! A layer's bar, keys and markers never draw outside the composition's 0..duration, whatever its in point is
//! (QA 0.1.5b, H1: a bar showed a darker piece to the left of 0 s).

use super::tests::Harness;
use super::timeline::{self, rows};
use eframe::egui::{Rect, pos2};
use serde_json::json;

/// A time area wide enough for the whole composition, with time 0 at its lead-in and 0.3 points per millisecond.
fn timeline_with_area() -> (timeline::TimelineState, Rect) {
    let area = Rect::from_min_max(pos2(640.0, 100.0), pos2(1_600.0, 400.0));
    let mut state = timeline::TimelineState::default();
    state.area = crate::motion::LastRect(area);
    state.px_per_ms = 0.3;
    (state, area)
}

#[test]
fn the_composition_clip_ends_at_time_zero_and_at_the_duration() {
    let (state, area) = timeline_with_area();
    let clip = state.composition_clip(area, 2_000.0, 0.0);
    assert_eq!(clip.left(), state.x_of(0.0));
    assert_eq!(clip.right(), state.x_of(2_000.0));
    assert_eq!((clip.top(), clip.bottom()), (area.top(), area.bottom()));
    let with_margin = state.composition_clip(area, 2_000.0, 6.0);
    assert_eq!(with_margin.left(), state.x_of(0.0) - 6.0, "a key at 0 s stays whole");
}

#[test]
fn a_view_scrolled_before_zero_keeps_the_clip_inside_the_time_area() {
    let (mut state, area) = timeline_with_area();
    state.scroll_ms = -500.0;
    let clip = state.composition_clip(area, 2_000.0, 0.0);
    assert!(clip.left() > area.left(), "0 s is {} points in", clip.left() - area.left());
    state.scroll_ms = 5_000.0;
    let clip = state.composition_clip(area, 2_000.0, 0.0);
    assert!(clip.width() <= 0.0, "the whole composition is scrolled out of view: {clip:?}");
}

#[test]
fn a_bar_starting_before_zero_is_cut_at_the_rulers_start() {
    let (state, area) = timeline_with_area();
    let clip = state.composition_clip(area, 2_000.0, 0.0);
    let bar = rows::bar_rect(&state, area, -100.0, 1_900.0);
    assert!(bar.left() < state.x_of(0.0), "the bar itself reaches before 0 s: {bar:?}");
    let shown = bar.intersect(clip);
    assert_eq!(shown.left(), state.x_of(0.0));
    assert_eq!(shown.right(), state.x_of(1_900.0));
    let past_end = rows::bar_rect(&state, area, 1_000.0, 2_600.0).intersect(clip);
    assert_eq!(past_end.right(), state.x_of(2_000.0), "a bar past the last frame is cut there too");
}

#[test]
fn a_layer_pushed_before_zero_keeps_its_in_point_and_its_bar_is_cut_when_drawn() {
    let mut harness = Harness::new("clip-bar");
    let badge = harness.id("badge");
    let apply = json!([{ "op": "layer_timing_update", "nodes": [badge], "in_ms": -100, "out_ms": 1900 }]);
    let apply = serde_json::from_value(json!({ "board": harness.space, "ops": apply })).unwrap();
    harness.app.dispatch(fc_core::Command::Motion(fc_core::motion::MotionCommand::Apply(apply))).unwrap();
    harness.frame(vec![]);
    let composition = harness.composition().clone();
    let (start_ms, end_ms) = rows::bar_span(composition.layer(badge), composition.duration_ms);
    assert_eq!((start_ms, end_ms), (-100.0, 1_900.0));
    let state = &harness.app.motion_ui.timeline;
    let time = state.area.0;
    let shown = rows::bar_rect(state, time, start_ms, end_ms).intersect(state.composition_clip(time, composition.duration_ms, 0.0));
    assert_eq!(shown.left(), state.x_of(0.0));
}
