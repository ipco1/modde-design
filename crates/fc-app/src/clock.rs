//! The local wall clock for tasks (DR8): today's date and the time of day where the user is, so a due date of
//! "today" and a reminder at "09:00 on the day" mean the user's day and 9:00, not UTC's. fc-core has no clock and
//! takes these as arguments.
//!
//! The time-zone offset comes from the C library (`localtime_r`), which reads the system's zone and `TZ`.
//!
//! It also writes dates as the user reads them (Settings › Language and region › Date format, [`date_label`]) and
//! names the computer's time zone for that page ([`time_zone_label`]).
// ponytail: other platforms than Unix count in UTC until a time-zone source exists there.

use fc_core::kinds::todo::dates;
use fc_core::remote::{DateFormat, WeekStart};
use std::sync::OnceLock;

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

const MS_PER_SECOND: i64 = 1_000;
const SECONDS_PER_MINUTE: i64 = 60;
const MINUTES_PER_DAY: i64 = 24 * 60;

/// The local date and time at one instant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalNow {
    pub unix_ms: i64,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// `HH:MM`, 24-hour clock.
    pub time: String,
}

/// The local date and time now.
pub fn now() -> LocalNow {
    let unix_ms = i64::try_from(fc_core::author::unix_ms_now()).unwrap_or(i64::MAX);
    at(unix_ms, offset_seconds(unix_ms / MS_PER_SECOND))
}

/// Today's local date, `YYYY-MM-DD`.
pub fn today() -> String {
    now().date
}

/// The local date and time of `unix_ms` in a zone `offset_seconds` east of UTC.
fn at(unix_ms: i64, offset_seconds: i64) -> LocalNow {
    let local_ms = unix_ms + offset_seconds * MS_PER_SECOND;
    let minute_of_day = (local_ms.div_euclid(MS_PER_SECOND * SECONDS_PER_MINUTE)).rem_euclid(MINUTES_PER_DAY);
    let time = format!("{:02}:{:02}", minute_of_day / 60, minute_of_day % 60);
    LocalNow { unix_ms, date: dates::date_from_unix_ms(local_ms), time }
}

/// The Unix time (ms) of a local `YYYY-MM-DDTHH:MM`, or `None` when it isn't one.
pub fn unix_ms_of_local(date_time: &str) -> Option<i64> {
    let (date, time) = date_time.split_once('T')?;
    if !dates::is_time_of_day(time) {
        return None;
    }
    let days = dates::days_from_date(date)?;
    let hours: i64 = time[0..2].parse().ok()?;
    let minutes: i64 = time[3..5].parse().ok()?;
    let as_if_utc_seconds = days * MINUTES_PER_DAY * SECONDS_PER_MINUTE + (hours * 60 + minutes) * SECONDS_PER_MINUTE;
    // The offset at the wanted instant, found from a first guess, so a date across a daylight-saving change is
    // still right.
    let guess = as_if_utc_seconds - offset_seconds(as_if_utc_seconds);
    Some((as_if_utc_seconds - offset_seconds(guess)) * MS_PER_SECOND)
}

/// Seconds east of UTC of the local zone at `unix_seconds`.
#[cfg(unix)]
#[cfg_attr(
    target_pointer_width = "64",
    expect(clippy::useless_conversion, reason = "`tm_gmtoff` is a `c_long`: `i64` here, `i32` on 32-bit Unix")
)]
fn offset_seconds(unix_seconds: i64) -> i64 {
    // `time_t` is 64 bits on every platform the app ships for; a 32-bit one would wrap after 2038.
    let time = unix_seconds as libc::time_t;
    // SAFETY: `localtime_r` only writes the `tm` we pass and is thread-safe; a zeroed `tm` is a valid value.
    let mut local = unsafe { std::mem::zeroed::<libc::tm>() };
    let result = unsafe { libc::localtime_r(&time, &mut local) };
    if result.is_null() {
        return 0;
    }
    i64::from(local.tm_gmtoff)
}

#[cfg(not(unix))]
fn offset_seconds(_unix_seconds: i64) -> i64 {
    0
}

/// The first day of the week the user picked (Settings › Language and region › First day of the week).
pub fn week_start() -> WeekStart {
    crate::prefs::get().week_start
}

