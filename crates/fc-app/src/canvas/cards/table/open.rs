//! An open table: what a double-click on a table starts (`Card::edit_part`). While it is open, the card takes the
//! pointer and the keyboard:
//!
//! - Click a cell to select it; Shift+click or drag across cells selects a range (for merging and styling). Click a
//!   selected cell, double-click it, press Enter or start typing to edit it (`cell_editor.rs`). While editing,
//!   Enter stores the value and moves down (Shift+Enter up), Tab right (Shift+Tab left), Escape drops the edit.
//! - Arrows and Tab move the selection; Delete clears it. A checkbox toggles on click, a rating takes the star
//!   clicked, a status, tags or person cell offers its choices under it. Ctrl+click opens a link cell.
//! - Drag a column's header or a row's number to reorder, a header's right edge to resize.
//! - "+ Row" and "+" add a row or a column; right-click has the cell, row, column and table menus (`menu.rs`).
//! - Escape or a click outside closes the table.
//!
//! The canvas ends part editing when the response `edit` returns loses focus, so the open table keeps the focus on
//! a widget over the card (the anchor), or hands back whichever of its own fields has it. The state between frames
//! (`OpenState`) lives in egui's memory under the item, so the card's `paint` can leave the edited cell out.

use super::Opened;
use super::cache::{self, TableView, ViewInputs};
use super::cell_editor;
use super::display::{self, CellShow, user_region};
use super::layout::{TableHit, TableLayout};
use super::look::{self, CELL_PAD};
use super::menu;
use crate::canvas::cards::PartEdit;
use crate::theme;
use eframe::egui::{self, Event, EventFilter, Key, Modifiers, Pos2, Rect, Response, Sense, Stroke, Vec2};
use fc_core::formula::column_letters;
use fc_core::ids::{ColumnId, RowId};
use fc_core::kinds::table::cell::{self, Region};
use fc_core::kinds::table::{
    CellAt, MAX_COLUMN_WIDTH, MIN_COLUMN_WIDTH, TableCellSet, TableColumnAdd, TableColumnMove, TableColumnUpdate,
    TableRowAdd, TableRowMove, TableRowPageCreate,
};
use fc_core::kinds::{ColumnKind, Table, TableCommand};
use fc_core::project_info::{Person, ProjectInfo};
use fc_core::{BoardId, Command, Item};
use std::sync::Arc;

/// Width of the outline of the selected cell and of drop lines (screen points).
const SELECTION_WIDTH: f32 = 2.0;
/// How strongly the cells of a selected range are tinted blue.
const RANGE_TINT: f32 = 0.08;

/// What the open table remembers between frames.
#[derive(Clone, Default)]
pub struct OpenState {
    /// The selected cell, and the corner of the range a Shift+click or a drag started from.
    pub selected: Option<CellAt>,
    /// The other corner of the selected range, when there is one.
    pub range_end: Option<CellAt>,
    /// The selected cell is being typed in.
    pub is_editing_cell: bool,
    pub composer: Option<Composer>,
    /// A field was just opened; give it the keyboard.
    pub focus_field: bool,
    drag: Option<Dragging>,
    /// What the context menu was opened on.
    pub menu: Option<MenuTarget>,
    /// A row or column was just added; select or name it once it exists.
    pub pending: Option<Pending>,
    /// What the filter fields of the column menu hold.
    pub filter: FilterDraft,
}

/// A text field over the card for the table's title or a column's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Composer {
    Title,
    ColumnName(ColumnId),
}

#[derive(Clone, Copy, Debug)]
enum Dragging {
    /// `grab_x` is the local x where the drag started.
    Resize { column: ColumnId, start_width: f32, grab_x: f32 },
    Column(ColumnId),
    Row(RowId),
    /// A range of cells, from the selected cell to the one under the pointer.
    Range,
}

/// What a right-click hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuTarget {
    Cell(CellAt),
    Column(ColumnId),
    Row(RowId),
    Table,
}

#[derive(Clone, Copy, Debug)]
pub enum Pending {
    NewRow { rows_before: usize },
    NewColumn { columns_before: usize },
}

#[derive(Clone, Default)]
pub struct FilterDraft {
    pub text: String,
    pub min: String,
    pub max: String,
}

/// The cell being typed in, in the open table `item`, which its card leaves out.
pub fn editing_cell(ctx: &egui::Context, item: fc_core::Id) -> Option<CellAt> {
    let state: OpenState = ctx.data(|data| data.get_temp(state_id(item)))?;
    if state.is_editing_cell { state.selected } else { None }
}

