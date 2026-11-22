//! Where everything sits on a kanban card, in world units from the card's top-left corner. Painting, double-click,
//! the open kanban's clicks and drags, and the drop of a ticket card all read this one layout, so they always agree.
//!
//! The layout uses fixed row heights (a ticket is one title line, plus one row of chips when it has labels, a due
//! date or assignees), so it needs no text measuring and costs a few additions per ticket.
// ponytail: one title line per ticket (cut with "…"); the full title is in the detail panel. Wrap titles when the
// layout can measure text cheaply (a galley cache per ticket).

use eframe::egui::{Pos2, Rect, pos2, vec2};
use fc_core::ids::{ColumnId, TicketId};
use fc_core::kinds::{Kanban, Ticket};

/// Inner padding of the card.
pub const PAD: f32 = 12.0;
/// Height of the title row, which also holds the "+ Column" button.
pub const TITLE_HEIGHT: f32 = 32.0;
/// Width of the "+ Column" button at the right of the title row.
pub const ADD_COLUMN_WIDTH: f32 = 88.0;
pub const COLUMN_GAP: f32 = 8.0;
/// Columns never get narrower than this; the card widens instead.
pub const MIN_COLUMN_WIDTH: f32 = 168.0;
pub const COLUMN_HEADER_HEIGHT: f32 = 32.0;
/// Padding inside a column, around its tickets.
pub const COLUMN_PAD: f32 = 8.0;
pub const TICKET_GAP: f32 = 8.0;
/// A ticket with only its title.
pub const TICKET_HEIGHT: f32 = 36.0;
/// The chip row a ticket gets when it has labels, a due date or assignees.
pub const TICKET_META_HEIGHT: f32 = 24.0;
/// The "+ Add ticket" row under a column's tickets.
pub const ADD_TICKET_HEIGHT: f32 = 28.0;
/// Body height of a kanban without columns, where the empty hint shows.
pub const EMPTY_BODY_HEIGHT: f32 = 96.0;
/// Narrowest kanban card.
pub const MIN_WIDTH: f32 = 240.0;

pub struct KanbanLayout {
    /// The size the card takes: the width it was given (or the minimum its columns need) and the height of its
    /// tallest column.
    pub size: eframe::egui::Vec2,
    pub title: Rect,
    pub add_column: Rect,
    pub columns: Vec<ColumnBox>,
    /// The empty hint's box, when there are no columns.
    pub empty: Option<Rect>,
}

pub struct ColumnBox {
    pub id: ColumnId,
    /// The whole column panel. Every column is as tall as the tallest.
    pub frame: Rect,
    pub header: Rect,
    pub tickets: Vec<TicketBox>,
    pub add_ticket: Rect,
}

pub struct TicketBox {
    pub id: TicketId,
    /// Its index in `Kanban::tickets`, so painting reads it without a search.
    pub index: usize,
    pub rect: Rect,
}

/// What a point of the card is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KanbanHit {
    Title,
    AddColumn,
    ColumnHeader(ColumnId),
    Ticket(TicketId),
    AddTicket(ColumnId),
    /// A column's empty space.
    Column(ColumnId),
}

/// The ticket has a second row for its chips.
pub fn has_chips(ticket: &Ticket) -> bool {
    !ticket.labels.is_empty() || ticket.due_date.is_some() || !ticket.assignees.is_empty()
}

pub fn ticket_height(ticket: &Ticket) -> f32 {
    if has_chips(ticket) { TICKET_HEIGHT + TICKET_META_HEIGHT } else { TICKET_HEIGHT }
}

/// The narrowest card that fits `column_count` columns.
pub fn min_width(column_count: usize) -> f32 {
    if column_count == 0 {
        return MIN_WIDTH;
    }
    let count = column_count as f32;
    let columns = PAD * 2.0 + count * MIN_COLUMN_WIDTH + (count - 1.0) * COLUMN_GAP;
    columns.max(MIN_WIDTH)
}