/// `YYYY-MM-DD` as `format` writes it: "30 Nov 2026", "Nov 30, 2026", "30/11/2026", "11/30/2026" or "2026-11-30".
/// Anything that isn't such a date comes back as it is.
pub fn date_label(date: &str, format: DateFormat) -> String {
    let Some(parts) = DateParts::of(date) else { return date.to_owned() };
    let DateParts { year, month, day } = parts;
    let month_name = parts.month_name();
    match format {
        DateFormat::DayMonthYear => format!("{day} {month_name} {year}"),
        DateFormat::MonthDayYear => format!("{month_name} {day}, {year}"),
        DateFormat::DayMonthYearNumeric => format!("{day:02}/{month:02}/{year}"),
        DateFormat::MonthDayYearNumeric => format!("{month:02}/{day:02}/{year}"),
        DateFormat::Iso => date.to_owned(),
    }
}

/// A date within `today`'s year without its year ("30 Nov", "Nov 30", "30/11", "11/30"), as cards and lists
/// write near dates; any other date as [`date_label`] writes it.
// ponytail: ISO dates keep their year this year too ("2026-11-30"): "11-30" reads as neither format. My call.
pub fn short_date_label(date: &str, today: &str, format: DateFormat) -> String {
    let (Some(parts), Some(now)) = (DateParts::of(date), DateParts::of(today)) else { return date_label(date, format) };
    if parts.year != now.year {
        return date_label(date, format);
    }
    let DateParts { month, day, .. } = parts;
    let month_name = parts.month_name();
    match format {
        DateFormat::DayMonthYear => format!("{day} {month_name}"),
        DateFormat::MonthDayYear => format!("{month_name} {day}"),
        DateFormat::DayMonthYearNumeric => format!("{day:02}/{month:02}"),
        DateFormat::MonthDayYearNumeric => format!("{month:02}/{day:02}"),
        DateFormat::Iso => date.to_owned(),
    }
}

/// Today and the user's date format, read once per frame and handed to every label that writes a date in it.
#[derive(Clone, Copy, Debug)]
pub struct Today<'a> {
    /// `YYYY-MM-DD`, the user's day.
    pub date: &'a str,
    pub format: DateFormat,
}

/// A checked `YYYY-MM-DD`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateParts {
    pub year: i32,
    /// 1–12.
    pub month: u8,
    /// 1–31.
    pub day: u8,
}

impl DateParts {
    /// The parts of `date`, or `None` when it isn't a real `YYYY-MM-DD` day.
    pub fn of(date: &str) -> Option<DateParts> {
        dates::days_from_date(date)?;
        // `days_from_date` accepted it, so it is ASCII `YYYY-MM-DD` and these slices are on character boundaries.
        let year = date.get(0..4)?.parse().ok()?;
        let month = date.get(5..7)?.parse().ok()?;
        let day = date.get(8..10)?.parse().ok()?;
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        Some(DateParts { year, month, day })
    }

    /// "Jan" … "Dec".
    pub fn month_name(self) -> &'static str {
        let index = usize::from(self.month).wrapping_sub(1);
        MONTHS.get(index).copied().unwrap_or_default()
    }
}

/// The computer's time zone as Settings shows it: "Bogota (GMT−5)", "Kolkata (GMT+5:30)", or only the offset when
/// the zone has no city name. Read once per run.
pub fn time_zone_label() -> String {
    static NAME: OnceLock<Option<String>> = OnceLock::new();
    let name = NAME.get_or_init(zone_city);
    let unix_seconds = i64::try_from(fc_core::author::unix_ms_now()).unwrap_or(0) / MS_PER_SECOND;
    let offset = offset_label(offset_seconds(unix_seconds));
    match name {
        Some(city) => format!("{city} ({offset})"),
        None => offset,
    }
}

/// "GMT−5", "GMT+5:30", "GMT" for an offset in seconds east of UTC (with a real minus sign).
fn offset_label(offset_seconds: i64) -> String {
    if offset_seconds == 0 {
        return "GMT".to_owned();
    }
    let sign = if offset_seconds < 0 { '\u{2212}' } else { '+' };
    let minutes = offset_seconds.abs() / SECONDS_PER_MINUTE;
    let (hours, minutes) = (minutes / 60, minutes % 60);
    if minutes == 0 { format!("GMT{sign}{hours}") } else { format!("GMT{sign}{hours}:{minutes:02}") }
}

/// The city of the computer's zone: from `TZ`, else from where `/etc/localtime` points ("America/Bogota" →
/// "Bogota"). `None` when neither names one.
fn zone_city() -> Option<String> {
    let from_environment = std::env::var("TZ").ok().filter(|zone| !zone.trim().is_empty());
    let zone = from_environment.or_else(|| {
        let target = std::fs::read_link("/etc/localtime").ok()?;
        Some(target.to_string_lossy().into_owned())
    })?;
    city_of_zone(&zone)
}