pub fn state_id(item: fc_core::Id) -> egui::Id {
    egui::Id::unique(("table_open", item))
}

/// Maps the card's local world units to the screen and back. The open table ignores the item's rotation.
// ponytail: a rotated table opens unrotated over itself; rotate the overlay when someone rotates tables.
#[derive(Clone, Copy)]
pub struct CardFrame {
    pub card: Rect,
    pub scale: f32,
}

impl CardFrame {
    pub fn to_local(self, screen: Pos2) -> Pos2 {
        ((screen - self.card.min) / self.scale).to_pos2()
    }

    pub fn to_screen(self, local: Rect) -> Rect {
        Rect::from_min_size(self.card.min + local.min.to_vec2() * self.scale, local.size() * self.scale)
    }
}

/// Everything one frame of the open table reads.
pub struct Frame<'a> {
    pub item: &'a Item,
    pub board: BoardId,
    pub table: &'a Table,
    pub view: Arc<TableView>,
    pub card: CardFrame,
    pub project: &'a ProjectInfo,
    pub people: &'a [Person],
    pub region: Region,
}

impl Frame<'_> {
    pub fn layout(&self) -> &TableLayout {
        &self.view.layout
    }

    /// (stored row, column position) of a cell given by ids.
    pub fn index(&self, at: CellAt) -> Option<(usize, usize)> {
        super::cell_index(self.table, at)
    }

    pub fn at(&self, row: usize, column: usize) -> CellAt {
        CellAt { row: self.table.rows[row].id, column: self.table.columns[column].id }
    }

    pub fn command(&self, cmd: TableCommand) -> Command {
        Command::Table(cmd)
    }

    pub fn cell_show(&self, row: usize, column: usize) -> &CellShow {
        self.view.cell(row, column)
    }

    /// A `TableCellSet` for a cell, already in stored form.
    pub fn set_cell(&self, at: CellAt, value: String) -> Command {
        let set = TableCellSet { board: self.board, item: self.item.id, row: at.row, column: at.column, value };
        Command::Table(TableCommand::CellSet(set))
    }
}

impl OpenState {
    /// The state right after a double-click opened `opened`.
    fn opened(opened: Opened, frame: &Frame<'_>, buffer: &mut String) -> Self {
        let mut state = OpenState::default();
        match opened {
            Opened::Table => {}
            Opened::Title => state.open_composer(Composer::Title, buffer, frame.table.title.clone()),
            Opened::ColumnName(column) => {
                let name = frame.table.columns.iter().find(|c| c.id == column).map(|c| c.name.clone());
                state.open_composer(Composer::ColumnName(column), buffer, name.unwrap_or_default());
            }
            Opened::Cell(at) => {
                state.selected = Some(at);
                start_editing(frame, &mut state, buffer, None);
            }
        }
        state
    }

    pub fn open_composer(&mut self, composer: Composer, buffer: &mut String, text: String) {
        self.composer = Some(composer);
        self.is_editing_cell = false;
        self.focus_field = true;
        *buffer = text;
    }

    pub fn select(&mut self, at: CellAt) {
        self.selected = Some(at);
        self.range_end = None;
        self.is_editing_cell = false;
    }

    /// Forgets cells, columns and rows that were deleted.
    fn forget_missing(&mut self, table: &Table) {
        let exists = |at: &CellAt| super::cell_index(table, *at).is_some();
        if !self.selected.as_ref().is_some_and(exists) {
            self.selected = None;
            self.is_editing_cell = false;
        }
        if !self.range_end.as_ref().is_some_and(exists) {
            self.range_end = None;
        }
        if let Some(Composer::ColumnName(column)) = self.composer
            && !table.columns.iter().any(|c| c.id == column)
        {
            self.composer = None;
        }
    }
}

