//! What a cell's text means for its column's type (DR5.14.2), and regional formats (DR5.14.7).
//!
//! Cells are stored in one canonical form, the same in every region, so a file reads the same everywhere and
//! agents write values without knowing the user's region:
//!
//! | Column type | Stored as | Example |
//! |:--|:--|:--|
//! | text | Markdown (DR6), one line | `**Wide** shot` |
//! | number, currency | a number with a `.` decimal point | `1234.5` |
//! | percent | the fraction | `0.25` is 25 % |
//! | date and time | `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM` | `2026-11-22T21:30` |
//! | duration | seconds | `5400` is 1:30 |
//! | checkbox | `true` (unchecked is empty) | |
//! | rating | stars, 0 to [`MAX_RATING`] | `4` |
//! | status | the name of one choice | `Done` |
//! | tags | choice names joined by `, ` | `Night, Exterior` |
//! | person | person ids joined by `,` | `1,4` |
//! | URL, email, phone | as typed | `https://example.com` |
//! | document | empty (the row's page is `TableRow::page`) | |
//!
//! A value that doesn't fit its type stays as typed and the card marks it. A value starting with `=` is a formula
//! (`crate::formula`).
//!
//! [`parse_typed`] reads what a user typed in their region into that form; [`canonicalize`] is the smaller cleanup
//! `table_cell_set` applies to every value. The `format_*` functions write values for a region.

use super::ColumnKind;
use crate::formula::Value;
use crate::kinds::{is_date, is_date_time, is_web_url};
use crate::project_info::Person;
use crate::richtext;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Stars of a rating column.
pub const MAX_RATING: u8 = 5;
/// Decimals shown at most for a number that has more (`1/3` shows `0.333333`).
const MAX_SHOWN_DECIMALS: usize = 6;
/// Digits a phone number needs at least.
const MIN_PHONE_DIGITS: usize = 5;
/// Separator of tag names in a tags cell.
pub const TAG_SEPARATOR: &str = ", ";

/// A region's formats for numbers, currency and dates (DR5.14.7). Serialized as its locale tag (`"es-MX"`).
// ponytail: a fixed list of common regions; add more here, or read them from a locale database if users ask.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum Region {
    #[default]
    #[serde(rename = "en-US")]
    EnUs,
    #[serde(rename = "en-GB")]
    EnGb,
    #[serde(rename = "es-ES")]
    EsEs,
    #[serde(rename = "es-MX")]
    EsMx,
    #[serde(rename = "de-DE")]
    DeDe,
    #[serde(rename = "fr-FR")]
    FrFr,
    #[serde(rename = "pt-BR")]
    PtBr,
    #[serde(rename = "ja-JP")]
    JaJp,
}

/// Order of day, month and year in a written date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DateOrder {
    MonthDayYear,
    DayMonthYear,
    YearMonthDay,
}

impl Region {
    pub const ALL: [Region; 8] = [
        Region::EnUs,
        Region::EnGb,
        Region::EsEs,
        Region::EsMx,
        Region::DeDe,
        Region::FrFr,
        Region::PtBr,
        Region::JaJp,
    ];

