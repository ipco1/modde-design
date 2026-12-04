//! Settings › Language and region in a whole app frame: every select and the time format write their preference,
//! and the time zone names this computer's.

use super::super::agent::full_app::AppHarness;
use crate::prefs::{DateFormat, Language, NumberFormat, WeekStart};
use crate::settings::Section;
use fc_core::remote::PrefsSet;

fn lock() -> std::sync::MutexGuard<'static, ()> {
    crate::settings::tests::shared_preferences_turn()
}

/// Rows the content's header and the window's bottom edge hide: a row counts as on screen between these margins.
const HEADER_MARGIN: f32 = 96.0;
const FOOTER_MARGIN: f32 = 24.0;
/// How far one wheel step scrolls the page (points).
const SCROLL_STEP: f32 = 160.0;

/// Whether `rect` sits between the window's header and footer margins.
fn shows_inside(rect: eframe::egui::Rect, window: eframe::egui::Rect) -> bool {
    rect.top() >= window.top() + HEADER_MARGIN && rect.bottom() <= window.bottom() - FOOTER_MARGIN
}

/// Scrolls the page until the text `label` is painted inside the window: rows under the fold aren't painted.
fn scroll_to(harness: &mut AppHarness, label: &str) {
    let window = harness.window();
    let over_content = window.center() + eframe::egui::vec2(100.0, 0.0);
    for _ in 0..12 {
        let painted = harness.settle();
        let found = painted.iter().find(|text| text.text == label);
        if found.is_some_and(|text| shows_inside(text.rect, window)) {
            return;
        }
        let wheel = eframe::egui::Event::MouseWheel {
            unit: eframe::egui::MouseWheelUnit::Point,
            delta: eframe::egui::vec2(0.0, -SCROLL_STEP),
            phase: eframe::egui::TouchPhase::Move,
            source: eframe::egui::MouseWheelSource::Unknown,
            modifiers: eframe::egui::Modifiers::NONE,
        };
        harness.frame(vec![eframe::egui::Event::PointerMoved(over_content), wheel]);
        for _ in 0..30 {
            harness.frame(vec![eframe::egui::Event::PointerMoved(over_content)]);
        }
    }
    panic!("{label:?} never came into view");
}

fn reset_region_prefs() {
    let set = PrefsSet {
        uses_24_hour_clock: Some(true),
        date_format: Some(DateFormat::DayMonthYear),
        week_start: Some(WeekStart::Monday),
        language: Some(Language::English),
        number_format: Some(NumberFormat::SameAsComputer),
        currency: Some(None),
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
fn the_language_select_offers_each_language_in_its_own_words() {
    let mut harness = AppHarness::open_at("region-language", Section::Region);
    harness.click_text("English");
    let texts = harness.settle();
    let count = |word: &str| texts.iter().filter(|text| text.text == word).count();
    assert_eq!(count("English"), 2, "the field and its option");
    assert_eq!(count("Espa\u{f1}ol"), 1, "its option");
    assert!(!harness.board_was_clicked());
}

#[test]
fn picking_a_language_writes_the_preference_and_nothing_else() {
    let _turn = lock();
    reset_region_prefs();
    let mut harness = AppHarness::open_at("region-pick-language", Section::Region);
    harness.click_text("English");
    harness.click_text("Espa\u{f1}ol");
    assert_eq!(crate::prefs::get().language, Language::Spanish);
    assert_eq!(crate::prefs::get().date_format, DateFormat::DayMonthYear);
    assert!(!harness.board_was_clicked());
    reset_region_prefs();
}

#[test]
fn the_number_format_and_the_default_currency_write_their_preferences() {
    let _turn = lock();
    reset_region_prefs();
    let mut harness = AppHarness::open_at("region-numbers", Section::Region);
    scroll_to(&mut harness, "Number format");
    let computer = format!("Same as this computer ({})", crate::i18n::numbers::example(NumberFormat::SameAsComputer));
    harness.click_text(&computer);
    harness.click_text("1.234,56");
    assert_eq!(crate::prefs::get().number_format, NumberFormat::CommaDecimal);
    scroll_to(&mut harness, "Default currency");
    harness.click_text("Same as the number format");
    harness.click_text("COP \u{b7} Colombian peso");
    assert_eq!(crate::prefs::get().currency.as_deref(), Some("COP"));
    assert!(!harness.board_was_clicked());
    reset_region_prefs();
}

#[test]
fn a_currency_an_agent_set_that_the_list_lacks_still_shows_and_can_be_left() {
    let _turn = lock();
    reset_region_prefs();
    let set = PrefsSet { currency: Some(Some("CHF".to_owned())), ..Default::default() };
    crate::prefs::apply_set(&set).expect("valid");
    let mut harness = AppHarness::open_at("region-odd-currency", Section::Region);
    scroll_to(&mut harness, "Default currency");
    assert!(harness.shows("CHF"), "the saved code is the field's text");
    harness.click_text("CHF");
    harness.click_text("EUR \u{b7} Euro");
    assert_eq!(crate::prefs::get().currency.as_deref(), Some("EUR"));
    reset_region_prefs();
}

#[test]
fn the_page_reads_in_spanish_and_keeps_the_names_of_the_languages() {
    let _turn = lock();
    reset_region_prefs();
    let mut harness = AppHarness::open_at("region-spanish", Section::Region);
    let texts: Vec<String> =
        crate::i18n::with_language(Language::Spanish, || harness.settle()).into_iter().map(|text| text.text).collect();
    let words =
        ["Idioma", "Idioma de la interfaz", "Formato de fecha", "Formato de n\u{fa}meros", "Moneda predeterminada"];
    for word in words {
        assert!(texts.iter().any(|text| text == word), "{word} in {texts:?}");
    }
    assert!(texts.iter().any(|text| text == "English"), "the field shows the language's own name: {texts:?}");
    assert!(!texts.iter().any(|text| text == "Interface language"), "nothing of the page stays in English");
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