/// One frame of the open table. Returns the response the canvas watches for focus.
pub fn edit(ui: &mut egui::Ui, edit: PartEdit<'_>, table: &Table) -> Option<Response> {
    let ctx = ui.ctx().clone();
    let id = state_id(edit.item.id);
    let region = table.region_or(user_region());
    let inputs = ViewInputs { board: edit.board, item: edit.item.id, region, people: &edit.ws.people, doc: edit.doc };
    let frame = Frame {
        item: edit.item,
        board: edit.board,
        table,
        view: cache::shared_view(&ctx, table, &inputs),
        card: CardFrame { card: edit.card, scale: edit.scale },
        project: edit.ws.project_info(edit.board),
        people: &edit.ws.people,
        region,
    };
    let mut state = if edit.is_loaded {
        ctx.data(|data| data.get_temp::<OpenState>(id)).unwrap_or_default()
    } else {
        OpenState::opened(Opened::from_part(edit.part), &frame, edit.buffer)
    };
    state.forget_missing(table);
    resolve_pending(&frame, &mut state, edit.buffer);
    let anchor = ui.interact(edit.card, id.with("anchor"), Sense::click_and_drag());
    let commands = edit.commands;
    handle_pointer(&anchor, &frame, &mut state, edit.buffer, commands);
    let mut is_closing = false;
    if anchor.has_focus() && !state.is_editing_cell && state.composer.is_none() {
        is_closing = handle_keys(ui, &frame, &mut state, edit.buffer, commands);
    }
    paint_overlay(ui, &anchor, &frame, &state);
    let had_field = state.is_editing_cell || state.composer.is_some();
    let field = cell_editor::show(ui, &frame, &mut state, edit.buffer, commands);
    if had_field && field.is_none() {
        // The field closed (Enter, Tab, Escape): the keyboard goes back to the table.
        anchor.request_focus();
    }
    let popup = cell_editor::choices(&ctx, &frame, &state, commands);
    menu::show(&anchor, &frame, &mut state, edit.buffer, commands);

    is_closing |= is_pressed_outside(&ctx, edit.card, popup);
    if is_closing {
        state = OpenState::default();
    }
    ctx.data_mut(|data| data.insert_temp(id, state));
    Some(focus(&ctx, anchor, field, is_closing, edit.card, popup))
}

/// The response the canvas watches: a focused field of the open table (or of one of its menus), else the anchor,
/// focused while open. Arrows and Tab stay with the anchor instead of moving the focus.
fn focus(
    ctx: &egui::Context,
    anchor: Response,
    field: Option<Response>,
    is_closing: bool,
    card: Rect,
    popup: Option<Rect>,
) -> Response {
    if is_closing {
        anchor.surrender_focus();
        return anchor;
    }
    if let Some(field) = field
        && field.has_focus()
    {
        return field;
    }
    let focused = ctx.memory(|memory| memory.focused()).and_then(|id| ctx.read_response(id));
    if let Some(focused) = focused
        && focused.id != anchor.id
    {
        let is_ours = card.contains_rect(focused.rect) || popup.is_some_and(|rect| rect.intersects(focused.rect));
        if is_ours || egui::Popup::is_any_open(ctx) {
            return focused;
        }
    }
    anchor.request_focus();
    let filter = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false };
    ctx.memory_mut(|memory| memory.set_focus_lock_filter(anchor.id, filter));
    anchor
}

/// A press this frame outside the card and the choices under the selected cell, with no menu open.
fn is_pressed_outside(ctx: &egui::Context, card: Rect, popup: Option<Rect>) -> bool {
    if egui::Popup::is_any_open(ctx) {
        return false;
    }
    let press = ctx.input(|input| if input.pointer.any_pressed() { input.pointer.press_origin() } else { None });
    let Some(press) = press else { return false };
    !card.contains(press) && !popup.is_some_and(|rect| rect.contains(press))
}

/// Selects the row or names the column that "+ Row" or "+" added last frame.
fn resolve_pending(frame: &Frame<'_>, state: &mut OpenState, buffer: &mut String) {
    let table = frame.table;
    match state.pending.take() {
        Some(Pending::NewRow { rows_before }) if table.rows.len() > rows_before && !table.columns.is_empty() => {
            state.select(frame.at(table.rows.len() - 1, 0));
            start_editing(frame, state, buffer, None);
        }
        Some(Pending::NewColumn { columns_before }) if table.columns.len() > columns_before => {
            let Some(column) = table.columns.last() else { return };
            state.open_composer(Composer::ColumnName(column.id), buffer, column.name.clone());
        }
        Some(Pending::NewRow { .. } | Pending::NewColumn { .. }) | None => {}
    }
}

// ------------------------------------------------------------------ editing a cell