    /// The locale tag, as stored: `es-MX`.
    pub fn tag(self) -> &'static str {
        match self {
            Region::EnUs => "en-US",
            Region::EnGb => "en-GB",
            Region::EsEs => "es-ES",
            Region::EsMx => "es-MX",
            Region::DeDe => "de-DE",
            Region::FrFr => "fr-FR",
            Region::PtBr => "pt-BR",
            Region::JaJp => "ja-JP",
        }
    }

    /// The region of a POSIX or BCP 47 locale (`es_MX.UTF-8`, `de-DE`, `fr`). A language alone picks its first
    /// region in [`Region::ALL`].
    pub fn from_locale(locale: &str) -> Option<Region> {
        let name = locale.split(['.', '@']).next().unwrap_or("").replace('_', "-");
        let lower = name.to_ascii_lowercase();
        if let Some(region) = Region::ALL.into_iter().find(|region| region.tag().to_ascii_lowercase() == lower) {
            return Some(region);
        }
        let language = lower.split('-').next().unwrap_or("");
        Region::ALL.into_iter().find(|region| region.tag()[..2] == *language)
    }

    pub fn decimal_mark(self) -> char {
        match self {
            Region::EnUs | Region::EnGb | Region::EsMx | Region::JaJp => '.',
            Region::EsEs | Region::DeDe | Region::FrFr | Region::PtBr => ',',
        }
    }

    fn group_mark(self) -> char {
        match self {
            Region::EnUs | Region::EnGb | Region::EsMx | Region::JaJp => ',',
            Region::EsEs | Region::DeDe | Region::PtBr => '.',
            // A narrow no-break space, as French writes thousands.
            Region::FrFr => '\u{202F}',
        }
    }

    fn date_order(self) -> DateOrder {
        match self {
            Region::EnUs => DateOrder::MonthDayYear,
            Region::JaJp => DateOrder::YearMonthDay,
            Region::EnGb | Region::EsEs | Region::EsMx | Region::DeDe | Region::FrFr | Region::PtBr => {
                DateOrder::DayMonthYear
            }
        }
    }

    fn date_separator(self) -> char {
        match self {
            Region::DeDe => '.',
            Region::EnUs | Region::EnGb | Region::EsEs | Region::EsMx | Region::FrFr | Region::PtBr | Region::JaJp => {
                '/'
            }
        }
    }

    fn uses_12_hour_clock(self) -> bool {
        self == Region::EnUs
    }

    /// The currency a currency column uses when it doesn't name one (ISO 4217).
    pub fn currency(self) -> &'static str {
        match self {
            Region::EnUs => "USD",
            Region::EnGb => "GBP",
            Region::EsEs | Region::DeDe | Region::FrFr => "EUR",
            Region::EsMx => "MXN",
            Region::PtBr => "BRL",
            Region::JaJp => "JPY",
        }
    }

    /// The symbol goes after the amount (`12,50 €`).
    fn puts_currency_after(self) -> bool {
        matches!(self, Region::EsEs | Region::DeDe | Region::FrFr)
    }

    /// A space before `%` (`25 %`).
    fn spaces_percent(self) -> bool {
        matches!(self, Region::EsEs | Region::DeDe | Region::FrFr)
    }
}

