//! A ticket's detail panel (DR5.15.2 "open a ticket"): everything about one ticket, next to its kanban or ticket
//! card. It is chrome, so it doesn't scale with the zoom. Every change is a command: `TicketUpdate` for the fields
//! (the same command for a ticket in a kanban and a ticket card), `TicketMove` for the column, `TicketDetach` and
//! `TicketDelete` (or `ItemsDelete` for a card) for the buttons.

use super::open::{column_label, detach_beside};
use crate::color_picker;
use crate::richtext::editor::RichEditor;
use crate::richtext::layout::LayoutParams;
use crate::richtext::look::RichLook;
use crate::theme;
use eframe::egui::{self, Rect, RichText, pos2};
use fc_core::color::ColorRef;
use fc_core::color::palette::PaletteColor;
use fc_core::ids::{LabelId, PersonId, TicketId};
use fc_core::kinds::kanban::{KanbanTicketDelete, KanbanTicketMove, KanbanTicketUpdate};
use fc_core::kinds::{KanbanColumn, KanbanCommand, Ticket};
use fc_core::project_info::{Person, ProjectInfo};
use fc_core::{BoardId, Command, Item, command};

/// Width of the panel's content (screen points).
const PANEL_WIDTH: f32 = 320.0;
/// Gap between the card and the panel.
const PANEL_GAP: f32 = 12.0;
const PANEL_MARGIN: i8 = 16;
const PANEL_RADIUS: u8 = 8;
/// Gap between the panel's sections.
const SECTION_GAP: f32 = 12.0;
const TITLE_FONT: f32 = 16.0;
const DESCRIPTION_FONT: f32 = 13.0;
/// Characters of a complete `YYYY-MM-DD` date: the due date is sent once it has this many (or none).
const DATE_LENGTH: usize = 10;

/// What the panel keeps between frames: the due date being typed, which may not be a date yet.
#[derive(Clone, Default)]
pub struct DetailState {
    due_date: String,
    /// The (item, ticket) `due_date` was read from.
    loaded_for: Option<(fc_core::Id, TicketId)>,
}

/// The ticket the panel shows and where it lives.
pub struct DetailTarget<'a> {
    pub board: BoardId,
    /// The kanban, or the ticket card.
    pub item: &'a Item,
    /// The ticket in the kanban; 0 for a ticket card.
    pub ticket_id: TicketId,
    pub ticket: &'a Ticket,
    /// The kanban's columns; empty for a ticket card.
    pub columns: &'a [KanbanColumn],
    pub project: &'a ProjectInfo,
    pub people: &'a [Person],
}

pub struct DetailOutput {
    /// The panel on screen, so a click inside it doesn't close the ticket.
    pub rect: Rect,
    /// The user closed the panel, deleted the ticket or moved it to the board.
    pub is_closed: bool,
}

/// Shows the panel right of `card` (left of it when there is no room) and pushes a command per change.
pub fn show(
    ctx: &egui::Context,
    card: Rect,
    target: &DetailTarget<'_>,
    state: &mut DetailState,
    commands: &mut Vec<Command>,
) -> DetailOutput {
    let key = (target.item.id, target.ticket_id);
    if state.loaded_for != Some(key) {
        state.due_date = target.ticket.due_date.clone().unwrap_or_default();
        state.loaded_for = Some(key);
    }
    let screen = ctx.content_rect();
    let outer_width = PANEL_WIDTH + f32::from(PANEL_MARGIN) * 2.0;
    let fits_right = card.max.x + PANEL_GAP + outer_width <= screen.max.x;
    let x = if fits_right { card.max.x + PANEL_GAP } else { card.min.x - PANEL_GAP - outer_width };
    let at = pos2(x.max(screen.min.x), card.min.y.max(screen.min.y));
    let mut is_closed = false;
    let area = egui::Area::new(egui::Id::unique(("ticket_detail", target.item.id)))
        .order(egui::Order::Foreground)
        .fixed_pos(at)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::ISLAND)
                .stroke(egui::Stroke::new(1.0, theme::LINE))
                .corner_radius(PANEL_RADIUS)
                .inner_margin(PANEL_MARGIN)
                .shadow(ui.style().visuals.popup_shadow)
                .show(ui, |ui| {
                    ui.set_width(PANEL_WIDTH);
                    is_closed = contents(ui, target, state, commands);
                });
        });
    DetailOutput { rect: area.response.rect, is_closed }
}