/// Starts typing in the selected cell: from `typed` (the first key), or from the cell's value. Checkbox, rating
/// and page cells have no text to type.
pub fn start_editing(frame: &Frame<'_>, state: &mut OpenState, buffer: &mut String, typed: Option<String>) {
    let Some(at) = state.selected else { return };
    let Some((row, column)) = frame.index(at) else { return };
    let kind = frame.table.columns[column].kind;
    if matches!(kind, ColumnKind::Checkbox | ColumnKind::Rating | ColumnKind::Document) {
        return;
    }
    *buffer = match typed {
        Some(typed) => typed,
        None => display::edit_text(frame.table, row, column, frame.region, frame.people),
    };
    state.is_editing_cell = true;
    state.composer = None;
    state.focus_field = true;
}

/// Stores what was typed in a cell, read in the user's region, when it differs from the cell.
pub fn commit_cell(frame: &Frame<'_>, at: CellAt, buffer: &str, commands: &mut Vec<Command>) {
    let Some((row, column)) = frame.index(at) else { return };
    let typed = buffer.replace('\n', " ");
    let value = cell::parse_typed(&frame.table.columns[column], &typed, frame.region, frame.people);
    if value != frame.table.cell(row, column) {
        commands.push(frame.set_cell(at, value));
    }
}

/// Where the selection moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    Left,
    Right,
    /// Right, then the first cell of the next row (Tab).
    Next,
    /// Left, then the last cell of the row above (Shift+Tab).
    Previous,
}

/// The cell one step from `from` (stored row, column), skipping the rest of a merged block and hidden rows.
pub fn step(layout: &TableLayout, from: (usize, usize), direction: Step) -> Option<(usize, usize)> {
    let columns = layout.column_x.len() - 1;
    let (row, column) = from;
    let position = layout.position(row)?;
    let block = layout.anchor(row, column);
    let next = |position: usize, column: usize| layout.rows.get(position).map(|row| layout.anchor(*row, column));
    match direction {
        Step::Right | Step::Next => {
            let mut next_column = column + 1;
            while next_column < columns && layout.anchor(row, next_column) == block {
                next_column += 1;
            }
            if next_column < columns {
                return Some(layout.anchor(row, next_column));
            }
            if direction == Step::Next { next(position + 1, 0) } else { None }
        }
        Step::Left | Step::Previous => {
            let (_, block_column) = block;
            if block_column > 0 {
                return Some(layout.anchor(row, block_column - 1));
            }
            if direction != Step::Previous || position == 0 {
                return None;
            }
            next(position - 1, columns.saturating_sub(1))
        }
        Step::Down => {
            let mut next_position = position + 1;
            while layout.rows.get(next_position).is_some_and(|row| layout.anchor(*row, column) == block) {
                next_position += 1;
            }
            next(next_position, column)
        }
        Step::Up => {
            let (block_row, _) = block;
            let top = layout.position(block_row)?;
            if top == 0 { None } else { next(top - 1, column) }
        }
    }
}

/// Moves the selection one step; at the edge it stays.
pub fn move_selection(frame: &Frame<'_>, state: &mut OpenState, direction: Step) {
    let Some(from) = state.selected.and_then(|at| frame.index(at)) else { return };
    if let Some((row, column)) = step(frame.layout(), from, direction) {
        state.select(frame.at(row, column));
    }
}

// ------------------------------------------------------------------ pointer

fn handle_pointer(
    anchor: &Response,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    commands: &mut Vec<Command>,
) {
    let local_of = |screen: Pos2| frame.card.to_local(screen);
    let hit_at = |screen: Pos2| frame.layout().hit(local_of(screen));
    let modifiers = anchor.ctx.input(|input| input.modifiers);
    if anchor.drag_started_by(egui::PointerButton::Primary)
        && let Some(origin) = anchor.ctx.input(|input| input.pointer.press_origin())
    {
        state.drag = start_drag(frame, state, local_of(origin));
    }
    if let (Some(Dragging::Range), Some(pointer)) = (state.drag, anchor.interact_pointer_pos())
        && let Some(TableHit::Cell { row, column }) = hit_at(pointer)
    {
        state.range_end = Some(frame.at(row, column));
    }
    if anchor.drag_stopped()
        && let Some(drag) = state.drag.take()
        && let Some(pointer) = anchor.interact_pointer_pos().or(anchor.ctx.pointer_latest_pos())
    {
        end_drag(frame, drag, local_of(pointer), commands);
    }
    if anchor.secondary_clicked() {
        state.menu = anchor.interact_pointer_pos().map(|pointer| menu_target(frame, state, hit_at(pointer)));
    }
    if anchor.double_clicked() {
        match anchor.interact_pointer_pos().and_then(hit_at) {
            Some(TableHit::Title) => state.open_composer(Composer::Title, buffer, frame.table.title.clone()),
            Some(TableHit::Header(column) | TableHit::ColumnEdge(column)) => {
                let data = &frame.table.columns[column];
                state.open_composer(Composer::ColumnName(data.id), buffer, data.name.clone());
            }
            Some(TableHit::Cell { row, column }) if !is_one_click_kind(frame, column) => {
                state.select(frame.at(row, column));
                start_editing(frame, state, buffer, None);
            }
            _ => {}
        }
        return;
    }
    if anchor.clicked()
        && let Some(pointer) = anchor.interact_pointer_pos()
    {
        click(&anchor.ctx, frame, state, buffer, commands, local_of(pointer), modifiers);
    }
}