/// Symbol and decimals of an ISO 4217 code. Unknown codes show the code itself.
fn currency_style(code: &str) -> (&str, usize) {
    match code {
        "USD" | "MXN" | "CAD" | "AUD" => ("$", 2),
        "EUR" => ("€", 2),
        "GBP" => ("£", 2),
        "JPY" => ("¥", 0),
        "BRL" => ("R$", 2),
        other => (other, 2),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Reading values

/// A canonical number (`.` decimal point, no grouping).
pub fn number(stored: &str) -> Option<f64> {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|number| number.is_finite())
}

/// A checkbox cell is checked.
pub fn is_checked(stored: &str) -> bool {
    stored.trim().eq_ignore_ascii_case("true")
}

/// Stars of a rating cell, `None` when it isn't a rating.
pub fn rating(stored: &str) -> Option<u8> {
    let stars = number(stored)?;
    if stars.fract() == 0.0 && (0.0..=f64::from(MAX_RATING)).contains(&stars) { Some(stars as u8) } else { None }
}

/// The names in a tags cell.
pub fn tags(stored: &str) -> impl Iterator<Item = &str> {
    stored.split(',').map(str::trim).filter(|name| !name.is_empty())
}

/// The person ids in a person cell; `None` when one isn't an id.
pub fn people(stored: &str) -> Option<Vec<crate::ids::PersonId>> {
    stored
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(|id| id.parse::<u64>().ok().map(crate::ids::PersonId))
        .collect()
}

/// Whether a stored value fits its column's type (an empty cell always does). A formula is checked by its result.
pub fn is_valid(kind: ColumnKind, options: &[super::ChoiceOption], stored: &str) -> bool {
    let value = stored.trim();
    if value.is_empty() || value.starts_with('=') {
        return true;
    }
    let is_option = |name: &str| options.iter().any(|option| option.name == name);
    match kind {
        ColumnKind::Text | ColumnKind::Document => true,
        ColumnKind::Number | ColumnKind::Currency | ColumnKind::Percent | ColumnKind::Duration => {
            number(value).is_some()
        }
        ColumnKind::DateTime => is_date(value) || is_date_time(value),
        ColumnKind::Checkbox => is_checked(value),
        ColumnKind::Rating => rating(value).is_some(),
        ColumnKind::Status => is_option(value),
        ColumnKind::Tags => tags(value).all(is_option),
        ColumnKind::Person => people(value).is_some(),
        ColumnKind::Url => is_web_url(value),
        ColumnKind::Email => is_email(value),
        ColumnKind::Phone => is_phone(value),
    }
}

/// `name@host.tld`, without spaces.
pub fn is_email(text: &str) -> bool {
    let Some((name, host)) = text.split_once('@') else { return false };
    let has_dot_inside = host.trim_matches('.').contains('.');
    !name.is_empty() && has_dot_inside && !text.contains(char::is_whitespace) && !host.contains('@')
}

/// Digits with spaces, dots, dashes, brackets and a leading `+`.
pub fn is_phone(text: &str) -> bool {
    let body = text.strip_prefix('+').unwrap_or(text);
    let is_allowed = |c: char| c.is_ascii_digit() || " .-()".contains(c);
    body.chars().all(is_allowed) && body.chars().filter(char::is_ascii_digit).count() >= MIN_PHONE_DIGITS
}

/// The address a link cell opens: the URL, `mailto:` an email, `tel:` a phone. `None` when the value isn't valid.
pub fn link_target(kind: ColumnKind, stored: &str) -> Option<String> {
    let value = stored.trim();
    match kind {
        ColumnKind::Url if is_web_url(value) => Some(value.to_owned()),
        ColumnKind::Email if is_email(value) => Some(format!("mailto:{value}")),
        ColumnKind::Phone if is_phone(value) => {
            let digits: String = value.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
            Some(format!("tel:{digits}"))
        }
        _ => None,
    }
}

/// A plain (non-formula) cell as a formula reads it. Numbers of number-like columns, and text cells that are a
/// number, are numbers; a checkbox is a boolean; anything else is its plain text.
pub fn value_of(kind: ColumnKind, stored: &str) -> Value {
    if stored.trim().is_empty() {
        return Value::Empty;
    }
    match kind {
        ColumnKind::Number | ColumnKind::Currency | ColumnKind::Percent | ColumnKind::Duration | ColumnKind::Rating => {
            number(stored).map_or_else(|| Value::Text(stored.to_owned()), Value::Number)
        }
        ColumnKind::Checkbox => Value::Bool(is_checked(stored)),
        ColumnKind::Text => {
            let plain = richtext::plain_text(stored);
            number(&plain).map_or(Value::Text(plain), Value::Number)
        }
        ColumnKind::DateTime
        | ColumnKind::Status
        | ColumnKind::Tags
        | ColumnKind::Person
        | ColumnKind::Url
        | ColumnKind::Email
        | ColumnKind::Phone
        | ColumnKind::Document => Value::Text(stored.trim().to_owned()),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Writing values

/// The cleanup `table_cell_set` applies: `25%` in a percent column is `0.25`, `yes`, `x` or `1` in a checkbox
/// column is `true` (and `no`, `0` or `false` empties it), and values of non-text columns are trimmed. Text and
/// formulas are kept as they are.
pub fn canonicalize(kind: ColumnKind, value: &str) -> String {
    if value.starts_with('=') || kind == ColumnKind::Text {
        return value.to_owned();
    }
    let trimmed = value.trim();
    match kind {
        ColumnKind::Percent => match trimmed.strip_suffix('%').and_then(number) {
            Some(percent) => number_text(percent / 100.0),
            None => trimmed.to_owned(),
        },
        ColumnKind::Checkbox => match trimmed.to_ascii_lowercase().as_str() {
            "true" | "yes" | "x" | "1" | "✓" => "true".to_owned(),
            "false" | "no" | "0" | "" => String::new(),
            _ => trimmed.to_owned(),
        },
        _ => trimmed.to_owned(),
    }
}

/// What a user typed into a cell, in their region, read into the stored form (see the module docs). Text that
/// doesn't fit the type is kept as typed. `people` resolves person names (a case-insensitive start of the name).
pub fn parse_typed(column: &super::TableColumn, typed: &str, region: Region, people: &[Person]) -> String {
    let text = typed.trim();
    if typed.starts_with('=') || column.kind == ColumnKind::Text {
        return typed.to_owned();
    }
    let parsed = match column.kind {
        ColumnKind::Number => parse_number(text, region).map(number_text),
        ColumnKind::Currency => parse_number(strip_currency(text, column, region), region).map(number_text),
        ColumnKind::Percent => {
            let body = text.trim_end_matches('%').trim_end();
            parse_number(body, region).map(|percent| number_text(percent / 100.0))
        }
        ColumnKind::DateTime => parse_date_time(text, region),
        ColumnKind::Duration => parse_duration(text, region).map(number_text),
        ColumnKind::Rating => parse_rating(text),
        ColumnKind::Status => match_option(&column.options, text).map(str::to_owned),
        ColumnKind::Tags => {
            let names: Option<Vec<&str>> = tags(text).map(|name| match_option(&column.options, name)).collect();
            names.map(|names| names.join(TAG_SEPARATOR))
        }
        ColumnKind::Person => parse_people(text, people),
        ColumnKind::Url if text.starts_with("www.") => Some(format!("https://{text}")),
        ColumnKind::Checkbox
        | ColumnKind::Url
        | ColumnKind::Email
        | ColumnKind::Phone
        | ColumnKind::Text
        | ColumnKind::Document => None,
    };
    parsed.unwrap_or_else(|| canonicalize(column.kind, text))
}

/// A number written in `region` (`1.234,5` in Spain) or canonically (`1234.5`).
pub fn parse_number(text: &str, region: Region) -> Option<f64> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace() && *c != '\u{202F}').collect();
    if let Some(number) = number(&compact) {
        // A canonical number, unless the region groups with `.` and this looks like `1.234`.
        let is_grouped = region.group_mark() == '.' && compact.contains('.') && !compact.contains(',');
        if !is_grouped || compact.split('.').skip(1).any(|group| group.len() != 3) {
            return Some(number);
        }
    }
    let without_groups: String = compact.chars().filter(|c| *c != region.group_mark()).collect();
    number(&without_groups.replace(region.decimal_mark(), "."))
}

fn strip_currency<'a>(text: &'a str, column: &super::TableColumn, region: Region) -> &'a str {
    let code = column.currency.as_deref().unwrap_or(region.currency());
    let (symbol, _) = currency_style(code);
    let without_symbol = text.trim().trim_start_matches(symbol).trim_end_matches(symbol);
    without_symbol.trim_start_matches(code).trim_end_matches(code).trim()
}

