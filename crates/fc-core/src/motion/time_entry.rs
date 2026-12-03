//! How a time reads and how a typed time is understood (MO5.3, MO27.2 "Time units"): the Motion time code shows the
//! playhead as time, frames or After Effects' `H:MM:SS:FF`, and the field next to it takes a time back in any of
//! those forms, absolute or relative to the playhead (`+10`, `-0.5s`, `1:12`). The app's time field and the
//! `playhead_set` tool use the same parser, so both mean the same thing by a typed value.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Longest text accepted as a time (`playhead_set`, the time field).
pub const MAX_ENTRY_CHARS: usize = 40;

/// How the playhead's time is shown (Settings › Motion › Time units).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TimeUnits {
    /// After Effects' time code, `0:00:01:12` (hours, minutes, seconds, frames).
    #[default]
    Timecode,
    /// Seconds, `1.5 s`.
    Time,
    /// The frame number, `90`.
    Frames,
}

/// The frame number `time_ms` falls on at `fps` (rounded; never negative).
pub fn frame_of(time_ms: f32, fps: f32) -> u64 {
    (time_ms * fps / 1_000.0).round().max(0.0) as u64
}

/// After Effects' time code `H:MM:SS:FF` for `time_ms` at `fps`.
pub fn timecode(time_ms: f32, fps: f32) -> String {
    let frames_total = frame_of(time_ms, fps);
    let fps_whole = fps.round().max(1.0) as u64;
    let frames = frames_total % fps_whole;
    let seconds_total = frames_total / fps_whole;
    let seconds = seconds_total % 60;
    let minutes = (seconds_total / 60) % 60;
    let hours = seconds_total / 3_600;
    format!("{hours}:{minutes:02}:{seconds:02}:{frames:02}")
}

/// `time_ms` as `units` show it: `0:00:01:12`, `90` or `1.5 s`.
pub fn format_time(time_ms: f32, fps: f32, units: TimeUnits) -> String {
    match units {
        TimeUnits::Timecode => timecode(time_ms, fps),
        TimeUnits::Frames => frame_of(time_ms, fps).to_string(),
        TimeUnits::Time => format!("{} s", trim_zeros(format!("{:.3}", time_ms / 1_000.0))),
    }
}

/// `1.500` → `1.5`, `2.000` → `2`.
fn trim_zeros(text: String) -> String {
    if !text.contains('.') {
        return text;
    }
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// What a typed time is measured from and in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntryContext {
    /// Where the playhead is: what `+10` and `-0.5s` move from.
    pub playhead_ms: f32,
    pub fps: f32,
    /// What a bare number means: seconds in `Time`, frames in `Frames` and `Timecode`.
    // ponytail: After Effects reads bare digits in time code mode as `HH:MM:SS:FF` filled from the right ("1234" is
    // 0:00:12:34); here a bare number is a frame count, which is the same thing a person types after `+`.
    pub units: TimeUnits,
}

/// The time in milliseconds that `text` stands for. Forms: `1.5s`, `500ms`, `36f`, `0:00:01:12` (fields from the
/// right, so `1:12` is one second and twelve frames), a bare number (see [`EntryContext::units`]), and any of those
/// after `+` or `-` to move from the playhead. The result is not clamped to a composition.
pub fn parse_entry(text: &str, context: &EntryContext) -> Result<f32, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("type a time, like 1.5s, 36f or 0:00:01:12".to_owned());
    }
    if text.chars().count() > MAX_ENTRY_CHARS {
        return Err(format!("a time is at most {MAX_ENTRY_CHARS} characters"));
    }
    let (sign, body) = match text.chars().next() {
        Some('+') => (Some(1.0), &text[1..]),
        Some('-') => (Some(-1.0), &text[1..]),
        Some('\u{2212}') => (Some(-1.0), &text['\u{2212}'.len_utf8()..]),
        _ => (None, text),
    };
    let amount_ms = amount_ms(body.trim(), context).ok_or_else(|| format!("\"{text}\" is not a time"))?;
    let time_ms = match sign {
        Some(sign) => context.playhead_ms + sign * amount_ms,
        None => amount_ms,
    };
    if time_ms.is_finite() { Ok(time_ms) } else { Err(format!("\"{text}\" is not a time")) }
}

/// A length of time as written, in milliseconds.
fn amount_ms(body: &str, context: &EntryContext) -> Option<f32> {
    let fps = context.fps.max(1.0);
    if body.contains(':') {
        return timecode_ms(body, fps);
    }
    let frame_ms = 1_000.0 / fps;
    let (number, unit_ms) = if let Some(number) = body.strip_suffix("ms") {
        (number, 1.0)
    } else if let Some(number) = body.strip_suffix('s') {
        (number, 1_000.0)
    } else if let Some(number) = body.strip_suffix('f') {
        (number, frame_ms)
    } else {
        let bare_ms = if context.units == TimeUnits::Time { 1_000.0 } else { frame_ms };
        (body, bare_ms)
    };
    let value = plain_number(number.trim())?;
    Some(value * unit_ms)
}

