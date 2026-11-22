//! Reading a table as a grid: formula values, filters, sorting, merged blocks, and CSV import into it.

use super::cell::{self, number};
use super::csv::{self, MAX_CSV_BYTES, MAX_IMPORT_COLUMNS, MAX_IMPORT_ROWS};
use super::{
    CellMerge, ColumnKind, CsvImportMode, FilterRule, Table, TableColumn, TableCsvImport, TableMerge, TableRow,
};
use crate::command::CommandError;
use crate::formula::{self, CellInput, Grid, Value};
use crate::ids::{ColumnId, RowId};
use crate::kinds::error;
use crate::richtext;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    /// A to Z, smallest first.
    #[default]
    Ascending,
    /// Z to A, largest first.
    Descending,
}

/// The table as the formula evaluator sees it.
struct TableGrid<'a>(&'a Table);

impl Grid for TableGrid<'_> {
    fn row_count(&self) -> usize {
        self.0.rows.len()
    }

    fn column_count(&self) -> usize {
        self.0.columns.len()
    }

    fn cell(&self, row: usize, column: usize) -> CellInput<'_> {
        let stored = self.0.cell(row, column);
        match stored.strip_prefix('=') {
            Some(formula) => CellInput::Formula(formula),
            None => CellInput::Literal(cell::value_of(self.0.columns[column].kind, stored)),
        }
    }
}

impl Table {
    /// Every cell's value, `[row][column]` in stored order, with formulas computed.
    pub fn evaluate(&self) -> Vec<Vec<Value>> {
        formula::evaluate_grid(&TableGrid(self))
    }

    /// Positions of the rows that pass every filter, in order. `values` comes from [`Table::evaluate`].
    pub fn visible_rows(&self, values: &[Vec<Value>]) -> Vec<usize> {
        let tests: Vec<(usize, &FilterRule)> = self
            .filters
            .iter()
            .filter_map(|filter| Some((self.columns.iter().position(|c| c.id == filter.column)?, &filter.rule)))
            .collect();
        (0..self.rows.len())
            .filter(|row| {
                tests.iter().all(|(column, rule)| passes(rule, self.columns[*column].kind, &values[*row][*column]))
            })
            .collect()
    }

    /// The merged block anchored at a cell, as (rows, columns) clamped to the table, if there is one.
    pub fn merge_span(&self, row: usize, column: usize) -> Option<(usize, usize)> {
        let (row_id, column_id) = (self.rows.get(row)?.id, self.columns.get(column)?.id);
        let merge = self.merges.iter().find(|merge| merge.row == row_id && merge.column == column_id)?;
        let rows = (merge.rows as usize).min(self.rows.len() - row).max(1);
        let columns = (merge.columns as usize).min(self.columns.len() - column).max(1);
        Some((rows, columns))
    }
}

/// The text of a value for filters and sorting.
fn value_text(value: &Value) -> String {
    match value {
        Value::Empty => String::new(),
        Value::Number(number) => cell::number_text(*number),
        Value::Text(text) => text.clone(),
        Value::Bool(is_true) => if *is_true { "true" } else { "" }.to_owned(),
        Value::Error(error) => error.code().to_owned(),
    }
}

fn value_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => Some(*number),
        Value::Bool(is_true) => Some(if *is_true { 1.0 } else { 0.0 }),
        Value::Text(text) => number(text),
        Value::Empty | Value::Error(_) => None,
    }
}

