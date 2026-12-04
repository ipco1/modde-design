//! CSS values for the web import (I7.4): lengths (with `calc()`), colours, gradients, shadows, font families and
//! weights, and grid tracks, each read from text a page wrote. Every function returns `None` for what it doesn't
//! understand; none panics, and the nesting of `calc()` and of `var()` is bounded.

use super::css::{split_top_level, split_words};
use crate::design_tree::spec::TrackValue;
use crate::model::Rgba;
use crate::paint::{FillKind, GradientStop};

/// What `1rem` is.
pub const ROOT_FONT_SIZE: f32 = 16.0;
/// The window `vw` and `vh` are measured against, and the page width an import lays out for by default (CSS px).
pub const VIEWPORT_WIDTH: f32 = 1280.0;
pub const VIEWPORT_HEIGHT: f32 = 800.0;
/// Deepest parenthesis nesting `calc()` reads.
const MAX_CALC_DEPTH: usize = 12;
/// Most `var()` substitutions in one value, so `--a: var(--a)` ends.
const MAX_VAR_SUBSTITUTIONS: usize = 64;
/// Most grid tracks a `repeat()` makes.
const MAX_TRACKS: usize = 48;
/// Most stops a gradient keeps (the paint model's own limit).
const MAX_STOPS: usize = crate::paint::MAX_STOPS;
/// A border keyword's width (CSS px).
const THIN: f32 = 1.0;
const MEDIUM: f32 = 3.0;
const THICK: f32 = 5.0;

/// A length: `px` plus `percent` per cent of whatever the property is measured against (`calc(100% - 32px)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Length {
    pub px: f32,
    pub percent: f32,
}

impl Length {
    pub const ZERO: Length = Length { px: 0.0, percent: 0.0 };

    pub fn pixels(px: f32) -> Length {
        Length { px, percent: 0.0 }
    }

    /// In CSS px, given what 100 % is (`None` when that isn't known and the length needs it).
    pub fn resolve(self, basis: Option<f32>) -> Option<f32> {
        if self.percent == 0.0 {
            return Some(self.px);
        }
        basis.map(|basis| self.px + basis * self.percent / 100.0)
    }

    /// Whether the length is only a share of the parent (`100%`, `50%`).
    pub fn is_percent(self) -> bool {
        self.percent != 0.0 && self.px == 0.0
    }
}

/// What `em` is, for the property being read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Units {
    pub font_size: f32,
}

/// A length token: `12px`, `1.5rem`, `2em`, `50%`, `10vw`, `0`, or a `calc()`. `auto` and keywords are `None`.
pub fn length(text: &str, units: Units) -> Option<Length> {
    let text = text.trim();
    if let Some(inner) = function_arguments(text, "calc") {
        let value = CalcParser { units, text: inner, position: 0 }.parse_expression(0)?;
        return (!value.is_number || value.px == 0.0).then_some(Length { px: value.px, percent: value.percent });
    }
    if let Some(inner) = function_arguments(text, "clamp") {
        // ponytail: clamp(min, preferred, max) reads as its preferred value; the bounds need a real layout.
        let parts = split_top_level(inner, ',');
        return parts.get(1).and_then(|preferred| length(preferred, units));
    }
    for name in ["min", "max"] {
        if let Some(inner) = function_arguments(text, name) {
            let parts: Vec<Option<Length>> = split_top_level(inner, ',').iter().map(|part| length(part, units)).collect();
            let known: Vec<Length> = parts.iter().flatten().copied().filter(|found| found.percent == 0.0).collect();
            let pick = |a: &Length, b: &Length| if name == "min" { a.px <= b.px } else { a.px >= b.px };
            let best = known.iter().copied().reduce(|best, next| if pick(&best, &next) { best } else { next });
            return best.or_else(|| parts.first().copied().flatten());
        }
    }
    let (number, unit) = split_number(text)?;
    let unit = unit.to_ascii_lowercase();
    let px = match unit.as_str() {
        "" if number == 0.0 => 0.0,
        "px" => number,
        "rem" => number * ROOT_FONT_SIZE,
        "em" => number * units.font_size,
        "ch" | "ex" => number * units.font_size * 0.5,
        "pt" => number * 4.0 / 3.0,
        "pc" => number * 16.0,
        "in" => number * 96.0,
        "cm" => number * 96.0 / 2.54,
        "mm" => number * 96.0 / 25.4,
        "vw" => number * VIEWPORT_WIDTH / 100.0,
        "vh" => number * VIEWPORT_HEIGHT / 100.0,
        "vmin" => number * VIEWPORT_HEIGHT.min(VIEWPORT_WIDTH) / 100.0,
        "vmax" => number * VIEWPORT_HEIGHT.max(VIEWPORT_WIDTH) / 100.0,
        "%" => return Some(Length { px: 0.0, percent: number }),
        _ => return None,
    };
    Some(Length::pixels(px))
}

