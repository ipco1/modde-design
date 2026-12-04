//! Table: a small spreadsheet on the board (DR5.14) with typed columns, rows of cells, merged cells, cell styles,
//! filters and a page per row.
//!
//! - A cell holds its value as text in the column type's stored form (`cell.rs` lists them). A value starting with
//!   `=` is a formula (`crate::formula`), with A1 references counted in the stored order of columns and rows.
//! - Sorting reorders the rows (`TableCommand::Sort`), as a spreadsheet's "sort range" does. Filters only hide
//!   rows on the card; hidden rows keep their numbers, so references still point where they did.
//! - A row's page (DR5.14.6) is a Page item on the same board. The row's first cell and the page's title are kept
//!   equal both ways: writing either one writes the other.
//! - Values are written for the table's region, or the user's when the table has none (DR5.14.7).

pub mod cell;
pub mod csv;
mod view;
#[cfg(test)]
mod tests;

pub use cell::Region;
pub use view::SortOrder;

use super::{error, kind_command, kind_mut, move_to, wrong_kind};
use crate::color::ColorRef;
use crate::command::{CommandError, Outcome};
use crate::ids::{ColumnId, RowId, next_part_id};
use crate::math::v2;
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::richtext;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Width of a new column (world units).
pub const DEFAULT_COLUMN_WIDTH: f32 = 160.0;
/// Column widths a table accepts (world units).
pub const MIN_COLUMN_WIDTH: f32 = 24.0;
pub const MAX_COLUMN_WIDTH: f32 = 2000.0;
/// Gap between a table and the pages of its rows, and between those pages (world units).
const ROW_PAGE_GAP: f32 = 24.0;
/// Size of a page created from a row (world units), the size of a new page card.
const ROW_PAGE_SIZE: (f32, f32) = (240.0, 160.0);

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
    /// Rows the card shows: those that pass every filter (DR5.14.5).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<TableFilter>,
    /// Formats for numbers, money and dates. `None` uses the user's region.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<Region>,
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
    /// Alignment of the column's cells. `auto` puts numbers on the right and the rest on the left.
    #[serde(default, skip_serializing_if = "CellAlign::is_auto")]
    pub align: CellAlign,
    /// ISO 4217 code of a currency column (`EUR`). `None` uses the region's currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
}

fn default_width() -> f32 {
    DEFAULT_COLUMN_WIDTH
}

impl TableColumn {
    /// A text column of the default width.
    pub fn named(name: &str) -> Self {
        TableColumn {
            id: ColumnId(0),
            name: name.to_owned(),
            kind: ColumnKind::Text,
            width: DEFAULT_COLUMN_WIDTH,
            options: Vec::new(),
            align: CellAlign::Auto,
            currency: None,
        }
    }
}

/// Column types (DR5.14.2). How each stores its cells: `kinds::table::cell`.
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

impl ColumnKind {
    pub const ALL: [ColumnKind; 15] = [
        ColumnKind::Text,
        ColumnKind::Number,
        ColumnKind::Currency,
        ColumnKind::Percent,
        ColumnKind::DateTime,
        ColumnKind::Duration,
        ColumnKind::Checkbox,
        ColumnKind::Rating,
        ColumnKind::Status,
        ColumnKind::Tags,
        ColumnKind::Person,
        ColumnKind::Url,
        ColumnKind::Email,
        ColumnKind::Phone,
        ColumnKind::Document,
    ];

    /// The type's name in menus.
    pub fn label(self) -> &'static str {
        match self {
            ColumnKind::Text => "Text",
            ColumnKind::Number => "Number",
            ColumnKind::Currency => "Currency",
            ColumnKind::Percent => "Percent",
            ColumnKind::DateTime => "Date and time",
            ColumnKind::Duration => "Duration",
            ColumnKind::Checkbox => "Checkbox",
            ColumnKind::Rating => "Rating",
            ColumnKind::Status => "Status",
            ColumnKind::Tags => "Tags",
            ColumnKind::Person => "Person",
            ColumnKind::Url => "URL",
            ColumnKind::Email => "Email",
            ColumnKind::Phone => "Phone",
            ColumnKind::Document => "Document",
        }
    }

    /// Numbers sit on the right of their cell when the column's alignment is `auto`.
    pub fn is_numeric(self) -> bool {
        matches!(
            self,
            ColumnKind::Number | ColumnKind::Currency | ColumnKind::Percent | ColumnKind::Duration
        )
    }

    /// The type has choices (`TableColumn::options`).
    pub fn has_options(self) -> bool {
        matches!(self, ColumnKind::Status | ColumnKind::Tags)
    }
}