/// Checkbox and rating cells change with one click, so a double-click doesn't edit them.
fn is_one_click_kind(frame: &Frame<'_>, column: usize) -> bool {
    matches!(frame.table.columns[column].kind, ColumnKind::Checkbox | ColumnKind::Rating)
}

fn click(
    ctx: &egui::Context,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    commands: &mut Vec<Command>,
    local: Pos2,
    modifiers: Modifiers,
) {
    let (board, item) = (frame.board, frame.item.id);
    match frame.layout().hit(local) {
        Some(TableHit::Cell { row, column }) => {
            let clicked = Clicked { cell: (row, column), local, modifiers };
            click_cell(ctx, frame, state, buffer, commands, clicked);
        }
        Some(TableHit::RowNumber(row)) if !frame.table.columns.is_empty() => {
            state.select(frame.at(row, 0));
            state.range_end = Some(frame.at(row, frame.table.columns.len() - 1));
        }
        Some(TableHit::AddRow) => {
            let add = TableRowAdd { board, item, index: None, cells: Default::default() };
            commands.push(Command::Table(TableCommand::RowAdd(add)));
            state.pending = Some(Pending::NewRow { rows_before: frame.table.rows.len() });
        }
        Some(TableHit::AddColumn) => {
            let name = format!("Column {}", column_letters(frame.table.columns.len()));
            let add = TableColumnAdd { board, item, name, ..Default::default() };
            commands.push(Command::Table(TableCommand::ColumnAdd(add)));
            state.pending = Some(Pending::NewColumn { columns_before: frame.table.columns.len() });
        }
        Some(TableHit::Title | TableHit::Header(_) | TableHit::ColumnEdge(_) | TableHit::RowNumber(_)) | None => {
            state.range_end = None;
        }
    }
}

/// A click on a cell: which (stored row, column), where on the card and with which keys held.
struct Clicked {
    cell: (usize, usize),
    local: Pos2,
    modifiers: Modifiers,
}

fn click_cell(
    ctx: &egui::Context,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    commands: &mut Vec<Command>,
    clicked: Clicked,
) {
    let Clicked { cell: (row, column), local, modifiers } = clicked;
    let at = frame.at(row, column);
    if modifiers.shift && state.selected.is_some() {
        state.range_end = Some(at);
        return;
    }
    let was_selected = state.selected == Some(at) && state.range_end.is_none();
    state.select(at);
    let column_data = &frame.table.columns[column];
    let stored = frame.table.cell(row, column);
    match column_data.kind {
        ColumnKind::Checkbox if !stored.starts_with('=') => {
            let value = if cell::is_checked(stored) { String::new() } else { "true".to_owned() };
            commands.push(frame.set_cell(at, value));
        }
        ColumnKind::Rating if !stored.starts_with('=') => {
            let Some(rect) = frame.layout().cell_rect(row, column) else { return };
            let align = look::cell_align(frame.table, row, column, frame.cell_show(row, column));
            let Some(stars) = look::star_at(rect, align, local.x) else { return };
            // Clicking the current rating again clears it.
            let value = if cell::rating(stored) == Some(stars) { String::new() } else { stars.to_string() };
            commands.push(frame.set_cell(at, value));
        }
        ColumnKind::Document if frame.cell_show(row, column) == &CellShow::Page(false) => {
            let create = TableRowPageCreate { board: frame.board, item: frame.item.id, row: at.row };
            commands.push(Command::Table(TableCommand::RowPageCreate(create)));
        }
        ColumnKind::Url | ColumnKind::Email | ColumnKind::Phone if modifiers.command => {
            if let Some(target) = cell::link_target(column_data.kind, stored) {
                ctx.open_url(egui::OpenUrl::new_tab(target));
            }
        }
        _ if was_selected => start_editing(frame, state, buffer, None),
        _ => {}
    }
}

