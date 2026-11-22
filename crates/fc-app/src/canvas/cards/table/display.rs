//! What a cell shows (DR5.14.2), worked out from its stored text, its column's type, the formula values and the
//! region (DR5.14.7); and the text the cell editor starts from, which reads back through
//! `fc_core::kinds::table::cell::parse_typed`.

use fc_core::color::ColorRef;
use fc_core::formula::Value;
use fc_core::kinds::table::cell::{self, Region};
use fc_core::kinds::{ColumnKind, Table, TableColumn};
use fc_core::project_info::Person;
use fc_core::richtext;
use std::sync::OnceLock;

/// What one cell shows on the card.
#[derive(Clone, Debug, PartialEq)]
pub enum CellShow {
    Empty,
    /// Text. `is_rich` when the stored Markdown has formatting, so the card lays it out as rich text.
    Text { text: String, is_rich: bool },
    /// A number, money, percent, date or duration, written for the region.
    Number(String),
    Check(bool),
    Stars(u8),
    /// Status, tags and people.
    Chips(Vec<Chip>),
    /// A URL, an email or a phone number that opens on click.
    Link(String),
    /// The row's page (DR5.14.6): `true` when the row has one.
    Page(bool),
    /// A value that doesn't fit its column's type, shown as typed and marked.
    Invalid(String),
    /// A formula error code (`#DIV/0!`), marked.
    Error(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub name: String,
    pub color: Option<ColorRef>,
}

impl CellShow {
    /// Numbers sit on the right when the alignment is automatic.
    pub fn is_numeric(&self) -> bool {
        matches!(self, CellShow::Number(_))
    }
}

/// Everything besides the table that a cell's look depends on.
pub struct ShowContext<'a> {
    pub region: Region,
    pub people: &'a [Person],
    /// Whether the page item a row points at still exists.
    pub page_exists: &'a dyn Fn(fc_core::Id) -> bool,
}

/// What the cell at stored `row` and column position `column` shows. `values` comes from `Table::evaluate`.
pub fn show(table: &Table, values: &[Vec<Value>], row: usize, column: usize, context: &ShowContext<'_>) -> CellShow {
    let Some(column_data) = table.columns.get(column) else { return CellShow::Empty };
    let stored = table.cell(row, column);
    if stored.starts_with('=') {
        let value = values.get(row).and_then(|row| row.get(column)).unwrap_or(&Value::Empty);
        return show_value(value, column_data, context.region);
    }
    if column_data.kind == ColumnKind::Document {
        let has_page = table.rows[row].page.is_some_and(|page| (context.page_exists)(page));
        return CellShow::Page(has_page);
    }
    if stored.trim().is_empty() {
        return CellShow::Empty;
    }
    if !cell::is_valid(column_data.kind, &column_data.options, stored) {
        return CellShow::Invalid(richtext::plain_text(stored));
    }
    show_stored(stored, column_data, context)
}

/// A formula's value, written for its column.
fn show_value(value: &Value, column: &TableColumn, region: Region) -> CellShow {
    match value {
        Value::Empty => CellShow::Empty,
        Value::Error(error) => CellShow::Error(error.code()),
        Value::Bool(is_true) if column.kind == ColumnKind::Checkbox => CellShow::Check(*is_true),
        Value::Number(_) => CellShow::Number(cell::format_value(value, column, region)),
        Value::Bool(_) | Value::Text(_) => {
            CellShow::Text { text: cell::format_value(value, column, region), is_rich: false }
        }
    }
}

/// A plain cell that fits its column's type.
fn show_stored(stored: &str, column: &TableColumn, context: &ShowContext<'_>) -> CellShow {
    let region = context.region;
    match column.kind {
        ColumnKind::Text => {
            let text = richtext::plain_text(stored);
            let is_rich = text != stored;
            CellShow::Text { text, is_rich }
        }
        ColumnKind::Number | ColumnKind::Currency | ColumnKind::Percent | ColumnKind::Duration => {
            match cell::number(stored) {
                Some(number) => CellShow::Number(cell::format_number_as(number, column, region)),
                None => CellShow::Invalid(stored.to_owned()),
            }
        }
        ColumnKind::DateTime => {
            CellShow::Number(cell::format_date_time(stored, region).unwrap_or_else(|| stored.to_owned()))
        }
        ColumnKind::Checkbox => CellShow::Check(cell::is_checked(stored)),
        ColumnKind::Rating => CellShow::Stars(cell::rating(stored).unwrap_or(0)),
        ColumnKind::Status => CellShow::Chips(vec![chip(column, stored.trim())]),
        ColumnKind::Tags => CellShow::Chips(cell::tags(stored).map(|name| chip(column, name)).collect()),
        ColumnKind::Person => CellShow::Chips(person_chips(stored, context.people)),
        ColumnKind::Url | ColumnKind::Email | ColumnKind::Phone => CellShow::Link(stored.trim().to_owned()),
        ColumnKind::Document => CellShow::Page(false),
    }
}

fn chip(column: &TableColumn, name: &str) -> Chip {
    let color = column.options.iter().find(|option| option.name == name).and_then(|option| option.color);
    Chip { name: name.to_owned(), color }
}

fn person_chips(stored: &str, people: &[Person]) -> Vec<Chip> {
    let ids = cell::people(stored).unwrap_or_default();
    ids.iter()
        .map(|id| {
            let name = people.iter().find(|person| person.id == *id).map(|person| person.name.clone());
            Chip { name: name.unwrap_or_else(|| "Unknown person".to_owned()), color: None }
        })
        .collect()
}