/// `25`, `25.0`, or stars typed as `***`.
fn parse_rating(text: &str) -> Option<String> {
    if !text.is_empty() && text.chars().all(|c| c == '*' || c == '★') {
        let stars = text.chars().count().min(usize::from(MAX_RATING));
        return Some(stars.to_string());
    }
    rating(text).map(|stars| stars.to_string())
}

/// The option whose name is `typed`, or else the first that starts with it (case-insensitive).
pub fn match_option<'a>(options: &'a [super::ChoiceOption], typed: &str) -> Option<&'a str> {
    let lower = typed.trim().to_lowercase();
    if lower.is_empty() {
        return None;
    }
    let exact = options.iter().find(|option| option.name.to_lowercase() == lower);
    let prefix = || options.iter().find(|option| option.name.to_lowercase().starts_with(&lower));
    exact.or_else(prefix).map(|option| option.name.as_str())
}

fn parse_people(text: &str, people: &[Person]) -> Option<String> {
    let mut ids = Vec::new();
    for typed in text.split(',').map(str::trim).filter(|name| !name.is_empty()) {
        let lower = typed.to_lowercase();
        let person = people.iter().find(|person| person.name.to_lowercase() == lower).or_else(|| {
            people.iter().find(|person| person.name.to_lowercase().starts_with(&lower))
        })?;
        ids.push(person.id.0.to_string());
    }
    Some(ids.join(","))
}