/// A border width: a length or `thin`, `medium`, `thick`.
pub fn border_width(text: &str, units: Units) -> Option<f32> {
    match text.trim().to_ascii_lowercase().as_str() {
        "thin" => Some(THIN),
        "medium" => Some(MEDIUM),
        "thick" => Some(THICK),
        other => length(other, units).and_then(|found| found.resolve(None)),
    }
}

/// A plain number (`1.5`, `0`), as in `flex-grow` and `line-height: 1.4`.
pub fn number(text: &str) -> Option<f32> {
    let (value, unit) = split_number(text.trim())?;
    unit.is_empty().then_some(value)
}

/// `12px` as (12.0, "px"); the number has an optional sign and decimals, no exponent.
fn split_number(text: &str) -> Option<(f32, &str)> {
    let bytes = text.as_bytes();
    let mut end = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        end = 1;
    }
    let digits_start = end;
    while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'.') {
        end += 1;
    }
    if end == digits_start {
        return None;
    }
    let value: f32 = text[..end].parse().ok()?;
    value.is_finite().then(|| (value, &text[end..]))
}

/// The text inside `name( … )` when `text` is exactly one such call.
pub fn function_arguments<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let text = text.trim();
    let head = text.get(..name.len())?;
    if !head.eq_ignore_ascii_case(name) {
        return None;
    }
    let rest = text[name.len()..].trim_start().strip_prefix('(')?;
    rest.trim_end().strip_suffix(')')
}

/// A `calc()` value while it is being read: a length, or a plain number (to scale a length by).
#[derive(Clone, Copy)]
struct Quantity {
    px: f32,
    percent: f32,
    is_number: bool,
}

struct CalcParser<'a> {
    units: Units,
    text: &'a str,
    position: usize,
}

impl CalcParser<'_> {
    fn skip_space(&mut self) {
        while self.text.as_bytes().get(self.position).is_some_and(u8::is_ascii_whitespace) {
            self.position += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_space();
        self.text.as_bytes().get(self.position).copied()
    }

    fn parse_expression(&mut self, depth: usize) -> Option<Quantity> {
        if depth > MAX_CALC_DEPTH {
            return None;
        }
        let mut left = self.parse_term(depth)?;
        while let Some(operator @ (b'+' | b'-')) = self.peek() {
            self.position += 1;
            let right = self.parse_term(depth)?;
            let sign = if operator == b'+' { 1.0 } else { -1.0 };
            left = Quantity {
                px: left.px + sign * right.px,
                percent: left.percent + sign * right.percent,
                is_number: left.is_number && right.is_number,
            };
        }
        if self.peek().is_some() {
            return None;
        }
        Some(left)
    }

    fn parse_term(&mut self, depth: usize) -> Option<Quantity> {
        let mut left = self.parse_factor(depth)?;
        while let Some(operator @ (b'*' | b'/')) = self.peek() {
            self.position += 1;
            let right = self.parse_factor(depth)?;
            left = match operator {
                b'*' if right.is_number => scale(left, right.px),
                b'*' if left.is_number => scale(right, left.px),
                b'/' if right.is_number && right.px != 0.0 => scale(left, 1.0 / right.px),
                _ => return None,
            };
        }
        Some(left)
    }

    fn parse_factor(&mut self, depth: usize) -> Option<Quantity> {
        match self.peek()? {
            b'(' => {
                self.position += 1;
                let close = matching_paren(&self.text[self.position..])?;
                let inner = &self.text[self.position..self.position + close];
                let value = CalcParser { units: self.units, text: inner, position: 0 }.parse_expression(depth + 1)?;
                self.position += close + 1;
                Some(value)
            }
            b'-' if self.text.as_bytes().get(self.position + 1).is_some_and(|next| *next == b'(' || *next == b' ') => {
                self.position += 1;
                let value = self.parse_factor(depth)?;
                Some(scale(value, -1.0))
            }
            _ => {
                let rest = &self.text[self.position..];
                let end = rest
                    .find(|c: char| c.is_whitespace() || matches!(c, '+' | '*' | '/' | '(' | ')') && c != '%')
                    .map(|found| if found == 0 { 1 } else { found })
                    .unwrap_or(rest.len());
                // A sign belongs to the number it starts (`-4px`); `+` and `-` between terms have spaces around them.
                let token = &rest[..end];
                self.position += end;
                let units = self.units;
                match number(token) {
                    Some(plain) => Some(Quantity { px: plain, percent: 0.0, is_number: true }),
                    None => length(token, units).map(|found| Quantity { px: found.px, percent: found.percent, is_number: false }),
                }
            }
        }
    }
}

