//! A ticket on its own on the board (DR5.15.3): its title on one line, its description as rich text through the
//! shared layout cache (so its checkboxes, toggles and links click like a note's), and its label, due date and
//! assignee chips, all on the ticket's colour with readable text (DR5.15.4). The card grows to fit.
//!
//! Double-click opens the ticket's detail panel beside the card (`detail.rs`); typing on the selected card edits
//! its description inline, like a note. A ticket card dropped on a kanban goes into a column
//! (`kanban::drop_ticket_cards`).

use super::detail::{self, DetailState, DetailTarget};
use super::look::{self, TicketPainter};
use super::{HEIGHT_GRID, Opened};
use crate::canvas::Field;
use crate::canvas::cards::{Card, CardPaint, CardView, DoubleClick, PartEdit};
use crate::canvas::paint::{Anchor, CARD_RADIUS, Line, card_shadow};
use crate::canvas::rich_card::{self, CardText, RichContext, TextStyle};
use crate::richtext::look::Weight;
use crate::theme;
use eframe::egui::{self, Pos2, Rect, Sense, vec2};
use fc_core::ids::TicketId;
use fc_core::kinds::kanban::KanbanTicketUpdate;
use fc_core::kinds::{KanbanCommand, Ticket};
use fc_core::{BoardId, Command, Id, Item, ItemKind, V2, v2};
use crate::i18n::tr;

/// Inner padding of the card (world units).
const PAD: f32 = 12.0;
const TITLE_FONT: f32 = 14.0;
/// The title's row (world units). The title is one line, cut with "…"; the detail panel shows it whole.
// ponytail: one title line keeps the description's place known without measuring text, which `Card::rich_text`
// can't do (it gets no egui context). Wrap the title once that method can measure.
const TITLE_HEIGHT: f32 = 20.0;
const DESCRIPTION_FONT: f32 = 13.0;
/// Gap between the title, the description and the chips (world units).
const GAP: f32 = 8.0;
/// A card is never shorter than its title row with padding (world units).
const MIN_HEIGHT: f32 = PAD * 2.0 + TITLE_HEIGHT;

pub struct TicketCard;

impl Card for TicketCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Ticket(ticket) = &view.item.kind else { return None };
        let geo = view.geo;
        let size = view.transform.size;
        let tickets = TicketPainter::new(paint, geo);
        let colors = look::ticket_colors(ticket.color, &tickets.project.colors);
        card_shadow(paint.painter, geo, CARD_RADIUS);
        tickets.panel(Rect::from_min_size(Pos2::ZERO, geo.size), CARD_RADIUS, colors.fill, colors.outline);
        let width = size.x - PAD * 2.0;
        if geo.shows_text(TITLE_FONT) {
            let title = if ticket.title.is_empty() { "Untitled ticket" } else { ticket.title.as_str() };
            let line = Line { text: title, font: paint.fonts.strong(TITLE_FONT), color: colors.text };
            geo.line_mid(paint.painter, line, vec2(PAD, PAD + TITLE_HEIGHT * 0.5), width, Anchor::Start);
        }
        let mut bottom = PAD + TITLE_HEIGHT;
        let is_editing_description = view.editing == Some(Field::Main);
        if !ticket.description.is_empty() || is_editing_description {
            let ctx = paint.painter.ctx();
            let context = RichContext::for_board(ctx, paint.ws, paint.board);
            let description = description_text(ticket, size, &context);
            let measured = rich_card::measure(ctx, &description, description.width);
            // The detail panel (a part edit) shows beside the card, so the card keeps showing the description.
            let editing = if is_editing_description { view.editing } else { None };
            let has_literal_colors = view.has_literal_colors;
            let shown = CardView { item: view.item, transform: view.transform, geo, editing, has_literal_colors };
            rich_card::paint(paint, &shown, &description, &measured);
            bottom = description.min.y + measured.height();
        }
        if super::layout::has_chips(ticket) {
            let top = bottom + GAP;
            if geo.shows_text(look::CHIP_FONT) {
                tickets.chips(ticket, &colors, vec2(PAD, top), width);
            }
            bottom = top + look::CHIP_HEIGHT;
        }
        let height = card_height(bottom);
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
        Some(edit_detail(ui, edit, ticket))
    }

    fn rich_text<'a>(&self, item: &'a Item, field: Field, size: V2, context: &RichContext) -> Option<CardText<'a>> {
        let (ItemKind::Ticket(ticket), Field::Main) = (&item.kind, field) else { return None };
        Some(description_text(ticket, size, context))
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Ticket(ticket) = &item.kind else { return };
        let mut title = ticket.title.clone();
        let title_edit =
            egui::TextEdit::singleline(&mut title).hint_text(tr("Ticket title")).desired_width(f32::INFINITY);
        if ui.add(title_edit).changed() {
            let update = KanbanTicketUpdate { board, item: item.id, title: Some(title), ..Default::default() };
            edits.push(Command::Kanban(KanbanCommand::TicketUpdate(update)));
        }
        let hint = "Double-click the card for its description, labels, dates and people.";
        ui.label(egui::RichText::new(hint).color(theme::text_secondary()));
    }
}