/// `1:12` or `0:00:01:12`: fields from the right are frames, seconds, minutes and hours.
fn timecode_ms(body: &str, fps: f32) -> Option<f32> {
    let fields: Vec<&str> = body.split(':').collect();
    if fields.len() > 4 {
        return None;
    }
    let fps_whole = fps.round().max(1.0);
    let mut frames = 0.0_f64;
    // The weight of each field from the right, in frames: 1, one second, one minute, one hour.
    let weights = [1.0, f64::from(fps_whole), f64::from(fps_whole) * 60.0, f64::from(fps_whole) * 3_600.0];
    for (field, weight) in fields.iter().rev().zip(weights) {
        let field = field.trim();
        if field.is_empty() || !field.bytes().all(|byte| byte.is_ascii_digit()) || field.len() > 9 {
            return None;
        }
        frames += field.parse::<f64>().ok()? * weight;
    }
    Some((frames * 1_000.0 / f64::from(fps_whole)) as f32)
}

/// A non-negative decimal number: digits with at most one point. Refuses `inf`, `nan`, exponents and signs.
fn plain_number(text: &str) -> Option<f32> {
    let is_plain = !text.is_empty()
        && text.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.')
        && text.bytes().filter(|byte| *byte == b'.').count() <= 1
        && text.bytes().any(|byte| byte.is_ascii_digit());
    if !is_plain {
        return None;
    }
    text.parse::<f32>().ok().filter(|value| value.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(units: TimeUnits) -> EntryContext {
        EntryContext { playhead_ms: 1_000.0, fps: 24.0, units }
    }

    fn parse(text: &str, units: TimeUnits) -> Result<f32, String> {
        parse_entry(text, &context(units))
    }

    #[test]
    fn a_time_reads_in_the_unit_the_user_picked() {
        assert_eq!(format_time(1_500.0, 24.0, TimeUnits::Timecode), "0:00:01:12");
        assert_eq!(format_time(1_500.0, 24.0, TimeUnits::Frames), "36");
        assert_eq!(format_time(1_500.0, 24.0, TimeUnits::Time), "1.5 s");
        assert_eq!(format_time(0.0, 24.0, TimeUnits::Time), "0 s");
        assert_eq!(format_time(2_000.0, 24.0, TimeUnits::Time), "2 s");
        assert_eq!(format_time(-5.0, 24.0, TimeUnits::Frames), "0", "a time before the start reads as the start");
    }

    #[test]
    fn typed_times_in_every_form_mean_the_same_instant() {
        for text in ["1.5s", "1500ms", "36f", "0:00:01:12", "1:12", "01:12"] {
            let time = parse(text, TimeUnits::Timecode).unwrap_or_else(|error| panic!("{text}: {error}"));
            assert!((time - 1_500.0).abs() < 0.01, "{text} is {time}");
        }
    }

    #[test]
    fn a_bare_number_follows_the_units() {
        assert!((parse("12", TimeUnits::Frames).unwrap() - 500.0).abs() < 0.01);
        assert!((parse("12", TimeUnits::Timecode).unwrap() - 500.0).abs() < 0.01);
        assert!((parse("2", TimeUnits::Time).unwrap() - 2_000.0).abs() < 0.01);
    }

    #[test]
    fn plus_and_minus_move_from_the_playhead() {
        assert!((parse("+10", TimeUnits::Frames).unwrap() - (1_000.0 + 10.0 * 1_000.0 / 24.0)).abs() < 0.01);
        assert!((parse("-0.5s", TimeUnits::Frames).unwrap() - 500.0).abs() < 0.01);
        assert!((parse("\u{2212}0.5s", TimeUnits::Frames).unwrap() - 500.0).abs() < 0.01);
        assert!((parse("+1:00", TimeUnits::Timecode).unwrap() - 2_000.0).abs() < 0.01);
    }

    #[test]
    fn bad_times_are_refused_and_never_panic() {
        let long = "9".repeat(100);
        let cases = [
            "",
            " ",
            "abc",
            "1..2s",
            "--3",
            "+",
            "-",
            "s",
            "1e5",
            "inf",
            "nan",
            "infs",
            "1:2:3:4:5",
            "1::2",
            "a:b",
            "é",
            "1é",
            "+é",
            "\u{2212}",
            long.as_str(),
            "99999999999:00",
            ":",
            "1:-2",
            "0x10",
        ];
        for text in cases {
            assert!(parse(text, TimeUnits::Timecode).is_err(), "{text:?} was accepted");
        }
    }

    #[test]
    fn a_huge_value_is_still_a_finite_time_for_the_caller_to_clamp() {
        let time = parse("999999999s", TimeUnits::Time).unwrap();
        assert!(time.is_finite());
    }
}