fn scale(value: Quantity, factor: f32) -> Quantity {
    Quantity { px: value.px * factor, percent: value.percent * factor, is_number: value.is_number }
}

/// The index of the `)` that closes a `(` just before `text`.
fn matching_paren(text: &str) -> Option<usize> {
    let mut depth = 1usize;
    for (index, character) in text.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

/// A colour: any CSS colour, `transparent`, or `currentcolor` (`current`).
pub fn color(text: &str, current: Rgba) -> Option<Rgba> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("currentcolor") {
        return Some(current);
    }
    crate::color::css::parse(text)
}

/// `var(--a, fallback)` replaced by the custom property's value (or the fallback), as many times as it appears.
/// `lookup` gives a custom property by name (with its `--`). A reference that can't be filled is left out as an
/// empty value, which makes the declaration invalid.
pub fn substitute_variables(value: &str, lookup: &dyn Fn(&str) -> Option<String>) -> String {
    let mut text = value.to_owned();
    for _ in 0..MAX_VAR_SUBSTITUTIONS {
        let Some(start) = find_ignoring_case(&text, "var(") else { break };
        let after = &text[start + 4..];
        let Some(close) = matching_paren(after) else {
            text.truncate(start);
            break;
        };
        let inner = &after[..close];
        let (name, fallback) = match inner.split_once(',') {
            Some((name, fallback)) => (name.trim(), Some(fallback.trim())),
            None => (inner.trim(), None),
        };
        let replacement = lookup(name).or_else(|| fallback.map(str::to_owned)).unwrap_or_default();
        text = format!("{}{}{}", &text[..start], replacement, &text[start + 4 + close + 1..]);
    }
    if find_ignoring_case(&text, "var(").is_some() {
        return String::new();
    }
    text
}

fn find_ignoring_case(haystack: &str, needle: &str) -> Option<usize> {
    haystack.as_bytes().windows(needle.len()).position(|window| window.eq_ignore_ascii_case(needle.as_bytes()))
}

/// The first family of a `font-family` list that isn't a generic one; a leading `monospace` is the bundled mono.
pub fn font_family(text: &str) -> Option<String> {
    const GENERIC: &[&str] = &[
        "serif",
        "sans-serif",
        "system-ui",
        "ui-sans-serif",
        "ui-serif",
        "cursive",
        "fantasy",
        "-apple-system",
        "blinkmacsystemfont",
        "inherit",
        "initial",
        "unset",
    ];
    const MONO: &[&str] = &["monospace", "ui-monospace"];
    for family in split_top_level(text, ',') {
        let name = family.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        let lower = name.to_ascii_lowercase();
        if name.is_empty() || GENERIC.contains(&lower.as_str()) {
            continue;
        }
        if MONO.contains(&lower.as_str()) {
            return Some("Geist Mono".to_owned());
        }
        return Some(name.chars().filter(|c| !matches!(c, '"' | '\\' | '<' | '>')).collect());
    }
    None
}

/// A font weight, 100–900.
pub fn font_weight(text: &str, parent: u16) -> Option<u16> {
    let text = text.trim().to_ascii_lowercase();
    let weight = match text.as_str() {
        "normal" => 400,
        "bold" => 700,
        "bolder" => i32::from(parent) + 300,
        "lighter" => i32::from(parent) - 300,
        other => number(other)?.round() as i32,
    };
    Some(weight.clamp(100, 900) as u16)
}

