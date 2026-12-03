//! Settings › Language and region (pen `O1xF8`): interface language, date format, time format, first day of the
//! week, time zone, and (not in the pen) the number format and the default currency.
//!
//! MCP parity: every control is a preference (`prefs_set`: `language`, `date_format`, `uses_24_hour_clock`,
//! `week_start`, `number_format`, `currency`). The time zone is read-only: it follows the computer (`clock.rs`).
//!
//! Where they take effect: the language in every word the app writes (`i18n`), with the month and weekday names
//! of the dates and the calendar; the date format in the calendar's week title (`calendar.rs`) and every date
//! written through `clock::date_label`; the time format wherever `prefs::time_label` writes a time (due dates,
//! reminders, the calendar's pills); the first day of the week in the calendar's month and week views; the number
//! format and the default currency in table cells and the counts (`i18n::numbers`).

use super::rows;
use crate::app::FrankApp;
use crate::i18n::numbers;
use crate::prefs::{DateFormat, Language, NumberFormat, WeekStart};
use crate::widgets::{self, Segment, SegmentContent, SegmentedKind, SelectOption};
use eframe::egui::{RichText, Ui};
use fc_core::remote::PrefsSet;
use crate::i18n::tr;

/// Width of the selects (pen: 160 px).
const SELECT_WIDTH: f32 = 160.0;

/// The currencies the select offers: ISO 4217 code and English name. A code an agent set that isn't here still
/// shows, as its own option.
// ponytail: the pen has no currency row; these are the currencies of the countries the Spanish and English
// speakers of the first users live in. Add more here, or read them from a currency list if users ask.
const CURRENCIES: [(&str, &str); 12] = [
    ("USD", "US dollar"),
    ("EUR", "Euro"),
    ("GBP", "Pound sterling"),
    ("MXN", "Mexican peso"),
    ("COP", "Colombian peso"),
    ("ARS", "Argentine peso"),
    ("CLP", "Chilean peso"),
    ("PEN", "Peruvian sol"),
    ("BRL", "Brazilian real"),
    ("JPY", "Japanese yen"),
    ("CAD", "Canadian dollar"),
    ("AUD", "Australian dollar"),
];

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
    let languages: Vec<SelectOption<'_, Language>> =
        Language::ALL.iter().map(|language| SelectOption { value: *language, label: language.native_name() }).collect();
    let mut language = prefs.language;
    rows::row(ui, "Interface language", "More languages later.", |ui| {
        if widgets::select(ui, "fc-settings-language", &mut language, &languages, SELECT_WIDTH).changed() {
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
    number_rows(ui, &prefs, &mut set);
    super::apply(app, &set);
}

/// Numbers and currency: how a number is written, and the currency of money columns that name none.
// ponytail: the pen's page ends at the time zone; these two rows copy its select row.
fn number_rows(ui: &mut Ui, prefs: &crate::prefs::Prefs, set: &mut PrefsSet) {
    rows::section_title(ui, "Numbers and currency");
    let examples: Vec<(NumberFormat, String)> =
        numbers::FORMATS.iter().map(|format| (*format, format_label(*format))).collect();
    let formats: Vec<SelectOption<'_, NumberFormat>> =
        examples.iter().map(|(value, label)| SelectOption { value: *value, label }).collect();
    let mut number_format = prefs.number_format;
    let description = "Used by tables and counts. Tables can set their own.";
    rows::row(ui, "Number format", description, |ui| {
        if widgets::select(ui, "fc-settings-number-format", &mut number_format, &formats, SELECT_WIDTH).changed() {
            set.number_format = Some(number_format);
        }
    });
    let labels = currency_labels(prefs.currency.as_deref());
    let currencies: Vec<SelectOption<'_, Option<&str>>> =
        labels.iter().map(|(code, label)| SelectOption { value: *code, label }).collect();
    let mut currency = prefs.currency.as_deref();
    let description = "For money columns in tables that don't name one.";
    rows::row(ui, "Default currency", description, |ui| {
        if widgets::select(ui, "fc-settings-currency", &mut currency, &currencies, SELECT_WIDTH).changed() {
            set.currency = Some(currency.map(str::to_owned));
        }
    });
}

/// A number format as the select shows it: its example, "1,234.56", and for the computer's own what it writes.
fn format_label(format: NumberFormat) -> String {
    let example = numbers::example(format);
    match format {
        NumberFormat::SameAsComputer => format!("{} ({example})", tr("Same as this computer")),
        NumberFormat::PointDecimal | NumberFormat::CommaDecimal | NumberFormat::SpaceCommaDecimal => example,
    }
}

/// The currency select's options: "Same as the number format", then the common currencies as "EUR · Euro", and
/// `saved` first among them when it isn't one of them.
fn currency_labels(saved: Option<&str>) -> Vec<(Option<&str>, String)> {
    let mut labels = vec![(None, tr("Same as the number format").to_owned())];
    if let Some(code) = saved.filter(|code| CURRENCIES.iter().all(|(known, _)| known != code)) {
        labels.push((Some(code), code.to_owned()));
    }
    for (code, name) in CURRENCIES {
        labels.push((Some(code), format!("{code} \u{b7} {}", tr(name))));
    }
    labels
}

#[cfg(test)]
#[path = "region_tests.rs"]
mod tests;