/// The description's place under the title, on the ticket's fill.
fn description_text<'a>(ticket: &'a Ticket, size: V2, context: &RichContext) -> CardText<'a> {
    let colors = look::ticket_colors(ticket.color, &context.project_colors);
    let style = TextStyle {
        font_size: DESCRIPTION_FONT,
        weight: Weight::Regular,
        text_color: look::rgba(colors.text),
        background: look::rgba(colors.fill),
    };
    CardText {
        source: &ticket.description,
        min: egui::Vec2::new(PAD, PAD + TITLE_HEIGHT + GAP),
        width: (size.x - PAD * 2.0).max(1.0),
        look: rich_card::look(context, &style),
        editor_slack: 0.0,
        hint: "Add a description…",
        is_document: false,
        update: description_update,
    }
}

/// The command that stores a ticket card's new description.
fn description_update(board: BoardId, item: Id, description: String) -> Command {
    let update = KanbanTicketUpdate { board, item, description: Some(description), ..Default::default() };
    Command::Kanban(KanbanCommand::TicketUpdate(update))
}

/// The card's height for content ending at `bottom` (world units): padding below, on the grid, never below the
/// title row.
fn card_height(bottom: f32) -> f32 {
    (((bottom + PAD) / HEIGHT_GRID).ceil() * HEIGHT_GRID).max(MIN_HEIGHT)
}

/// A ticket card being edited: its detail panel beside it. Closes on Escape or a press outside the panel and card.
fn edit_detail(ui: &mut egui::Ui, edit: PartEdit<'_>, ticket: &Ticket) -> egui::Response {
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
        boards: crate::task_fields::Boards { ws: edit.ws, open_board: edit.board, open_doc: edit.doc },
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ticket_card_is_its_content_plus_padding_on_the_grid_and_never_below_its_title_row() {
        assert_eq!(card_height(0.0), MIN_HEIGHT);
        assert_eq!(card_height(PAD + TITLE_HEIGHT + GAP + 41.0), 96.0, "81 + 12 = 93, up to 96 on the 4 px grid");
    }

    #[test]
    fn the_description_sits_under_the_title_row_and_stores_through_ticket_update() {
        let ticket = Ticket { description: "- [ ] fog".into(), ..Default::default() };
        let context = RichContext {
            project_colors: Default::default(),
            shows_hashtags: false,
            tag_labels: Default::default(),
            has_literal_colors: false,
        };
        let text = description_text(&ticket, v2(240.0, 96.0), &context);
        assert_eq!(text.min, egui::Vec2::new(PAD, PAD + TITLE_HEIGHT + GAP));
        assert_eq!(text.width, 240.0 - PAD * 2.0);
        let Command::Kanban(KanbanCommand::TicketUpdate(update)) = (text.update)(1, 7, "boo".into()) else { panic!() };
        assert_eq!((update.item, update.description.as_deref()), (7, Some("boo")));
    }
}