/// The 90°-turn angle `deg`, `turn`, `rad` or `grad` names, in degrees.
pub fn angle(text: &str) -> Option<f32> {
    let (value, unit) = split_number(text.trim())?;
    match unit.to_ascii_lowercase().as_str() {
        "deg" | "" if unit.is_empty() && value != 0.0 => None,
        "deg" | "" => Some(value),
        "turn" => Some(value * 360.0),
        "rad" => Some(value.to_degrees()),
        "grad" => Some(value * 0.9),
        _ => None,
    }
}

/// A gradient: `linear-gradient`, `radial-gradient` or `conic-gradient` (and the `repeating-` forms, read as plain).
/// Angles are the model's (0 is left to right), stops run 0–1.
pub fn gradient(text: &str, current: Rgba) -> Option<FillKind> {
    let text = text.trim();
    let open = text.find('(')?;
    let name = text[..open].trim().to_ascii_lowercase();
    let name = name.strip_prefix("repeating-").unwrap_or(&name);
    let arguments = text[open + 1..].trim_end().strip_suffix(')')?;
    let parts = split_top_level(arguments, ',');
    let first = parts.first()?.trim();
    match name {
        "linear-gradient" => {
            let (css_angle, skip) = match linear_direction(first) {
                Some(css_angle) => (css_angle, 1),
                None => (180.0, 0),
            };
            let stops = stops(&parts[skip..], current)?;
            Some(FillKind::Linear { angle_degrees: css_angle - 90.0, stops })
        }
        "radial-gradient" => {
            let skip = usize::from(stop_of(first, current).is_none());
            Some(FillKind::Radial { stops: stops(&parts[skip..], current)? })
        }
        "conic-gradient" => {
            let is_setup = first.starts_with("from ") || first.starts_with("at ");
            let from = first
                .strip_prefix("from ")
                .and_then(|rest| rest.split_whitespace().next())
                .and_then(angle)
                .unwrap_or(0.0);
            let stops = stops(&parts[usize::from(is_setup)..], current)?;
            Some(FillKind::Angular { angle_degrees: from - 90.0, stops })
        }
        _ => None,
    }
}

/// The CSS angle (0 is up, clockwise) of a linear gradient's first argument, when it is one.
fn linear_direction(first: &str) -> Option<f32> {
    let lower = first.to_ascii_lowercase();
    if let Some(sides) = lower.strip_prefix("to ") {
        let mut words: Vec<&str> = sides.split_whitespace().collect();
        words.sort_unstable();
        return Some(match words.as_slice() {
            ["top"] => 0.0,
            ["right"] => 90.0,
            ["bottom"] => 180.0,
            ["left"] => 270.0,
            ["right", "top"] => 45.0,
            ["bottom", "right"] => 135.0,
            ["bottom", "left"] => 225.0,
            ["left", "top"] => 315.0,
            _ => return None,
        });
    }
    angle(&lower).or_else(|| (lower == "0").then_some(0.0))
}

/// One colour stop: a colour and up to two positions.
fn stop_of(text: &str, current: Rgba) -> Option<Vec<(Rgba, Option<f32>)>> {
    let words = split_words(text);
    let color_at = words.iter().position(|word| color(word, current).is_some())?;
    let found = color(words[color_at], current)?;
    let positions: Vec<Option<f32>> = words
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != color_at)
        .map(|(_, word)| word.strip_suffix('%').and_then(|percent| percent.parse::<f32>().ok()).map(|v| v / 100.0))
        .collect();
    if positions.is_empty() {
        return Some(vec![(found, None)]);
    }
    Some(positions.into_iter().map(|position| (found, position)).collect())
}

/// Stops from the comma-separated parts, with the ones that have no position spread evenly. Needs two.
fn stops(parts: &[&str], current: Rgba) -> Option<Vec<GradientStop>> {
    let mut listed: Vec<(Rgba, Option<f32>)> = Vec::new();
    for part in parts {
        listed.extend(stop_of(part.trim(), current)?);
    }
    if listed.len() < 2 {
        return None;
    }
    listed.truncate(MAX_STOPS);
    let count = listed.len();
    if listed[0].1.is_none() {
        listed[0].1 = Some(0.0);
    }
    if listed[count - 1].1.is_none() {
        listed[count - 1].1 = Some(1.0);
    }
    let mut at = 0;
    while at < count {
        if listed[at].1.is_some() {
            at += 1;
            continue;
        }
        let before = listed[at - 1].1.unwrap_or(0.0);
        let run_end = (at..count).find(|index| listed[*index].1.is_some()).unwrap_or(count - 1);
        let after = listed[run_end].1.unwrap_or(1.0).max(before);
        let steps = (run_end - at + 1) as f32;
        for (offset, entry) in listed[at..run_end].iter_mut().enumerate() {
            entry.1 = Some(before + (after - before) * (offset + 1) as f32 / steps);
        }
        at = run_end;
    }
    let mut floor = 0.0f32;
    Some(
        listed
            .into_iter()
            .map(|(stop_color, position)| {
                floor = position.unwrap_or(floor).clamp(0.0, 1.0).max(floor);
                GradientStop::new(floor, stop_color)
            })
            .collect(),
    )
}

