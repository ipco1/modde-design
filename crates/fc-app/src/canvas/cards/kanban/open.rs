//! An open kanban: what a double-click on a kanban starts (`Card::edit_part`). While it is open, the card takes the
//! pointer: drag tickets between columns or out onto the board, drag columns to reorder them, click a ticket for its
//! detail, "+ Add ticket" and "+ Column" for new ones, double-click a name to rename it, right-click for the
//! column and ticket menus. Escape or a click outside the card and its detail panel closes it.
//!
//! The canvas ends part editing when the response `edit` returns loses focus, so the open kanban keeps the focus
//! on a widget over the card (the anchor), or hands back whichever of its own fields has it.
//!
//! The state between frames (`OpenState`) lives in egui's memory under the item, so the card's `paint` can leave
//! the dragged ticket out of its column.

use super::detail::{self, DetailState, DetailTarget};
use super::layout::{self, KanbanHit, KanbanLayout, TICKET_GAP};
use super::look::{self, TICKET_FONT, TicketPainter};
use super::Opened;
use crate::canvas::cards::PartEdit;
use crate::canvas::paint::{Fonts, Geo};
use crate::color_picker;
use crate::theme;
use eframe::egui::{self, Key, Pos2, Rect, Response, Sense, Stroke, Vec2, pos2, vec2};
use fc_core::color::ColorRef;
use fc_core::color::palette::PaletteColor;
use fc_core::ids::{ColumnId, TicketId};
use fc_core::kinds::kanban::{
    KanbanColumnAdd, KanbanColumnDelete, KanbanColumnMove, KanbanColumnUpdate, KanbanTicketAdd, KanbanTicketDelete,
    KanbanTicketDetach, KanbanTicketMove, KanbanUpdate, TICKET_CARD_SIZE,
};
use fc_core::kinds::{Kanban, KanbanCommand};
use fc_core::project_info::ProjectInfo;
use fc_core::{BoardId, Command, Id, Item, V2, v2};
use crate::i18n::tr;

/// Width of the drop line that shows where a dragged ticket or column lands (screen points).
const DROP_LINE_WIDTH: f32 = 2.0;
/// Outline of the hovered ticket or button (screen points).
const HOVER_OUTLINE: f32 = 1.5;
/// Gap between a kanban and a ticket card sent next to it from a menu (world units).
const DETACH_GAP: f32 = 24.0;
/// Width of the "+ Column" composer, which is wider than its button (world units).
const COLUMN_COMPOSER_WIDTH: f32 = 160.0;

/// What the open kanban remembers between frames.
#[derive(Clone, Default)]
pub struct OpenState {
    pub detail: Option<TicketId>,
    pub composer: Option<Composer>,
    pub drag: Option<Dragging>,
    /// What the context menu was opened on.
    menu: Option<KanbanHit>,
    /// The composer was just opened; give it the keyboard.
    focus_composer: bool,
    detail_state: DetailState,
}

/// A text field over the card for a new or renamed thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Composer {
    AddTicket(ColumnId),
    AddColumn,
    RenameColumn(ColumnId),
    Title,
}

/// A drag in progress.
#[derive(Clone, Copy, Debug)]
pub enum Dragging {
    /// `grab` is where the pointer holds the ticket, from its top-left corner (world units).
    Ticket { ticket: TicketId, grab: Vec2 },
    Column { column: ColumnId },
}

/// The ticket being dragged in the open kanban `item`, which its card leaves out of its column.
pub fn dragged_ticket(ctx: &egui::Context, item: Id) -> Option<TicketId> {
    let state: OpenState = ctx.data(|data| data.get_temp(state_id(item)))?;
    match state.drag? {
        Dragging::Ticket { ticket, .. } => Some(ticket),
        Dragging::Column { .. } => None,
    }
}

fn state_id(item: Id) -> egui::Id {
    egui::Id::unique(("kanban_open", item))
}

impl OpenState {
    /// The state right after a double-click opened `opened`.
    fn opened(opened: Opened, kanban: &Kanban, buffer: &mut String) -> Self {
        let mut state = OpenState::default();
        match opened {
            Opened::Board => {}
            Opened::Ticket(ticket) => state.detail = Some(ticket),
            Opened::ColumnName(column) => {
                let name = kanban.columns.iter().find(|c| c.id == column).map(|c| c.name.clone());
                state.open_composer(Composer::RenameColumn(column), buffer, name.unwrap_or_default());
            }
            Opened::Title => state.open_composer(Composer::Title, buffer, kanban.title.clone()),
        }
        state
    }