fn start_drag(frame: &Frame<'_>, state: &mut OpenState, local: Pos2) -> Option<Dragging> {
    let table = frame.table;
    match frame.layout().hit(local)? {
        TableHit::ColumnEdge(column) => {
            let data = &table.columns[column];
            Some(Dragging::Resize { column: data.id, start_width: data.width, grab_x: local.x })
        }
        TableHit::Header(column) => Some(Dragging::Column(table.columns[column].id)),
        TableHit::RowNumber(row) => Some(Dragging::Row(table.rows[row].id)),
        TableHit::Cell { row, column } => {
            state.select(frame.at(row, column));
            Some(Dragging::Range)
        }
        TableHit::Title | TableHit::AddRow | TableHit::AddColumn => None,
    }
}

fn end_drag(frame: &Frame<'_>, drag: Dragging, local: Pos2, commands: &mut Vec<Command>) {
    let (board, item) = (frame.board, frame.item.id);
    let table = frame.table;
    match drag {
        Dragging::Resize { column, start_width, grab_x } => {
            let width = resized_width(start_width, grab_x, local.x);
            if (width - start_width).abs() >= 1.0 {
                let update = TableColumnUpdate { board, item, column, width: Some(width), ..Default::default() };
                commands.push(Command::Table(TableCommand::ColumnUpdate(update)));
            }
        }
        Dragging::Column(column) => {
            let Some(current) = table.columns.iter().position(|c| c.id == column) else { return };
            let index = frame.layout().column_slot(local.x, current);
            if index != current {
                let column_move = TableColumnMove { board, item, column, index };
                commands.push(Command::Table(TableCommand::ColumnMove(column_move)));
            }
        }
        Dragging::Row(row) => {
            let Some(current) = table.rows.iter().position(|r| r.id == row) else { return };
            let index = frame.layout().row_slot(local.y, current);
            if index != current {
                let row_move = TableRowMove { board, item, row, index };
                commands.push(Command::Table(TableCommand::RowMove(row_move)));
            }
        }
        Dragging::Range => {}
    }
}

fn resized_width(start_width: f32, grab_x: f32, x: f32) -> f32 {
    (start_width + x - grab_x).round().clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH)
}

/// What a right-click at `hit` opens the menu for. A cell inside the selected range keeps the range.
fn menu_target(frame: &Frame<'_>, state: &mut OpenState, hit: Option<TableHit>) -> MenuTarget {
    match hit {
        Some(TableHit::Cell { row, column }) => {
            let at = frame.at(row, column);
            let is_in_range = menu::range_cells(frame, state).contains(&at);
            if !is_in_range {
                state.select(at);
            }
            MenuTarget::Cell(at)
        }
        Some(TableHit::Header(column) | TableHit::ColumnEdge(column)) => {
            MenuTarget::Column(frame.table.columns[column].id)
        }
        Some(TableHit::RowNumber(row)) => MenuTarget::Row(frame.table.rows[row].id),
        Some(TableHit::Title | TableHit::AddRow | TableHit::AddColumn) | None => MenuTarget::Table,
    }
}

// ------------------------------------------------------------------ keys

/// Keys on the selected cell while nothing is being typed. Returns true when Escape closes the table.
fn handle_keys(
    ui: &mut egui::Ui,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    commands: &mut Vec<Command>,
) -> bool {
    if take_key(ui, Key::Escape).is_some() {
        return true;
    }
    if state.selected.is_none() {
        return false;
    }
    let moves = [
        (Key::ArrowUp, Step::Up),
        (Key::ArrowDown, Step::Down),
        (Key::ArrowLeft, Step::Left),
        (Key::ArrowRight, Step::Right),
    ];
    for (key, direction) in moves {
        if take_key(ui, key).is_some() {
            move_selection(frame, state, direction);
        }
    }
    if let Some(modifiers) = take_key(ui, Key::Tab) {
        move_selection(frame, state, if modifiers.shift { Step::Previous } else { Step::Next });
    }
    if take_key(ui, Key::Delete).is_some() || take_key(ui, Key::Backspace).is_some() {
        for at in menu::range_cells(frame, state) {
            commands.push(frame.set_cell(at, String::new()));
        }
    }
    if take_key(ui, Key::Enter).is_some() {
        enter_on_selected(frame, state, buffer, commands);
    }
    if let Some(typed) = take_typed_text(ui) {
        type_on_selected(frame, state, buffer, commands, typed);
    }
    false
}

