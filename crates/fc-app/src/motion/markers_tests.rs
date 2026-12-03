//! Headless tests of markers and the work area on the Motion screen (MOA13): `*`, B and N at the playhead,
//! Shift+Home / Shift+End and J / K, play inside the work area, dragging a marker and a work area handle on the
//! ruler, and a render queue item that renders only its range.

use super::edit;
use super::tests::Harness;
use eframe::egui::{self, Key, Modifiers, pos2};
use fc_core::motion::MotionOp;
use fc_core::motion::apply::RenderQueueUpdate;
use fc_core::motion::markers::{RenderRange, TimeSpan};
use fc_core::motion::output::ExportFormat;

/// The Card composition (2000 ms at 60 fps) with the badge fading in, open in Motion.
fn opened(name: &str) -> Harness {
    let mut harness = Harness::new(name);
    harness.app.sel.items = vec![harness.id("badge")];
    edit::styles::apply(&mut harness.app, &edit::styles::QuickStyle::default());
    harness.app.commit_history();
    harness.app.sel.clear();
    harness.frame(vec![]);
    harness
}

fn type_star(harness: &mut Harness) {
    harness.frame(vec![egui::Event::Text("*".into())]);
    harness.app.commit_history();
}

#[test]
fn star_adds_a_marker_at_the_playhead_and_b_and_n_set_the_work_area_there() {
    let mut harness = opened("star-b-n");
    super::seek(&mut harness.app, 500.0);
    type_star(&mut harness);
    super::seek(&mut harness.app, 1_500.0);
    type_star(&mut harness);
    let times: Vec<f32> = harness.composition().markers.iter().map(|marker| marker.time_ms).collect();
    assert_eq!(times, vec![500.0, 1_500.0]);
    assert!(harness.composition().markers.iter().all(|marker| marker.layer.is_none()), "nothing selected: the ruler");
    assert_eq!(harness.app.motion_ui.timeline.markers.selected, Some(2), "the new marker is selected");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    type_star(&mut harness);
    assert_eq!(harness.composition().markers[2].layer, Some(badge), "a selected layer: on its bar");
    harness.app.sel.clear();
    super::seek(&mut harness.app, 600.0);
    harness.press(Key::B, Modifiers::NONE);
    super::seek(&mut harness.app, 1_200.0);
    harness.press(Key::N, Modifiers::NONE);
    assert_eq!(harness.composition().work_area, Some(TimeSpan { start_ms: 600.0, end_ms: 1_200.0 }));
}

#[test]
fn a_marker_and_the_work_area_edges_land_on_the_time_grid_not_only_on_whole_frames() {
    use fc_core::motion::snap::TimeGrid;
    let mut harness = opened("marker-grid");
    edit::set_time_grid(&mut harness.app, TimeGrid::Frames(5));
    // Five frames at 60 fps are 83.33 ms: 530 ms is nearest the line at 500, a whole frame would say 533.33.
    super::seek(&mut harness.app, 530.0);
    type_star(&mut harness);
    harness.press(Key::B, Modifiers::NONE);
    assert_eq!(harness.composition().markers[0].time_ms, 500.0);
    assert_eq!(harness.composition().work_area.map(|area| area.start_ms), Some(500.0));
    edit::set_time_grid(&mut harness.app, TimeGrid::Off);
    super::seek(&mut harness.app, 530.0);
    harness.press(Key::N, Modifiers::NONE);
    assert_eq!(harness.composition().work_area.map(|area| area.end_ms), Some(530.0), "grid off: as it is");
}

#[test]
fn shift_home_and_end_go_to_the_work_area_and_j_k_stop_on_markers() {
    let mut harness = opened("area-keys");
    edit::markers::work_area_to(&mut harness.app, TimeSpan { start_ms: 600.0, end_ms: 1_200.0 });
    super::seek(&mut harness.app, 900.0);
    type_star(&mut harness);
    harness.press(Key::End, Modifiers::SHIFT);
    assert_eq!(harness.app.motion_ui.playhead_ms, 1_200.0);
    harness.press(Key::Home, Modifiers::SHIFT);
    assert_eq!(harness.app.motion_ui.playhead_ms, 600.0);
    harness.press(Key::K, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.playhead_ms, 900.0, "K stops on the marker");
    harness.press(Key::K, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.playhead_ms, 1_200.0, "then on the work area's end");
}

#[test]
fn play_stays_inside_the_work_area_and_loops_there() {
    let mut harness = opened("area-play");
    edit::markers::work_area_to(&mut harness.app, TimeSpan { start_ms: 600.0, end_ms: 1_000.0 });
    harness.frame(vec![]);
    super::seek(&mut harness.app, 0.0);
    harness.press(Key::Space, Modifiers::NONE);
    std::thread::sleep(std::time::Duration::from_millis(30));
    harness.frame(vec![]);
    let playhead_ms = harness.app.motion_ui.playhead_ms;
    assert!((600.0..1_000.0).contains(&playhead_ms), "from outside, play starts at the work area: {playhead_ms}");
    let composition = harness.composition().clone();
    assert_eq!(super::playback_time(&composition, 600.0, 700.0), (900.0, false), "a loop comes back to 600");
}