/// The panel's sections. Returns true when the panel should close.
fn contents(
    ui: &mut egui::Ui,
    target: &DetailTarget<'_>,
    state: &mut DetailState,
    commands: &mut Vec<Command>,
) -> bool {
    let ticket = target.ticket;
    let mut is_closed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Ticket").color(theme::TEXT_2));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            is_closed = ui.button("Close").clicked();
        });
    });
    let mut title = ticket.title.clone();
    let title_edit = egui::TextEdit::singleline(&mut title)
        .hint_text("Ticket title")
        .font(egui::FontId::proportional(TITLE_FONT))
        .desired_width(f32::INFINITY);
    if ui.add(title_edit).changed() {
        commands.push(update(target, KanbanTicketUpdate { title: Some(title), ..Default::default() }));
    }
    ui.add_space(SECTION_GAP);
    if !target.columns.is_empty() {
        column_row(ui, target, commands);
    }
    due_date_row(ui, target, state, commands);
    assignees_row(ui, target, commands);
    labels_row(ui, target, commands);
    color_row(ui, target, commands);
    ui.add_space(SECTION_GAP);
    ui.label(RichText::new("Description").color(theme::TEXT_2));
    let mut description = ticket.description.clone();
    let look = RichLook { font_size: DESCRIPTION_FONT, ..Default::default() };
    let params = LayoutParams { width: PANEL_WIDTH, scale: 1.0, look };
    let editor_id = egui::Id::unique(("ticket_description", target.item.id, target.ticket_id));
    let output = RichEditor::new(editor_id, &mut description, params).hint("Add a description…").show(ui);
    if output.changed {
        commands.push(update(target, KanbanTicketUpdate { description: Some(description), ..Default::default() }));
    }
    ui.add_space(SECTION_GAP);
    ui.horizontal(|ui| {
        if !target.columns.is_empty() && ui.button("Move to the board").clicked() {
            commands.push(detach_beside(target.board, target.item, target.ticket_id));
            is_closed = true;
        }
        if ui.button(RichText::new("Delete ticket").color(theme::BLOOD)).clicked() {
            commands.push(delete(target));
            is_closed = true;
        }
    });
    is_closed
}

/// A `TicketUpdate` of the shown ticket with the fields of `fields`.
fn update(target: &DetailTarget<'_>, fields: KanbanTicketUpdate) -> Command {
    let update = KanbanTicketUpdate { board: target.board, item: target.item.id, ticket: target.ticket_id, ..fields };
    Command::Kanban(KanbanCommand::TicketUpdate(update))
}

/// Deletes the ticket from its kanban, or the ticket card.
fn delete(target: &DetailTarget<'_>) -> Command {
    if target.columns.is_empty() {
        return Command::ItemsDelete(command::ItemsDelete { board: target.board, items: vec![target.item.id] });
    }
    let delete = KanbanTicketDelete { board: target.board, item: target.item.id, tickets: vec![target.ticket_id] };
    Command::Kanban(KanbanCommand::TicketDelete(delete))
}

/// A row title above its controls.
fn row_label(ui: &mut egui::Ui, text: &str) {
    ui.add_space(SECTION_GAP * 0.5);
    ui.label(RichText::new(text).color(theme::TEXT_2));
}

/// The ticket's column, one button per column; picking another moves the ticket to its end (its status changes).
fn column_row(ui: &mut egui::Ui, target: &DetailTarget<'_>, commands: &mut Vec<Command>) {
    row_label(ui, "Column");
    ui.horizontal_wrapped(|ui| {
        for column in target.columns {
            let is_current = column.id == target.ticket.column;
            if ui.selectable_label(is_current, column_label(&column.name)).clicked() && !is_current {
                let ticket_move = KanbanTicketMove {
                    board: target.board,
                    item: target.item.id,
                    ticket: target.ticket_id,
                    column: column.id,
                    index: None,
                };
                commands.push(Command::Kanban(KanbanCommand::TicketMove(ticket_move)));
            }
        }
    });
}