/// Enter edits the selected cell, or toggles it when it is a checkbox.
fn enter_on_selected(frame: &Frame<'_>, state: &mut OpenState, buffer: &mut String, commands: &mut Vec<Command>) {
    let Some(at) = state.selected else { return };
    let Some((row, column)) = frame.index(at) else { return };
    if frame.table.columns[column].kind == ColumnKind::Checkbox {
        let is_checked = cell::is_checked(frame.table.cell(row, column));
        commands.push(frame.set_cell(at, if is_checked { String::new() } else { "true".to_owned() }));
        return;
    }
    start_editing(frame, state, buffer, None);
}

/// Typing on a selected cell replaces its value, as in a spreadsheet. A digit on a rating sets the stars and a
/// space toggles a checkbox.
fn type_on_selected(
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    commands: &mut Vec<Command>,
    typed: String,
) {
    let Some(at) = state.selected else { return };
    let Some((_, column)) = frame.index(at) else { return };
    match frame.table.columns[column].kind {
        ColumnKind::Rating => {
            if let Some(stars) = cell::rating(typed.trim()) {
                commands.push(frame.set_cell(at, if stars == 0 { String::new() } else { stars.to_string() }));
            }
        }
        ColumnKind::Checkbox if typed == " " => enter_on_selected(frame, state, buffer, commands),
        ColumnKind::Checkbox | ColumnKind::Document => {}
        _ => start_editing(frame, state, buffer, Some(typed)),
    }
}

/// Takes the first press of `key` out of this frame's input (so nothing else sees it) and returns its modifiers.
pub fn take_key(ui: &mut egui::Ui, key: Key) -> Option<Modifiers> {
    ui.input_mut(|input| {
        let index = input.events.iter().position(|event| {
            matches!(event, Event::Key { key: pressed, pressed: true, .. } if *pressed == key)
        })?;
        let Event::Key { modifiers, .. } = input.events.remove(index) else { return None };
        Some(modifiers)
    })
}

/// Takes the text typed this frame out of the input, when there is some and no command key is held.
fn take_typed_text(ui: &mut egui::Ui) -> Option<String> {
    ui.input_mut(|input| {
        if input.modifiers.command || input.modifiers.ctrl {
            return None;
        }
        let mut typed = String::new();
        input.events.retain(|event| match event {
            Event::Text(text) => {
                typed.push_str(text);
                false
            }
            _ => true,
        });
        if typed.is_empty() { None } else { Some(typed) }
    })
}

// ------------------------------------------------------------------ overlay

/// The selected range and cell, the hovered resize edge, and while dragging where the column or row lands.
fn paint_overlay(ui: &egui::Ui, anchor: &Response, frame: &Frame<'_>, state: &OpenState) {
    let painter = ui.painter();
    let accent = Stroke::new(SELECTION_WIDTH, theme::accent());
    let layout = frame.layout();
    for at in menu::range_cells(frame, state) {
        let Some((row, column)) = frame.index(at) else { continue };
        if let Some(rect) = layout.cell_rect(row, column) {
            painter.rect_filled(frame.card.to_screen(rect), 0.0, theme::accent().gamma_multiply(RANGE_TINT));
        }
    }
    if let Some((row, column)) = state.selected.and_then(|at| frame.index(at))
        && let Some(rect) = layout.cell_rect(row, column)
    {
        painter.rect_stroke(frame.card.to_screen(rect), 0.0, accent, egui::StrokeKind::Inside);
    }
    let pointer = anchor.hover_pos().or(anchor.interact_pointer_pos());
    let Some(pointer) = pointer else { return };
    let local = frame.card.to_local(pointer);
    let line = |from: Pos2, to: Pos2| {
        let rect = frame.card.to_screen(Rect::from_two_pos(from, to));
        painter.line_segment([rect.min, rect.max], accent);
    };
    let top = layout.header.min.y;
    let bottom = layout.add_row.min.y;
    match state.drag {
        Some(Dragging::Resize { column, start_width, grab_x }) => {
            let Some(index) = frame.table.columns.iter().position(|c| c.id == column) else { return };
            let x = layout.column_x[index] + resized_width(start_width, grab_x, local.x);
            line(Pos2::new(x, top), Pos2::new(x, bottom));
        }
        Some(Dragging::Column(column)) => {
            let Some(index) = frame.table.columns.iter().position(|c| c.id == column) else { return };
            let slot = layout.column_slot(local.x, index);
            let Some(x) = column_slot_x(layout, index, slot) else { return };
            line(Pos2::new(x, top), Pos2::new(x, bottom));
        }
        Some(Dragging::Row(_)) => {
            let y = row_slot_y(layout, local.y);
            line(Pos2::new(layout.header.min.x, y), Pos2::new(layout.header.max.x, y));
        }
        Some(Dragging::Range) => {}
        None => paint_hover(ui, frame, local),
    }
}