/// Lays out `kanban` on a card `width` world units wide (widened to fit its columns).
pub fn layout(kanban: &Kanban, width: f32) -> KanbanLayout {
    let width = width.max(min_width(kanban.columns.len()));
    let title_width = width - PAD * 2.0 - ADD_COLUMN_WIDTH;
    let title = Rect::from_min_size(pos2(PAD, PAD), vec2(title_width.max(0.0), TITLE_HEIGHT));
    let add_column_min = pos2(width - PAD - ADD_COLUMN_WIDTH, PAD);
    let add_column = Rect::from_min_size(add_column_min, vec2(ADD_COLUMN_WIDTH, TITLE_HEIGHT));
    let body_top = PAD + TITLE_HEIGHT;
    if kanban.columns.is_empty() {
        let empty = Rect::from_min_size(pos2(PAD, body_top), vec2(width - PAD * 2.0, EMPTY_BODY_HEIGHT));
        let size = vec2(width, empty.max.y + PAD);
        return KanbanLayout { size, title, add_column, columns: Vec::new(), empty: Some(empty) };
    }
    let count = kanban.columns.len() as f32;
    let column_width = (width - PAD * 2.0 - (count - 1.0) * COLUMN_GAP) / count;
    let mut columns: Vec<ColumnBox> = kanban
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let left = PAD + index as f32 * (column_width + COLUMN_GAP);
            column_box(kanban, column.id, left, body_top, column_width)
        })
        .collect();
    let bottom = columns.iter().map(|column| column.frame.max.y).fold(body_top, f32::max);
    for column in &mut columns {
        column.frame.max.y = bottom;
    }
    KanbanLayout { size: vec2(width, bottom + PAD), title, add_column, columns, empty: None }
}

/// One column's boxes, with its frame as tall as its own content.
fn column_box(kanban: &Kanban, id: ColumnId, left: f32, top: f32, width: f32) -> ColumnBox {
    let header = Rect::from_min_size(pos2(left, top), vec2(width, COLUMN_HEADER_HEIGHT));
    let inner_left = left + COLUMN_PAD;
    let inner_width = width - COLUMN_PAD * 2.0;
    let mut y = header.max.y;
    let mut tickets = Vec::new();
    let in_column = kanban.tickets.iter().enumerate().filter(|(_, ticket)| ticket.column == id);
    for (index, ticket) in in_column {
        let height = ticket_height(ticket);
        let rect = Rect::from_min_size(pos2(inner_left, y), vec2(inner_width, height));
        tickets.push(TicketBox { id: ticket.id, index, rect });
        y += height + TICKET_GAP;
    }
    let add_ticket = Rect::from_min_size(pos2(inner_left, y), vec2(inner_width, ADD_TICKET_HEIGHT));
    let frame = Rect::from_min_max(pos2(left, top), pos2(left + width, add_ticket.max.y + COLUMN_PAD));
    ColumnBox { id, frame, header, tickets, add_ticket }
}

impl KanbanLayout {
    pub fn column(&self, id: ColumnId) -> Option<&ColumnBox> {
        self.columns.iter().find(|column| column.id == id)
    }

    pub fn ticket(&self, id: TicketId) -> Option<&TicketBox> {
        self.columns.iter().flat_map(|column| &column.tickets).find(|ticket| ticket.id == id)
    }

    /// What `local` is on, or `None` for the card's own background.
    pub fn hit(&self, local: Pos2) -> Option<KanbanHit> {
        if self.add_column.contains(local) {
            return Some(KanbanHit::AddColumn);
        }
        if self.title.contains(local) {
            return Some(KanbanHit::Title);
        }
        let column = self.columns.iter().find(|column| column.frame.contains(local))?;
        if column.header.contains(local) {
            return Some(KanbanHit::ColumnHeader(column.id));
        }
        if let Some(ticket) = column.tickets.iter().find(|ticket| ticket.rect.contains(local)) {
            return Some(KanbanHit::Ticket(ticket.id));
        }
        if column.add_ticket.contains(local) {
            return Some(KanbanHit::AddTicket(column.id));
        }
        Some(KanbanHit::Column(column.id))
    }

    /// Where a ticket dropped at `local` lands: the column under it (the nearest one left or right of the columns)
    /// and its position there, counted without `dragged` (the `index` of `KanbanTicketMove`). `None` off the body.
    pub fn drop_slot(&self, local: Pos2, dragged: Option<TicketId>) -> Option<(ColumnId, usize)> {
        let first = self.columns.first()?;
        let is_in_body = local.y >= first.frame.min.y && local.y <= first.frame.max.y;
        if !is_in_body {
            return None;
        }
        let column = self
            .columns
            .iter()
            .min_by(|a, b| distance_x(a.frame, local.x).total_cmp(&distance_x(b.frame, local.x)))?;
        let index = column
            .tickets
            .iter()
            .filter(|ticket| Some(ticket.id) != dragged)
            .filter(|ticket| ticket.rect.center().y < local.y)
            .count();
        Some((column.id, index))
    }