    fn open_composer(&mut self, composer: Composer, buffer: &mut String, text: String) {
        self.composer = Some(composer);
        self.focus_composer = true;
        *buffer = text;
    }
}

/// Maps the card's local world units to the screen and back. The open kanban ignores the item's rotation.
// ponytail: a rotated kanban opens unrotated over itself; rotate the overlay when someone rotates kanbans.
#[derive(Clone, Copy)]
struct CardFrame {
    card: Rect,
    scale: f32,
}

impl CardFrame {
    fn to_local(self, screen: Pos2) -> Pos2 {
        ((screen - self.card.min) / self.scale).to_pos2()
    }

    fn to_screen(self, local: Rect) -> Rect {
        Rect::from_min_size(self.card.min + local.min.to_vec2() * self.scale, local.size() * self.scale)
    }
}

/// Everything one frame of the open kanban reads.
struct Frame<'a> {
    item: &'a Item,
    board: BoardId,
    kanban: &'a Kanban,
    layout: KanbanLayout,
    card: CardFrame,
    project: &'a ProjectInfo,
}

/// One frame of the open kanban. Returns the response the canvas watches for focus.
pub fn edit(ui: &mut egui::Ui, edit: PartEdit<'_>, kanban: &Kanban) -> Option<Response> {
    let ctx = ui.ctx().clone();
    let id = state_id(edit.item.id);
    let mut state = if edit.is_loaded {
        ctx.data(|data| data.get_temp::<OpenState>(id)).unwrap_or_default()
    } else {
        OpenState::opened(Opened::from_part(edit.part), kanban, edit.buffer)
    };
    let frame = Frame {
        item: edit.item,
        board: edit.board,
        kanban,
        layout: layout::layout(kanban, edit.item.transform.size.x),
        card: CardFrame { card: edit.card, scale: edit.scale },
        project: edit.ws.project_info(edit.board),
    };
    let anchor = ui.interact(edit.card, id.with("anchor"), Sense::click_and_drag());
    let commands = edit.commands;
    handle_pointer(&anchor, &frame, &mut state, edit.buffer, commands);
    paint_overlay(ui, &anchor, &frame, &state, edit.ws);
    show_menu(&anchor, &frame, &mut state, edit.buffer, commands);
    let composer = show_composer(ui, &frame, &mut state, edit.buffer, commands);

    let mut detail_rect = None;
    if let Some(ticket_id) = state.detail {
        match kanban.ticket(ticket_id) {
            Some(ticket) => {
                let target = DetailTarget {
                    board: edit.board,
                    item: edit.item,
                    ticket_id,
                    ticket,
                    columns: &kanban.columns,
                    project: frame.project,
                    people: &edit.ws.people,
                    boards: crate::task_fields::Boards { ws: edit.ws, open_board: edit.board, open_doc: edit.doc },
                };
                let output = detail::show(&ctx, edit.card, &target, &mut state.detail_state, commands);
                detail_rect = Some(output.rect);
                if output.is_closed {
                    state.detail = None;
                }
            }
            None => state.detail = None,
        }
    }

    let is_escape = ui.input(|input| input.key_pressed(Key::Escape));
    let is_text_focused = ctx.memory(|memory| memory.focused()).is_some_and(|focused| focused != anchor.id);
    let mut is_closing = is_pressed_outside(&ctx, edit.card, detail_rect);
    if is_escape && !is_text_focused && composer.is_none() {
        // Escape closes the detail first, then the kanban.
        if state.detail.is_some() {
            state.detail = None;
        } else {
            is_closing = true;
        }
    }
    if is_closing {
        state = OpenState::default();
    }
    ctx.data_mut(|data| data.insert_temp(id, state));
    Some(focus(&ctx, anchor, composer, is_closing, edit.card, detail_rect))
}

