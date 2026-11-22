//! Table: a small spreadsheet on the board (DR5.14) with typed columns, rows of cells and merged
//! cells. A cell holds its text as typed; a value starting with `=` is a formula (DR5.14.3),
//! evaluated outside fc-core.

use super::{error, kind_command, kind_mut, move_to, wrong_kind};
use crate::color::ColorRef;
use crate::command::{CommandError, Outcome};
use crate::ids::{ColumnId, RowId, next_part_id};
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Width of a new column (world units).
pub const DEFAULT_COLUMN_WIDTH: f32 = 160.0;
/// Column widths a table accepts (world units).
pub const MIN_COLUMN_WIDTH: f32 = 24.0;
pub const MAX_COLUMN_WIDTH: f32 = 2000.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Table {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub columns: Vec<TableColumn>,
    #[serde(default)]
    pub rows: Vec<TableRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merges: Vec<CellMerge>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableColumn {
    /// Given by the table; leave out (or 0) when creating.
    #[serde(default)]
    pub id: ColumnId,
    pub name: String,
    #[serde(default)]
    pub kind: ColumnKind,
    /// World units.
    #[serde(default = "default_width")]
    pub width: f32,
    /// Choices of a status or tags column.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<ChoiceOption>,
}

fn default_width() -> f32 {
    DEFAULT_COLUMN_WIDTH
}

/// Column types (DR5.14.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ColumnKind {
    #[default]
    Text,
    Number,
    Currency,
    Percent,
    DateTime,
    Duration,
    Checkbox,
    /// Stars.
    Rating,
    /// One choice of `options`.
    Status,
    /// Several choices of `options`.
    Tags,
    Person,
    Url,
    Email,
    Phone,
    /// A page per row (DR5.14.6).
    Document,
}

/// A choice of a status or tags column.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ChoiceOption {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorRef>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableRow {
    /// Given by the table; leave out (or 0) when creating.
    #[serde(default)]
    pub id: RowId,
    /// Cell text by column id. A missing column is an empty cell.
    #[serde(default)]
    pub cells: BTreeMap<ColumnId, String>,
    /// The page item opened from this row (DR5.14.6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<Id>,
}

/// A block of merged cells, anchored at its top-left cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CellMerge {
    pub row: RowId,
    pub column: ColumnId,
    /// Rows and columns covered, each at least 1.
    pub rows: u32,
    pub columns: u32,
}

impl Table {
    /// Gives every column and row an id and drops cells and merges of unknown columns or rows.
    /// On create, `cells` keys can't refer to columns before they have ids, so a new table's cells
    /// use the column's position (0, 1, ...) when columns come without ids.
    pub(super) fn prepare_new(&mut self) -> Result<(), CommandError> {
        let has_column_ids = self.columns.iter().all(|column| column.id.0 != 0);
        for index in 0..self.columns.len() {
            check_width(self.columns[index].width)?;
            if self.columns[..index].iter().any(|other| other.id == self.columns[index].id) || !has_column_ids {
                self.columns[index].id = ColumnId(next_part_id(self.columns.iter().map(|c| c.id.0)));
            }
        }
        if !has_column_ids {
            let by_position: Vec<ColumnId> = self.columns.iter().map(|column| column.id).collect();
            for row in &mut self.rows {
                let cells = std::mem::take(&mut row.cells);
                row.cells = cells
                    .into_iter()
                    .filter_map(|(position, text)| {
                        let column = usize::try_from(position.0).ok().and_then(|p| by_position.get(p))?;
                        Some((*column, text))
                    })
                    .collect();
            }
        }
        for index in 0..self.rows.len() {
            if self.rows[index].id.0 == 0 || self.rows[..index].iter().any(|other| other.id == self.rows[index].id) {
                self.rows[index].id = RowId(next_part_id(self.rows.iter().map(|r| r.id.0)));
            }
        }
        self.drop_dangling();
        Ok(())
    }

    fn drop_dangling(&mut self) {
        let columns: Vec<ColumnId> = self.columns.iter().map(|column| column.id).collect();
        let rows: Vec<RowId> = self.rows.iter().map(|row| row.id).collect();
        for row in &mut self.rows {
            row.cells.retain(|column, _| columns.contains(column));
        }
        self.merges.retain(|merge| columns.contains(&merge.column) && rows.contains(&merge.row));
    }