/// The x of the line where a column dragged to slot `slot` lands.
fn column_slot_x(layout: &TableLayout, dragged: usize, slot: usize) -> Option<f32> {
    let others: Vec<usize> = (0..layout.column_x.len() - 1).filter(|column| *column != dragged).collect();
    match others.get(slot) {
        Some(next) => Some(layout.column_x[*next]),
        None => others.last().map(|last| layout.column_x[last + 1]),
    }
}

/// The y of the line where a row dragged to local `y` lands (between shown rows).
fn row_slot_y(layout: &TableLayout, y: f32) -> f32 {
    let gaps = layout.rows.len() as f32;
    let gap = ((y - layout.body_top) / super::layout::ROW_HEIGHT + 0.5).floor().clamp(0.0, gaps);
    layout.body_top + gap * super::layout::ROW_HEIGHT
}

/// A resize cursor over a header's edge, a grab cursor over headers and row numbers.
fn paint_hover(ui: &egui::Ui, frame: &Frame<'_>, local: Pos2) {
    let icon = match frame.layout().hit(local) {
        Some(TableHit::ColumnEdge(_)) => egui::CursorIcon::ResizeHorizontal,
        Some(TableHit::Header(_) | TableHit::RowNumber(_)) => egui::CursorIcon::Grab,
        Some(TableHit::AddRow | TableHit::AddColumn) => egui::CursorIcon::PointingHand,
        Some(TableHit::Cell { column, .. }) if is_one_click_kind(frame, column) => egui::CursorIcon::PointingHand,
        Some(TableHit::Title | TableHit::Cell { .. }) | None => return,
    };
    ui.ctx().set_cursor_icon(icon);
}

/// The local rect of the editing field over a cell: its first row, inset by the cell's padding.
pub fn cell_field(rect: Rect) -> Rect {
    let row = Rect::from_min_size(rect.min, Vec2::new(rect.width(), super::layout::ROW_HEIGHT.min(rect.height())));
    row.shrink2(Vec2::new(CELL_PAD, 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::kinds::{CellMerge, TableColumn, TableRow};

    fn grid(rows: u64, columns: u64) -> Table {
        let column = |id: u64| TableColumn { id: ColumnId(id), ..TableColumn::named("C") };
        Table {
            columns: (1..=columns).map(column).collect(),
            rows: (1..=rows).map(|id| TableRow { id: RowId(id), ..Default::default() }).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn tab_wraps_to_the_next_row_and_shift_tab_back() {
        let table = grid(2, 2);
        let layout = TableLayout::new(&table, vec![0, 1]);
        assert_eq!(step(&layout, (0, 1), Step::Next), Some((1, 0)));
        assert_eq!(step(&layout, (1, 0), Step::Previous), Some((0, 1)));
        assert_eq!(step(&layout, (1, 1), Step::Next), None);
        assert_eq!(step(&layout, (0, 1), Step::Right), None);
    }

    #[test]
    fn steps_skip_merged_blocks_and_hidden_rows() {
        let mut table = grid(4, 3);
        table.merges.push(CellMerge { row: RowId(1), column: ColumnId(1), rows: 2, columns: 2 });
        let layout = TableLayout::new(&table, vec![0, 1, 3]);
        assert_eq!(step(&layout, (0, 0), Step::Right), Some((0, 2)));
        assert_eq!(step(&layout, (0, 0), Step::Down), Some((3, 0)), "past the block and the hidden row 2");
        assert_eq!(step(&layout, (3, 1), Step::Up), Some((0, 0)), "into the block, at its anchor");
        assert_eq!(step(&layout, (0, 2), Step::Left), Some((0, 0)));
    }

    #[test]
    fn a_resized_column_keeps_within_the_allowed_widths() {
        assert_eq!(resized_width(160.0, 100.0, 140.0), 200.0);
        assert_eq!(resized_width(160.0, 100.0, -900.0), MIN_COLUMN_WIDTH);
    }
}