/// The response the canvas watches: a focused field of the open kanban, else the anchor (focused while open).
fn focus(
    ctx: &egui::Context,
    anchor: Response,
    composer: Option<Response>,
    is_closing: bool,
    card: Rect,
    detail: Option<Rect>,
) -> Response {
    if is_closing {
        anchor.surrender_focus();
        return anchor;
    }
    if let Some(composer) = composer
        && composer.has_focus()
    {
        return composer;
    }
    let focused = ctx.memory(|memory| memory.focused()).and_then(|id| ctx.read_response(id));
    if let Some(focused) = focused {
        let is_ours = card.contains_rect(focused.rect) || detail.is_some_and(|rect| rect.contains_rect(focused.rect));
        if is_ours && focused.id != anchor.id {
            return focused;
        }
    }
    anchor.request_focus();
    anchor
}

/// A press this frame outside the card and the detail panel, with no menu open.
fn is_pressed_outside(ctx: &egui::Context, card: Rect, detail: Option<Rect>) -> bool {
    if egui::Popup::is_any_open(ctx) {
        return false;
    }
    let press = ctx.input(|input| if input.pointer.any_pressed() { input.pointer.press_origin() } else { None });
    let Some(press) = press else { return false };
    !card.contains(press) && !detail.is_some_and(|rect| rect.contains(press))
}

// ------------------------------------------------------------------ pointer

fn handle_pointer(
    anchor: &Response,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    commands: &mut Vec<Command>,
) {
    let hit_at = |screen: Pos2| frame.layout.hit(frame.card.to_local(screen));
    if anchor.drag_started_by(egui::PointerButton::Primary)
        && let Some(origin) = anchor.ctx.input(|input| input.pointer.press_origin())
    {
        state.drag = start_drag(frame, frame.card.to_local(origin));
    }
    if anchor.drag_stopped()
        && let Some(drag) = state.drag.take()
        && let Some(pointer) = anchor.interact_pointer_pos().or(anchor.ctx.pointer_latest_pos())
    {
        end_drag(frame, drag, pointer, commands);
    }
    if anchor.secondary_clicked() {
        state.menu = anchor.interact_pointer_pos().and_then(hit_at);
    }
    if anchor.double_clicked() {
        match anchor.interact_pointer_pos().and_then(hit_at) {
            Some(KanbanHit::Title) => state.open_composer(Composer::Title, buffer, frame.kanban.title.clone()),
            Some(KanbanHit::ColumnHeader(column)) => rename_column(frame, state, buffer, column),
            _ => {}
        }
        return;
    }
    if anchor.clicked() {
        match anchor.interact_pointer_pos().and_then(hit_at) {
            Some(KanbanHit::Ticket(ticket)) => state.detail = Some(ticket),
            Some(KanbanHit::AddTicket(column)) => {
                state.open_composer(Composer::AddTicket(column), buffer, String::new());
            }
            Some(KanbanHit::AddColumn) => state.open_composer(Composer::AddColumn, buffer, String::new()),
            Some(KanbanHit::Title | KanbanHit::ColumnHeader(_) | KanbanHit::Column(_)) | None => state.detail = None,
        }
    }
}

fn rename_column(frame: &Frame<'_>, state: &mut OpenState, buffer: &mut String, column: ColumnId) {
    let name = frame.kanban.columns.iter().find(|c| c.id == column).map(|c| c.name.clone());
    state.open_composer(Composer::RenameColumn(column), buffer, name.unwrap_or_default());
}

/// A drag that starts on a ticket moves the ticket; on a column header, the column.
fn start_drag(frame: &Frame<'_>, local: Pos2) -> Option<Dragging> {
    match frame.layout.hit(local)? {
        KanbanHit::Ticket(ticket) => {
            let rect = frame.layout.ticket(ticket)?.rect;
            Some(Dragging::Ticket { ticket, grab: local - rect.min })
        }
        KanbanHit::ColumnHeader(column) => Some(Dragging::Column { column }),
        KanbanHit::Title | KanbanHit::AddColumn | KanbanHit::AddTicket(_) | KanbanHit::Column(_) => None,
    }
}

