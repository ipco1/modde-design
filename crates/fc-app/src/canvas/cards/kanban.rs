//! Kanban card (DR5.15) and ticket card (DR5.15.3).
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

use super::{Card, CardPaint, CardView, DoubleClick, PartEdit};
use crate::app::FrankApp;
use crate::canvas::create::create_item;
use crate::canvas::menu::AddEntry;
use crate::canvas::paint::{Anchor, CARD_RADIUS, Geo, Line, MUTED, card, card_shadow};
use crate::canvas::{Field, Part};
use crate::icons::Icon;
use crate::theme;
use detail::{DetailState, DetailTarget};
use eframe::egui::{self, Pos2, Rect, Sense, Vec2, epaint, pos2, text::LayoutJob, vec2};
use fc_core::ids::{ColumnId, TicketId};
use fc_core::kinds::kanban::{KanbanColumnAdd, KanbanColumnDelete, KanbanColumnMove, KanbanTicketAttach, TICKET_CARD_SIZE};
use fc_core::kinds::kanban::{KanbanColumnUpdate, KanbanTicketUpdate, KanbanUpdate};
use fc_core::kinds::{Kanban, KanbanColumn, KanbanCommand, Ticket};
use fc_core::{BoardId, Command, Document, Id, Item, ItemKind, V2, v2};
use layout::{KanbanHit, KanbanLayout};
use look::{COLUMN_DOT_RADIUS, COLUMN_RADIUS, TicketPainter};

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

/// Ticket card text (world units).
const TICKET_CARD_PAD: f32 = 12.0;
const TICKET_CARD_TITLE_FONT: f32 = 14.0;
const TICKET_CARD_DESCRIPTION_FONT: f32 = 12.0;
const TICKET_CARD_TITLE_ROWS: usize = 3;
const TICKET_CARD_DESCRIPTION_ROWS: usize = 3;
/// Gap between the ticket card's title, description and chips.
const TICKET_CARD_GAP: f32 = 8.0;
/// A description longer than this is cut before its plain text is taken for the preview (characters).
const DESCRIPTION_PREVIEW_CHARS: usize = 400;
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
            let line = Line { text: hint, font: paint.fonts.regular(SMALL_FONT), color: MUTED };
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
    let (text, color) = if kanban.title.is_empty() { ("Untitled kanban", MUTED) } else { (kanban.title.as_str(), theme::TEXT) };
    let line = Line { text, font: paint.fonts.strong(KANBAN_TITLE_FONT), color };
    let title = layout.title;
    geo.line_mid(paint.painter, line, vec2(title.min.x, title.center().y), title.width(), Anchor::Start);
    if is_active {
        let add = layout.add_column;
        let line = Line { text: "+ Column", font: paint.fonts.regular(SMALL_FONT), color: MUTED };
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
            let dot = theme::color(color.fill(fc_core::color::palette::Theme::Light, &tickets.project.colors), 1.0);
            let center = geo.at(vec2(name_x + COLUMN_DOT_RADIUS, header.center().y));
            paint.painter.circle_filled(center, COLUMN_DOT_RADIUS * geo.scale, dot.gamma_multiply(geo.opacity));
            name_x += COLUMN_DOT_RADIUS * 2.0 + HEADER_INSET * 0.5;
        }
        let count = kanban.tickets_in(column.id).count().to_string();
        let count_line = Line { text: &count, font: paint.fonts.regular(SMALL_FONT), color: header_text };
        let right = header.max.x - HEADER_INSET;
        let count_width = geo.line_mid(paint.painter, count_line, vec2(right, header.center().y), header.width(), Anchor::End);
        let name = open::column_label(&column.name);
        let name_line = Line { text: name, font: paint.fonts.strong(COLUMN_NAME_FONT), color: header_text };
        let name_width = right - count_width - HEADER_INSET * 0.5 - name_x;
        geo.line_mid(paint.painter, name_line, vec2(name_x, header.center().y), name_width, Anchor::Start);
    }
    for ticket_box in &column_box.tickets {
        if Some(ticket_box.id) == dragged || !is_on_screen(geo, paint.rect, ticket_box.rect) {
            continue;
        }
        if let Some(ticket) = kanban.ticket(ticket_box.id) {
            tickets.ticket(ticket, ticket_box.rect);
        }
    }
    if is_active && geo.shows_text(SMALL_FONT) {
        let add = column_box.add_ticket;
        let line = Line { text: "+ Add ticket", font: paint.fonts.regular(SMALL_FONT), color: header_text };
        geo.line_mid(paint.painter, line, vec2(add.min.x + HEADER_INSET * 0.5, add.center().y), add.width(), Anchor::Start);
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
    ui.label(egui::RichText::new("Columns").color(theme::TEXT_2));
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
        if ui.button(egui::RichText::new("Delete with its tickets").color(theme::BLOOD)).clicked() {
            ui.close();
            delete(None);
        }
    });
}

