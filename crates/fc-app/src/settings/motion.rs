//! Settings › Motion (MO27.2): how Motion shows times (time code, seconds or frames: the transport, the timeline's
//! header, marker tooltips and what a bare number means in the time field) and the length and frame rate of a
//! composition the app makes from a frame.
//!
//! MCP parity: every row is a preference (`prefs_set`: `time_units`, `default_composition_duration_ms`,
//! `default_composition_fps`, `snaps_in_time`). The shortcuts are Settings › Keyboard shortcuts.
// ponytail: the pen has no Motion page; this follows the other pages' rows (`Settings/Row`, a select and number
// fields as Canvas and Media draw them). Move it under the pen's design when the owner draws one.

use super::rows;
use crate::app::FrankApp;
use crate::prefs::TimeUnits;
use crate::widgets::{self, SelectOption};
use eframe::egui::{self, Ui};
use fc_core::motion::composition::{MAX_DURATION_MS, MAX_FPS, MIN_FPS};
use fc_core::remote::PrefsSet;

/// Width of a select (pen: 160 px) and of a number field (pen: 64 px).
const SELECT_WIDTH: f32 = 160.0;
const FIELD_WIDTH: f32 = 64.0;
/// Seconds and frames per second a field drag moves per point.
const DURATION_DRAG_SPEED: f64 = 0.05;
const FPS_DRAG_SPEED: f64 = 0.25;
/// The shortest default length, in seconds (`prefs::MIN_DEFAULT_DURATION_MS`).
const MIN_DURATION_SECONDS: f32 = 0.1;

const UNIT_CHOICES: [SelectOption<'static, TimeUnits>; 3] = [
    SelectOption { value: TimeUnits::Timecode, label: "Time code" },
    SelectOption { value: TimeUnits::Time, label: "Seconds" },
    SelectOption { value: TimeUnits::Frames, label: "Frames" },
];

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let prefs = crate::prefs::get();
    let mut set = PrefsSet::default();

    rows::section_title(ui, "Time");
    let description = "0:00:01:12, 1.5 s or the frame number. A bare number you type is read in this unit.";
    let mut units = prefs.time_units;
    rows::row(ui, "Show time as", description, |ui| {
        if widgets::select(ui, "fc-settings-time-units", &mut units, &UNIT_CHOICES, SELECT_WIDTH).changed() {
            set.time_units = Some(units);
        }
    });

    rows::section_title(ui, "Snapping");
    let snap_description = "Drags stick to the playhead, keys and markers. Shift flips it for one drag.";
    let mut snaps = prefs.snaps_in_time;
    rows::row(ui, "Snap to targets", snap_description, |ui| {
        if rows::switch(ui, &mut snaps).changed() {
            set.snaps_in_time = Some(snaps);
        }
    });

    rows::section_title(ui, "New compositions");
    let duration_description = "Animate on a frame makes a composition this long.";
    rows::row(ui, "Duration", duration_description, |ui| {
        let mut seconds = prefs.default_composition_duration_ms / 1_000.0;
        if duration_field(ui, &mut seconds).changed() {
            set.default_composition_duration_ms = Some(seconds * 1_000.0);
        }
    });
    rows::row(ui, "Frames per second", "", |ui| {
        let mut fps = prefs.default_composition_fps;
        if fps_field(ui, &mut fps).changed() {
            set.default_composition_fps = Some(fps);
        }
    });

    super::apply(app, &set);
}

fn duration_field(ui: &mut Ui, seconds: &mut f32) -> egui::Response {
    let max_seconds = MAX_DURATION_MS / 1_000.0;
    let drag = egui::DragValue::new(seconds)
        .range(MIN_DURATION_SECONDS..=max_seconds)
        .speed(DURATION_DRAG_SPEED)
        .custom_formatter(|value, _| format!("{value:.1} s"))
        .custom_parser(|text| {
            text.trim().trim_end_matches('s').trim().parse::<f64>().ok().filter(|value| value.is_finite())
        });
    widgets::drag_value(ui, drag, FIELD_WIDTH)
}

fn fps_field(ui: &mut Ui, fps: &mut f32) -> egui::Response {
    let drag = egui::DragValue::new(fps)
        .range(MIN_FPS..=MAX_FPS)
        .speed(FPS_DRAG_SPEED)
        .custom_formatter(|value, _| format!("{value:.0}"))
        .custom_parser(|text| {
            text.trim().trim_end_matches("fps").trim().parse::<f64>().ok().filter(|value| value.is_finite())
        });
    widgets::drag_value(ui, drag, FIELD_WIDTH)
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod tests;