/// A date with an optional time, written in `region` (`22/11/2026 21:30`), as `9:30 PM`, or in ISO form.
pub fn parse_date_time(text: &str, region: Region) -> Option<String> {
    let text = text.trim();
    if is_date(text) || is_date_time(text) {
        return Some(text.to_owned());
    }
    let (date_part, time_part) = match text.find([' ', 'T']) {
        Some(split) => (&text[..split], Some(text[split + 1..].trim())),
        None => (text, None),
    };
    let date = parse_date(date_part, region)?;
    match time_part {
        None => Some(date),
        Some(time) => Some(format!("{date}T{}", parse_time(time)?)),
    }
}

fn parse_date(text: &str, region: Region) -> Option<String> {
    let parts: Vec<&str> = text.split(['/', '.', '-']).collect();
    let [first, second, third] = parts.as_slice() else { return None };
    let numbers: Vec<u32> = [first, second, third].iter().map(|part| part.parse().ok()).collect::<Option<_>>()?;
    let (year, month, day) = if first.len() == 4 {
        (numbers[0], numbers[1], numbers[2])
    } else {
        match region.date_order() {
            DateOrder::MonthDayYear => (numbers[2], numbers[0], numbers[1]),
            DateOrder::DayMonthYear | DateOrder::YearMonthDay => (numbers[2], numbers[1], numbers[0]),
        }
    };
    let iso = format!("{year:04}-{month:02}-{day:02}");
    is_date(&iso).then_some(iso)
}

/// `21:30`, `9:30 pm`, `9 PM`.
fn parse_time(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let (clock, offset) = if let Some(body) = lower.strip_suffix("pm") {
        (body.trim(), 12)
    } else if let Some(body) = lower.strip_suffix("am") {
        (body.trim(), 0)
    } else {
        (lower.trim(), -1)
    };
    let (hour, minute) = match clock.split_once(':') {
        Some((hour, minute)) => (hour.parse::<i32>().ok()?, minute.parse::<i32>().ok()?),
        None => (clock.parse::<i32>().ok()?, 0),
    };
    let hour = match offset {
        -1 => hour,
        _ if !(1..=12).contains(&hour) => return None,
        _ => hour % 12 + offset,
    };
    if !(0..24).contains(&hour) || !(0..60).contains(&minute) {
        return None;
    }
    Some(format!("{hour:02}:{minute:02}"))
}

/// Seconds of a typed duration: `1:30` (hours and minutes), `1:30:15`, `90m`, `2h`, `1h 30m`, `45s`, or a plain
/// number of minutes.
pub fn parse_duration(text: &str, region: Region) -> Option<f64> {
    let text = text.trim().to_ascii_lowercase();
    if text.contains(':') {
        let parts: Vec<f64> = text.split(':').map(|part| part.trim().parse::<f64>().ok()).collect::<Option<_>>()?;
        return match parts.as_slice() {
            [hours, minutes] => Some(hours * 3600.0 + minutes * 60.0),
            [hours, minutes, seconds] => Some(hours * 3600.0 + minutes * 60.0 + seconds),
            _ => None,
        };
    }
    if let Some(minutes) = parse_number(&text, region) {
        return Some(minutes * 60.0);
    }
    let mut total = 0.0;
    let mut amount = String::new();
    let mut has_unit = false;
    for character in text.chars().filter(|c| !c.is_whitespace()) {
        let unit_seconds = match character {
            'h' => 3600.0,
            'm' => 60.0,
            's' => 1.0,
            _ => {
                amount.push(character);
                continue;
            }
        };
        total += parse_number(&amount, region)? * unit_seconds;
        amount.clear();
        has_unit = true;
    }
    (has_unit && amount.is_empty()).then_some(total)
}