/// Drops a ticket in the column under the pointer, or on the board as a ticket card when the pointer left the
/// card; drops a column at its new place.
fn end_drag(frame: &Frame<'_>, drag: Dragging, pointer: Pos2, commands: &mut Vec<Command>) {
    let local = frame.card.to_local(pointer);
    let (board, item) = (frame.board, frame.item.id);
    match drag {
        Dragging::Ticket { ticket, grab } => {
            if !frame.card.card.contains(pointer) {
                let card_center = local - grab + TICKET_CARD_SIZE_VEC * 0.5;
                let pos = world_at(frame, card_center);
                let detach = KanbanTicketDetach { board, item, ticket, pos };
                commands.push(Command::Kanban(KanbanCommand::TicketDetach(detach)));
                return;
            }
            let Some((column, index)) = frame.layout.drop_slot(local, Some(ticket)) else { return };
            if is_same_place(frame, ticket, column, index) {
                return;
            }
            let ticket_move = KanbanTicketMove { board, item, ticket, column, index: Some(index) };
            commands.push(Command::Kanban(KanbanCommand::TicketMove(ticket_move)));
        }
        Dragging::Column { column, .. } => {
            let index = frame.layout.column_slot(local.x, column);
            let current = frame.kanban.columns.iter().position(|c| c.id == column);
            if current != Some(index) {
                let column_move = KanbanColumnMove { board, item, column, index };
                commands.push(Command::Kanban(KanbanCommand::ColumnMove(column_move)));
            }
        }
    }
}

const TICKET_CARD_SIZE_VEC: Vec2 = vec2(TICKET_CARD_SIZE.x, TICKET_CARD_SIZE.y);

/// The ticket already sits at `index` of `column`.
fn is_same_place(frame: &Frame<'_>, ticket: TicketId, column: ColumnId, index: usize) -> bool {
    let position = frame.kanban.tickets_in(column).position(|t| t.id == ticket);
    position == Some(index)
}

/// The world point at `local` (world units from the card's top-left corner).
fn world_at(frame: &Frame<'_>, local: Pos2) -> V2 {
    let size = frame.item.transform.size;
    frame.item.transform.local_to_world(v2(local.x - size.x * 0.5, local.y - size.y * 0.5))
}

// ------------------------------------------------------------------ overlay

/// Hover outline, and while dragging the ghost of the dragged box and the line where it lands.
fn paint_overlay(ui: &egui::Ui, anchor: &Response, frame: &Frame<'_>, state: &OpenState, ws: &fc_core::Workspace) {
    let painter = ui.painter();
    let pointer = anchor.hover_pos().or(anchor.interact_pointer_pos()).or(ui.ctx().pointer_latest_pos());
    let Some(pointer) = pointer else { return };
    let local = frame.card.to_local(pointer);
    let Some(drag) = state.drag else {
        if let Some(hovered) = hovered_rect(frame, local) {
            let stroke = Stroke::new(HOVER_OUTLINE, theme::accent());
            let corner = look::TICKET_RADIUS * frame.card.scale;
            painter.rect_stroke(frame.card.to_screen(hovered), corner, stroke, egui::StrokeKind::Outside);
        }
        return;
    };
    let accent = Stroke::new(DROP_LINE_WIDTH, theme::accent());
    match drag {
        Dragging::Ticket { ticket, grab } => {
            if frame.card.card.contains(pointer)
                && let Some((column, index)) = frame.layout.drop_slot(local, Some(ticket))
                && let Some(line) = ticket_drop_line(frame, ticket, column, index)
            {
                let line = frame.card.to_screen(line);
                painter.line_segment([line.left_top(), line.right_top()], accent);
            }
            let Some(data) = frame.kanban.ticket(ticket) else { return };
            let Some(rect) = frame.layout.ticket(ticket).map(|ticket| ticket.rect) else { return };
            let ghost = Rect::from_min_size(local - grab, rect.size());
            paint_ghost(ui, frame, ws, data, ghost);
        }
        Dragging::Column { column, .. } => {
            let index = frame.layout.column_slot(local.x, column);
            if let Some(x) = column_drop_x(frame, column, index) {
                let column_frame = frame.layout.columns[0].frame;
                let line = Rect::from_min_max(pos2(x, column_frame.min.y), pos2(x, column_frame.max.y));
                let screen = frame.card.to_screen(line);
                painter.line_segment([screen.left_top(), screen.left_bottom()], accent);
            }
        }
    }
}