fn passes(rule: &FilterRule, kind: ColumnKind, value: &Value) -> bool {
    let text = value_text(value);
    match rule {
        FilterRule::Contains { text: needle } => text.to_lowercase().contains(&needle.to_lowercase()),
        FilterRule::Is { value: wanted } => match kind {
            ColumnKind::Checkbox => cell::is_checked(&text) == cell::is_checked(wanted),
            ColumnKind::Tags => cell::tags(&text).any(|tag| tag.eq_ignore_ascii_case(wanted.trim())),
            ColumnKind::Person => text.split(',').any(|id| id.trim() == wanted.trim()),
            _ => text.trim().eq_ignore_ascii_case(wanted.trim()),
        },
        FilterRule::Between { min, max } => {
            let is_numeric = kind.is_numeric() || kind == ColumnKind::Rating || matches!(value, Value::Number(_));
            let compare = |bound: &str| -> Option<Ordering> {
                if is_numeric {
                    value_number(value)?.partial_cmp(&number(bound)?)
                } else if text.is_empty() {
                    None
                } else {
                    Some(text.to_lowercase().cmp(&bound.to_lowercase()))
                }
            };
            let is_above_min = min.as_deref().is_none_or(|min| compare(min).is_some_and(Ordering::is_ge));
            let is_below_max = max.as_deref().is_none_or(|max| compare(max).is_some_and(Ordering::is_le));
            is_above_min && is_below_max
        }
        FilterRule::IsEmpty => text.trim().is_empty(),
        FilterRule::IsNotEmpty => !text.trim().is_empty(),
    }
}

/// What a row sorts by. Empty cells sort last in both orders.
#[derive(Clone, Debug, PartialEq)]
enum SortKey {
    Number(f64),
    Text(String),
    Empty,
}

fn sort_key(column: &TableColumn, value: &Value) -> SortKey {
    let text = value_text(value);
    if text.trim().is_empty() && column.kind != ColumnKind::Checkbox {
        return SortKey::Empty;
    }
    let option_index = |name: &str| column.options.iter().position(|option| option.name == name);
    match column.kind {
        ColumnKind::Checkbox => SortKey::Number(if cell::is_checked(&text) { 1.0 } else { 0.0 }),
        ColumnKind::Status => match option_index(text.trim()) {
            Some(index) => SortKey::Number(index as f64),
            None => SortKey::Text(text.to_lowercase()),
        },
        _ => match value_number(value) {
            Some(number) => SortKey::Number(number),
            None => SortKey::Text(text.to_lowercase()),
        },
    }
}

