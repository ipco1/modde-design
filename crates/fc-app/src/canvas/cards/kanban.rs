//! Kanban card (DR5.15); the ticket card (DR5.15.3) is in `ticket_card.rs`.
//!
//! A kanban is a white card with a title row and columns of tickets. Double-click opens it (`open.rs`): then
//! tickets drag between columns (or out onto the board, where they become ticket cards), columns drag to reorder,
//! a click opens a ticket's detail panel (`detail.rs`), and right-click has the column and ticket menus. A ticket
//! card dropped on a kanban goes into the column under the pointer ([`drop_ticket_cards`], called by the move drag).
//! Ticket and label colours keep their text readable on any fill (`look.rs`).
//!
//! Every change is a `KanbanCommand` (tools `kanban_*`), so an agent can do the same over MCP.

mod detail;
mod layout;
mod look;
mod open;
mod ticket_card;
#[cfg(test)]
mod canvas_tests;

use super::{Card, CardPaint, CardView, DoubleClick, PartEdit};
use crate::app::FrankApp;
use crate::canvas::create::create_item;
use crate::canvas::menu::AddEntry;
use crate::canvas::paint::{Anchor, CARD_RADIUS, Geo, Line, card};
use crate::canvas::{Field, Part};
use crate::icons::Icon;
use crate::theme;
use eframe::egui::{self, Rect, pos2, vec2};
use fc_core::ids::{ColumnId, TicketId};
use fc_core::kinds::kanban::{KanbanColumnAdd, KanbanColumnDelete, KanbanColumnMove, KanbanColumnUpdate};
use fc_core::kinds::kanban::{KanbanTicketAttach, KanbanUpdate, TICKET_CARD_SIZE};
use fc_core::kinds::{Kanban, KanbanColumn, KanbanCommand, Ticket};
use fc_core::{BoardId, Command, Document, Id, Item, ItemKind, V2, v2};
use layout::{KanbanHit, KanbanLayout};
use look::{COLUMN_DOT_RADIUS, COLUMN_RADIUS, TicketPainter};
pub use ticket_card::TicketCard;

/// Context menu entries that add a kanban or a ticket card at the clicked point.
pub const ADD: &[AddEntry] = &[
    // ponytail: Phosphor has a `kanban` icon; until icons.rs ships it, the kanban borrows the wall's columns icon.
    AddEntry { label: "New kanban", icon: Icon::Columns, add: add_kanban },
    AddEntry { label: "New ticket", icon: Icon::CheckSquare, add: add_ticket_card },
];

/// Width of a new kanban (world units); its height follows its columns.
const NEW_KANBAN_WIDTH: f32 = 600.0;
// ponytail: the three starting columns are my choice (the usual kanban start).
const NEW_KANBAN_COLUMNS: [&str; 3] = ["To do", "Doing", "Done"];

const KANBAN_TITLE_FONT: f32 = 15.0;
const COLUMN_NAME_FONT: f32 = 13.0;
const SMALL_FONT: f32 = 12.0;
/// Inset of text inside a column header.
const HEADER_INSET: f32 = 10.0;

/// Card heights snap to this grid, so text metrics at different zooms don't make them jitter.
const HEIGHT_GRID: f32 = 4.0;

/// What a double-click opened, kept in the editing `Part` (`aspect` says which, `id` is the ticket or column).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opened {
    Board,
    Ticket(TicketId),
    ColumnName(ColumnId),
    Title,
}

impl Opened {
    const BOARD: u64 = 0;
    const TICKET: u64 = 1;
    const COLUMN_NAME: u64 = 2;
    const TITLE: u64 = 3;

    fn part(self) -> Part {
        match self {
            Opened::Board => Part { id: 0, aspect: Self::BOARD },
            Opened::Ticket(ticket) => Part { id: ticket.0, aspect: Self::TICKET },
            Opened::ColumnName(column) => Part { id: column.0, aspect: Self::COLUMN_NAME },
            Opened::Title => Part { id: 0, aspect: Self::TITLE },
        }
    }

    fn from_part(part: Part) -> Self {
        match part.aspect {
            Self::TICKET => Opened::Ticket(TicketId(part.id)),
            Self::COLUMN_NAME => Opened::ColumnName(ColumnId(part.id)),
            Self::TITLE => Opened::Title,
            _ => Opened::Board,
        }
    }
}

// ------------------------------------------------------------------ kanban card

pub struct KanbanCard;