/// A number in canonical form, without a trailing `.0`.
pub fn number_text(number: f64) -> String {
    let rounded = (number * 1e9).round() / 1e9;
    if rounded.fract() == 0.0 && rounded.abs() < 1e15 {
        return format!("{}", rounded as i64);
    }
    format!("{rounded}")
}

/// A number in `region`, grouped, with `decimals` decimals (or as many as it has, up to six).
pub fn format_number(number: f64, decimals: Option<usize>, region: Region) -> String {
    let fixed = match decimals {
        Some(decimals) => format!("{:.*}", decimals, number.abs()),
        None => {
            let text = format!("{:.*}", MAX_SHOWN_DECIMALS, number.abs());
            let trimmed = text.trim_end_matches('0').trim_end_matches('.');
            trimmed.to_owned()
        }
    };
    let (whole, fraction) = fixed.split_once('.').unwrap_or((&fixed, ""));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push(region.group_mark());
        }
        grouped.push(digit);
    }
    let sign = if number < 0.0 && fixed.chars().any(|c| c != '0' && c != '.') { "-" } else { "" };
    if fraction.is_empty() {
        format!("{sign}{grouped}")
    } else {
        format!("{sign}{grouped}{}{fraction}", region.decimal_mark())
    }
}

/// An amount in `currency` (ISO 4217), written for `region`: `$1,234.50`, `1.234,50 €`.
pub fn format_currency(amount: f64, currency: &str, region: Region) -> String {
    let (symbol, decimals) = currency_style(currency);
    let number = format_number(amount.abs(), Some(decimals), region);
    let sign = if amount < 0.0 { "-" } else { "" };
    if region.puts_currency_after() { format!("{sign}{number} {symbol}") } else { format!("{sign}{symbol}{number}") }
}

/// A fraction as a percent: `0.25` is `25%` (`25 %` in regions that space it).
pub fn format_percent(fraction: f64, region: Region) -> String {
    let number = format_number(fraction * 100.0, None, region);
    if region.spaces_percent() { format!("{number}\u{00A0}%") } else { format!("{number}%") }
}

/// A stored date or date-time, written for `region`: `11/22/2026 9:30 PM`, `22/11/2026 21:30`, `2026/11/22`.
pub fn format_date_time(stored: &str, region: Region) -> Option<String> {
    let (date, time) = match stored.split_once('T') {
        Some((date, time)) => (date, Some(time)),
        None => (stored, None),
    };
    if !is_date(date) {
        return None;
    }
    let (year, month, day) = (&date[0..4], &date[5..7], &date[8..10]);
    let separator = region.date_separator();
    let written = match region.date_order() {
        DateOrder::MonthDayYear => format!("{month}{separator}{day}{separator}{year}"),
        DateOrder::DayMonthYear => format!("{day}{separator}{month}{separator}{year}"),
        DateOrder::YearMonthDay => format!("{year}{separator}{month}{separator}{day}"),
    };
    let Some(time) = time else { return Some(written) };
    if !crate::kinds::is_time(time) {
        return None;
    }
    if !region.uses_12_hour_clock() {
        return Some(format!("{written} {time}"));
    }
    let hour: u32 = time[0..2].parse().ok()?;
    let suffix = if hour < 12 { "AM" } else { "PM" };
    let hour_12 = if hour.is_multiple_of(12) { 12 } else { hour % 12 };
    Some(format!("{written} {hour_12}:{} {suffix}", &time[3..5]))
}

/// Seconds as `h:mm`, or `h:mm:ss` when there are seconds. Negative durations get a `-`.
pub fn format_duration(seconds: f64) -> String {
    let sign = if seconds < 0.0 { "-" } else { "" };
    let total = seconds.abs().round() as u64;
    let (hours, minutes, rest) = (total / 3600, total / 60 % 60, total % 60);
    if rest == 0 { format!("{sign}{hours}:{minutes:02}") } else { format!("{sign}{hours}:{minutes:02}:{rest:02}") }
}