// ------------------------------------------------------------------ ticket card

pub struct TicketCard;

impl Card for TicketCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Ticket(ticket) = &view.item.kind else { return None };
        let geo = view.geo;
        let size = view.transform.size;
        let tickets = TicketPainter::new(paint, geo);
        let colors = look::ticket_colors(ticket.color, tickets.project);
        card_shadow(paint.painter, geo, CARD_RADIUS);
        tickets.panel(Rect::from_min_size(Pos2::ZERO, geo.size), CARD_RADIUS, colors.fill, colors.outline);
        let width = size.x - TICKET_CARD_PAD * 2.0;
        let title = if ticket.title.is_empty() { "Untitled ticket" } else { ticket.title.as_str() };
        let title_font = paint.fonts.strong(TICKET_CARD_TITLE_FONT);
        let mut y = TICKET_CARD_PAD;
        y += paint_wrapped(paint, geo, title, title_font, colors.text, vec2(TICKET_CARD_PAD, y), width, TICKET_CARD_TITLE_ROWS);
        let preview = description_preview(&ticket.description);
        if !preview.is_empty() {
            y += TICKET_CARD_GAP;
            let font = paint.fonts.regular(TICKET_CARD_DESCRIPTION_FONT);
            let rows = TICKET_CARD_DESCRIPTION_ROWS;
            y += paint_wrapped(paint, geo, &preview, font, colors.muted_on_fill(), vec2(TICKET_CARD_PAD, y), width, rows);
        }
        if layout::has_chips(ticket) {
            y += TICKET_CARD_GAP;
            if geo.shows_text(look::CHIP_FONT) {
                tickets.chips(ticket, &colors, vec2(TICKET_CARD_PAD, y), width);
            }
            y += look::CHIP_HEIGHT;
        }
        let height = ((y + TICKET_CARD_PAD) / HEIGHT_GRID).ceil() * HEIGHT_GRID;
        if (height - size.y).abs() > 0.5 { Some(v2(size.x, height)) } else { None }
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, _item: &Item, _local: V2, _size: V2) -> DoubleClick {
        DoubleClick::Edit(Field::Part(Opened::Ticket(TicketId::default()).part()))
    }

    fn edit_part(&self, ui: &mut egui::Ui, edit: PartEdit<'_>) -> Option<egui::Response> {
        let ItemKind::Ticket(ticket) = &edit.item.kind else { return None };
        Some(edit_ticket_card(ui, edit, ticket))
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Ticket(ticket) = &item.kind else { return };
        let mut title = ticket.title.clone();
        let title_edit = egui::TextEdit::singleline(&mut title).hint_text("Ticket title").desired_width(f32::INFINITY);
        if ui.add(title_edit).changed() {
            let update = KanbanTicketUpdate { board, item: item.id, title: Some(title), ..Default::default() };
            edits.push(Command::Kanban(KanbanCommand::TicketUpdate(update)));
        }
        ui.label(egui::RichText::new("Double-click the card for its labels, dates and people.").color(theme::TEXT_2));
    }
}

impl look::TicketColors {
    /// Description text on the ticket's own fill.
    fn muted_on_fill(&self) -> egui::Color32 {
        let muted = fc_core::color::palette::readable(look::rgba(MUTED), look::rgba(self.fill));
        theme::color(muted, 1.0)
    }
}

