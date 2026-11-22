//! Calendar dates for due dates and reminders (DR5.13.5, DR8.1, DR8.2), as the `YYYY-MM-DD` strings a task
//! stores. Pure arithmetic on the proleptic Gregorian calendar, so fc-core needs no date crate and no clock: the
//! caller passes "now".

use crate::kinds::is_date;

/// Milliseconds in one day.
const MS_PER_DAY: i64 = 86_400_000;

/// Time of day of the preset reminders (DR8.2: "at 9:00 on the due day, or the day before").
pub const REMINDER_TIME: &str = "09:00";

/// The reminders a user picks from (DR8.2). A custom time is set through `reminder` directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReminderPreset {
    /// At [`REMINDER_TIME`] on the due day.
    OnTheDay,
    /// At [`REMINDER_TIME`] the day before the due day.
    DayBefore,
}

/// The date of a Unix time in milliseconds, in UTC.
// ponytail: UTC, not the user's time zone; near midnight "today" can be a day off. Change it when a time-zone
// source exists (a crate in fc-app, or the project's region, DR5.14.7).
pub fn date_from_unix_ms(unix_ms: i64) -> String {
    date_from_days(unix_ms.div_euclid(MS_PER_DAY))
}

/// The date `days` days after 1970-01-01.
pub fn date_from_days(days: i64) -> String {
    // Howard Hinnant's civil_from_days: count in 400-year eras that start on March 1st.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Days from 1970-01-01 to `date` (`YYYY-MM-DD`), or `None` when it isn't a date.
pub fn days_from_date(date: &str) -> Option<i64> {
    if !is_date(date) {
        return None;
    }
    let year: i64 = date[0..4].parse().ok()?;
    let month: i64 = date[5..7].parse().ok()?;
    let day: i64 = date[8..10].parse().ok()?;
    // The inverse of `date_from_days` (Hinnant's days_from_civil).
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month_index = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some(era * 146_097 + day_of_era - 719_468)
}

/// `date` moved by `days` (negative goes back), or `None` when `date` isn't a date.
pub fn add_days(date: &str, days: i64) -> Option<String> {
    days_from_date(date).map(|start| date_from_days(start + days))
}

/// Is `text` a time of day as a task stores it (`HH:MM`, 24-hour clock)?
pub fn is_time_of_day(text: &str) -> bool {
    crate::kinds::is_time(text)
}

/// The reminder (`YYYY-MM-DDTHH:MM`) a preset gives for a task due on `due_date`.
pub fn reminder_at(due_date: &str, preset: ReminderPreset) -> Option<String> {
    let day = match preset {
        ReminderPreset::OnTheDay => due_date.to_owned(),
        ReminderPreset::DayBefore => add_days(due_date, -1)?,
    };
    Some(format!("{day}T{REMINDER_TIME}"))
}

/// Which preset a stored reminder matches, if any.
pub fn reminder_preset(due_date: &str, reminder: &str) -> Option<ReminderPreset> {
    [ReminderPreset::OnTheDay, ReminderPreset::DayBefore]
        .into_iter()
        .find(|preset| reminder_at(due_date, *preset).as_deref() == Some(reminder))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_dates_convert_both_ways_across_leap_years() {
        assert_eq!(date_from_days(0), "1970-01-01");
        assert_eq!(date_from_days(-1), "1969-12-31");
        assert_eq!(days_from_date("2000-02-29"), Some(11_016));
        for days in [-719_162, -1, 0, 59, 11_016, 20_779, 2_932_896] {
            assert_eq!(days_from_date(&date_from_days(days)), Some(days), "{days}");
        }
        assert_eq!(date_from_days(-719_162), "0001-01-01");
        assert_eq!(date_from_days(2_932_896), "9999-12-31");
        assert_eq!(days_from_date("2026-11-31-"), None);
    }

    #[test]
    fn unix_milliseconds_give_the_utc_date() {
        // 2026-11-22T23:59:59.999Z and one millisecond later.
        assert_eq!(date_from_unix_ms(1_795_391_999_999), "2026-11-22");
        assert_eq!(date_from_unix_ms(1_795_392_000_000), "2026-11-23");
    }

    #[test]
    fn adding_days_crosses_months_and_years() {
        assert_eq!(add_days("2026-12-31", 1).as_deref(), Some("2027-01-01"));
        assert_eq!(add_days("2028-03-01", -1).as_deref(), Some("2028-02-29"));
        assert_eq!(add_days("soon", 1), None);
    }

    #[test]
    fn reminder_presets_are_at_nine_on_the_day_or_the_day_before() {
        assert_eq!(reminder_at("2026-11-01", ReminderPreset::OnTheDay).as_deref(), Some("2026-11-01T09:00"));
        assert_eq!(reminder_at("2026-11-01", ReminderPreset::DayBefore).as_deref(), Some("2026-10-31T09:00"));
        assert_eq!(reminder_preset("2026-11-01", "2026-10-31T09:00"), Some(ReminderPreset::DayBefore));
        assert_eq!(reminder_preset("2026-11-01", "2026-10-31T10:00"), None);
    }
}