/// A formula's value written for a column of `kind`: numbers in the column's format, booleans as TRUE or FALSE.
pub fn format_value(value: &Value, column: &super::TableColumn, region: Region) -> String {
    match value {
        Value::Empty => String::new(),
        Value::Number(number) => format_number_as(*number, column, region),
        Value::Text(text) => text.clone(),
        Value::Bool(is_true) => if *is_true { "TRUE" } else { "FALSE" }.to_owned(),
        Value::Error(error) => error.code().to_owned(),
    }
}

/// A number in the format of a column of `kind`.
pub fn format_number_as(number: f64, column: &super::TableColumn, region: Region) -> String {
    match column.kind {
        ColumnKind::Currency => {
            format_currency(number, column.currency.as_deref().unwrap_or(region.currency()), region)
        }
        ColumnKind::Percent => format_percent(number, region),
        ColumnKind::Duration => format_duration(number),
        _ => format_number(number, None, region),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::table::{ChoiceOption, TableColumn};
    use crate::ids::PersonId;

    fn column(kind: ColumnKind) -> TableColumn {
        TableColumn { kind, ..TableColumn::named("Column") }
    }

    #[test]
    fn regions_come_from_posix_and_bcp47_locales() {
        assert_eq!(Region::from_locale("es_MX.UTF-8"), Some(Region::EsMx));
        assert_eq!(Region::from_locale("de-DE"), Some(Region::DeDe));
        assert_eq!(Region::from_locale("fr"), Some(Region::FrFr));
        assert_eq!(Region::from_locale("C"), None);
        let json = serde_json::to_string(&Region::EsMx).unwrap();
        assert_eq!(json, "\"es-MX\"");
    }

    #[test]
    fn numbers_and_money_follow_the_region() {
        assert_eq!(format_number(1234567.5, None, Region::EnUs), "1,234,567.5");
        assert_eq!(format_number(1234567.5, None, Region::DeDe), "1.234.567,5");
        assert_eq!(format_number(-0.000_000_1, None, Region::EnUs), "0", "no minus on a rounded zero");
        assert_eq!(format_currency(1234.5, "USD", Region::EnUs), "$1,234.50");
        assert_eq!(format_currency(1234.5, "EUR", Region::EsEs), "1.234,50 €");
        assert_eq!(format_currency(-3.0, "JPY", Region::JaJp), "-¥3");
        assert_eq!(format_percent(0.25, Region::EnUs), "25%");
        assert_eq!(format_percent(0.125, Region::FrFr), "12,5\u{00A0}%");
    }

    #[test]
    fn typed_numbers_are_read_in_the_users_region() {
        assert_eq!(parse_number("1.234,5", Region::EsEs), Some(1234.5));
        assert_eq!(parse_number("1.234", Region::DeDe), Some(1234.0), "a dot groups thousands in Germany");
        assert_eq!(parse_number("1.5", Region::DeDe), Some(1.5), "but a canonical decimal still reads");
        assert_eq!(parse_number("1,234.5", Region::EnUs), Some(1234.5));
        assert_eq!(parse_number("12 345,6", Region::FrFr), Some(12345.6));
        assert_eq!(parse_number("abc", Region::EnUs), None);
        let money = TableColumn { currency: Some("EUR".into()), ..column(ColumnKind::Currency) };
        assert_eq!(parse_typed(&money, "12,50 €", Region::EsEs, &[]), "12.5");
        assert_eq!(parse_typed(&column(ColumnKind::Percent), "25", Region::EnUs, &[]), "0.25");
    }

    #[test]
    fn dates_are_typed_and_shown_in_the_region_and_stored_as_iso() {
        assert_eq!(parse_date_time("11/22/2026", Region::EnUs).as_deref(), Some("2026-11-22"));
        assert_eq!(parse_date_time("22/11/2026 21:30", Region::EsEs).as_deref(), Some("2026-11-22T21:30"));
        assert_eq!(parse_date_time("22.11.2026 9:30 pm", Region::DeDe).as_deref(), Some("2026-11-22T21:30"));
        assert_eq!(parse_date_time("2026-11-22T09:30", Region::EnUs).as_deref(), Some("2026-11-22T09:30"));
        assert_eq!(parse_date_time("31/31/2026", Region::EsEs), None);
        assert_eq!(format_date_time("2026-11-22T21:30", Region::EnUs).as_deref(), Some("11/22/2026 9:30 PM"));
        assert_eq!(format_date_time("2026-11-22T21:30", Region::DeDe).as_deref(), Some("22.11.2026 21:30"));
        assert_eq!(format_date_time("2026-11-22", Region::JaJp).as_deref(), Some("2026/11/22"));
    }

    #[test]
    fn durations_read_clock_and_unit_forms_and_store_seconds() {
        assert_eq!(parse_duration("1:30", Region::EnUs), Some(5400.0));
        assert_eq!(parse_duration("1h 30m", Region::EnUs), Some(5400.0));
        assert_eq!(parse_duration("90", Region::EnUs), Some(5400.0), "a plain number is minutes");
        assert_eq!(parse_duration("45s", Region::EnUs), Some(45.0));
        assert_eq!(parse_duration("soon", Region::EnUs), None);
        assert_eq!(format_duration(5400.0), "1:30");
        assert_eq!(format_duration(3725.0), "1:02:05");
    }

    #[test]
    fn choices_people_and_ratings_resolve_what_was_typed() {
        let options = vec![ChoiceOption::named("To do"), ChoiceOption::named("Done")];
        let status = TableColumn { options: options.clone(), ..column(ColumnKind::Status) };
        assert_eq!(parse_typed(&status, "do", Region::EnUs, &[]), "Done", "a start of a name picks it");
        assert_eq!(parse_typed(&status, "Later", Region::EnUs, &[]), "Later", "an unknown choice stays as typed");
        assert!(!is_valid(ColumnKind::Status, &options, "Later"));
        let tags = TableColumn { options, ..column(ColumnKind::Tags) };
        assert_eq!(parse_typed(&tags, "to, done", Region::EnUs, &[]), "To do, Done");
        let people = [Person { id: PersonId(1), name: "Me".into() }, Person { id: PersonId(4), name: "Ana".into() }];
        assert_eq!(parse_typed(&column(ColumnKind::Person), "ana, me", Region::EnUs, &people), "4,1");
        assert_eq!(parse_typed(&column(ColumnKind::Rating), "***", Region::EnUs, &[]), "3");
        assert!(!is_valid(ColumnKind::Rating, &[], "9"));
    }

    #[test]
    fn links_are_validated_and_open_the_right_scheme() {
        assert_eq!(link_target(ColumnKind::Email, "ana@example.com").as_deref(), Some("mailto:ana@example.com"));
        assert_eq!(link_target(ColumnKind::Phone, "+52 (55) 1234-5678").as_deref(), Some("tel:+525512345678"));
        assert_eq!(link_target(ColumnKind::Url, "javascript:alert(1)"), None);
        assert!(!is_valid(ColumnKind::Email, &[], "ana@"));
        let url = parse_typed(&column(ColumnKind::Url), "www.example.com", Region::EnUs, &[]);
        assert_eq!(url, "https://www.example.com");
    }

    #[test]
    fn canonicalize_cleans_percent_and_checkbox_values_only() {
        assert_eq!(canonicalize(ColumnKind::Percent, "25%"), "0.25");
        assert_eq!(canonicalize(ColumnKind::Checkbox, "yes"), "true");
        assert_eq!(canonicalize(ColumnKind::Checkbox, "no"), "");
        assert_eq!(canonicalize(ColumnKind::Text, "  **a** "), "  **a** ");
        assert_eq!(canonicalize(ColumnKind::Number, "=A1*2"), "=A1*2");
    }

    #[test]
    fn formulas_read_text_cells_that_hold_a_number_as_numbers() {
        assert_eq!(value_of(ColumnKind::Text, "42"), Value::Number(42.0));
        assert_eq!(value_of(ColumnKind::Text, "**Wide**"), Value::Text("Wide".into()));
        assert_eq!(value_of(ColumnKind::Checkbox, "true"), Value::Bool(true));
        assert_eq!(value_of(ColumnKind::Number, ""), Value::Empty);
    }
}