impl Card for KanbanCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Kanban(kanban) = &view.item.kind else { return None };
        let geo = view.geo;
        let size = view.transform.size;
        let layout = layout::layout(kanban, size.x);
        card(paint.painter, geo, view.fill());
        let is_open = matches!(view.editing, Some(Field::Part(_)));
        let is_active = is_open || paint.selection.contains(&view.item.id);
        let dragged = if is_open { open::dragged_ticket(paint.painter.ctx(), view.item.id) } else { None };
        let tickets = TicketPainter::new(paint, geo);
        paint_kanban_title(&tickets, paint, kanban, &layout, is_active);
        for (column, column_box) in kanban.columns.iter().zip(&layout.columns) {
            paint_column(&tickets, paint, kanban, column, column_box, dragged, is_active);
        }
        if let Some(empty) = layout.empty
            && geo.shows_text(SMALL_FONT)
        {
            let hint = "No columns yet. Double-click, then + Column";
            let line = Line { text: hint, font: paint.fonts.regular(SMALL_FONT), color: theme::text_secondary() };
            let at = vec2(empty.min.x, empty.center().y);
            geo.line_mid(paint.painter, line, at, empty.width(), Anchor::Start);
        }
        let wanted = v2(layout.size.x, layout.size.y);
        let is_resized = (wanted.x - size.x).abs() > 0.5 || (wanted.y - size.y).abs() > 0.5;
        if is_resized { Some(wanted) } else { None }
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, item: &Item, local: V2, size: V2) -> DoubleClick {
        let ItemKind::Kanban(kanban) = &item.kind else { return DoubleClick::Nothing };
        let opened = match layout::layout(kanban, size.x).hit(pos2(local.x, local.y)) {
            Some(KanbanHit::Ticket(ticket)) => Opened::Ticket(ticket),
            Some(KanbanHit::ColumnHeader(column)) => Opened::ColumnName(column),
            Some(KanbanHit::Title) => Opened::Title,
            Some(KanbanHit::AddColumn | KanbanHit::AddTicket(_) | KanbanHit::Column(_)) | None => Opened::Board,
        };
        DoubleClick::Edit(Field::Part(opened.part()))
    }

    fn edit_part(&self, ui: &mut egui::Ui, edit: PartEdit<'_>) -> Option<egui::Response> {
        let ItemKind::Kanban(kanban) = &edit.item.kind else { return None };
        open::edit(ui, edit, kanban)
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Kanban(kanban) = &item.kind else { return };
        kanban_inspector(ui, kanban, item.id, board, edits);
    }
}

fn paint_kanban_title(
    tickets: &TicketPainter<'_>,
    paint: &CardPaint<'_>,
    kanban: &Kanban,
    layout: &KanbanLayout,
    is_active: bool,
) {
    let geo = tickets.geo;
    if !geo.shows_text(KANBAN_TITLE_FONT) {
        return;
    }
    let line = match kanban.title.as_str() {
        "" => Line {
            text: "Untitled kanban",
            font: paint.fonts.strong(KANBAN_TITLE_FONT),
            color: theme::text_secondary(),
        },
        title => Line { text: title, font: paint.fonts.strong(KANBAN_TITLE_FONT), color: theme::text_primary() },
    };
    let title = layout.title;
    geo.line_mid(paint.painter, line, vec2(title.min.x, title.center().y), title.width(), Anchor::Start);
    if is_active {
        let add = layout.add_column;
        let line = Line { text: "+ Column", font: paint.fonts.regular(SMALL_FONT), color: theme::text_secondary() };
        geo.line_mid(paint.painter, line, vec2(add.max.x, add.center().y), add.width(), Anchor::End);
    }
}