/// Up to `max_rows` lines of `text` at local `min`, cut with "…". Returns their height in world units.
#[expect(clippy::too_many_arguments, reason = "one text block: what, where, how wide and in which font")]
fn paint_wrapped(
    paint: &CardPaint<'_>,
    geo: &Geo,
    text: &str,
    mut font: egui::FontId,
    color: egui::Color32,
    min: Vec2,
    width: f32,
    max_rows: usize,
) -> f32 {
    let world_font = font.size;
    font.size *= geo.scale;
    let mut job = LayoutJob::simple(text.to_owned(), font, color.gamma_multiply(geo.opacity), width * geo.scale);
    job.wrap.max_rows = max_rows;
    job.wrap.overflow_character = Some('…');
    let galley = paint.painter.layout_job(job);
    let height = galley.size().y / geo.scale;
    if geo.shows_text(world_font) {
        let shape = epaint::TextShape::new(geo.at(min), galley, color).with_angle(geo.rotation);
        paint.painter.add(shape);
    }
    height
}

/// The description's plain text, its lines joined, for the card's preview.
fn description_preview(description: &str) -> String {
    let start: String = description.chars().take(DESCRIPTION_PREVIEW_CHARS).collect();
    let plain = fc_core::richtext::plain_text(&start);
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A ticket card being edited: its detail panel beside it. Closes on Escape or a press outside the panel and card.
fn edit_ticket_card(ui: &mut egui::Ui, edit: PartEdit<'_>, ticket: &Ticket) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = egui::Id::unique(("ticket_card_detail", edit.item.id));
    let mut state: DetailState = if edit.is_loaded {
        ctx.data(|data| data.get_temp(id)).unwrap_or_default()
    } else {
        DetailState::default()
    };
    let target = DetailTarget {
        board: edit.board,
        item: edit.item,
        ticket_id: TicketId::default(),
        ticket,
        columns: &[],
        project: edit.ws.project_info(edit.board),
        people: &edit.ws.people,
    };
    let output = detail::show(&ctx, edit.card, &target, &mut state, edit.commands);
    ctx.data_mut(|data| data.insert_temp(id, state));
    let anchor = ui.interact(output.rect, id.with("anchor"), Sense::click());
    let is_escape = ctx.input(|input| input.key_pressed(egui::Key::Escape));
    let press = ctx.input(|input| if input.pointer.any_pressed() { input.pointer.press_origin() } else { None });
    let is_pressed_outside = press.is_some_and(|press| !output.rect.contains(press) && !edit.card.contains(press));
    let is_closing = output.is_closed || is_escape || (is_pressed_outside && !egui::Popup::is_any_open(&ctx));
    if is_closing {
        anchor.surrender_focus();
        return anchor;
    }
    let focused = ctx.memory(|memory| memory.focused()).and_then(|focused| ctx.read_response(focused));
    if let Some(focused) = focused
        && focused.id != anchor.id
        && output.rect.contains_rect(focused.rect)
    {
        return focused;
    }
    anchor.request_focus();
    anchor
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
        let kanban = Kanban { title: "Shoot".into(), columns: vec![column(1, "To do"), column(2, "Done")], tickets: vec![] };
        let kanban_layout = layout::layout(&kanban, 600.0);
        let size = v2(kanban_layout.size.x, kanban_layout.size.y);
        let kanban_id = doc.add_item(ItemKind::Kanban(kanban), V2::ZERO, size);
        let card = doc.add_item(ItemKind::Ticket(Ticket::default()), V2::ZERO, TICKET_CARD_SIZE);
        let done = kanban_layout.column(ColumnId(2)).unwrap().frame.center();
        let point = v2(done.x - size.x * 0.5, done.y - size.y * 0.5);
        assert_eq!(kanban_slot_at(&doc, point, &[card], 0.0), Some((kanban_id, ColumnId(2), 0)));
        assert_eq!(kanban_slot_at(&doc, v2(5_000.0, 0.0), &[card], 0.0), None);
    }

    #[test]
    fn a_description_preview_is_its_plain_text_on_one_line() {
        assert_eq!(description_preview("# Plan\n\n**Rent** a hearse"), "Plan Rent a hearse");
    }
}