/// One `box-shadow`: offset, blur, spread, colour, and whether it is inside the box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParsedShadow {
    pub is_inset: bool,
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Rgba,
}

/// The shadows of a `box-shadow` value (`none` is an empty list). A shadow without two lengths is left out.
pub fn shadows(text: &str, units: Units, current: Rgba) -> Vec<ParsedShadow> {
    let mut found = Vec::new();
    if text.trim().eq_ignore_ascii_case("none") {
        return found;
    }
    for part in split_top_level(text, ',') {
        let mut shadow =
            ParsedShadow { is_inset: false, x: 0.0, y: 0.0, blur: 0.0, spread: 0.0, color: current };
        let mut lengths = Vec::new();
        for word in split_words(part) {
            if word.eq_ignore_ascii_case("inset") {
                shadow.is_inset = true;
            } else if let Some(shadow_color) = color(word, current) {
                shadow.color = shadow_color;
            } else if let Some(pixels) = length(word, units).and_then(|found| found.resolve(None)) {
                lengths.push(pixels);
            }
        }
        if !(2..=4).contains(&lengths.len()) {
            continue;
        }
        shadow.x = lengths[0];
        shadow.y = lengths[1];
        shadow.blur = lengths.get(2).copied().unwrap_or(0.0).max(0.0);
        shadow.spread = lengths.get(3).copied().unwrap_or(0.0);
        found.push(shadow);
    }
    found
}

/// Grid tracks from `grid-template-columns` or `-rows`: `240px 1fr minmax(0, 2fr) auto`, `repeat(3, 1fr)`.
/// `available` is what a percentage is a share of. A track list that can't be read (`repeat(auto-fill, …)`) is
/// `None`.
pub fn tracks(text: &str, units: Units, available: Option<f32>) -> Option<Vec<TrackValue>> {
    let mut found = Vec::new();
    for word in split_words(text) {
        if word.starts_with('[') {
            continue;
        }
        if let Some(inner) = function_arguments(word, "repeat") {
            let (count, body) = inner.split_once(',')?;
            let count: usize = count.trim().parse().ok()?;
            let one = tracks(body, units, available)?;
            for _ in 0..count.min(MAX_TRACKS) {
                found.extend(one.iter().cloned());
            }
        } else if let Some(inner) = function_arguments(word, "minmax") {
            let (_, max) = inner.split_once(',')?;
            found.extend(tracks(max, units, available)?);
        } else {
            found.push(track(word, units, available)?);
        }
        if found.len() > MAX_TRACKS {
            return None;
        }
    }
    (!found.is_empty()).then_some(found)
}

