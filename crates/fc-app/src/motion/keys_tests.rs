//! Motion's panel focus (MO27.1.3), the time code's typed time (MO5.3), `playhead_set` and the Motion fields of
//! `view_set` (MO26), run on the whole Motion screen with synthetic input. Shortcut preferences are not changed here:
//! the rules for rebinding are tested on values in `shortcuts.rs` and `shortcuts/user_set_tests.rs`.

use super::focus::MotionPanel;
use super::tests::Harness;
use eframe::egui::{self, Key, Modifiers, PointerButton, Pos2, pos2};
use fc_core::remote::{MotionFocus, PlayheadSet, ViewSet};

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
}

/// A point inside the viewer, away from the card the frame draws (which a click would select).
fn in_viewer(harness: &Harness) -> Pos2 {
    let rect = harness.app.motion_ui.viewer.rect.0;
    pos2(rect.right() - 20.0, rect.center().y)
}

/// A point inside the timeline's panel, on its tab strip's empty right side.
fn in_timeline(harness: &Harness) -> Pos2 {
    let area = harness.app.motion_ui.timeline.area.0;
    pos2(area.center().x, area.bottom() - 4.0)
}

/// A point inside the browser, below its frames.
fn in_browser() -> Pos2 {
    pos2(40.0, 560.0)
}

fn focused(harness: &Harness) -> Option<MotionPanel> {
    harness.app.motion_ui.focus.focused()
}

fn type_text(harness: &mut Harness, text: &str) {
    harness.frame(vec![egui::Event::Text(text.to_owned())]);
}

#[test]
fn a_click_in_a_panel_gives_it_the_keyboard_focus() {
    let mut harness = Harness::new("focus-click");
    assert_eq!(focused(&harness), None, "nothing is focused before the first click");
    let at = in_viewer(&harness);
    click(&mut harness, at);
    assert_eq!(focused(&harness), Some(MotionPanel::Viewer));
    let at = in_timeline(&harness);
    click(&mut harness, at);
    assert_eq!(focused(&harness), Some(MotionPanel::Timeline));
    click(&mut harness, in_browser());
    assert_eq!(focused(&harness), Some(MotionPanel::Browser));
    harness.app.motion_ui.bottom_tab = super::BottomTab::RenderQueue;
    harness.frame(vec![]);
    let at = in_timeline(&harness);
    click(&mut harness, at);
    assert_eq!(focused(&harness), Some(MotionPanel::Queue), "the queue is the bottom panel's other tab");
}

#[test]
fn a_timeline_shortcut_waits_for_the_timeline_and_a_viewer_one_for_the_viewer() {
    let mut harness = Harness::new("focus-keys");
    let at = in_viewer(&harness);
    click(&mut harness, at);
    let before = harness.app.motion_ui.timeline.px_per_ms;
    harness.press(Key::Equals, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.timeline.px_per_ms, before, "`=` zooms the time only in the timeline");
    let zoom = harness.app.motion_ui.viewer.cam.zoom;
    harness.press(Key::Period, Modifiers::NONE);
    assert!(harness.app.motion_ui.viewer.cam.zoom > zoom, "`.` zooms the viewer, which has the focus");

    let at = in_timeline(&harness);
    click(&mut harness, at);
    let zoom = harness.app.motion_ui.viewer.cam.zoom;
    harness.press(Key::Period, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.viewer.cam.zoom, zoom, "`.` does nothing while the timeline has the focus");
    harness.press(Key::Equals, Modifiers::NONE);
    assert!(harness.app.motion_ui.timeline.px_per_ms > before, "`=` zooms the time now");
}

#[test]
fn mode_level_keys_work_whatever_panel_has_the_focus() {
    let mut harness = Harness::new("focus-mode-keys");
    click(&mut harness, in_browser());
    assert_eq!(focused(&harness), Some(MotionPanel::Browser));
    harness.press(Key::PageDown, Modifiers::NONE);
    assert!(harness.app.motion_ui.playhead_ms > 0.0, "stepping a frame is Motion's, not a panel's");
    harness.press(Key::Space, Modifiers::NONE);
    assert!(harness.app.motion_ui.playback.is_some());
}

