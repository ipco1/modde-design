//! The local wall clock for tasks (DR8): today's date and the time of day where the user is, so a due date of
//! "today" and a reminder at "09:00 on the day" mean the user's day and 9:00, not UTC's. fc-core has no clock and
//! takes these as arguments.
//!
//! The time-zone offset comes from the C library (`localtime_r`), which reads the system's zone and `TZ`.
// ponytail: other platforms than Unix count in UTC until a time-zone source exists there.

use fc_core::kinds::todo::dates;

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

impl LocalNow {
    /// `YYYY-MM-DDTHH:MM`, the format a reminder is stored in, so reminders compare with it as text.
    pub fn date_time(&self) -> String {
        format!("{}T{}", self.date, self.time)
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offset_moves_the_local_date_and_time() {
        // 2026-11-23T01:30Z is still the 22nd at 20:30 five hours west of UTC.
        let unix_ms = 1_795_397_400_000;
        assert_eq!(at(unix_ms, 0), LocalNow { unix_ms, date: "2026-11-23".into(), time: "01:30".into() });
        let west = at(unix_ms, -5 * 3_600);
        assert_eq!((west.date.as_str(), west.time.as_str()), ("2026-11-22", "20:30"));
        assert_eq!(west.date_time(), "2026-11-22T20:30");
    }

    #[test]
    fn a_local_date_time_converts_back_to_the_same_instant() {
        let now = now();
        let back = unix_ms_of_local(&now.date_time()).unwrap();
        // `now` has seconds; the stored form keeps minutes.
        assert!((now.unix_ms - back).abs() < 60_000, "{} vs {back}", now.unix_ms);
        assert_eq!(unix_ms_of_local("2026-11-22 09:00"), None);
        assert_eq!(unix_ms_of_local("2026-11-22T25:00"), None);
    }
}
