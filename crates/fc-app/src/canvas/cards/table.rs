//! Table card (DR5.14): a small spreadsheet on the board.
//!
//! Closed, the card shows the title, the header (column letters for formulas, names), row numbers and the cells,
//! each by its column's type (`display.rs`, `look.rs`). Its size follows the columns and the rows that pass the
//! filters (`layout.rs`). The formula values and cell texts are worked out once per change (`cache.rs`).
//!
//! Double-click opens it (`open.rs`): click a cell to select it, type or press Enter to edit, Tab, Shift+Tab and
//! Enter move on; drag headers and row numbers to reorder, a header's edge to resize; right-click for the cell,
//! row and column menus (`menu.rs`: insert, delete, merge, split, align, colour, sort, filter, page). The
//! inspector has the title, region, columns with their choices, filters and CSV (`inspector.rs`). Double-clicking
//! a row's page cell on the closed card opens that page; dropping a page card on a row attaches it.
//!
//! Every change is a `TableCommand` (tools `table_*`), so an agent can do the same over MCP.

mod cache;
mod cell_editor;
mod display;
mod inspector;
mod layout;
mod look;
mod menu;
mod open;
#[cfg(test)]
mod canvas_tests;

use super::{Card, CardPaint, CardView, DoubleClick, PartEdit};
use crate::app::FrankApp;
use crate::canvas::create::create_item;
use crate::canvas::menu::AddEntry;
use crate::canvas::paint::CARD_RADIUS;
use crate::canvas::{Field, Part};
use crate::icons::Icon;
use cache::ViewInputs;
use display::user_region;
use eframe::egui;
use fc_core::ids::{ColumnId, RowId};
use fc_core::kinds::table::{CellAt, TableRowPageAttach};
use fc_core::kinds::{ColumnKind, Table, TableColumn, TableCommand};
use fc_core::{BoardId, Command, Document, Id, Item, ItemKind, V2, v2};
use layout::{TableHit, TableLayout};

/// Context menu entry that adds a table at the clicked point.
pub const ADD: &[AddEntry] = &[AddEntry { label: "New table", icon: Icon::Table, add: add_table }];

// ponytail: a new table's three columns and three rows are my choice (enough to start typing, like Milanote).
const NEW_TABLE_COLUMNS: [&str; 3] = ["Name", "Notes", "Status"];
const NEW_TABLE_ROWS: usize = 3;

/// What a double-click opened, kept in the editing `Part`. A cell is its row id in `id` and its column id in
/// `aspect`; the rest use `id` 0, which no row has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opened {
    Table,
    Title,
    ColumnName(ColumnId),
    Cell(CellAt),
}

impl Opened {
    const TABLE: u64 = 0;
    const TITLE: u64 = 1;
    /// Set in `aspect` (with `id` 0) for a column name; the rest of `aspect` is the column id.
    const COLUMN_FLAG: u64 = 1 << 63;

    fn part(self) -> Part {
        match self {
            Opened::Table => Part { id: 0, aspect: Self::TABLE },
            Opened::Title => Part { id: 0, aspect: Self::TITLE },
            Opened::ColumnName(column) => Part { id: 0, aspect: Self::COLUMN_FLAG | column.0 },
            Opened::Cell(at) => Part { id: at.row.0, aspect: at.column.0 },
        }
    }

    fn from_part(part: Part) -> Self {
        if part.id != 0 {
            return Opened::Cell(CellAt { row: RowId(part.id), column: ColumnId(part.aspect) });
        }
        match part.aspect {
            Self::TITLE => Opened::Title,
            aspect if aspect & Self::COLUMN_FLAG != 0 => Opened::ColumnName(ColumnId(aspect & !Self::COLUMN_FLAG)),
            _ => Opened::Table,
        }
    }
}

pub struct TableCard;

impl Card for TableCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Table(table) = &view.item.kind else { return None };
        let inputs = ViewInputs {
            board: paint.board,
            item: view.item.id,
            region: table.region_or(user_region()),
            people: &paint.ws.people,
            doc: paint.doc,
        };
        let ctx = paint.painter.ctx();
        let table_view = cache::shared_view(ctx, table, &inputs);
        let is_open = matches!(view.editing, Some(Field::Part(_)));
        let hidden_cell = if is_open { open::editing_cell(ctx, view.item.id) } else { None };
        let state = look::PaintState {
            is_active: is_open || paint.selection.contains(&view.item.id),
            hidden_cell: hidden_cell.and_then(|at| cell_index(table, at)),
            filtered: table.columns.iter().map(|column| table.filters.iter().any(|f| f.column == column.id)).collect(),
        };
        look::paint(paint, view, table, &table_view, &state);
        let wanted = v2(table_view.layout.size.x, table_view.layout.size.y);
        let size = view.transform.size;
        let is_resized = (wanted.x - size.x).abs() > 0.5 || (wanted.y - size.y).abs() > 0.5;
        if is_resized { Some(wanted) } else { None }
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, item: &Item, local: V2, _size: V2) -> DoubleClick {
        let ItemKind::Table(table) = &item.kind else { return DoubleClick::Nothing };
        let layout = layout_of(table);
        let opened = match layout.hit(egui::pos2(local.x, local.y)) {
            Some(TableHit::Title) => Opened::Title,
            Some(TableHit::Header(column) | TableHit::ColumnEdge(column)) => {
                Opened::ColumnName(table.columns[column].id)
            }
            Some(TableHit::Cell { row, column }) => {
                let row_data = &table.rows[row];
                if let (ColumnKind::Document, Some(page)) = (table.columns[column].kind, row_data.page) {
                    return DoubleClick::OpenItem(page);
                }
                Opened::Cell(CellAt { row: row_data.id, column: table.columns[column].id })
            }
            Some(TableHit::RowNumber(_) | TableHit::AddRow | TableHit::AddColumn) | None => Opened::Table,
        };
        DoubleClick::Edit(Field::Part(opened.part()))
    }

    fn edit_part(&self, ui: &mut egui::Ui, edit: PartEdit<'_>) -> Option<egui::Response> {
        let ItemKind::Table(table) = &edit.item.kind else { return None };
        open::edit(ui, edit, table)
    }

    fn is_size_editable(&self) -> bool {
        false
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Table(table) = &item.kind else { return };
        inspector::show(ui, table, item.id, board, edits);
    }
}