    /// The position a dragged column takes when dropped at `local_x`, counted without it (the `index` of
    /// `KanbanColumnMove`).
    pub fn column_slot(&self, local_x: f32, dragged: ColumnId) -> usize {
        self.columns.iter().filter(|column| column.id != dragged && column.frame.center().x < local_x).count()
    }
}

/// How far `x` is from the horizontal span of `rect` (0 inside it).
fn distance_x(rect: Rect, x: f32) -> f32 {
    if x < rect.min.x {
        rect.min.x - x
    } else if x > rect.max.x {
        x - rect.max.x
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::ids::LabelId;
    use fc_core::kinds::KanbanColumn;

    fn production() -> Kanban {
        let column = |id: u64, name: &str| KanbanColumn { id: ColumnId(id), name: name.into(), color: None };
        let ticket = |id: u64, column: u64, title: &str| Ticket {
            id: TicketId(id),
            column: ColumnId(column),
            title: title.into(),
            ..Default::default()
        };
        let mut labelled = ticket(3, 1, "Fog");
        labelled.labels = vec![LabelId(1)];
        Kanban {
            title: "Shoot".into(),
            columns: vec![column(1, "To do"), column(2, "Done")],
            tickets: vec![ticket(1, 1, "Script"), ticket(2, 2, "Cast"), labelled],
        }
    }

    #[test]
    fn columns_share_the_width_and_are_as_tall_as_the_tallest() {
        let layout = layout(&production(), 600.0);
        let [todo, done] = &layout.columns[..] else { panic!() };
        assert_eq!(todo.frame.width(), done.frame.width());
        assert_eq!(todo.frame.max.y, done.frame.max.y);
        assert_eq!(todo.frame.min.x, PAD);
        assert_eq!(done.frame.max.x, 600.0 - PAD);
        assert_eq!(layout.size.y, todo.frame.max.y + PAD);
    }

    #[test]
    fn a_narrow_card_widens_to_fit_its_columns() {
        let layout = layout(&production(), 100.0);
        assert_eq!(layout.size.x, min_width(2));
        assert_eq!(layout.columns[0].frame.width(), MIN_COLUMN_WIDTH);
    }

    #[test]
    fn a_ticket_with_labels_gets_a_chip_row() {
        let layout = layout(&production(), 600.0);
        assert_eq!(layout.ticket(TicketId(1)).unwrap().rect.height(), TICKET_HEIGHT);
        assert_eq!(layout.ticket(TicketId(3)).unwrap().rect.height(), TICKET_HEIGHT + TICKET_META_HEIGHT);
    }

    #[test]
    fn hits_find_the_part_under_the_point() {
        let layout = layout(&production(), 600.0);
        let script = layout.ticket(TicketId(1)).unwrap().rect.center();
        assert_eq!(layout.hit(script), Some(KanbanHit::Ticket(TicketId(1))));
        let header = layout.column(ColumnId(2)).unwrap().header.center();
        assert_eq!(layout.hit(header), Some(KanbanHit::ColumnHeader(ColumnId(2))));
        let add = layout.column(ColumnId(2)).unwrap().add_ticket.center();
        assert_eq!(layout.hit(add), Some(KanbanHit::AddTicket(ColumnId(2))));
        assert_eq!(layout.hit(layout.add_column.center()), Some(KanbanHit::AddColumn));
        assert_eq!(layout.hit(pos2(1.0, 1.0)), None);
    }

    #[test]
    fn a_drop_lands_in_the_nearest_column_counted_without_the_dragged_ticket() {
        let layout = layout(&production(), 600.0);
        let todo = layout.column(ColumnId(1)).unwrap();
        let below_everything = pos2(todo.frame.center().x, todo.frame.max.y - 1.0);
        assert_eq!(layout.drop_slot(below_everything, Some(TicketId(1))), Some((ColumnId(1), 1)));
        let above_script = pos2(todo.frame.center().x, todo.header.max.y + 1.0);
        assert_eq!(layout.drop_slot(above_script, None), Some((ColumnId(1), 0)));
        let right_of_done = pos2(layout.size.x + 50.0, todo.header.max.y + 1.0);
        assert_eq!(layout.drop_slot(right_of_done, None), Some((ColumnId(2), 0)));
        assert_eq!(layout.drop_slot(pos2(100.0, -20.0), None), None);
    }

    #[test]
    fn a_column_dropped_past_another_takes_its_place() {
        let layout = layout(&production(), 600.0);
        let done_center = layout.column(ColumnId(2)).unwrap().frame.center().x;
        assert_eq!(layout.column_slot(done_center + 1.0, ColumnId(1)), 1);
        assert_eq!(layout.column_slot(0.0, ColumnId(2)), 0);
    }
}