/// The due date as `YYYY-MM-DD`, sent when it is complete or emptied. fc-core refuses a date that isn't one, and
/// the status line says why.
fn due_date_row(ui: &mut egui::Ui, target: &DetailTarget<'_>, state: &mut DetailState, commands: &mut Vec<Command>) {
    row_label(ui, "Due date");
    let edit = egui::TextEdit::singleline(&mut state.due_date).hint_text("YYYY-MM-DD").desired_width(f32::INFINITY);
    if !ui.add(edit).changed() {
        return;
    }
    let text = state.due_date.trim();
    let due_date = match text.len() {
        0 => Some(None),
        DATE_LENGTH => Some(Some(text.to_owned())),
        _ => None,
    };
    if due_date.is_some() {
        commands.push(update(target, KanbanTicketUpdate { due_date, ..Default::default() }));
    }
}

fn assignees_row(ui: &mut egui::Ui, target: &DetailTarget<'_>, commands: &mut Vec<Command>) {
    row_label(ui, "Assignees");
    let assigned = &target.ticket.assignees;
    let mut toggled: Option<PersonId> = None;
    ui.horizontal_wrapped(|ui| {
        for person in target.people {
            if ui.selectable_label(assigned.contains(&person.id), &person.name).clicked() {
                toggled = Some(person.id);
            }
        }
    });
    if let Some(person) = toggled {
        let assignees = toggle(assigned, person);
        commands.push(update(target, KanbanTicketUpdate { assignees: Some(assignees), ..Default::default() }));
    }
    commands.extend(crate::people::add_field(ui, ("ticket", target.ticket.id)));
}

fn labels_row(ui: &mut egui::Ui, target: &DetailTarget<'_>, commands: &mut Vec<Command>) {
    row_label(ui, "Labels");
    let labels = &target.project.labels;
    if labels.is_empty() {
        // Labels are made in the label manager (the tag button at the canvas's bottom-left) or with `label_create`.
        ui.label(RichText::new("No labels yet: add them with the tag button, bottom-left").color(theme::TEXT_2));
        return;
    }
    let chosen = &target.ticket.labels;
    let mut toggled: Option<LabelId> = None;
    ui.horizontal_wrapped(|ui| {
        for label in labels {
            if ui.selectable_label(chosen.contains(&label.id), &label.name).clicked() {
                toggled = Some(label.id);
            }
        }
    });
    if let Some(label) = toggled {
        let labels = toggle(chosen, label);
        commands.push(update(target, KanbanTicketUpdate { labels: Some(labels), ..Default::default() }));
    }
}

/// The ticket's fill. Its text adapts to stay readable (DR5.15.4).
fn color_row(ui: &mut egui::Ui, target: &DetailTarget<'_>, commands: &mut Vec<Command>) {
    row_label(ui, "Colour");
    let mut color = target.ticket.color.unwrap_or(ColorRef::Palette { name: PaletteColor::Grey });
    let mut picked = None;
    if color_picker::pick(ui, &mut color, target.project) {
        picked = Some(Some(color));
    }
    if target.ticket.color.is_some() && ui.button("No colour").clicked() {
        picked = Some(None);
    }
    if let Some(color) = picked {
        commands.push(update(target, KanbanTicketUpdate { color: Some(color), ..Default::default() }));
    }
}

/// `list` with `value` added, or removed when it was there.
fn toggle<T: Copy + PartialEq>(list: &[T], value: T) -> Vec<T> {
    if list.contains(&value) {
        list.iter().copied().filter(|other| *other != value).collect()
    } else {
        let mut list = list.to_vec();
        list.push(value);
        list
    }
}

#[cfg(test)]
mod tests {
    use super::toggle;

    #[test]
    fn toggling_adds_a_missing_value_and_removes_a_present_one() {
        assert_eq!(toggle(&[1, 2], 3), [1, 2, 3]);
        assert_eq!(toggle(&[1, 2, 3], 2), [1, 3]);
    }
}