/// The layout of a table without the shared cache (for a double-click or a drop, outside painting). Formulas run
/// only when a filter needs their values.
fn layout_of(table: &Table) -> TableLayout {
    let shown = if table.filters.is_empty() {
        (0..table.rows.len()).collect()
    } else {
        table.visible_rows(&table.evaluate())
    };
    TableLayout::new(table, shown)
}

/// (stored row, column position) of a cell given by ids.
fn cell_index(table: &Table, at: CellAt) -> Option<(usize, usize)> {
    let row = table.rows.iter().position(|row| row.id == at.row)?;
    let column = table.columns.iter().position(|column| column.id == at.column)?;
    Some((row, column))
}

// ------------------------------------------------------------------ creating and dropping

/// Adds a table with three columns and three empty rows at `point` and starts naming it.
fn add_table(app: &mut FrankApp, point: V2) {
    let mut columns: Vec<TableColumn> = NEW_TABLE_COLUMNS.iter().map(|name| TableColumn::named(name)).collect();
    columns[2].kind = ColumnKind::Status;
    columns[2].options = ["To do", "Doing", "Done"].map(fc_core::kinds::ChoiceOption::named).to_vec();
    let rows = (0..NEW_TABLE_ROWS).map(|_| fc_core::kinds::TableRow::default()).collect();
    let table = Table { columns, rows, ..Default::default() };
    let size = layout_of(&table).size;
    let Some(id) = create_item(app, ItemKind::Table(table), point, v2(size.x, size.y), None) else { return };
    app.sel.set(id);
    app.canvas.start_editing(id, Field::Part(Opened::Title.part()));
}

/// Attaches a page card dropped on a table row to that row (DR5.14.6). Returns true when it did, so the move drag
/// doesn't also drop it in a wall. Called when a move drag ends.
pub fn drop_page_on_table_row(app: &mut FrankApp, moved: &[Id], point: V2) -> bool {
    let [page] = moved else { return false };
    if !matches!(app.doc.item(*page).map(|item| &item.kind), Some(ItemKind::Page(_))) {
        return false;
    }
    let Some((table, row)) = row_at(&app.doc, point, *page, app.time) else { return false };
    let attach = TableRowPageAttach { board: app.current, item: table, row, page: Some(*page) };
    crate::canvas::emit(app, Command::Table(TableCommand::RowPageAttach(attach)));
    true
}

/// The topmost table under `point` (other than `moved`) and the row there.
fn row_at(doc: &Document, point: V2, moved: Id, time: f32) -> Option<(Id, RowId)> {
    doc.items.iter().rev().filter(|item| item.id != moved).find_map(|item| {
        let ItemKind::Table(table) = &item.kind else { return None };
        let transform = doc.transform_at(item, time);
        let local = transform.world_to_local(point) + transform.size * 0.5;
        let is_inside = local.x >= 0.0 && local.y >= 0.0 && local.x <= transform.size.x && local.y <= transform.size.y;
        if !is_inside {
            return None;
        }
        let layout = layout_of(table);
        let position = layout.position_at(local.y)?;
        Some((item.id, table.rows[layout.rows[position]].id))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_double_click_opened_survives_the_part() {
        let cell = Opened::Cell(CellAt { row: RowId(3), column: ColumnId(7) });
        for opened in [Opened::Table, Opened::Title, Opened::ColumnName(ColumnId(5)), cell] {
            assert_eq!(Opened::from_part(opened.part()), opened);
        }
    }

    #[test]
    fn a_page_dropped_on_a_row_finds_that_row() {
        let mut doc = Document::default();
        let column = TableColumn { id: ColumnId(1), ..TableColumn::named("Scene") };
        let rows = [1, 2].map(|id| fc_core::kinds::TableRow { id: RowId(id), ..Default::default() }).to_vec();
        let table = Table { columns: vec![column], rows, ..Default::default() };
        let table_layout = layout_of(&table);
        let size = v2(table_layout.size.x, table_layout.size.y);
        let table_id = doc.add_item(ItemKind::Table(table), V2::ZERO, size);
        let page = doc.add_item(ItemKind::Page(Default::default()), v2(900.0, 0.0), v2(240.0, 160.0));
        let second_row = table_layout.row_rect(1).center();
        let point = v2(second_row.x - size.x * 0.5, second_row.y - size.y * 0.5);
        assert_eq!(row_at(&doc, point, page, 0.0), Some((table_id, RowId(2))));
        assert_eq!(row_at(&doc, v2(5_000.0, 0.0), page, 0.0), None);
    }
}