/// A choice of a status or tags column.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ChoiceOption {
    /// Unique in its column, without commas (a tags cell joins names with `, `).
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorRef>,
}

impl ChoiceOption {
    pub fn named(name: &str) -> Self {
        ChoiceOption { name: name.to_owned(), color: None }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableRow {
    /// Given by the table; leave out (or 0) when creating.
    #[serde(default)]
    pub id: RowId,
    /// Cell text by column id. A missing column is an empty cell.
    #[serde(default, deserialize_with = "crate::int_keys::btree")]
    pub cells: BTreeMap<ColumnId, String>,
    /// The page item opened from this row (DR5.14.6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<Id>,
    /// Alignment and fill of cells that have their own, by column id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", deserialize_with = "crate::int_keys::btree")]
    pub styles: BTreeMap<ColumnId, CellStyle>,
}

/// A block of merged cells, anchored at its top-left cell. It covers `rows` rows and `columns` columns from there,
/// in the table's current order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CellMerge {
    pub row: RowId,
    pub column: ColumnId,
    /// Rows and columns covered, each at least 1.
    pub rows: u32,
    pub columns: u32,
}

/// Horizontal alignment of a cell's content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CellAlign {
    /// A cell follows its column; a column puts numbers on the right and the rest on the left.
    #[default]
    Auto,
    Left,
    Center,
    Right,
}

impl CellAlign {
    pub fn is_auto(&self) -> bool {
        *self == CellAlign::Auto
    }
}

/// A cell's own look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CellStyle {
    #[serde(default, skip_serializing_if = "CellAlign::is_auto")]
    pub align: CellAlign,
    /// Background of the cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<ColorRef>,
}

impl CellStyle {
    fn is_plain(&self) -> bool {
        self.align.is_auto() && self.fill.is_none()
    }
}

/// One filter: only rows whose cell in `column` passes `rule` show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableFilter {
    pub column: ColumnId,
    pub rule: FilterRule,
}

/// How a filter tests a cell. Formula cells are tested by their result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "test", rename_all = "snake_case")]
pub enum FilterRule {
    /// The cell's text contains `text`, ignoring case.
    Contains { text: String },
    /// The cell is `value` in stored form: a status choice, `true` (or empty) for a checkbox, one tag of a tags
    /// cell, one person id of a person cell.
    Is { value: String },
    /// Numbers, ratings, durations and percents (as fractions) between `min` and `max`; dates between two ISO
    /// dates; text between two words. Both ends are included and either may be left out.
    Between {
        #[serde(default)]
        min: Option<String>,
        #[serde(default)]
        max: Option<String>,
    },
    IsEmpty,
    IsNotEmpty,
}