    fn column_index(&self, column: ColumnId) -> Result<usize, CommandError> {
        match self.columns.iter().position(|c| c.id == column) {
            Some(index) => Ok(index),
            None => error(format!("column {column} does not exist in this table")),
        }
    }

    fn row_index(&self, row: RowId) -> Result<usize, CommandError> {
        match self.rows.iter().position(|r| r.id == row) {
            Some(index) => Ok(index),
            None => error(format!("row {row} does not exist in this table")),
        }
    }
}

fn check_width(width: f32) -> Result<(), CommandError> {
    if (MIN_COLUMN_WIDTH..=MAX_COLUMN_WIDTH).contains(&width) {
        Ok(())
    } else {
        error(format!("a column width must be {MIN_COLUMN_WIDTH}–{MAX_COLUMN_WIDTH}"))
    }
}

kind_command!(
    /// Edits a table.
    TableCommand {
        Update(TableUpdate),
        ColumnAdd(TableColumnAdd),
        ColumnUpdate(TableColumnUpdate),
        ColumnDelete(TableColumnDelete),
        ColumnMove(TableColumnMove),
        RowAdd(TableRowAdd),
        RowDelete(TableRowDelete),
        RowMove(TableRowMove),
        CellSet(TableCellSet),
    }
);

/// Sets a table's title.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableUpdate {
    pub board: BoardId,
    pub item: Id,
    pub title: String,
}

/// Inserts a column. Returns its id in `parts`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableColumnAdd {
    pub board: BoardId,
    pub item: Id,
    pub name: String,
    #[serde(default)]
    pub kind: ColumnKind,
    /// 0 = first. Default: last.
    #[serde(default)]
    pub index: Option<usize>,
    /// World units. Default 160.
    #[serde(default)]
    pub width: Option<f32>,
}

/// Renames a column, changes its type, width or choices.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableColumnUpdate {
    pub board: BoardId,
    pub item: Id,
    pub column: ColumnId,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub kind: Option<ColumnKind>,
    #[serde(default)]
    pub width: Option<f32>,
    /// Replaces the choices of a status or tags column.
    #[serde(default)]
    pub options: Option<Vec<ChoiceOption>>,
}

/// Deletes a column and its cells.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableColumnDelete {
    pub board: BoardId,
    pub item: Id,
    pub column: ColumnId,
}

/// Moves a column to another position.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableColumnMove {
    pub board: BoardId,
    pub item: Id,
    pub column: ColumnId,
    /// New position (0 = first), counted after taking the column out.
    pub index: usize,
}

/// Inserts a row, optionally with cell values. Returns its id in `parts`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableRowAdd {
    pub board: BoardId,
    pub item: Id,
    /// 0 = first. Default: last.
    #[serde(default)]
    pub index: Option<usize>,
    /// Cell text by column id.
    #[serde(default)]
    pub cells: BTreeMap<ColumnId, String>,
}

/// Deletes rows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableRowDelete {
    pub board: BoardId,
    pub item: Id,
    pub rows: Vec<RowId>,
}

/// Moves a row to another position.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableRowMove {
    pub board: BoardId,
    pub item: Id,
    pub row: RowId,
    /// New position (0 = first), counted after taking the row out.
    pub index: usize,
}

/// Writes one cell (typing in it). An empty value empties the cell; `=` starts a formula.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableCellSet {
    pub board: BoardId,
    pub item: Id,
    pub row: RowId,
    pub column: ColumnId,
    pub value: String,
}