#[test]
fn property_keys_work_from_the_viewer_and_not_from_the_browser() {
    let mut harness = Harness::new("focus-properties");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    let at = in_viewer(&harness);
    click(&mut harness, at);
    harness.app.sel.set(badge);
    harness.press(Key::R, Modifiers::NONE);
    assert!(harness.app.motion_ui.timeline.revealed.contains_key(&badge), "R reveals rotation from the viewer");
    harness.app.motion_ui.timeline.revealed.clear();
    click(&mut harness, in_browser());
    harness.app.sel.set(badge);
    harness.press(Key::R, Modifiers::NONE);
    assert!(harness.app.motion_ui.timeline.revealed.is_empty(), "the browser has no layers to reveal");
}

#[test]
fn the_backslash_hands_the_focus_between_the_viewer_and_the_timeline() {
    let mut harness = Harness::new("focus-backslash");
    harness.press(Key::Backslash, Modifiers::NONE);
    assert_eq!(focused(&harness), Some(MotionPanel::Timeline));
    harness.press(Key::Backslash, Modifiers::NONE);
    assert_eq!(focused(&harness), Some(MotionPanel::Viewer));
}

#[test]
fn alt_shift_j_opens_the_time_field_and_a_typed_relative_time_moves_the_playhead() {
    let mut harness = Harness::new("time-field");
    harness.press(Key::J, Modifiers::ALT | Modifiers::SHIFT);
    assert!(harness.app.motion_ui.time_entry.is_open(), "the field is open");
    type_text(&mut harness, "+10");
    harness.press(Key::Enter, Modifiers::NONE);
    assert!(!harness.app.motion_ui.time_entry.is_open(), "Enter closes it");
    let ten_frames_ms = 10.0 * 1_000.0 / 60.0;
    assert!((harness.app.motion_ui.playhead_ms - ten_frames_ms).abs() < 0.01, "{}", harness.app.motion_ui.playhead_ms);

    harness.press(Key::J, Modifiers::ALT | Modifiers::SHIFT);
    type_text(&mut harness, "0:00:01:12");
    harness.press(Key::Enter, Modifiers::NONE);
    assert!((harness.app.motion_ui.playhead_ms - 1_200.0).abs() < 0.01, "one second and twelve frames at 60 fps");
}

#[test]
fn a_text_that_is_not_a_time_keeps_the_field_open_with_the_reason_and_escape_closes_it() {
    let mut harness = Harness::new("time-field-bad");
    super::seek(&mut harness.app, 500.0);
    harness.press(Key::J, Modifiers::ALT | Modifiers::SHIFT);
    type_text(&mut harness, "soon");
    harness.press(Key::Enter, Modifiers::NONE);
    assert!(harness.app.motion_ui.time_entry.is_open(), "the field stays open");
    assert!(harness.app.motion_ui.time_entry.error().is_some_and(|error| error.contains("soon")));
    assert_eq!(harness.app.motion_ui.playhead_ms, 500.0, "the playhead stays");
    harness.press(Key::Escape, Modifiers::NONE);
    assert!(!harness.app.motion_ui.time_entry.is_open());
    assert_eq!(harness.app.motion_ui.playhead_ms, 500.0);
}

#[test]
fn clicking_the_time_code_opens_the_same_field() {
    let mut harness = Harness::new("time-field-click");
    // The time code is the first thing in the transport, 12 points in from the viewer's left edge.
    let viewer = harness.app.motion_ui.viewer.rect.0;
    let transport_y = viewer.bottom() + 20.0;
    click(&mut harness, pos2(viewer.left() + 40.0, transport_y));
    assert!(harness.app.motion_ui.time_entry.is_open());
}

#[test]
fn a_typed_time_goes_to_its_instant_clamped_to_the_composition() {
    let mut harness = Harness::new("go-to-entry");
    let duration_ms = harness.composition().duration_ms;
    assert_eq!(super::playhead::go_to_entry(&mut harness.app, "1.5s"), Ok(1_500.0));
    assert_eq!(super::playhead::go_to_entry(&mut harness.app, "-0.5s"), Ok(1_000.0));
    assert_eq!(super::playhead::go_to_entry(&mut harness.app, "+1s"), Ok(2_000.0));
    assert_eq!(super::playhead::go_to_entry(&mut harness.app, "99999s"), Ok(duration_ms), "past the end is the end");
    assert_eq!(super::playhead::go_to_entry(&mut harness.app, "-99999s"), Ok(0.0), "before the start is the start");
    for bad in ["", "later", "1:2:3:4:5", "--1", "1e9", "nan"] {
        assert!(super::playhead::go_to_entry(&mut harness.app, bad).is_err(), "{bad:?} was accepted");
    }
    assert_eq!(harness.app.motion_ui.playhead_ms, 0.0, "a refused text moves nothing");
}