/// One column: its panel, its header (colour dot, name, ticket count), its tickets and, while the kanban is
/// selected or open, its "+ Add ticket" row.
fn paint_column(
    tickets: &TicketPainter<'_>,
    paint: &CardPaint<'_>,
    kanban: &Kanban,
    column: &KanbanColumn,
    column_box: &layout::ColumnBox,
    dragged: Option<TicketId>,
    is_active: bool,
) {
    let geo = tickets.geo;
    let (panel, header_text) = look::column_colors(column.color, tickets.project);
    tickets.panel(column_box.frame, COLUMN_RADIUS, panel, None);
    if geo.shows_text(COLUMN_NAME_FONT) {
        let header = column_box.header;
        let mut name_x = header.min.x + HEADER_INSET;
        if let Some(color) = column.color {
            let dot = theme::color(color.fill(crate::canvas::paint::content_theme(), &tickets.project.colors), 1.0);
            let center = geo.at(vec2(name_x + COLUMN_DOT_RADIUS, header.center().y));
            paint.painter.circle_filled(center, COLUMN_DOT_RADIUS * geo.scale, dot.gamma_multiply(geo.opacity));
            name_x += COLUMN_DOT_RADIUS * 2.0 + HEADER_INSET * 0.5;
        }
        let count = column_box.tickets.len().to_string();
        let count_line = Line { text: &count, font: paint.fonts.regular(SMALL_FONT), color: header_text };
        let right = header.max.x - HEADER_INSET;
        let count_at = vec2(right, header.center().y);
        let count_width = geo.line_mid(paint.painter, count_line, count_at, header.width(), Anchor::End);
        let name = open::column_label(&column.name);
        let name_line = Line { text: name, font: paint.fonts.strong(COLUMN_NAME_FONT), color: header_text };
        let name_width = right - count_width - HEADER_INSET * 0.5 - name_x;
        geo.line_mid(paint.painter, name_line, vec2(name_x, header.center().y), name_width, Anchor::Start);
    }
    for ticket_box in &column_box.tickets {
        if Some(ticket_box.id) == dragged || !is_on_screen(geo, paint.rect, ticket_box.rect) {
            continue;
        }
        if let Some(ticket) = kanban.tickets.get(ticket_box.index) {
            tickets.ticket(ticket, ticket_box.rect);
        }
    }
    if is_active && geo.shows_text(SMALL_FONT) {
        let add = column_box.add_ticket;
        let line = Line { text: "+ Add ticket", font: paint.fonts.regular(SMALL_FONT), color: header_text };
        let at = vec2(add.min.x + HEADER_INSET * 0.5, add.center().y);
        geo.line_mid(paint.painter, line, at, add.width(), Anchor::Start);
    }
}

/// Whether a local box of the card shows on the canvas (ignoring rotation, with a small margin).
fn is_on_screen(geo: &Geo, canvas: Rect, local: Rect) -> bool {
    geo.sub(local.min.to_vec2(), local.size()).expand(geo.scale * CARD_RADIUS).intersects(canvas)
}

/// The inspector's Content section: the title, then each column with its name, order and delete.
fn kanban_inspector(ui: &mut egui::Ui, kanban: &Kanban, item: Id, board: BoardId, edits: &mut Vec<Command>) {
    let mut title = kanban.title.clone();
    let title_edit = egui::TextEdit::singleline(&mut title).hint_text("Kanban name").desired_width(f32::INFINITY);
    if ui.add(title_edit).changed() {
        edits.push(Command::Kanban(KanbanCommand::Update(KanbanUpdate { board, item, title })));
    }
    ui.label(egui::RichText::new("Columns").color(theme::text_secondary()));
    let count = kanban.columns.len();
    for (index, column) in kanban.columns.iter().enumerate() {
        ui.horizontal(|ui| {
            let mut name = column.name.clone();
            if ui.add(egui::TextEdit::singleline(&mut name).desired_width(120.0)).changed() {
                let update = KanbanColumnUpdate { board, item, column: column.id, name: Some(name), color: None };
                edits.push(Command::Kanban(KanbanCommand::ColumnUpdate(update)));
            }
            let mut move_to = |index: usize| {
                let column_move = KanbanColumnMove { board, item, column: column.id, index };
                edits.push(Command::Kanban(KanbanCommand::ColumnMove(column_move)));
            };
            if index > 0 && ui.small_button("Left").clicked() {
                move_to(index - 1);
            }
            if index + 1 < count && ui.small_button("Right").clicked() {
                move_to(index + 1);
            }
            inspector_delete_column(ui, kanban, column, item, board, edits);
        });
    }
    if ui.button("Add column").clicked() {
        let add = KanbanColumnAdd { board, item, name: "New column".into(), index: None, color: None };
        edits.push(Command::Kanban(KanbanCommand::ColumnAdd(add)));
    }
}

/// "Delete": right away for an empty column; with tickets, a menu of where they go.
fn inspector_delete_column(
    ui: &mut egui::Ui,
    kanban: &Kanban,
    column: &KanbanColumn,
    item: Id,
    board: BoardId,
    edits: &mut Vec<Command>,
) {
    let mut delete = |tickets_to: Option<ColumnId>| {
        let delete = KanbanColumnDelete { board, item, column: column.id, tickets_to };
        edits.push(Command::Kanban(KanbanCommand::ColumnDelete(delete)));
    };
    if kanban.tickets_in(column.id).next().is_none() {
        if ui.small_button("Delete").clicked() {
            delete(None);
        }
        return;
    }
    ui.menu_button("Delete", |ui| {
        for other in kanban.columns.iter().filter(|other| other.id != column.id) {
            if ui.button(format!("Move tickets to {}", open::column_label(&other.name))).clicked() {
                ui.close();
                delete(Some(other.id));
            }
        }
        if ui.button(egui::RichText::new("Delete with its tickets").color(theme::danger())).clicked() {
            ui.close();
            delete(None);
        }
    });
}