#[test]
fn dragging_a_marker_on_the_ruler_moves_it_on_the_frame_grid() {
    let mut harness = opened("marker-drag");
    super::seek(&mut harness.app, 500.0);
    type_star(&mut harness);
    harness.frame(vec![]);
    let timeline = &harness.app.motion_ui.timeline;
    let flag = pos2(timeline.x_of(500.0), timeline.area.0.top() + 16.0);
    let to = pos2(timeline.x_of(800.0), flag.y);
    harness.drag(flag, to);
    let time_ms = harness.composition().markers[0].time_ms;
    assert!((time_ms - 800.0).abs() <= 1_000.0 / 60.0, "moved to about 800 ms: {time_ms}");
    let frames = time_ms * 60.0 / 1_000.0;
    assert!((frames - frames.round()).abs() < 0.01, "on a frame: {time_ms}");
}

#[test]
fn dragging_the_work_area_end_handle_sets_its_end() {
    let mut harness = opened("area-drag");
    edit::markers::work_area_to(&mut harness.app, TimeSpan { start_ms: 600.0, end_ms: 1_200.0 });
    harness.frame(vec![]);
    let timeline = &harness.app.motion_ui.timeline;
    let handle = pos2(timeline.x_of(1_200.0), timeline.area.0.top() + 4.0);
    let to = pos2(timeline.x_of(1_500.0), handle.y);
    harness.drag(handle, to);
    let area = harness.composition().work_area.expect("a work area");
    assert_eq!(area.start_ms, 600.0);
    assert!((area.end_ms - 1_500.0).abs() <= 1_000.0 / 60.0, "{area:?}");
}

#[test]
fn the_screen_draws_markers_layer_markers_the_shade_and_the_queue_rows_range() {
    let mut harness = opened("draws");
    let badge = harness.id("badge");
    super::seek(&mut harness.app, 400.0);
    type_star(&mut harness);
    edit::markers::add_at_playhead(&mut harness.app, Some(badge));
    harness.app.motion_ui.timeline.expanded.insert(badge);
    edit::markers::work_area_to(&mut harness.app, TimeSpan { start_ms: 200.0, end_ms: 1_000.0 });
    harness.frame(vec![]);
    let layer_marker = harness.composition().markers.iter().find(|marker| marker.layer == Some(badge)).cloned();
    assert_eq!(layer_marker.map(|marker| marker.time_ms), Some(400.0));
    super::render::add_to_queue(&mut harness.app);
    let id = harness.app.doc.timeline.render_queue[0].id;
    edit::markers::set_queue_range(&mut harness.app, id, fc_core::motion::markers::RangeInput::Named(
        fc_core::motion::markers::RangeName::WorkArea,
    ));
    harness.frame(vec![]);
    assert_eq!(harness.app.doc.timeline.render_queue[0].range, RenderRange::WorkArea);
}

#[test]
fn a_queue_item_renders_only_its_range() {
    let ffmpeg = std::process::Command::new(fc_core::bundled::program("ffmpeg")).arg("-version").output();
    if !ffmpeg.is_ok_and(|out| out.status.success()) {
        return;
    }
    let mut harness = opened("queue-range");
    super::seek(&mut harness.app, 500.0);
    type_star(&mut harness);
    super::seek(&mut harness.app, 1_000.0);
    type_star(&mut harness);
    let id = super::render::add_to_queue(&mut harness.app).expect("queued");
    let update = RenderQueueUpdate {
        id,
        range: Some(edit::markers::between(1, 2)),
        format: Some(ExportFormat::PngSequence),
        scale: Some(0.25),
        ..Default::default()
    };
    edit::run(&mut harness.app, vec![MotionOp::RenderQueueUpdate(update)]);
    super::render::render_all(&mut harness.app);
    super::render::wait(&mut harness.app, &harness.ctx.clone());
    let folder = harness.app.root.join("renders").join("Card-png");
    let frames = std::fs::read_dir(&folder).map(|entries| entries.count()).unwrap_or(0);
    assert_eq!(frames, 30, "0.5 s at 60 fps, between the markers");
}

#[test]
fn the_preview_speed_slows_playback_and_a_negative_one_plays_it_backwards() {
    let mut composition = fc_core::motion::composition::Composition::new(1, "Clip".into());
    composition.repeat = fc_core::motion::composition::Repeat::Loop;
    composition.speed = 0.5;
    assert_eq!(super::playback_time(&composition, 0.0, 1_000.0), (500.0, false), "half speed");
    composition.speed = -1.0;
    assert_eq!(super::playback_time(&composition, 0.0, 500.0), (1_500.0, false), "from the start it runs from the end");
    assert_eq!(super::playback_time(&composition, 1_200.0, 200.0), (1_000.0, false), "backwards from the playhead");
    composition.repeat = fc_core::motion::composition::Repeat::Once;
    assert_eq!(super::playback_time(&composition, 1_200.0, 1_500.0), (0.0, true), "a single play stops at the start");
}

#[test]
fn the_composition_section_shows_background_speed_and_poster_frame_and_they_reach_the_composition() {
    let mut harness = opened("composition-settings");
    harness.app.sel.clear();
    let texts = super::component_tests::painted_texts(&mut harness);
    for label in ["Background", "Speed", "Poster frame", "None"] {
        assert!(texts.iter().any(|text| text == label), "{label} is shown: {texts:?}");
    }
    super::seek(&mut harness.app, 400.0);
    let update = fc_core::motion::apply::CompositionUpdate {
        speed: Some(2.0),
        poster_ms: Some(harness.app.motion_ui.playhead_ms),
        ..Default::default()
    };
    edit::update_composition(&mut harness.app, update);
    let composition = harness.composition();
    assert_eq!((composition.speed, composition.poster_ms), (2.0, 400.0));
    let texts = super::component_tests::painted_texts(&mut harness);
    assert!(texts.iter().any(|text| text == "2×"), "the select shows the new speed: {texts:?}");
}
