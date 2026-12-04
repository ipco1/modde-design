//! The open table's right-click menus: for cells (edit, merge, split, align, colour, clear), rows (insert, move,
//! page, delete), columns (rename, type, insert, move, sort, filter, align, delete) and the table (rename, clear
//! the filters). Each entry pushes the `TableCommand` the matching `table_*` tool sends.

use super::open::{Composer, Frame, MenuTarget, OpenState, start_editing};
use crate::color_picker;
use crate::theme;
use eframe::egui::{self, Response};
use fc_core::color::ColorRef;
use fc_core::color::palette::PaletteColor;
use fc_core::formula::column_letters;
use fc_core::ids::{ColumnId, RowId};
use fc_core::kinds::table::cell;
use fc_core::kinds::table::{
    CellAt, TableCellsStyle, TableColumnAdd, TableColumnDelete, TableColumnMove, TableColumnUpdate, TableFilterSet,
    TableMerge, TableRowAdd, TableRowDelete, TableRowMove, TableRowPageAttach, TableRowPageCreate, TableSort,
    TableSplit,
};
use fc_core::kinds::{CellAlign, ColumnKind, FilterRule, SortOrder, TableCommand};
use fc_core::Command;
use crate::i18n::tr;

const ALIGNMENTS: [(CellAlign, &str); 4] = [
    (CellAlign::Auto, "Automatic"),
    (CellAlign::Left, "Left"),
    (CellAlign::Center, "Centre"),
    (CellAlign::Right, "Right"),
];
/// Width of the filter fields in the column menu (screen points).
const FILTER_FIELD_WIDTH: f32 = 140.0;

pub fn show(
    anchor: &Response,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    commands: &mut Vec<Command>,
) {
    anchor.context_menu(|ui| {
        match state.menu {
            Some(MenuTarget::Cell(at)) => {
                cell_menu(ui, frame, state, buffer, at, commands);
                ui.separator();
                ui.menu_button("Row", |ui| row_menu(ui, frame, state, at.row, commands));
                ui.menu_button("Column", |ui| column_menu(ui, frame, state, buffer, at.column, commands));
            }
            Some(MenuTarget::Row(row)) => row_menu(ui, frame, state, row, commands),
            Some(MenuTarget::Column(column)) => column_menu(ui, frame, state, buffer, column, commands),
            Some(MenuTarget::Table) | None => {}
        }
        ui.separator();
        table_menu(ui, frame, state, buffer, commands);
    });
}

/// The cells of the selected range (anchors of merged blocks once, hidden rows left out), or the selected cell.
pub fn range_cells(frame: &Frame<'_>, state: &OpenState) -> Vec<CellAt> {
    let Some(start) = state.selected.and_then(|at| frame.index(at)) else { return Vec::new() };
    let Some(end) = state.range_end.and_then(|at| frame.index(at)) else { return vec![frame.at(start.0, start.1)] };
    let layout = frame.layout();
    let (Some(first), Some(last)) = (layout.position(start.0), layout.position(end.0)) else { return Vec::new() };
    let positions = first.min(last)..=first.max(last);
    let columns = start.1.min(end.1)..=start.1.max(end.1);
    let mut cells = Vec::new();
    for position in positions {
        for column in columns.clone() {
            let (row, column) = layout.anchor(layout.rows[position], column);
            let at = frame.at(row, column);
            if !cells.contains(&at) {
                cells.push(at);
            }
        }
    }
    cells
}

/// The stored rows and columns the range spans: (first row, rows, first column, columns).
fn range_block(frame: &Frame<'_>, state: &OpenState) -> Option<(usize, usize, usize, usize)> {
    let start = frame.index(state.selected?)?;
    let end = frame.index(state.range_end?)?;
    let rows = start.0.min(end.0)..=start.0.max(end.0);
    let columns = start.1.min(end.1)..=start.1.max(end.1);
    Some((*rows.start(), rows.count(), *columns.start(), columns.count()))
}

fn push(frame: &Frame<'_>, commands: &mut Vec<Command>, cmd: TableCommand) {
    commands.push(frame.command(cmd));
}

/// A menu button that closes the menu when clicked.
fn entry(ui: &mut egui::Ui, label: &str) -> bool {
    let is_clicked = ui.button(label).clicked();
    if is_clicked {
        ui.close();
    }
    is_clicked
}

// ------------------------------------------------------------------ cells

