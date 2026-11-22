//! CSV import and export of a table (DR5.14.8), RFC 4180: fields separated by `,` (or `;` or a tab, detected from
//! the first line), quoted with `"` when they hold a separator, a quote or a line break.

use super::cell::{self, number};
use super::{ColumnKind, Table, TableColumn};
use crate::formula::Value;
use crate::kinds::{is_date, is_date_time};
use crate::richtext;

/// Largest CSV text an import reads (bytes). About 10 000 rows of 20 short fields.
pub const MAX_CSV_BYTES: usize = 2 * 1024 * 1024;
/// Rows and columns an import creates at most, so a pasted file can't make a table the board can't hold.
pub const MAX_IMPORT_ROWS: usize = 10_000;
pub const MAX_IMPORT_COLUMNS: usize = 200;

/// Fields of each record, in order. Line breaks inside quotes stay in the field. Empty lines are skipped.
pub fn parse(text: &str) -> Vec<Vec<String>> {
    let separator = detect_separator(text);
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut is_quoted = false;
    let mut chars = text.trim_start_matches('\u{FEFF}').chars().peekable();
    while let Some(character) = chars.next() {
        if is_quoted {
            match character {
                '"' if chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => is_quoted = false,
                other => field.push(other),
            }
            continue;
        }
        match character {
            '"' if field.is_empty() => is_quoted = true,
            '\r' => {}
            '\n' => end_record(&mut records, &mut record, &mut field),
            other if other == separator => record.push(std::mem::take(&mut field)),
            other => field.push(other),
        }
    }
    end_record(&mut records, &mut record, &mut field);
    records
}

fn end_record(records: &mut Vec<Vec<String>>, record: &mut Vec<String>, field: &mut String) {
    record.push(std::mem::take(field));
    let fields = std::mem::take(record);
    if !(fields.len() == 1 && fields[0].is_empty()) {
        records.push(fields);
    }
}

/// The separator that appears most often in the first line, outside quotes.
fn detect_separator(text: &str) -> char {
    let first_line = text.lines().next().unwrap_or("");
    let count = |separator: char| {
        let mut is_quoted = false;
        first_line
            .chars()
            .filter(|c| {
                if *c == '"' {
                    is_quoted = !is_quoted;
                }
                !is_quoted && *c == separator
            })
            .count()
    };
    [',', ';', '\t'].into_iter().max_by_key(|separator| count(*separator)).filter(|s| count(*s) > 0).unwrap_or(',')
}

/// One field, quoted when it needs to be.
fn field(text: &str) -> String {
    if text.contains([',', ';', '"', '\n', '\r', '\t']) || text.starts_with(' ') || text.ends_with(' ') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// The table as CSV: a header of column names, then one line per row with each cell's value. Formulas are
/// written as their result, text cells as plain text, other cells in their stored form (dates in ISO,
/// numbers with a `.`).
pub fn export(table: &Table) -> String {
    let values = table.evaluate();
    let mut out = String::new();
    let header: Vec<String> = table.columns.iter().map(|column| field(&column.name)).collect();
    out.push_str(&header.join(","));
    out.push_str("\r\n");
    for (row_index, row) in table.rows.iter().enumerate() {
        let fields: Vec<String> = table
            .columns
            .iter()
            .enumerate()
            .map(|(column_index, column)| {
                let stored = row.cells.get(&column.id).map_or("", String::as_str);
                field(&export_value(column, stored, &values[row_index][column_index]))
            })
            .collect();
        out.push_str(&fields.join(","));
        out.push_str("\r\n");
    }
    out
}

fn export_value(column: &TableColumn, stored: &str, value: &Value) -> String {
    if stored.starts_with('=') {
        return match value {
            Value::Number(number) => cell::number_text(*number),
            other => cell::format_value(other, column, cell::Region::EnUs),
        };
    }
    match column.kind {
        ColumnKind::Text => richtext::plain_text(stored),
        _ => stored.to_owned(),
    }
}

/// The type a column of imported values most likely has: number, date, or checkbox when every non-empty value
/// is one, else text.
pub fn guess_kind<'a>(values: impl Iterator<Item = &'a str> + Clone) -> ColumnKind {
    let mut filled = values.filter(|value| !value.trim().is_empty()).peekable();
    if filled.peek().is_none() {
        return ColumnKind::Text;
    }
    let all = |test: fn(&str) -> bool| filled.clone().all(|value| test(value.trim()));
    if all(|value| number(value).is_some()) {
        ColumnKind::Number
    } else if all(|value| is_date(value) || is_date_time(value)) {
        ColumnKind::DateTime
    } else if all(|value| matches!(value.to_ascii_lowercase().as_str(), "true" | "false")) {
        ColumnKind::Checkbox
    } else {
        ColumnKind::Text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_fields_keep_separators_quotes_and_line_breaks() {
        let records = parse("name,notes\r\n\"Hall, east\",\"says \"\"boo\"\"\nloud\"\r\n\r\nAttic,\n");
        assert_eq!(records, [vec!["name", "notes"], vec!["Hall, east", "says \"boo\"\nloud"], vec!["Attic", ""]]);
    }

    #[test]
    fn the_separator_is_detected_from_the_first_line() {
        assert_eq!(parse("a;b\n1,5;2"), [vec!["a", "b"], vec!["1,5", "2"]]);
        assert_eq!(parse("a\tb\n1\t2"), [vec!["a", "b"], vec!["1", "2"]]);
    }

    #[test]
    fn exported_fields_are_quoted_only_when_needed() {
        assert_eq!(field("plain"), "plain");
        assert_eq!(field("a,b"), "\"a,b\"");
        assert_eq!(field("say \"hi\""), "\"say \"\"hi\"\"\"");
    }

    #[test]
    fn column_types_are_guessed_from_every_value() {
        assert_eq!(guess_kind(["1", "2.5", ""].into_iter()), ColumnKind::Number);
        assert_eq!(guess_kind(["2026-11-22", "2026-11-23T10:00"].into_iter()), ColumnKind::DateTime);
        assert_eq!(guess_kind(["TRUE", "false"].into_iter()), ColumnKind::Checkbox);
        assert_eq!(guess_kind(["1", "two"].into_iter()), ColumnKind::Text);
    }
}
