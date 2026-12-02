//! Settings › Language and region in a whole app frame: every select and the time format write their preference,
//! and the time zone names this computer's.

use super::super::agent::full_app::{AppHarness, SHARED_PREFERENCES};
use crate::prefs::{DateFormat, WeekStart};
use crate::settings::Section;
use fc_core::remote::PrefsSet;

fn lock() -> std::sync::MutexGuard<'static, ()> {
    SHARED_PREFERENCES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn reset_region_prefs() {
    let set = PrefsSet {
        uses_24_hour_clock: Some(true),
        date_format: Some(DateFormat::DayMonthYear),
        week_start: Some(WeekStart::Monday),
        ..Default::default()
    };
    crate::prefs::apply_set(&set).expect("valid");
}

#[test]
fn the_page_shows_the_pens_rows_in_order() {
    let _turn = lock();
    reset_region_prefs();
    let mut harness = AppHarness::open_at("region-rows", Section::Region);
    let today = crate::clock::date_label(&crate::clock::today(), DateFormat::DayMonthYear);
    let texts: Vec<String> = harness.settle().into_iter().map(|text| text.text).collect();
    let wanted = [
        "Language",
        "Interface language",
        "More languages later.",
        "English",
        "Dates and time",
        "Date format",
        today.as_str(),
        "Time format",
        "Used by the clock, reminders and the calendar.",
        "24 hour",
        "12 hour",
        "First day of the week",
        "Monday",
        "Time zone",
        "Follows this computer.",
    ];
    let mut last = 0;
    for label in wanted {
        let at = texts.iter().position(|text| text == label).unwrap_or_else(|| panic!("{label} in {texts:?}"));
        assert!(at >= last, "{label} comes in the pen's order");
        last = at;
    }
    let zone = crate::clock::time_zone_label();
    assert!(zone.contains("GMT"), "{zone}");
    assert!(texts.contains(&zone), "the time zone row shows {zone}");
}

#[test]
fn the_date_format_select_lists_today_in_every_format_and_writes_the_pick() {
    let _turn = lock();
    reset_region_prefs();
    let mut harness = AppHarness::open_at("region-date", Section::Region);
    let today = crate::clock::today();
    harness.click_text(&crate::clock::date_label(&today, DateFormat::DayMonthYear));
    for format in [DateFormat::MonthDayYear, DateFormat::DayMonthYearNumeric, DateFormat::MonthDayYearNumeric] {
        assert!(harness.shows(&crate::clock::date_label(&today, format)), "{format:?} is offered");
    }
    harness.click_text(&today);
    assert_eq!(crate::prefs::get().date_format, DateFormat::Iso);
    assert!(!harness.board_was_clicked());
    reset_region_prefs();
}

#[test]
fn the_time_format_switches_to_the_12_hour_clock_and_back() {
    let _turn = lock();
    reset_region_prefs();
    let mut harness = AppHarness::open_at("region-time", Section::Region);
    harness.click_text("12 hour");
    assert!(!crate::prefs::get().uses_24_hour_clock);
    assert_eq!(crate::prefs::time_label("21:30"), "9:30 PM", "times read on the 12 hour clock");
    harness.click_text("24 hour");
    assert!(crate::prefs::get().uses_24_hour_clock);
    assert!(!harness.board_was_clicked());
    reset_region_prefs();
}

#[test]
fn the_first_day_of_the_week_moves_the_calendar() {
    let _turn = lock();
    reset_region_prefs();
    let mut harness = AppHarness::open_at("region-week", Section::Region);
    harness.click_text("Monday");
    harness.click_text("Sunday");
    assert_eq!(crate::prefs::get().week_start, WeekStart::Sunday);
    // 2026-11-25 is a Wednesday: its week now starts on Sunday the 22nd.
    assert_eq!(crate::calendar::week_range("2026-11-25").map(|range| range.0).as_deref(), Some("2026-11-22"));
    assert!(!harness.board_was_clicked());
    reset_region_prefs();
}

#[test]
fn the_language_select_offers_english() {
    let mut harness = AppHarness::open_at("region-language", Section::Region);
    harness.click_text("English");
    let count = harness.settle().iter().filter(|text| text.text == "English").count();
    assert_eq!(count, 2, "the field and its one option");
    assert!(!harness.board_was_clicked());
}

#[test]
fn the_region_preferences_patch_and_old_files_keep_the_defaults() {
    let mut prefs = crate::prefs::Prefs::default();
    assert_eq!((prefs.date_format, prefs.week_start), (DateFormat::DayMonthYear, WeekStart::Monday));
    let set =
        PrefsSet { date_format: Some(DateFormat::Iso), week_start: Some(WeekStart::Saturday), ..Default::default() };
    assert_eq!(crate::prefs::check(&set), Ok(()));
    crate::prefs::patch(&mut prefs, &set);
    assert_eq!((prefs.date_format, prefs.week_start), (DateFormat::Iso, WeekStart::Saturday));
    let wrong: Result<PrefsSet, _> = serde_json::from_str(r#"{"week_start": "thursday"}"#);
    assert!(wrong.is_err(), "an unknown day is refused before it reaches the preferences");
    let old: crate::prefs::Prefs = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
    assert_eq!(old.week_start, WeekStart::Monday);
}