fn track(word: &str, units: Units, available: Option<f32>) -> Option<TrackValue> {
    let lower = word.to_ascii_lowercase();
    if let Some(share) = lower.strip_suffix("fr") {
        let share: f32 = share.parse().ok()?;
        return (share > 0.0).then(|| TrackValue::Text(format!("{share}fr")));
    }
    if matches!(lower.as_str(), "auto" | "min-content" | "max-content") || lower.starts_with("fit-content") {
        return Some(TrackValue::Text("hug".to_owned()));
    }
    let size = length(&lower, units)?;
    match size.resolve(available) {
        Some(pixels) => Some(TrackValue::Size(pixels.max(0.0))),
        None => Some(TrackValue::Text("1fr".to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNITS: Units = Units { font_size: 16.0 };

    fn px(text: &str) -> Option<f32> {
        length(text, UNITS).and_then(|found| found.resolve(Some(1000.0)))
    }

    #[test]
    fn lengths_read_units_percentages_and_calc() {
        assert_eq!(px("12px"), Some(12.0));
        assert_eq!(px("1.5rem"), Some(24.0));
        assert_eq!(px("2em"), Some(32.0));
        assert_eq!(px("50%"), Some(500.0));
        assert_eq!(px("0"), Some(0.0));
        assert_eq!(px("calc(100% - 32px)"), Some(968.0));
        assert_eq!(px("calc(2 * (8px + 4px))"), Some(24.0));
        assert_eq!(px("clamp(1rem, 5%, 3rem)"), Some(50.0));
        assert_eq!(px("min(10px, 20px)"), Some(10.0));
        assert_eq!(px("auto"), None);
        assert_eq!(px("12"), None, "a bare number is not a length");
        assert_eq!(px("calc(1px +)"), None);
        assert_eq!(px(&format!("calc({})", "(".repeat(200))), None);
    }

    #[test]
    fn variables_are_substituted_with_fallbacks_and_loops_end() {
        let lookup = |name: &str| (name == "--a").then(|| "12px".to_owned());
        assert_eq!(substitute_variables("var(--a)", &lookup), "12px");
        assert_eq!(substitute_variables("1px var(--b, 4px) var(--a)", &lookup), "1px 4px 12px");
        assert_eq!(substitute_variables("var(--missing)", &lookup), "");
        let looping = |_: &str| Some("var(--x)".to_owned());
        assert_eq!(substitute_variables("var(--x)", &looping), "");
    }

    #[test]
    fn gradients_keep_their_stops_and_turn_css_angles_into_the_models() {
        let black = Rgba::rgb(0, 0, 0);
        let Some(FillKind::Linear { angle_degrees, stops }) =
            gradient("linear-gradient(90deg, #ff0000, rgb(0 0 255) 50%, #00ff00)", black)
        else {
            panic!("linear")
        };
        assert_eq!(angle_degrees, 0.0, "CSS 90deg runs left to right, the model's 0");
        assert_eq!(stops.len(), 3);
        assert_eq!(stops[1].at, 0.5);
        assert_eq!(stops[0].at, 0.0);
        assert_eq!(stops[2].at, 1.0);
        let Some(FillKind::Linear { angle_degrees, .. }) = gradient("linear-gradient(to bottom, red, blue)", black)
        else {
            panic!("to bottom")
        };
        assert_eq!(angle_degrees, 90.0);
        assert!(matches!(gradient("radial-gradient(circle at 50% 50%, red, blue)", black), Some(FillKind::Radial { .. })));
        let Some(FillKind::Angular { angle_degrees, .. }) = gradient("conic-gradient(from 90deg, red, blue)", black)
        else {
            panic!("conic")
        };
        assert_eq!(angle_degrees, 0.0);
        assert!(gradient("linear-gradient(red)", black).is_none());
    }

    #[test]
    fn shadows_read_offsets_blur_spread_colour_and_inset() {
        let black = Rgba::rgb(0, 0, 0);
        let found = shadows("0 4px 8px rgba(0,0,0,0.25), inset 0 0 0 2px #fff", UNITS, black);
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].y, found[0].blur, found[0].is_inset), (4.0, 8.0, false));
        assert_eq!(found[0].color.0[3], 64);
        assert!(found[1].is_inset);
        assert_eq!(found[1].spread, 2.0);
        assert!(shadows("none", UNITS, black).is_empty());
    }

    #[test]
    fn fonts_weights_and_tracks() {
        assert_eq!(font_family("\"Inter\", sans-serif").as_deref(), Some("Inter"));
        assert_eq!(font_family("system-ui, sans-serif"), None);
        assert_eq!(font_family("ui-monospace, Menlo").as_deref(), Some("Geist Mono"));
        assert_eq!(font_weight("bold", 400), Some(700));
        assert_eq!(font_weight("bolder", 400), Some(700));
        assert_eq!(font_weight("1000", 400), Some(900));
        let found = tracks("repeat(2, minmax(0, 1fr)) 240px auto", UNITS, Some(1000.0)).unwrap();
        assert_eq!(
            found,
            vec![
                TrackValue::Text("1fr".into()),
                TrackValue::Text("1fr".into()),
                TrackValue::Size(240.0),
                TrackValue::Text("hug".into())
            ]
        );
        assert!(tracks("repeat(auto-fill, 100px)", UNITS, None).is_none());
    }
}