impl Table {
    /// Gives every column and row an id and drops cells, styles and merges of unknown columns or rows.
    /// On create, `cells` keys can't refer to columns before they have ids, so a new table's cells
    /// use the column's position (0, 1, ...) when columns come without ids.
    pub(super) fn prepare_new(&mut self) -> Result<(), CommandError> {
        let has_column_ids = self.columns.iter().all(|column| column.id.0 != 0);
        for index in 0..self.columns.len() {
            check_width(self.columns[index].width)?;
            check_options(&self.columns[index].options)?;
            check_currency(self.columns[index].currency.as_deref())?;
            if self.columns[..index].iter().any(|other| other.id == self.columns[index].id) || !has_column_ids {
                self.columns[index].id = ColumnId(next_part_id(self.columns.iter().map(|c| c.id.0)));
            }
        }
        if !has_column_ids {
            let by_position: Vec<ColumnId> = self.columns.iter().map(|column| column.id).collect();
            let rekey = |position: ColumnId| usize::try_from(position.0).ok().and_then(|p| by_position.get(p)).copied();
            for row in &mut self.rows {
                let cells = std::mem::take(&mut row.cells);
                row.cells = cells.into_iter().filter_map(|(position, text)| Some((rekey(position)?, text))).collect();
                let styles = std::mem::take(&mut row.styles);
                let rekeyed = styles.into_iter().filter_map(|(position, style)| Some((rekey(position)?, style)));
                row.styles = rekeyed.collect();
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
            row.styles.retain(|column, _| columns.contains(column));
        }
        self.merges.retain(|merge| columns.contains(&merge.column) && rows.contains(&merge.row));
        self.filters.retain(|filter| columns.contains(&filter.column));
    }

    pub fn column_index(&self, column: ColumnId) -> Result<usize, CommandError> {
        match self.columns.iter().position(|c| c.id == column) {
            Some(index) => Ok(index),
            None => error(format!("column {column} does not exist in this table")),
        }
    }

    pub fn row_index(&self, row: RowId) -> Result<usize, CommandError> {
        match self.rows.iter().position(|r| r.id == row) {
            Some(index) => Ok(index),
            None => error(format!("row {row} does not exist in this table")),
        }
    }

    /// The stored text of a cell ("" when empty).
    pub fn cell(&self, row: usize, column: usize) -> &str {
        let Some(column) = self.columns.get(column) else { return "" };
        self.rows.get(row).and_then(|row| row.cells.get(&column.id)).map_or("", String::as_str)
    }

    /// The region the table is written in: its own, or `fallback` (the user's).
    pub fn region_or(&self, fallback: Region) -> Region {
        self.region.unwrap_or(fallback)
    }

    /// The text the row's page title mirrors: the first cell as plain text on one line.
    fn first_cell_title(&self, row: usize) -> String {
        let first = self.cell(row, 0);
        richtext::plain_text(first).replace('\n', " ")
    }

    /// Writes `title` into the row's first cell, in that column's stored form.
    fn set_first_cell(&mut self, row: usize, title: &str) {
        let Some(column) = self.columns.first() else { return };
        let value = if column.kind == ColumnKind::Text { richtext::escape_plain(title) } else { title.to_owned() };
        let id = column.id;
        let cells = &mut self.rows[row].cells;
        if value.is_empty() {
            cells.remove(&id);
        } else {
            cells.insert(id, value);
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

fn check_options(options: &[ChoiceOption]) -> Result<(), CommandError> {
    for (index, option) in options.iter().enumerate() {
        if option.name.trim().is_empty() || option.name.contains(',') {
            return error(format!("choice `{}` needs a name without commas", option.name));
        }
        if options[..index].iter().any(|other| other.name == option.name) {
            return error(format!("two choices are called `{}`", option.name));
        }
    }
    Ok(())
}

fn check_currency(code: Option<&str>) -> Result<(), CommandError> {
    match code {
        Some(code) if code.len() != 3 || !code.bytes().all(|b| b.is_ascii_uppercase()) => {
            error(format!("a currency is a three-letter ISO 4217 code such as EUR, got `{code}`"))
        }
        _ => Ok(()),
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
        CellsStyle(TableCellsStyle),
        Merge(TableMerge),
        Split(TableSplit),
        Sort(TableSort),
        FilterSet(TableFilterSet),
        RowPageCreate(TableRowPageCreate),
        RowPageAttach(TableRowPageAttach),
        CsvImport(TableCsvImport),
    }
);

/// Sets a table's title or region (the inspector's Content section).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableUpdate {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub title: Option<String>,
    /// Formats for numbers, money and dates, as a locale tag (`es-MX`). `null` uses the user's region.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub region: Option<Option<Region>>,
}

/// Inserts a column (the column header's menu: insert left or right). Returns its id in `parts`.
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
    /// Choices of a status or tags column.
    #[serde(default)]
    pub options: Vec<ChoiceOption>,
}

/// Renames a column, changes its type, width, choices, alignment or currency (the inspector's column list).
/// Changing the type keeps the cells as they are; cells that don't fit the new type are marked on the card.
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
    #[serde(default)]
    pub align: Option<CellAlign>,
    /// ISO 4217 code (`EUR`). `null` uses the region's currency.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub currency: Option<Option<String>>,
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

/// Inserts a row, optionally with cell values (the row menu: insert above or below). Returns its id in `parts`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableRowAdd {
    pub board: BoardId,
    pub item: Id,
    /// 0 = first. Default: last.
    #[serde(default)]
    pub index: Option<usize>,
    /// Cell text by column id, in each column's stored form (see `table_cell_set`).
    #[serde(default, deserialize_with = "crate::int_keys::btree")]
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

/// Writes one cell (typing in it and pressing Enter or Tab). An empty value empties the cell; `=` starts a
/// formula (`=SUM(B1:B4)`). Values are stored in the column type's form: Markdown for text, numbers with a `.`,
/// percents as fractions (`25%` is read as 0.25), dates as `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM`, durations in
/// seconds, `true` for a checked box (`yes` and `x` too), ratings as 0–5 stars, a choice name for status, choice
/// names joined by `, ` for tags, person ids joined by `,` for person. A value that doesn't fit is stored as given
/// and marked on the card. Writing the first cell of a row with a page renames the page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableCellSet {
    pub board: BoardId,
    pub item: Id,
    pub row: RowId,
    pub column: ColumnId,
    pub value: String,
}

/// One cell, by row and column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CellAt {
    pub row: RowId,
    pub column: ColumnId,
}