#[test]
fn playhead_set_takes_a_time_or_an_entry_and_answers_where_the_playhead_is() {
    let mut harness = Harness::new("playhead-set");
    let card = harness.id("card");
    let at_time = PlayheadSet { time_ms: Some(1_000.0), ..Default::default() };
    let state = super::playhead::apply(&mut harness.app, &at_time).unwrap();
    assert_eq!((state.composition, state.time_ms, state.frame), (card, 1_000.0, 60));
    assert_eq!(state.duration_ms, harness.composition().duration_ms);

    let moved = PlayheadSet { entry: Some("+0.5s".to_owned()), ..Default::default() };
    assert_eq!(super::playhead::apply(&mut harness.app, &moved).unwrap().time_ms, 1_500.0);
    let both = PlayheadSet { time_ms: Some(200.0), entry: Some("1s".to_owned()), ..Default::default() };
    assert_eq!(super::playhead::apply(&mut harness.app, &both).unwrap().time_ms, 200.0, "time_ms wins");
    let none = PlayheadSet::default();
    assert_eq!(super::playhead::apply(&mut harness.app, &none).unwrap().time_ms, 200.0, "nothing asked: just reads");
    let beyond = PlayheadSet { time_ms: Some(1e9), ..Default::default() };
    let end = harness.composition().duration_ms;
    assert_eq!(super::playhead::apply(&mut harness.app, &beyond).unwrap().time_ms, end);

    let nan = PlayheadSet { time_ms: Some(f32::NAN), ..Default::default() };
    assert!(super::playhead::apply(&mut harness.app, &nan).is_err());
    let bad_entry = PlayheadSet { entry: Some("soon".to_owned()), ..Default::default() };
    assert!(super::playhead::apply(&mut harness.app, &bad_entry).is_err());
    let missing = PlayheadSet { composition: Some(999_999), time_ms: Some(0.0), ..Default::default() };
    assert!(super::playhead::apply(&mut harness.app, &missing).unwrap_err().contains("does not exist"));
}

#[test]
fn playhead_set_stops_playback_and_refuses_outside_motion() {
    let mut harness = Harness::new("playhead-set-off");
    super::toggle_playback(&mut harness.app);
    assert!(harness.app.motion_ui.playback.is_some());
    let at_time = PlayheadSet { time_ms: Some(300.0), ..Default::default() };
    super::playhead::apply(&mut harness.app, &at_time).unwrap();
    assert!(harness.app.motion_ui.playback.is_none(), "moving the playhead stops the play, as scrubbing does");
    super::leave(&mut harness.app);
    let error = super::playhead::apply(&mut harness.app, &at_time).unwrap_err();
    assert!(error.contains("Motion is not open"), "{error}");
}

