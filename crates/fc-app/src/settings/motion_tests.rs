//! Settings › Motion inside a whole app frame: the rows, the select and the number fields change their preferences,
//! and no press reaches the board.

use super::super::Section;
use super::super::canvas::harness::{PrefsTurn, SectionHarness, names};
use crate::prefs::TimeUnits;
use fc_core::remote::PrefsSet;

/// Holds the turn on the shared preferences and puts the Motion ones back when dropped.
struct MotionTurn {
    _turn: PrefsTurn,
    saved: crate::prefs::Prefs,
}

impl MotionTurn {
    fn take() -> Self {
        let turn = PrefsTurn::take();
        MotionTurn { _turn: turn, saved: crate::prefs::get() }
    }
}

impl Drop for MotionTurn {
    fn drop(&mut self) {
        let set = PrefsSet {
            time_units: Some(self.saved.time_units),
            default_composition_duration_ms: Some(self.saved.default_composition_duration_ms),
            default_composition_fps: Some(self.saved.default_composition_fps),
            snaps_in_time: Some(self.saved.snaps_in_time),
            ..Default::default()
        };
        // The saved values passed the same checks when they were set.
        let _ = crate::prefs::apply_set(&set);
    }
}

fn motion_page(name: &str) -> SectionHarness {
    SectionHarness::open_at(name, Section::Motion)
}

/// Opens the select showing `current` and picks `choice`.
fn pick(harness: &mut SectionHarness, current: &str, choice: &str) {
    harness.click_text(current);
    harness.click_text(choice);
}

#[test]
fn the_page_reads_time_units_and_the_defaults_of_a_new_composition() {
    // Holds the shared preferences: another test of this page changes the defaults the rows read.
    let _turn = MotionTurn::take();
    let mut harness = motion_page("rows");
    let texts = harness.frame(vec![]);
    for wanted in [
        "Time",
        "Show time as",
        "Time code",
        "Snapping",
        "Snap to targets",
        "New compositions",
        "Duration",
        "2.0 s",
        "Frames per second",
        "60",
    ] {
        assert!(names(&texts).contains(&wanted), "{wanted} in {:?}", names(&texts));
    }
    assert!(names(&texts).contains(&"Motion"), "the page is in the list on the left");
}

#[test]
fn the_select_picks_how_motion_shows_times() {
    let _turn = MotionTurn::take();
    let mut harness = motion_page("units");
    pick(&mut harness, "Time code", "Seconds");
    assert_eq!(crate::prefs::get().time_units, TimeUnits::Time);
    pick(&mut harness, "Seconds", "Frames");
    assert_eq!(crate::prefs::get().time_units, TimeUnits::Frames);
    pick(&mut harness, "Frames", "Time code");
    assert_eq!(crate::prefs::get().time_units, TimeUnits::Timecode);
    assert!(!harness.board_was_touched(), "no menu row reached the board under it");
}

#[test]
fn the_fields_set_the_length_and_fps_of_a_new_composition() {
    let _turn = MotionTurn::take();
    let mut harness = motion_page("defaults");
    let duration = harness.find_nth("2.0 s", 0);
    harness.type_into(duration, "3");
    assert_eq!(crate::prefs::get().default_composition_duration_ms, 3_000.0);
    let fps = harness.find_nth("60", 0);
    harness.type_into(fps, "30");
    assert_eq!(crate::prefs::get().default_composition_fps, 30.0);
    let (duration_ms, fps) = crate::prefs::new_composition_defaults();
    assert_eq!((duration_ms, fps), (3_000.0, 30.0), "what a new composition gets");
    // Out of range numbers are held to the range, not refused with a message.
    let duration = harness.find_nth("3.0 s", 0);
    harness.type_into(duration, "99999");
    assert_eq!(crate::prefs::get().default_composition_duration_ms, 3_600_000.0);
    assert!(!harness.board_was_touched());
}

#[test]
fn a_change_made_over_mcp_shows_in_the_page() {
    let _turn = MotionTurn::take();
    let mut harness = motion_page("from-mcp");
    let set = PrefsSet { time_units: Some(TimeUnits::Frames), ..Default::default() };
    crate::prefs::apply_set(&set).unwrap();
    harness.frame(vec![]);
    let texts = harness.frame(vec![]);
    assert!(names(&texts).contains(&"Frames"), "the select follows {:?}", names(&texts));
}

#[test]
fn the_snap_switch_is_a_preference_the_timelines_magnet_starts_from() {
    let _turn = MotionTurn::take();
    let mut harness = motion_page("snap-switch");
    assert!(!crate::prefs::get().snaps_in_time, "off until the user turns it on");
    let snap = &harness.app.motion_ui.timeline.snap;
    assert!(!snap.is_on_by_default());
    harness.click_switch_of("Snap to targets");
    assert!(crate::prefs::get().snaps_in_time);
    assert!(harness.app.motion_ui.timeline.snap.is_on_by_default(), "the magnet follows the preference");
    harness.app.motion_ui.timeline.snap.session_choice = Some(false);
    assert!(!harness.app.motion_ui.timeline.snap.is_on_by_default(), "the footer's magnet wins for the session");
    assert!(!harness.board_was_touched());
}