/// Aligns cells or sets their background colour (the cell menu).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableCellsStyle {
    pub board: BoardId,
    pub item: Id,
    pub cells: Vec<CellAt>,
    /// `auto` follows the column.
    #[serde(default)]
    pub align: Option<CellAlign>,
    /// `null` removes the cell's colour.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub fill: Option<Option<ColorRef>>,
}

/// Merges a block of cells into one, anchored at its top-left cell (the cell menu: merge right, merge down).
/// The block may not overlap another merged block; merging an anchor again resizes its block, and a 1 × 1 block
/// splits it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableMerge {
    pub board: BoardId,
    pub item: Id,
    /// Top-left cell.
    pub row: RowId,
    pub column: ColumnId,
    /// Rows and columns the block covers, each at least 1.
    pub rows: u32,
    pub columns: u32,
}

/// Splits the merged block that covers a cell back into cells (the cell menu).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableSplit {
    pub board: BoardId,
    pub item: Id,
    pub row: RowId,
    pub column: ColumnId,
}

/// Sorts the rows by one column, by its type: numbers by value, dates by date, statuses in the order of their
/// choices, checkboxes unchecked first, text alphabetically; empty cells go last (the column header's menu).
/// Formulas sort by their result and keep their text, so their references now point at the sorted rows.
/// Refused while a merged block spans rows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableSort {
    pub board: BoardId,
    pub item: Id,
    pub column: ColumnId,
    #[serde(default)]
    pub order: SortOrder,
}

/// Sets the filter of one column (the inspector's Filters), or removes it with `rule: null`. Rows that fail any
/// filter are hidden on the card; nothing is deleted.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableFilterSet {
    pub board: BoardId,
    pub item: Id,
    pub column: ColumnId,
    #[serde(default)]
    pub rule: Option<FilterRule>,
}

/// Creates a page for a row (double-click the row's document cell): a page item next to the table, titled like
/// the row's first cell. Returns the page in `items`. Refused when the row already has a page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableRowPageCreate {
    pub board: BoardId,
    pub item: Id,
    pub row: RowId,
}

/// Attaches an existing page item of the same board to a row (drop a page card on the row), or detaches the
/// row's page with `page: null`. A page with a title renames the row's first cell; an untitled page takes the
/// first cell's text as its title.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableRowPageAttach {
    pub board: BoardId,
    pub item: Id,
    pub row: RowId,
    #[serde(default)]
    pub page: Option<Id>,
}

/// Imports CSV text (the table menu's Import CSV…). `replace` makes the table's columns from the CSV's first line
/// (when `has_header`) and guesses each column's type from its values; `append` adds the rows under the existing
/// ones, field by column position. At most 2 MB, 10 000 rows and 200 columns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableCsvImport {
    pub board: BoardId,
    pub item: Id,
    pub csv: String,
    /// The first line names the columns. Default true.
    #[serde(default = "default_true")]
    pub has_header: bool,
    #[serde(default)]
    pub mode: CsvImportMode,
}

fn default_true() -> bool {
    true
}