/// The box to outline under the pointer: a ticket, a column name, or an add button.
fn hovered_rect(frame: &Frame<'_>, local: Pos2) -> Option<Rect> {
    match frame.layout.hit(local)? {
        KanbanHit::Ticket(ticket) => frame.layout.ticket(ticket).map(|ticket| ticket.rect),
        KanbanHit::AddTicket(column) => frame.layout.column(column).map(|column| column.add_ticket),
        KanbanHit::AddColumn => Some(frame.layout.add_column),
        KanbanHit::ColumnHeader(column) => frame.layout.column(column).map(|column| column.header),
        KanbanHit::Title | KanbanHit::Column(_) => None,
    }
}

/// A zero-height box at the top of where a ticket dropped at `index` of `column` lands.
fn ticket_drop_line(frame: &Frame<'_>, dragged: TicketId, column: ColumnId, index: usize) -> Option<Rect> {
    let column = frame.layout.column(column)?;
    let others: Vec<&layout::TicketBox> = column.tickets.iter().filter(|ticket| ticket.id != dragged).collect();
    let y = match (others.get(index), others.last()) {
        (Some(next), _) => next.rect.min.y - TICKET_GAP * 0.5,
        (None, Some(last)) => last.rect.max.y + TICKET_GAP * 0.5,
        (None, None) => column.header.max.y,
    };
    let left = column.add_ticket.min.x;
    Some(Rect::from_min_max(pos2(left, y), pos2(column.add_ticket.max.x, y)))
}

/// The x of the line where a column dropped at `index` lands.
fn column_drop_x(frame: &Frame<'_>, dragged: ColumnId, index: usize) -> Option<f32> {
    let others: Vec<&layout::ColumnBox> = frame.layout.columns.iter().filter(|column| column.id != dragged).collect();
    match (others.get(index), others.last()) {
        (Some(next), _) => Some(next.frame.min.x - layout::COLUMN_GAP * 0.5),
        (None, Some(last)) => Some(last.frame.max.x + layout::COLUMN_GAP * 0.5),
        (None, None) => None,
    }
}

/// The dragged ticket under the pointer, slightly see-through.
fn paint_ghost(
    ui: &egui::Ui,
    frame: &Frame<'_>,
    ws: &fc_core::Workspace,
    ticket: &fc_core::kinds::Ticket,
    ghost: Rect,
) {
    // ponytail: 85 % opacity for the ghost is my choice.
    const GHOST_OPACITY: f32 = 0.85;
    let fonts = Fonts::new(ui.painter());
    let geo = Geo {
        center: frame.card.card.center(),
        size: frame.card.card.size() / frame.card.scale,
        scale: frame.card.scale,
        rotation: 0.0,
        opacity: GHOST_OPACITY,
        marked_item: None,
    };
    let painter = ui.painter();
    let ticket_painter = TicketPainter {
        painter,
        geo: &geo,
        regular: fonts.regular(look::CHIP_FONT),
        strong: fonts.strong(TICKET_FONT),
        project: frame.project,
        people: &ws.people,
    };
    ticket_painter.ticket(ticket, ghost);
}

// ------------------------------------------------------------------ menu

fn show_menu(
    anchor: &Response,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    commands: &mut Vec<Command>,
) {
    anchor.context_menu(|ui| {
        match state.menu {
            Some(KanbanHit::Ticket(ticket)) => ticket_menu(ui, frame, state, ticket, commands),
            Some(KanbanHit::ColumnHeader(column) | KanbanHit::Column(column) | KanbanHit::AddTicket(column)) => {
                column_menu(ui, frame, state, buffer, column, commands);
            }
            Some(KanbanHit::Title | KanbanHit::AddColumn) | None => {}
        }
        if ui.button(tr("Add column")).clicked() {
            ui.close();
            state.open_composer(Composer::AddColumn, buffer, String::new());
        }
        if ui.button(tr("Rename kanban")).clicked() {
            ui.close();
            state.open_composer(Composer::Title, buffer, frame.kanban.title.clone());
        }
    });
}