fn cell_menu(
    ui: &mut egui::Ui,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    at: CellAt,
    commands: &mut Vec<Command>,
) {
    let (board, item) = (frame.board, frame.item.id);
    let Some((row, column)) = frame.index(at) else { return };
    let table = frame.table;
    if entry(ui, "Edit") {
        state.select(at);
        start_editing(frame, state, buffer, None);
    }
    let span = table.merge_span(row, column).unwrap_or((1, 1));
    let merge = |rows: usize, columns: usize| TableMerge {
        board,
        item,
        row: at.row,
        column: at.column,
        rows: u32::try_from(rows).unwrap_or(u32::MAX),
        columns: u32::try_from(columns).unwrap_or(u32::MAX),
    };
    if let Some((first_row, rows, first_column, columns)) = range_block(frame, state)
        && (rows > 1 || columns > 1)
        && entry(ui, "Merge cells")
    {
        let anchor = frame.at(first_row, first_column);
        let block = TableMerge { row: anchor.row, column: anchor.column, ..merge(rows, columns) };
        push(frame, commands, TableCommand::Merge(block));
    }
    if column + span.1 < table.columns.len() && entry(ui, "Merge right") {
        push(frame, commands, TableCommand::Merge(merge(span.0, span.1 + 1)));
    }
    if row + span.0 < table.rows.len() && entry(ui, "Merge down") {
        push(frame, commands, TableCommand::Merge(merge(span.0 + 1, span.1)));
    }
    if span != (1, 1) && entry(ui, "Split cells") {
        let split = TableSplit { board, item, row: at.row, column: at.column };
        push(frame, commands, TableCommand::Split(split));
    }
    let cells = range_cells(frame, state);
    let style = |align: Option<CellAlign>, fill: Option<Option<ColorRef>>| TableCellsStyle {
        board,
        item,
        cells: cells.clone(),
        align,
        fill,
    };
    ui.menu_button("Align", |ui| {
        for (align, label) in ALIGNMENTS {
            if entry(ui, label) {
                push(frame, commands, TableCommand::CellsStyle(style(Some(align), None)));
            }
        }
    });
    ui.menu_button("Colour", |ui| {
        let current = table.rows[row].styles.get(&at.column).and_then(|style| style.fill);
        let mut color = current.unwrap_or(ColorRef::Palette { name: PaletteColor::Grey });
        if color_picker::pick(ui, &mut color, frame.project) {
            push(frame, commands, TableCommand::CellsStyle(style(None, Some(Some(color)))));
        }
        if entry(ui, "No colour") {
            push(frame, commands, TableCommand::CellsStyle(style(None, Some(None))));
        }
    });
    if entry(ui, "Clear") {
        for cell in &cells {
            commands.push(frame.set_cell(*cell, String::new()));
        }
    }
}

// ------------------------------------------------------------------ rows

fn row_menu(ui: &mut egui::Ui, frame: &Frame<'_>, state: &OpenState, row: RowId, commands: &mut Vec<Command>) {
    let (board, item) = (frame.board, frame.item.id);
    let table = frame.table;
    let Some(index) = table.rows.iter().position(|r| r.id == row) else { return };
    let add = |index: usize| TableRowAdd { board, item, index: Some(index), cells: Default::default() };
    if entry(ui, "Insert row above") {
        push(frame, commands, TableCommand::RowAdd(add(index)));
    }
    if entry(ui, "Insert row below") {
        push(frame, commands, TableCommand::RowAdd(add(index + 1)));
    }
    if index > 0 && entry(ui, "Move up") {
        push(frame, commands, TableCommand::RowMove(TableRowMove { board, item, row, index: index - 1 }));
    }
    if index + 1 < table.rows.len() && entry(ui, "Move down") {
        push(frame, commands, TableCommand::RowMove(TableRowMove { board, item, row, index: index + 1 }));
    }
    match table.rows[index].page {
        Some(_) => {
            if entry(ui, "Detach page") {
                let detach = TableRowPageAttach { board, item, row, page: None };
                push(frame, commands, TableCommand::RowPageAttach(detach));
            }
        }
        None => {
            if entry(ui, "Create page") {
                push(frame, commands, TableCommand::RowPageCreate(TableRowPageCreate { board, item, row }));
            }
        }
    }
    let mut rows: Vec<RowId> = range_cells(frame, state).iter().map(|at| at.row).collect();
    rows.dedup();
    if !rows.contains(&row) {
        rows = vec![row];
    }
    let label = if rows.len() > 1 { format!("Delete {} rows", rows.len()) } else { "Delete row".to_owned() };
    if ui.button(egui::RichText::new(label).color(theme::danger())).clicked() {
        ui.close();
        push(frame, commands, TableCommand::RowDelete(TableRowDelete { board, item, rows }));
    }
}

// ------------------------------------------------------------------ columns