impl Default for TableCsvImport {
    fn default() -> Self {
        TableCsvImport { board: 0, item: 0, csv: String::new(), has_header: true, mode: CsvImportMode::Replace }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CsvImportMode {
    /// The CSV becomes the whole table.
    #[default]
    Replace,
    /// The CSV's rows are added under the existing rows.
    Append,
}

/// What `apply` must do after the table is changed, with the table no longer borrowed.
enum AfterEdit {
    Nothing,
    /// Rename this page to the row's first cell.
    RenamePage { page: Id, title: String },
}

pub(crate) fn apply(doc: &mut Document, cmd: &TableCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    match cmd {
        TableCommand::RowPageCreate(create) => return create_row_page(doc, create),
        TableCommand::RowPageAttach(attach) => return attach_row_page(doc, attach),
        _ => {}
    }
    let table = table_mut(doc, item)?;
    let (outcome, after) = apply_to_table(table, cmd)?;
    if let AfterEdit::RenamePage { page, title } = after
        && let Some(found) = doc.item_mut(page)
        && let ItemKind::Page(page) = &mut found.kind
    {
        page.title = title;
    }
    Ok(outcome)
}

fn table_mut(doc: &mut Document, item: Id) -> Result<&mut Table, CommandError> {
    match kind_mut(doc, item)? {
        ItemKind::Table(table) => Ok(table),
        other => Err(wrong_kind(item, "table", other)),
    }
}

fn apply_to_table(table: &mut Table, cmd: &TableCommand) -> Result<(Outcome, AfterEdit), CommandError> {
    let done = Ok((Outcome::default(), AfterEdit::Nothing));
    match cmd {
        TableCommand::Update(update) => {
            patch::set(&mut table.title, &update.title);
            patch::set(&mut table.region, &update.region);
        }
        TableCommand::ColumnAdd(add) => {
            let width = add.width.unwrap_or(DEFAULT_COLUMN_WIDTH);
            check_width(width)?;
            check_options(&add.options)?;
            let id = ColumnId(next_part_id(table.columns.iter().map(|c| c.id.0)));
            let options = add.options.clone();
            let column = TableColumn { id, kind: add.kind, width, options, ..TableColumn::named(&add.name) };
            let index = add.index.unwrap_or(table.columns.len()).min(table.columns.len());
            table.columns.insert(index, column);
            return Ok((Outcome { parts: vec![id.0], ..Default::default() }, AfterEdit::Nothing));
        }
        TableCommand::ColumnUpdate(update) => {
            let index = table.column_index(update.column)?;
            if let Some(width) = update.width {
                check_width(width)?;
            }
            if let Some(options) = &update.options {
                check_options(options)?;
            }
            if let Some(currency) = &update.currency {
                check_currency(currency.as_deref())?;
            }
            let column = &mut table.columns[index];
            patch::set(&mut column.name, &update.name);
            patch::set(&mut column.kind, &update.kind);
            patch::set(&mut column.width, &update.width);
            patch::set(&mut column.options, &update.options);
            patch::set(&mut column.align, &update.align);
            patch::set(&mut column.currency, &update.currency);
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
            let mut cells = BTreeMap::new();
            for (column, value) in &add.cells {
                let kind = table.columns[table.column_index(*column)?].kind;
                cells.insert(*column, cell::canonicalize(kind, value));
            }
            cells.retain(|_, value: &mut String| !value.is_empty());
            let id = RowId(next_part_id(table.rows.iter().map(|r| r.id.0)));
            let index = add.index.unwrap_or(table.rows.len()).min(table.rows.len());
            table.rows.insert(index, TableRow { id, cells, ..Default::default() });
            return Ok((Outcome { parts: vec![id.0], ..Default::default() }, AfterEdit::Nothing));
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
        TableCommand::CellSet(set) => return set_cell(table, set),
        TableCommand::CellsStyle(style) => style_cells(table, style)?,
        TableCommand::Merge(merge) => view::merge(table, merge)?,
        TableCommand::Split(split) => {
            let row = table.row_index(split.row)?;
            let column = table.column_index(split.column)?;
            let Some(index) = view::merge_covering(table, row, column) else {
                return error("that cell is not part of a merged block");
            };
            table.merges.remove(index);
        }
        TableCommand::Sort(sort) => view::sort(table, sort.column, sort.order)?,
        TableCommand::FilterSet(filter) => {
            table.column_index(filter.column)?;
            table.filters.retain(|existing| existing.column != filter.column);
            if let Some(rule) = &filter.rule {
                table.filters.push(TableFilter { column: filter.column, rule: rule.clone() });
            }
        }
        TableCommand::CsvImport(import) => view::import_csv(table, import)?,
        TableCommand::RowPageCreate(_) | TableCommand::RowPageAttach(_) => {
            unreachable!("page commands are applied by `apply` before the table is borrowed")
        }
    }
    done
}

fn set_cell(table: &mut Table, set: &TableCellSet) -> Result<(Outcome, AfterEdit), CommandError> {
    let column_index = table.column_index(set.column)?;
    let row_index = table.row_index(set.row)?;
    let value = cell::canonicalize(table.columns[column_index].kind, &set.value);
    let cells = &mut table.rows[row_index].cells;
    if value.is_empty() {
        cells.remove(&set.column);
    } else {
        cells.insert(set.column, value);
    }
    let after = match table.rows[row_index].page {
        Some(page) if column_index == 0 => AfterEdit::RenamePage { page, title: table.first_cell_title(row_index) },
        _ => AfterEdit::Nothing,
    };
    Ok((Outcome::default(), after))
}

fn style_cells(table: &mut Table, style: &TableCellsStyle) -> Result<(), CommandError> {
    let mut targets = Vec::with_capacity(style.cells.len());
    for at in &style.cells {
        table.column_index(at.column)?;
        targets.push((table.row_index(at.row)?, at.column));
    }
    for (row, column) in targets {
        let styles = &mut table.rows[row].styles;
        let mut cell_style = styles.get(&column).copied().unwrap_or_default();
        patch::set(&mut cell_style.align, &style.align);
        patch::set(&mut cell_style.fill, &style.fill);
        if cell_style.is_plain() {
            styles.remove(&column);
        } else {
            styles.insert(column, cell_style);
        }
    }
    Ok(())
}

fn create_row_page(doc: &mut Document, create: &TableRowPageCreate) -> Result<Outcome, CommandError> {
    let table_item = doc.item(create.item).ok_or_else(|| CommandError(format!("item {} does not exist", create.item)))?;
    let bounds = table_item.transform.aabb();
    let table = match &table_item.kind {
        ItemKind::Table(table) => table,
        other => return Err(wrong_kind(create.item, "table", other)),
    };
    let row = table.row_index(create.row)?;
    if let Some(page) = table.rows[row].page
        && doc.item(page).is_some()
    {
        return error(format!("row {} already has page {page}; detach it first with table_row_page_attach", create.row));
    }
    let title = table.first_cell_title(row);
    let has_page = |other: &&TableRow| other.page.is_some_and(|page| doc.item(page).is_some());
    let pages_above = table.rows[..row].iter().filter(has_page).count();
    let (width, height) = ROW_PAGE_SIZE;
    let x = bounds.max.x + ROW_PAGE_GAP + width * 0.5;
    let y = bounds.min.y + height * 0.5 + pages_above as f32 * (height + ROW_PAGE_GAP);
    let page = super::Page { title, ..Default::default() };
    let page_id = doc.add_item(ItemKind::Page(page), v2(x, y), v2(width, height));
    table_mut(doc, create.item)?.rows[row].page = Some(page_id);
    Ok(Outcome { items: vec![page_id], ..Default::default() })
}

fn attach_row_page(doc: &mut Document, attach: &TableRowPageAttach) -> Result<Outcome, CommandError> {
    let page_title = match attach.page {
        None => None,
        Some(page) => match doc.item(page).map(|item| &item.kind) {
            Some(ItemKind::Page(found)) => Some((page, found.title.clone())),
            Some(other) => return Err(wrong_kind(page, "page", other)),
            None => return error(format!("item {page} does not exist on this board")),
        },
    };
    let table = table_mut(doc, attach.item)?;
    let row = table.row_index(attach.row)?;
    table.rows[row].page = attach.page;
    let Some((page, title)) = page_title else { return Ok(Outcome::default()) };
    if !title.trim().is_empty() {
        table.set_first_cell(row, &title);
        return Ok(Outcome::default());
    }
    let cell_title = table.first_cell_title(row);
    if let Some(found) = doc.item_mut(page)
        && let ItemKind::Page(page) = &mut found.kind
    {
        page.title = cell_title;
    }
    Ok(Outcome::default())
}

/// Writes a page's title into the first cell of every table row that has that page, so the two stay equal when
/// the page is renamed (DR5.14.6). Called after every page edit that sets a title.
pub(crate) fn page_title_changed(doc: &mut Document, page: Id) {
    let Some(ItemKind::Page(found)) = doc.item(page).map(|item| &item.kind) else { return };
    let title = found.title.clone();
    for item in &mut doc.items {
        let ItemKind::Table(table) = &mut item.kind else { continue };
        let rows: Vec<usize> = (0..table.rows.len()).filter(|row| table.rows[*row].page == Some(page)).collect();
        for row in rows {
            table.set_first_cell(row, &title);
        }
    }
}