/// The text the cell editor starts with: what the user would type to get the stored value back in their region
/// (a formula as written, Markdown for text, `$1,234.50` for money, names for people).
pub fn edit_text(table: &Table, row: usize, column: usize, region: Region, people: &[Person]) -> String {
    let Some(column_data) = table.columns.get(column) else { return String::new() };
    let stored = table.cell(row, column);
    if stored.starts_with('=') || stored.trim().is_empty() {
        return stored.to_owned();
    }
    let number = cell::number(stored);
    match (column_data.kind, number) {
        (ColumnKind::Number | ColumnKind::Currency | ColumnKind::Percent | ColumnKind::Duration, Some(number)) => {
            cell::format_number_as(number, column_data, region)
        }
        (ColumnKind::DateTime, _) => cell::format_date_time(stored, region).unwrap_or_else(|| stored.to_owned()),
        (ColumnKind::Person, _) => {
            let chips = person_chips(stored, people);
            chips.into_iter().map(|chip| chip.name).collect::<Vec<_>>().join(", ")
        }
        _ => stored.to_owned(),
    }
}

/// The region the user's system is set to (`LC_ALL`, `LC_NUMERIC`, `LANG`), read once; US English when unset.
pub fn user_region() -> Region {
    static REGION: OnceLock<Region> = OnceLock::new();
    *REGION.get_or_init(|| {
        let locale = ["LC_ALL", "LC_NUMERIC", "LANG"]
            .into_iter()
            .filter_map(|name| std::env::var(name).ok())
            .find(|value| !value.is_empty());
        locale.and_then(|locale| Region::from_locale(&locale)).unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::ids::{ColumnId, PersonId, RowId};
    use fc_core::kinds::{ChoiceOption, TableRow};
    use std::collections::BTreeMap;

    fn one_cell(kind: ColumnKind, stored: &str) -> Table {
        let column = TableColumn {
            id: ColumnId(1),
            kind,
            options: vec![ChoiceOption::named("Done"), ChoiceOption::named("Night")],
            ..TableColumn::named("Column")
        };
        let cells = BTreeMap::from([(ColumnId(1), stored.to_owned())]);
        let row = TableRow { id: RowId(1), cells, ..Default::default() };
        Table { columns: vec![column], rows: vec![row], ..Default::default() }
    }

    fn shown(kind: ColumnKind, stored: &str, region: Region) -> CellShow {
        let table = one_cell(kind, stored);
        let people = [Person { id: PersonId(4), name: "Maya".into() }];
        let context = ShowContext { region, people: &people, page_exists: &|_| true };
        show(&table, &table.evaluate(), 0, 0, &context)
    }

    #[test]
    fn each_column_type_shows_its_value_for_the_region() {
        assert_eq!(shown(ColumnKind::Currency, "1234.5", Region::EsEs), CellShow::Number("1.234,50 €".into()));
        assert_eq!(shown(ColumnKind::Percent, "0.25", Region::EnUs), CellShow::Number("25%".into()));
        assert_eq!(shown(ColumnKind::DateTime, "2026-11-22", Region::EnGb), CellShow::Number("22/11/2026".into()));
        assert_eq!(shown(ColumnKind::Duration, "5400", Region::EnUs), CellShow::Number("1:30".into()));
        assert_eq!(shown(ColumnKind::Checkbox, "true", Region::EnUs), CellShow::Check(true));
        assert_eq!(shown(ColumnKind::Rating, "4", Region::EnUs), CellShow::Stars(4));
        let person = Chip { name: "Maya".into(), color: None };
        assert_eq!(shown(ColumnKind::Person, "4", Region::EnUs), CellShow::Chips(vec![person]));
        let url = "https://example.com";
        assert_eq!(shown(ColumnKind::Url, url, Region::EnUs), CellShow::Link(url.into()));
        assert_eq!(shown(ColumnKind::Document, "", Region::EnUs), CellShow::Page(false));
    }

    #[test]
    fn formatted_text_is_laid_out_as_rich_text_and_plain_text_is_not() {
        let rich = CellShow::Text { text: "Wide shot".into(), is_rich: true };
        assert_eq!(shown(ColumnKind::Text, "**Wide** shot", Region::EnUs), rich);
        let plain = CellShow::Text { text: "Gate".into(), is_rich: false };
        assert_eq!(shown(ColumnKind::Text, "Gate", Region::EnUs), plain);
    }

    #[test]
    fn values_that_dont_fit_and_formula_errors_are_marked() {
        assert_eq!(shown(ColumnKind::Number, "lots", Region::EnUs), CellShow::Invalid("lots".into()));
        assert_eq!(shown(ColumnKind::Status, "Maybe", Region::EnUs), CellShow::Invalid("Maybe".into()));
        assert_eq!(shown(ColumnKind::Number, "=1/0", Region::EnUs), CellShow::Error("#DIV/0!"));
        assert_eq!(shown(ColumnKind::Number, "=2*21", Region::EnUs), CellShow::Number("42".into()));
    }

    #[test]
    fn the_editor_starts_from_what_reads_back_to_the_same_value() {
        let people = [Person { id: PersonId(4), name: "Maya".into() }];
        for (kind, stored, region) in [
            (ColumnKind::Currency, "1234.5", Region::DeDe),
            (ColumnKind::Percent, "0.25", Region::FrFr),
            (ColumnKind::DateTime, "2026-11-22T21:30", Region::EnUs),
            (ColumnKind::Duration, "5400", Region::EnUs),
            (ColumnKind::Person, "4", Region::EnUs),
            (ColumnKind::Text, "**Wide** shot", Region::EnUs),
        ] {
            let table = one_cell(kind, stored);
            let typed = edit_text(&table, 0, 0, region, &people);
            assert_eq!(cell::parse_typed(&table.columns[0], &typed, region, &people), stored, "{kind:?} via {typed}");
        }
    }
}
