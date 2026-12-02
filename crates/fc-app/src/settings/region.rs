//! Settings › Language and region (pen `O1xF8`): interface language, date format, time format, first day of the
//! week, time zone.
//!
//! MCP parity: every control is a preference (`prefs_set`: `language`, `date_format`, `uses_24_hour_clock`,
//! `week_start`). The time zone is read-only: it follows the computer (`clock.rs`).
//!
//! Where they take effect: the date format in the calendar's week title (`calendar.rs`) and every date written
//! through `clock::date_label`; the time format wherever `prefs::time_label` writes a time (due dates, reminders,
//! the calendar's pills); the first day of the week in the calendar's month and week views.

use super::rows;
use crate::app::FrankApp;
use crate::prefs::{DateFormat, Language, WeekStart};
use crate::widgets::{self, Segment, SegmentContent, SegmentedKind, SelectOption};
use eframe::egui::{RichText, Ui};
use fc_core::remote::PrefsSet;

/// Width of the selects (pen: 160 px).
const SELECT_WIDTH: f32 = 160.0;

const LANGUAGES: [SelectOption<'static, Language>; 1] = [SelectOption { value: Language::English, label: "English" }];

/// The date formats in the order the select lists them; each option shows today in that format.
const DATE_FORMATS: [DateFormat; 5] = [
    DateFormat::DayMonthYear,
    DateFormat::MonthDayYear,
    DateFormat::DayMonthYearNumeric,
    DateFormat::MonthDayYearNumeric,
    DateFormat::Iso,
];

const TIME_FORMATS: [Segment<'static, bool>; 2] =
    [Segment::new(true, SegmentContent::Text("24 hour")), Segment::new(false, SegmentContent::Text("12 hour"))];

// ponytail: the pen shows Monday only; Sunday and Saturday are the other common week starts.
const WEEK_STARTS: [SelectOption<'static, WeekStart>; 3] = [
    SelectOption { value: WeekStart::Monday, label: "Monday" },
    SelectOption { value: WeekStart::Sunday, label: "Sunday" },
    SelectOption { value: WeekStart::Saturday, label: "Saturday" },
];

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let prefs = crate::prefs::get();
    let mut set = PrefsSet::default();

    rows::section_title(ui, "Language");
    let mut language = prefs.language;
    rows::row(ui, "Interface language", "More languages later.", |ui| {
        if widgets::select(ui, "fc-settings-language", &mut language, &LANGUAGES, SELECT_WIDTH).changed() {
            set.language = Some(language);
        }
    });

    rows::section_title(ui, "Dates and time");
    let today = crate::clock::today();
    let labels: Vec<String> = DATE_FORMATS.iter().map(|format| crate::clock::date_label(&today, *format)).collect();
    let date_formats: Vec<SelectOption<'_, DateFormat>> =
        DATE_FORMATS.iter().zip(&labels).map(|(value, label)| SelectOption { value: *value, label }).collect();
    let mut date_format = prefs.date_format;
    rows::row(ui, "Date format", "", |ui| {
        if widgets::select(ui, "fc-settings-date-format", &mut date_format, &date_formats, SELECT_WIDTH).changed() {
            set.date_format = Some(date_format);
        }
    });
    let mut uses_24_hour_clock = prefs.uses_24_hour_clock;
    rows::row(ui, "Time format", "Used by the clock, reminders and the calendar.", |ui| {
        if widgets::segmented_as(ui, SegmentedKind::Settings, &mut uses_24_hour_clock, &TIME_FORMATS).changed() {
            set.uses_24_hour_clock = Some(uses_24_hour_clock);
        }
    });
    let mut week_start = prefs.week_start;
    rows::row(ui, "First day of the week", "", |ui| {
        if widgets::select(ui, "fc-settings-week-start", &mut week_start, &WEEK_STARTS, SELECT_WIDTH).changed() {
            set.week_start = Some(week_start);
        }
    });
    let zone = crate::clock::time_zone_label();
    rows::row(ui, "Time zone", "Follows this computer.", |ui| {
        let text = RichText::new(zone).font(crate::theme::regular(crate::theme::UI_SM));
        ui.label(text.color(crate::theme::text_secondary()));
    });
    super::apply(app, &set);
}

#[cfg(test)]
#[path = "region_tests.rs"]
mod tests;