fn ticket_menu(
    ui: &mut egui::Ui,
    frame: &Frame<'_>,
    state: &mut OpenState,
    ticket: TicketId,
    commands: &mut Vec<Command>,
) {
    let Some(data) = frame.kanban.ticket(ticket) else { return };
    let (board, item) = (frame.board, frame.item.id);
    if ui.button(tr("Open")).clicked() {
        ui.close();
        state.detail = Some(ticket);
    }
    ui.menu_button("Move to", |ui| {
        for column in frame.kanban.columns.iter().filter(|column| column.id != data.column) {
            if ui.button(column_label(&column.name)).clicked() {
                ui.close();
                let ticket_move = KanbanTicketMove { board, item, ticket, column: column.id, index: None };
                commands.push(Command::Kanban(KanbanCommand::TicketMove(ticket_move)));
            }
        }
    });
    if ui.button(tr("Move to the board")).clicked() {
        ui.close();
        commands.push(detach_beside(board, frame.item, ticket));
    }
    if ui.button(tr("Delete ticket")).clicked() {
        ui.close();
        let delete = KanbanTicketDelete { board, item, tickets: vec![ticket] };
        commands.push(Command::Kanban(KanbanCommand::TicketDelete(delete)));
    }
    ui.separator();
}

/// A `TicketDetach` that puts the ticket card right of the kanban `item`, level with its top.
pub fn detach_beside(board: BoardId, item: &Item, ticket: TicketId) -> Command {
    let transform = &item.transform;
    let x = transform.size.x * 0.5 + DETACH_GAP + TICKET_CARD_SIZE.x * 0.5;
    let y = (TICKET_CARD_SIZE.y - transform.size.y) * 0.5;
    let pos = transform.local_to_world(v2(x, y));
    let detach = KanbanTicketDetach { board, item: item.id, ticket, pos };
    Command::Kanban(KanbanCommand::TicketDetach(detach))
}

fn column_menu(
    ui: &mut egui::Ui,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    column: ColumnId,
    commands: &mut Vec<Command>,
) {
    let Some(position) = frame.kanban.columns.iter().position(|c| c.id == column) else { return };
    let data = &frame.kanban.columns[position];
    let (board, item) = (frame.board, frame.item.id);
    if ui.button(tr("Add ticket")).clicked() {
        ui.close();
        state.open_composer(Composer::AddTicket(column), buffer, String::new());
    }
    if ui.button(tr("Rename column")).clicked() {
        ui.close();
        rename_column(frame, state, buffer, column);
    }
    let mut move_column = |index: usize| {
        let column_move = KanbanColumnMove { board, item, column, index };
        commands.push(Command::Kanban(KanbanCommand::ColumnMove(column_move)));
    };
    if position > 0 && ui.button(tr("Move left")).clicked() {
        ui.close();
        move_column(position - 1);
    }
    if position + 1 < frame.kanban.columns.len() && ui.button(tr("Move right")).clicked() {
        ui.close();
        move_column(position + 1);
    }
    ui.menu_button("Colour", |ui| {
        let mut color = data.color.unwrap_or(ColorRef::Palette { name: PaletteColor::Grey });
        let mut picked = None;
        if color_picker::pick(ui, &mut color, frame.project) {
            picked = Some(Some(color));
        }
        if ui.button(tr("No colour")).clicked() {
            picked = Some(None);
        }
        if let Some(color) = picked {
            let update = KanbanColumnUpdate { board, item, column, name: None, color: Some(color) };
            commands.push(Command::Kanban(KanbanCommand::ColumnUpdate(update)));
        }
    });
    delete_column_menu(ui, frame, column, commands);
    ui.separator();
}

/// "Delete column". With tickets in it, the user picks where they go: another column, or deleted with it.
fn delete_column_menu(ui: &mut egui::Ui, frame: &Frame<'_>, column: ColumnId, commands: &mut Vec<Command>) {
    let (board, item) = (frame.board, frame.item.id);
    let mut delete = |tickets_to: Option<ColumnId>| {
        let delete = KanbanColumnDelete { board, item, column, tickets_to };
        commands.push(Command::Kanban(KanbanCommand::ColumnDelete(delete)));
    };
    let ticket_count = frame.kanban.tickets_in(column).count();
    if ticket_count == 0 {
        if ui.button(tr("Delete column")).clicked() {
            ui.close();
            delete(None);
        }
        return;
    }
    ui.menu_button("Delete column", |ui| {
        for other in frame.kanban.columns.iter().filter(|other| other.id != column) {
            let label = format!("Move its {} to {}", tickets_label(ticket_count), column_label(&other.name));
            if ui.button(label).clicked() {
                ui.close();
                delete(Some(other.id));
            }
        }
        let label = format!("Delete it with its {}", tickets_label(ticket_count));
        if ui.button(egui::RichText::new(label).color(theme::danger())).clicked() {
            ui.close();
            delete(None);
        }
    });
}