/// Numbers before text; empty last whatever the order.
fn compare_keys(a: &SortKey, b: &SortKey, order: SortOrder) -> Ordering {
    let ascending = match (a, b) {
        (SortKey::Empty, SortKey::Empty) => return Ordering::Equal,
        (SortKey::Empty, _) => return Ordering::Greater,
        (_, SortKey::Empty) => return Ordering::Less,
        (SortKey::Number(x), SortKey::Number(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        (SortKey::Number(_), SortKey::Text(_)) => Ordering::Less,
        (SortKey::Text(_), SortKey::Number(_)) => Ordering::Greater,
        (SortKey::Text(x), SortKey::Text(y)) => x.cmp(y),
    };
    match order {
        SortOrder::Ascending => ascending,
        SortOrder::Descending => ascending.reverse(),
    }
}

pub(super) fn sort(table: &mut Table, column: ColumnId, order: SortOrder) -> Result<(), CommandError> {
    let column_index = table.column_index(column)?;
    if table.merges.iter().any(|merge| merge.rows > 1) {
        return error("split the merged cells that span several rows before sorting");
    }
    let values = table.evaluate();
    let column = &table.columns[column_index];
    let keys: Vec<SortKey> = values.iter().map(|row| sort_key(column, &row[column_index])).collect();
    let mut order_of_rows: Vec<usize> = (0..table.rows.len()).collect();
    // Stable, so rows with equal keys keep their order.
    order_of_rows.sort_by(|a, b| compare_keys(&keys[*a], &keys[*b], order));
    let mut rows: Vec<Option<TableRow>> = std::mem::take(&mut table.rows).into_iter().map(Some).collect();
    table.rows = order_of_rows.into_iter().filter_map(|index| rows[index].take()).collect();
    Ok(())
}

/// The index in `table.merges` of the block that covers a cell.
pub(super) fn merge_covering(table: &Table, row: usize, column: usize) -> Option<usize> {
    table.merges.iter().position(|merge| {
        let Some((top, left)) = anchor(table, merge) else { return false };
        let (rows, columns) = (merge.rows as usize, merge.columns as usize);
        (top..top + rows).contains(&row) && (left..left + columns).contains(&column)
    })
}

fn anchor(table: &Table, merge: &CellMerge) -> Option<(usize, usize)> {
    let row = table.rows.iter().position(|row| row.id == merge.row)?;
    let column = table.columns.iter().position(|column| column.id == merge.column)?;
    Some((row, column))
}

pub(super) fn merge(table: &mut Table, merge: &TableMerge) -> Result<(), CommandError> {
    let top = table.row_index(merge.row)?;
    let left = table.column_index(merge.column)?;
    if merge.rows == 0 || merge.columns == 0 {
        return error("a merged block covers at least one row and one column");
    }
    let (rows, columns) = (merge.rows as usize, merge.columns as usize);
    if top + rows > table.rows.len() || left + columns > table.columns.len() {
        return error("the merged block goes past the table's last row or column");
    }
    table.merges.retain(|existing| !(existing.row == merge.row && existing.column == merge.column));
    let overlaps = table.merges.iter().any(|existing| {
        let Some((other_top, other_left)) = anchor(table, existing) else { return false };
        let rows_overlap = other_top < top + rows && top < other_top + existing.rows as usize;
        let columns_overlap = other_left < left + columns && left < other_left + existing.columns as usize;
        rows_overlap && columns_overlap
    });
    if overlaps {
        return error("the block overlaps another merged block; split that one first");
    }
    if rows > 1 || columns > 1 {
        table.merges.push(CellMerge { row: merge.row, column: merge.column, rows: merge.rows, columns: merge.columns });
    }
    Ok(())
}

pub(super) fn import_csv(table: &mut Table, import: &TableCsvImport) -> Result<(), CommandError> {
    if import.csv.len() > MAX_CSV_BYTES {
        return error(format!("the CSV is {} bytes; at most {MAX_CSV_BYTES} can be imported", import.csv.len()));
    }
    let mut records = csv::parse(&import.csv);
    let header = if import.has_header && !records.is_empty() { Some(records.remove(0)) } else { None };
    let is_replacing = import.mode == CsvImportMode::Replace || table.columns.is_empty();
    let width = records.iter().map(Vec::len).chain(header.iter().map(Vec::len)).max().unwrap_or(0);
    if records.len() + if is_replacing { 0 } else { table.rows.len() } > MAX_IMPORT_ROWS {
        return error(format!("a table holds at most {MAX_IMPORT_ROWS} rows from a CSV"));
    }
    if width > MAX_IMPORT_COLUMNS {
        return error(format!("the CSV has {width} columns; at most {MAX_IMPORT_COLUMNS} can be imported"));
    }
    if is_replacing {
        replace_columns(table, header.as_deref(), &records, width);
    }
    let mut next_row = table.rows.iter().map(|row| row.id.0).max().unwrap_or(0);
    for record in records {
        next_row += 1;
        let mut row = TableRow { id: RowId(next_row), ..Default::default() };
        for (column, value) in table.columns.iter().zip(record) {
            let stored = match column.kind {
                ColumnKind::Text => richtext::escape_plain(&value),
                kind => cell::canonicalize(kind, &value),
            };
            if !stored.is_empty() {
                row.cells.insert(column.id, stored);
            }
        }
        table.rows.push(row);
    }
    Ok(())
}

/// Columns named by the header (or `Column 1`, `Column 2`, ...), typed by their values. Clears rows, merges and
/// filters.
fn replace_columns(table: &mut Table, header: Option<&[String]>, records: &[Vec<String>], width: usize) {
    table.rows.clear();
    table.merges.clear();
    table.filters.clear();
    table.columns = (0..width)
        .map(|index| {
            let name = header.and_then(|names| names.get(index)).filter(|name| !name.trim().is_empty());
            let name = name.cloned().unwrap_or_else(|| format!("Column {}", index + 1));
            let values = records.iter().map(move |record| record.get(index).map_or("", String::as_str));
            TableColumn { id: ColumnId(index as u64 + 1), kind: csv::guess_kind(values), ..TableColumn::named(&name) }
        })
        .collect();
}