fn column_menu(
    ui: &mut egui::Ui,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    column: ColumnId,
    commands: &mut Vec<Command>,
) {
    let (board, item) = (frame.board, frame.item.id);
    let table = frame.table;
    let Some(index) = table.columns.iter().position(|c| c.id == column) else { return };
    let data = &table.columns[index];
    if entry(ui, "Rename column") {
        state.open_composer(Composer::ColumnName(column), buffer, data.name.clone());
    }
    let update = || TableColumnUpdate { board, item, column, ..Default::default() };
    ui.menu_button("Type", |ui| {
        for kind in ColumnKind::ALL {
            if ui.radio(data.kind == kind, kind.label()).clicked() {
                ui.close();
                push(frame, commands, TableCommand::ColumnUpdate(TableColumnUpdate { kind: Some(kind), ..update() }));
            }
        }
    });
    let add = |index: usize| TableColumnAdd {
        board,
        item,
        name: format!("Column {}", column_letters(table.columns.len())),
        index: Some(index),
        ..Default::default()
    };
    if entry(ui, "Insert column left") {
        push(frame, commands, TableCommand::ColumnAdd(add(index)));
    }
    if entry(ui, "Insert column right") {
        push(frame, commands, TableCommand::ColumnAdd(add(index + 1)));
    }
    if index > 0 && entry(ui, "Move left") {
        push(frame, commands, TableCommand::ColumnMove(TableColumnMove { board, item, column, index: index - 1 }));
    }
    if index + 1 < table.columns.len() && entry(ui, "Move right") {
        push(frame, commands, TableCommand::ColumnMove(TableColumnMove { board, item, column, index: index + 1 }));
    }
    ui.separator();
    for (order, label) in [(SortOrder::Ascending, "Sort A → Z"), (SortOrder::Descending, "Sort Z → A")] {
        if entry(ui, label) {
            push(frame, commands, TableCommand::Sort(TableSort { board, item, column, order }));
        }
    }
    ui.menu_button("Filter", |ui| filter_menu(ui, frame, state, index, commands));
    if table.filters.iter().any(|filter| filter.column == column) && entry(ui, "Clear filter") {
        push(frame, commands, TableCommand::FilterSet(TableFilterSet { board, item, column, rule: None }));
    }
    ui.menu_button("Align", |ui| {
        for (align, label) in ALIGNMENTS {
            if ui.radio(data.align == align, label).clicked() {
                ui.close();
                push(frame, commands, TableCommand::ColumnUpdate(TableColumnUpdate { align: Some(align), ..update() }));
            }
        }
    });
    ui.separator();
    if ui.button(egui::RichText::new(tr("Delete column")).color(theme::danger())).clicked() {
        ui.close();
        push(frame, commands, TableCommand::ColumnDelete(TableColumnDelete { board, item, column }));
    }
}

/// The filter choices for a column's type (DR5.14.5): choices for status, tags, people and checkboxes, a range
/// for numbers and dates, "contains" for text; "is empty" and "is not empty" for every type.
fn filter_menu(ui: &mut egui::Ui, frame: &Frame<'_>, state: &mut OpenState, index: usize, commands: &mut Vec<Command>) {
    let data = &frame.table.columns[index];
    let (board, item, column) = (frame.board, frame.item.id, data.id);
    let mut set = |rule: FilterRule| {
        push(frame, commands, TableCommand::FilterSet(TableFilterSet { board, item, column, rule: Some(rule) }));
    };
    match data.kind {
        ColumnKind::Status | ColumnKind::Tags => {
            for option in &data.options {
                if entry(ui, &format!("Is {}", option.name)) {
                    set(FilterRule::Is { value: option.name.clone() });
                }
            }
        }
        ColumnKind::Person => {
            for person in frame.people {
                if entry(ui, &format!("Is {}", person.name)) {
                    set(FilterRule::Is { value: person.id.0.to_string() });
                }
            }
        }
        ColumnKind::Checkbox => {
            if entry(ui, "Checked") {
                set(FilterRule::Is { value: "true".into() });
            }
            if entry(ui, "Not checked") {
                set(FilterRule::IsEmpty);
            }
        }
        ColumnKind::Number
        | ColumnKind::Currency
        | ColumnKind::Percent
        | ColumnKind::DateTime
        | ColumnKind::Duration
        | ColumnKind::Rating => {
            let half = FILTER_FIELD_WIDTH * 0.5;
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut state.filter.min).hint_text(tr("From")).desired_width(half));
                ui.add(egui::TextEdit::singleline(&mut state.filter.max).hint_text(tr("To")).desired_width(half));
            });
            if entry(ui, "Show between") {
                let read = |text: &str| {
                    let typed = text.trim();
                    (!typed.is_empty()).then(|| cell::parse_typed(data, typed, frame.region, frame.people))
                };
                set(FilterRule::Between { min: read(&state.filter.min), max: read(&state.filter.max) });
            }
        }
        ColumnKind::Text | ColumnKind::Url | ColumnKind::Email | ColumnKind::Phone | ColumnKind::Document => {
            let field = egui::TextEdit::singleline(&mut state.filter.text).hint_text(tr("Contains"));
            ui.add(field.desired_width(FILTER_FIELD_WIDTH));
            if entry(ui, "Show matching") && !state.filter.text.trim().is_empty() {
                set(FilterRule::Contains { text: state.filter.text.trim().to_owned() });
            }
        }
    }
    ui.separator();
    if entry(ui, "Is empty") {
        set(FilterRule::IsEmpty);
    }
    if entry(ui, "Is not empty") {
        set(FilterRule::IsNotEmpty);
    }
}

// ------------------------------------------------------------------ table

fn table_menu(
    ui: &mut egui::Ui,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    commands: &mut Vec<Command>,
) {
    if entry(ui, "Rename table") {
        state.open_composer(Composer::Title, buffer, frame.table.title.clone());
    }
    if !frame.table.filters.is_empty() && entry(ui, "Show all rows") {
        let (board, item) = (frame.board, frame.item.id);
        for filter in &frame.table.filters {
            let clear = TableFilterSet { board, item, column: filter.column, rule: None };
            push(frame, commands, TableCommand::FilterSet(clear));
        }
    }
}