fn tickets_label(count: usize) -> String {
    if count == 1 { "ticket".to_owned() } else { format!("{count} tickets") }
}

pub fn column_label(name: &str) -> &str {
    if name.trim().is_empty() { "Untitled column" } else { name }
}

// ------------------------------------------------------------------ composer

/// The text field of the open composer, placed where the new or renamed thing shows. Enter commits (and keeps
/// "+ Add ticket" open for the next one), Escape drops it, clicking away commits.
fn show_composer(
    ui: &mut egui::Ui,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    commands: &mut Vec<Command>,
) -> Option<Response> {
    let composer = state.composer?;
    let Some(local) = composer_rect(frame, composer) else {
        state.composer = None;
        return None;
    };
    let rect = frame.card.to_screen(local);
    let scale = frame.card.scale;
    let corner = look::TICKET_RADIUS * scale;
    ui.painter().rect_filled(rect, corner, theme::bg_panel());
    ui.painter().rect_stroke(rect, corner, Stroke::new(HOVER_OUTLINE, theme::accent()), egui::StrokeKind::Outside);
    let fonts = Fonts::new(ui.painter());
    let hint = match composer {
        Composer::AddTicket(_) => "Ticket title",
        Composer::AddColumn | Composer::RenameColumn(_) => "Column name",
        Composer::Title => "Kanban name",
    };
    let edit = egui::TextEdit::singleline(buffer)
        .id(state_id(frame.item.id).with(("composer", composer)))
        .hint_text(hint)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::symmetric(8, 0))
        .font(fonts.regular(TICKET_FONT * scale))
        .text_color(theme::text_primary())
        .align(egui::Align2::LEFT_CENTER)
        .desired_width(rect.width());
    let response = ui.put(rect, edit);
    if state.focus_composer {
        response.request_focus();
        state.focus_composer = false;
        return Some(response);
    }
    if !response.lost_focus() {
        return Some(response);
    }
    let is_escape = ui.input(|input| input.key_pressed(Key::Escape));
    let is_enter = ui.input(|input| input.key_pressed(Key::Enter));
    if !is_escape {
        commit(frame, composer, buffer, commands);
    }
    if is_enter && !is_escape && matches!(composer, Composer::AddTicket(_)) {
        buffer.clear();
        state.focus_composer = true;
    } else {
        state.composer = None;
    }
    Some(response)
}

/// Where a composer's field goes on the card.
fn composer_rect(frame: &Frame<'_>, composer: Composer) -> Option<Rect> {
    match composer {
        Composer::AddTicket(column) => frame.layout.column(column).map(|column| column.add_ticket),
        Composer::AddColumn => {
            let button = frame.layout.add_column;
            Some(Rect::from_min_max(pos2(button.max.x - COLUMN_COMPOSER_WIDTH, button.min.y), button.max))
        }
        Composer::RenameColumn(column) => frame.layout.column(column).map(|column| column.header),
        Composer::Title => Some(frame.layout.title),
    }
}

/// The command for a composer's text. Empty text adds nothing, and an empty column name keeps the old one.
fn commit(frame: &Frame<'_>, composer: Composer, buffer: &str, commands: &mut Vec<Command>) {
    let (board, item) = (frame.board, frame.item.id);
    let text = buffer.trim().to_owned();
    let cmd = match composer {
        Composer::Title => KanbanCommand::Update(KanbanUpdate { board, item, title: text }),
        _ if text.is_empty() => return,
        Composer::AddTicket(column) => {
            KanbanCommand::TicketAdd(KanbanTicketAdd { board, item, column, title: text, ..Default::default() })
        }
        Composer::AddColumn => {
            KanbanCommand::ColumnAdd(KanbanColumnAdd { board, item, name: text, index: None, color: None })
        }
        Composer::RenameColumn(column) => {
            KanbanCommand::ColumnUpdate(KanbanColumnUpdate { board, item, column, name: Some(text), color: None })
        }
    };
    commands.push(Command::Kanban(cmd));
}