pub(crate) fn apply(doc: &mut Document, cmd: &TableCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let table = match kind_mut(doc, item)? {
        ItemKind::Table(table) => table,
        other => return Err(wrong_kind(item, "table", other)),
    };
    match cmd {
        TableCommand::Update(update) => table.title = update.title.clone(),
        TableCommand::ColumnAdd(add) => {
            let width = add.width.unwrap_or(DEFAULT_COLUMN_WIDTH);
            check_width(width)?;
            let id = ColumnId(next_part_id(table.columns.iter().map(|c| c.id.0)));
            let column = TableColumn { id, name: add.name.clone(), kind: add.kind, width, options: Vec::new() };
            let index = add.index.unwrap_or(table.columns.len()).min(table.columns.len());
            table.columns.insert(index, column);
            return Ok(Outcome { parts: vec![id.0], ..Default::default() });
        }
        TableCommand::ColumnUpdate(update) => {
            let index = table.column_index(update.column)?;
            if let Some(width) = update.width {
                check_width(width)?;
            }
            let column = &mut table.columns[index];
            patch::set(&mut column.name, &update.name);
            patch::set(&mut column.kind, &update.kind);
            patch::set(&mut column.width, &update.width);
            patch::set(&mut column.options, &update.options);
        }
        TableCommand::ColumnDelete(delete) => {
            let index = table.column_index(delete.column)?;
            table.columns.remove(index);
            table.drop_dangling();
        }
        TableCommand::ColumnMove(column_move) => {
            let index = table.column_index(column_move.column)?;
            move_to(&mut table.columns, index, column_move.index);
        }
        TableCommand::RowAdd(add) => {
            for column in add.cells.keys() {
                table.column_index(*column)?;
            }
            let id = RowId(next_part_id(table.rows.iter().map(|r| r.id.0)));
            let index = add.index.unwrap_or(table.rows.len()).min(table.rows.len());
            table.rows.insert(index, TableRow { id, cells: add.cells.clone(), page: None });
            return Ok(Outcome { parts: vec![id.0], ..Default::default() });
        }
        TableCommand::RowDelete(delete) => {
            for row in &delete.rows {
                table.row_index(*row)?;
            }
            table.rows.retain(|row| !delete.rows.contains(&row.id));
            table.drop_dangling();
        }
        TableCommand::RowMove(row_move) => {
            let index = table.row_index(row_move.row)?;
            move_to(&mut table.rows, index, row_move.index);
        }
        TableCommand::CellSet(set) => {
            table.column_index(set.column)?;
            let index = table.row_index(set.row)?;
            let cells = &mut table.rows[index].cells;
            if set.value.is_empty() {
                cells.remove(&set.column);
            } else {
                cells.insert(set.column, set.value.clone());
            }
        }
    }
    Ok(Outcome::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{V2, v2};
    use serde_json::json;

    fn table_of(doc: &Document, item: Id) -> &Table {
        match &doc.item(item).unwrap().kind {
            ItemKind::Table(table) => table,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_new_table_without_ids_keys_cells_by_column_position() {
        let json = json!({ "columns": [{ "name": "Scene" }, { "name": "Pages", "kind": "number" }],
            "rows": [{ "cells": { "0": "Opening", "1": "3", "7": "lost" } }] });
        let mut table: Table = serde_json::from_value(json).unwrap();
        table.prepare_new().unwrap();
        let ids: Vec<ColumnId> = table.columns.iter().map(|c| c.id).collect();
        assert_eq!(table.rows[0].cells.get(&ids[1]).map(String::as_str), Some("3"));
        assert_eq!(table.rows[0].cells.len(), 2, "a cell of no column is dropped");
        assert_ne!(table.rows[0].id, RowId(0));
    }

    #[test]
    fn deleting_a_column_deletes_its_cells_and_merges() {
        let mut doc = Document::default();
        let item = doc.add_item(ItemKind::Table(Table::default()), V2::ZERO, v2(320.0, 160.0));
        let column_add = |name: &str| TableCommand::ColumnAdd(TableColumnAdd { board: 1, item, name: name.into(), ..Default::default() });
        let first = ColumnId(apply(&mut doc, &column_add("A")).unwrap().parts[0]);
        let second = ColumnId(apply(&mut doc, &column_add("B")).unwrap().parts[0]);
        let cells = BTreeMap::from([(first, "a1".to_owned()), (second, "b1".to_owned())]);
        let row = RowId(apply(&mut doc, &TableCommand::RowAdd(TableRowAdd { board: 1, item, index: None, cells })).unwrap().parts[0]);
        if let Some(found) = doc.item_mut(item)
            && let ItemKind::Table(table) = &mut found.kind
        {
            table.merges.push(CellMerge { row, column: second, rows: 1, columns: 1 });
        }
        apply(&mut doc, &TableCommand::ColumnDelete(TableColumnDelete { board: 1, item, column: second })).unwrap();
        let table = table_of(&doc, item);
        assert_eq!(table.rows[0].cells, BTreeMap::from([(first, "a1".to_owned())]));
        assert!(table.merges.is_empty());
        let set = TableCellSet { board: 1, item, row, column: second, value: "x".into() };
        assert!(apply(&mut doc, &TableCommand::CellSet(set)).is_err());
    }
}