/// "America/Argentina/Buenos_Aires" → "Buenos Aires"; `None` for names without a region ("UTC", "EST5EDT").
fn city_of_zone(zone: &str) -> Option<String> {
    let zone = zone.trim_start_matches(':');
    let after_zoneinfo = zone.rsplit_once("zoneinfo/").map_or(zone, |(_, name)| name);
    let (region, city) = after_zoneinfo.rsplit_once('/')?;
    if region.is_empty() || city.is_empty() || region.starts_with("Etc") {
        return None;
    }
    Some(city.replace('_', " "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_this_year_drops_its_year_in_every_format_but_iso() {
        let today = "2026-06-01";
        let cases = [
            (DateFormat::DayMonthYear, "30 Nov", "5 Jan 2027"),
            (DateFormat::MonthDayYear, "Nov 30", "Jan 5, 2027"),
            (DateFormat::DayMonthYearNumeric, "30/11", "05/01/2027"),
            (DateFormat::MonthDayYearNumeric, "11/30", "01/05/2027"),
            (DateFormat::Iso, "2026-11-30", "2027-01-05"),
        ];
        for (format, this_year, next_year) in cases {
            assert_eq!(short_date_label("2026-11-30", today, format), this_year, "{format:?}");
            assert_eq!(short_date_label("2027-01-05", today, format), next_year, "{format:?}");
        }
        assert_eq!(short_date_label("soon", today, DateFormat::DayMonthYear), "soon", "not a date: as it is");
    }

    #[test]
    fn every_date_format_writes_the_same_day() {
        let date = "2026-11-30";
        assert_eq!(date_label(date, DateFormat::DayMonthYear), "30 Nov 2026");
        assert_eq!(date_label(date, DateFormat::MonthDayYear), "Nov 30, 2026");
        assert_eq!(date_label(date, DateFormat::DayMonthYearNumeric), "30/11/2026");
        assert_eq!(date_label(date, DateFormat::MonthDayYearNumeric), "11/30/2026");
        assert_eq!(date_label(date, DateFormat::Iso), "2026-11-30");
        assert_eq!(date_label("2026-02-03", DateFormat::DayMonthYear), "3 Feb 2026");
    }

    #[test]
    fn a_date_that_is_not_one_comes_back_as_it_is() {
        for odd in ["", "soon", "2026-13-01", "2026-11-3é", "ééééééééééé"] {
            assert_eq!(date_label(odd, DateFormat::DayMonthYear), odd);
        }
    }

    #[test]
    fn offsets_read_with_a_real_minus_and_minutes_only_when_there_are_some() {
        assert_eq!(offset_label(-5 * 3_600), "GMT\u{2212}5");
        assert_eq!(offset_label(5 * 3_600 + 30 * 60), "GMT+5:30");
        assert_eq!(offset_label(0), "GMT");
    }

    #[test]
    fn a_zone_names_its_city() {
        assert_eq!(city_of_zone("America/Bogota").as_deref(), Some("Bogota"));
        assert_eq!(city_of_zone("/usr/share/zoneinfo/America/Argentina/Buenos_Aires").as_deref(), Some("Buenos Aires"));
        assert_eq!(city_of_zone(":Europe/Madrid").as_deref(), Some("Madrid"));
        assert_eq!(city_of_zone("UTC"), None);
        assert_eq!(city_of_zone("Etc/GMT+5"), None);
    }

    #[test]
    fn an_offset_moves_the_local_date_and_time() {
        // 2026-11-23T01:30Z is still the 22nd at 20:30 five hours west of UTC.
        let unix_ms = 1_795_397_400_000;
        assert_eq!(at(unix_ms, 0), LocalNow { unix_ms, date: "2026-11-23".into(), time: "01:30".into() });
        let west = at(unix_ms, -5 * 3_600);
        assert_eq!((west.date.as_str(), west.time.as_str()), ("2026-11-22", "20:30"));
    }

    #[test]
    fn a_local_date_time_converts_back_to_the_same_instant() {
        let now = now();
        let back = unix_ms_of_local(&format!("{}T{}", now.date, now.time)).unwrap();
        // `now` has seconds; the stored form keeps minutes.
        assert!((now.unix_ms - back).abs() < 60_000, "{} vs {back}", now.unix_ms);
        assert_eq!(unix_ms_of_local("2026-11-22 09:00"), None);
        assert_eq!(unix_ms_of_local("2026-11-22T25:00"), None);
    }
}
