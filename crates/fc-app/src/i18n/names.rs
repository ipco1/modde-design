//! Month and weekday names in the interface language, for the dates the app writes (`clock::date_label`) and the
//! calendar of My tasks. Dates are stored as `YYYY-MM-DD`; only their reading changes.

use fc_core::remote::Language;

/// Days in a week: the length of the weekday lists.
pub const DAYS_PER_WEEK: usize = 7;

const MONTHS_SHORT_ENGLISH: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MONTHS_SHORT_SPANISH: [&str; 12] =
    ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
const MONTHS_ENGLISH: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
    "December",
];
const MONTHS_SPANISH: [&str; 12] = [
    "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre",
    "diciembre",
];
/// Monday first, as `tasks::weekday` counts.
const WEEKDAYS_SHORT_ENGLISH: [&str; DAYS_PER_WEEK] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const WEEKDAYS_SHORT_SPANISH: [&str; DAYS_PER_WEEK] = ["Lun", "Mar", "Mié", "Jue", "Vie", "Sáb", "Dom"];

/// "Nov" or "nov": the month (1–12) in three letters. Empty for a number that is no month.
pub fn month_short(month: u8) -> &'static str {
    let names = match super::language() {
        Language::English => &MONTHS_SHORT_ENGLISH,
        Language::Spanish => &MONTHS_SHORT_SPANISH,
    };
    names.get(usize::from(month).wrapping_sub(1)).copied().unwrap_or_default()
}

/// "November" or "noviembre": the month (1–12) in full. Empty for a number that is no month.
pub fn month_long(month: u8) -> &'static str {
    let names = match super::language() {
        Language::English => &MONTHS_ENGLISH,
        Language::Spanish => &MONTHS_SPANISH,
    };
    names.get(usize::from(month).wrapping_sub(1)).copied().unwrap_or_default()
}

/// "Mon" or "Lun": the weekday in three letters, `days_from_monday` 0 for Monday to 6 for Sunday. Empty past that.
pub fn weekday_short(days_from_monday: usize) -> &'static str {
    let names = match super::language() {
        Language::English => &WEEKDAYS_SHORT_ENGLISH,
        Language::Spanish => &WEEKDAYS_SHORT_SPANISH,
    };
    names.get(days_from_monday).copied().unwrap_or_default()
}

/// "November 2026" or "Noviembre de 2026": the calendar's title for a month.
pub fn month_and_year(month: u8, year: i32) -> String {
    match super::language() {
        Language::English => format!("{} {year}", month_long(month)),
        Language::Spanish => {
            let name = month_long(month);
            let mut letters = name.chars();
            let capital: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
            format!("{capital}{} de {year}", letters.as_str())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::with_language;

    #[test]
    fn months_and_weekdays_read_in_the_interface_language() {
        assert_eq!((month_short(11), month_long(11), weekday_short(2)), ("Nov", "November", "Wed"));
        with_language(Language::Spanish, || {
            assert_eq!((month_short(11), month_long(11), weekday_short(2)), ("nov", "noviembre", "Mié"));
            assert_eq!(month_and_year(11, 2026), "Noviembre de 2026");
        });
        assert_eq!(month_and_year(11, 2026), "November 2026");
    }

    #[test]
    fn a_number_that_is_not_a_month_or_a_weekday_has_no_name() {
        for language in Language::ALL {
            with_language(language, || {
                assert_eq!((month_short(0), month_short(13), month_long(0), month_long(200)), ("", "", "", ""));
                assert_eq!(weekday_short(DAYS_PER_WEEK), "");
            });
        }
    }

    #[test]
    fn both_languages_name_all_twelve_months_and_seven_days() {
        for language in Language::ALL {
            with_language(language, || {
                for month in 1..=12 {
                    assert!(!month_short(month).is_empty() && !month_long(month).is_empty(), "{language:?} {month}");
                }
                for day in 0..DAYS_PER_WEEK {
                    assert!(!weekday_short(day).is_empty(), "{language:?} {day}");
                }
            });
        }
    }
}