#[test]
fn view_set_opens_and_closes_tabs_zooms_the_time_and_moves_the_focus() {
    let mut harness = Harness::new("view-set");
    let card = harness.id("card");
    let second = super::edit::add_composition(&mut harness.app, card).expect("a second composition");
    harness.frame(vec![]);
    assert_eq!(harness.app.motion_ui.tabs, vec![card, second]);

    let open_first = ViewSet { motion_open_composition: Some(card), ..Default::default() };
    super::view_set::apply(&mut harness.app, &open_first).unwrap();
    assert_eq!(harness.app.motion_ui.active, Some(card));
    let close_second = ViewSet { motion_close_composition: Some(second), ..Default::default() };
    super::view_set::apply(&mut harness.app, &close_second).unwrap();
    assert_eq!(harness.app.motion_ui.tabs, vec![card]);
    let close_again = super::view_set::apply(&mut harness.app, &close_second).unwrap_err();
    assert!(close_again.contains("no open tab"), "{close_again}");
    let reopen = ViewSet { motion_open_composition: Some(second), ..Default::default() };
    super::view_set::apply(&mut harness.app, &reopen).unwrap();
    assert_eq!(harness.app.motion_ui.active, Some(second));
    let unknown = ViewSet { motion_open_composition: Some(999_999), ..Default::default() };
    assert!(super::view_set::apply(&mut harness.app, &unknown).unwrap_err().contains("does not exist"));

    let fit = ViewSet { motion_time_fit: true, ..Default::default() };
    super::view_set::apply(&mut harness.app, &fit).unwrap();
    let fitted = harness.app.motion_ui.timeline.px_per_ms;
    assert!(fitted > 0.0);
    let zoomed = ViewSet { motion_time_zoom_px_per_second: Some(fitted * 1_000.0 * 4.0), ..Default::default() };
    super::view_set::apply(&mut harness.app, &zoomed).unwrap();
    assert!(harness.app.motion_ui.timeline.px_per_ms > fitted * 3.9, "zoomed in");
    let too_far = ViewSet { motion_time_zoom_px_per_second: Some(1e12), ..Default::default() };
    super::view_set::apply(&mut harness.app, &too_far).unwrap();
    assert!(harness.app.motion_ui.timeline.px_per_ms.is_finite() && harness.app.motion_ui.timeline.px_per_ms < 1e6);
    for bad in [0.0, -5.0, f32::NAN, f32::INFINITY] {
        let set = ViewSet { motion_time_zoom_px_per_second: Some(bad), ..Default::default() };
        assert!(super::view_set::apply(&mut harness.app, &set).is_err(), "{bad} was accepted");
    }

    let focus = ViewSet { motion_focus: Some(MotionFocus::Viewer), ..Default::default() };
    super::view_set::apply(&mut harness.app, &focus).unwrap();
    assert_eq!(focused(&harness), Some(MotionPanel::Viewer));
    let none = ViewSet { motion_focus: Some(MotionFocus::None), ..Default::default() };
    super::view_set::apply(&mut harness.app, &none).unwrap();
    assert_eq!(focused(&harness), None);
}

#[test]
fn the_motion_fields_of_view_set_are_refused_while_motion_is_off() {
    let mut harness = Harness::new("view-set-off");
    super::leave(&mut harness.app);
    for set in [
        ViewSet { motion_time_fit: true, ..Default::default() },
        ViewSet { motion_focus: Some(MotionFocus::Timeline), ..Default::default() },
        ViewSet { motion_close_composition: Some(1), ..Default::default() },
    ] {
        assert!(super::view_set::apply(&mut harness.app, &set).unwrap_err().contains("Motion is not open"));
    }
    let card = harness.id("card");
    let open = ViewSet { motion_open_composition: Some(card), ..Default::default() };
    super::view_set::apply(&mut harness.app, &open).unwrap();
    assert!(super::is_active(&harness.app), "opening a composition enters Motion");
}

#[test]
fn every_quick_animation_has_a_shortcut_in_the_list() {
    for id in [
        "motion.style_fade_in",
        "motion.style_slide_in_below",
        "motion.style_slide_in_left",
        "motion.style_scale_in",
        "motion.style_fade_out",
        "motion.style_slide_out_down",
        "motion.stagger",
        "motion.auto_key",
        "motion.add_keys",
        "motion.repeat_mode",
    ] {
        assert!(crate::shortcuts::catalog::entry(id).is_some(), "{id} is not in the shortcut list");
    }
}

#[test]
fn the_repeat_mode_shortcut_goes_loop_ping_pong_once() {
    use fc_core::motion::composition::Repeat;
    let mut harness = Harness::new("repeat-mode");
    let start = harness.composition().repeat;
    assert_eq!(start, Repeat::Loop);
    super::bars::cycle_repeat(&mut harness.app);
    assert_eq!(harness.composition().repeat, Repeat::PingPong);
    super::bars::cycle_repeat(&mut harness.app);
    assert_eq!(harness.composition().repeat, Repeat::Once);
    super::bars::cycle_repeat(&mut harness.app);
    assert_eq!(harness.composition().repeat, Repeat::Loop);
}