// ------------------------------------------------------------------ creating and dropping

/// Adds a kanban with three columns at `point` and starts naming it.
fn add_kanban(app: &mut FrankApp, point: V2) {
    let column = |name: &str| KanbanColumn { id: ColumnId::default(), name: name.into(), color: None };
    let kanban = Kanban { title: String::new(), columns: NEW_KANBAN_COLUMNS.map(column).to_vec(), tickets: Vec::new() };
    let size = v2(NEW_KANBAN_WIDTH, layout::min_width(0));
    let Some(id) = create_item(app, ItemKind::Kanban(kanban), point, size, None) else { return };
    app.sel.set(id);
    app.canvas.start_editing(id, Field::Part(Opened::Title.part()));
}

/// Adds an empty ticket card at `point` and opens its detail.
fn add_ticket_card(app: &mut FrankApp, point: V2) {
    let Some(id) = create_item(app, ItemKind::Ticket(Ticket::default()), point, TICKET_CARD_SIZE, None) else { return };
    app.sel.set(id);
    app.canvas.start_editing(id, Field::Part(Opened::Ticket(TicketId::default()).part()));
}

/// Drops the moved items into the kanban column under `point` when they are all ticket cards. Returns true when it
/// did, so the move drag doesn't also drop them in a wall. Called when a move drag ends.
pub fn drop_ticket_cards(app: &mut FrankApp, moved: &[Id], point: V2) -> bool {
    let is_ticket = |id: &Id| matches!(app.doc.item(*id).map(|item| &item.kind), Some(ItemKind::Ticket(_)));
    if moved.is_empty() || !moved.iter().all(is_ticket) {
        return false;
    }
    let Some((kanban, column, index)) = kanban_slot_at(&app.doc, point, moved, app.time) else { return false };
    let board = app.current;
    for (offset, card) in moved.iter().enumerate() {
        let attach = KanbanTicketAttach { board, item: kanban, card: *card, column, index: Some(index + offset) };
        crate::canvas::emit(app, Command::Kanban(KanbanCommand::TicketAttach(attach)));
    }
    true
}

/// The topmost kanban under `point` (not one of `moved`) and the column slot there.
fn kanban_slot_at(doc: &Document, point: V2, moved: &[Id], time: f32) -> Option<(Id, ColumnId, usize)> {
    doc.items.iter().rev().filter(|item| !moved.contains(&item.id)).find_map(|item| {
        let ItemKind::Kanban(kanban) = &item.kind else { return None };
        let transform = doc.transform_at(item, time);
        let local = transform.world_to_local(point) + transform.size * 0.5;
        let is_inside = local.x >= 0.0 && local.y >= 0.0 && local.x <= transform.size.x && local.y <= transform.size.y;
        if !is_inside {
            return None;
        }
        let (column, index) = layout::layout(kanban, transform.size.x).drop_slot(pos2(local.x, local.y), None)?;
        Some((item.id, column, index))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_double_click_opened_survives_the_part() {
        for opened in [Opened::Board, Opened::Ticket(TicketId(4)), Opened::ColumnName(ColumnId(2)), Opened::Title] {
            assert_eq!(Opened::from_part(opened.part()), opened);
        }
    }

    #[test]
    fn a_ticket_card_dropped_on_a_column_finds_that_column() {
        let mut doc = Document::default();
        let column = |id: u64, name: &str| KanbanColumn { id: ColumnId(id), name: name.into(), color: None };
        let columns = vec![column(1, "To do"), column(2, "Done")];
        let kanban = Kanban { title: "Shoot".into(), columns, tickets: vec![] };
        let kanban_layout = layout::layout(&kanban, 600.0);
        let size = v2(kanban_layout.size.x, kanban_layout.size.y);
        let kanban_id = doc.add_item(ItemKind::Kanban(kanban), V2::ZERO, size);
        let card = doc.add_item(ItemKind::Ticket(Ticket::default()), V2::ZERO, TICKET_CARD_SIZE);
        let done = kanban_layout.column(ColumnId(2)).unwrap().frame.center();
        let point = v2(done.x - size.x * 0.5, done.y - size.y * 0.5);
        assert_eq!(kanban_slot_at(&doc, point, &[card], 0.0), Some((kanban_id, ColumnId(2), 0)));
        assert_eq!(kanban_slot_at(&doc, v2(5_000.0, 0.0), &[card], 0.0), None);
    }

}
