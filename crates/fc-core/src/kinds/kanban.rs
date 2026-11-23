//! Kanban: columns of tickets inside one item (DR5.15). Column order is the order of `columns`;
//! ticket order inside a column is the order of `tickets` filtered by that column.
//!
//! A ticket can also live on its own as a ticket card (`ItemKind::Ticket`, DR5.15.3). It is pulled out of a
//! kanban with `TicketDetach` and put back into a column with `TicketAttach`; both keep all its data. Its edits
//! use the same `TicketUpdate` as a ticket in a kanban.

use super::{check_date, check_format, error, is_date_time, is_time, kind_command, kind_mut, move_to, wrong_kind};
use crate::color::ColorRef;
use crate::command::{CommandError, Outcome};
use crate::ids::{ColumnId, LabelId, PersonId, TicketId, next_part_id};
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::wall;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Size a ticket card gets when it is pulled out of a kanban or created without a size (world units). Its card
/// grows to fit its text.
pub const TICKET_CARD_SIZE: V2 = v2(240.0, 96.0);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Kanban {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub columns: Vec<KanbanColumn>,
    #[serde(default)]
    pub tickets: Vec<Ticket>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KanbanColumn {
    /// Given by the kanban; leave out (or 0) when creating.
    #[serde(default)]
    pub id: ColumnId,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorRef>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Ticket {
    /// Given by the kanban; leave out (or 0) when creating.
    #[serde(default)]
    pub id: TicketId,
    /// The column it sits in. When creating, the column's position (0, 1, ...) if columns have no ids.
    /// A ticket card on its own has no column (0).
    #[serde(default)]
    pub column: ColumnId,
    pub title: String,
    /// Rich text as Markdown.
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<LabelId>,
    /// `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    /// `HH:MM`, with a due date (DR8.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_time: Option<String>,
    /// `YYYY-MM-DDTHH:MM`, local time (DR8.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminder: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<PersonId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorRef>,
    /// The to-do task this ticket is shared with (DR8.6, `task_link`). Edits on either side copy to the other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<crate::tasks::TodoTaskAt>,
}

impl Kanban {
    /// Gives columns and tickets ids. Tickets of a kanban whose columns come without ids name their
    /// column by position.
    pub(super) fn prepare_new(&mut self) -> Result<(), CommandError> {
        let has_column_ids = self.columns.iter().all(|column| column.id.0 != 0);
        let positions: Vec<ColumnId> = self.columns.iter().map(|column| column.id).collect();
        for index in 0..self.columns.len() {
            if !has_column_ids || self.columns[..index].iter().any(|other| other.id == self.columns[index].id) {
                self.columns[index].id = ColumnId(next_part_id(self.columns.iter().map(|c| c.id.0)));
            }
        }
        for index in 0..self.tickets.len() {
            let ticket = &self.tickets[index];
            ticket.check()?;
            let column = if has_column_ids {
                positions.iter().position(|id| *id == ticket.column)
            } else {
                usize::try_from(ticket.column.0).ok().filter(|position| *position < self.columns.len())
            };
            let Some(column) = column else {
                let title = &ticket.title;
                return error(format!("ticket \"{title}\" names column {}, which isn't in the kanban", ticket.column));
            };
            let needs_id = ticket.id.0 == 0 || self.tickets[..index].iter().any(|other| other.id == ticket.id);
            self.tickets[index].column = self.columns[column].id;
            if needs_id {
                self.tickets[index].id = TicketId(next_part_id(self.tickets.iter().map(|t| t.id.0)));
            }
        }
        Ok(())
    }

    /// Every person assigned to a ticket, for reference checks.
    pub fn assignees(&self) -> impl Iterator<Item = PersonId> + '_ {
        self.tickets.iter().flat_map(|ticket| ticket.assignees.iter().copied())
    }

    /// The tickets of `column`, top to bottom.
    pub fn tickets_in(&self, column: ColumnId) -> impl Iterator<Item = &Ticket> + '_ {
        self.tickets.iter().filter(move |ticket| ticket.column == column)
    }

    pub fn ticket(&self, ticket: TicketId) -> Option<&Ticket> {
        self.tickets.iter().find(|t| t.id == ticket)
    }

    fn column_index(&self, column: ColumnId) -> Result<usize, CommandError> {
        match self.columns.iter().position(|c| c.id == column) {
            Some(index) => Ok(index),
            None => error(format!("column {column} does not exist in this kanban")),
        }
    }

    fn ticket_index(&self, ticket: TicketId) -> Result<usize, CommandError> {
        match self.tickets.iter().position(|t| t.id == ticket) {
            Some(index) => Ok(index),
            None => error(format!("ticket {ticket} does not exist in this kanban")),
        }
    }

    /// Index in `tickets` where a ticket lands to be `index`-th in `column` (end of it by default).
    fn slot(&self, column: ColumnId, index: Option<usize>) -> usize {
        let in_column: Vec<usize> = (0..self.tickets.len()).filter(|i| self.tickets[*i].column == column).collect();
        match index {
            Some(index) if index < in_column.len() => in_column[index],
            _ => in_column.last().map_or(self.tickets.len(), |last| last + 1),
        }
    }
}

kind_command!(
    /// Edits a kanban.
    KanbanCommand {
        Update(KanbanUpdate),
        ColumnAdd(KanbanColumnAdd),
        ColumnUpdate(KanbanColumnUpdate),
        ColumnDelete(KanbanColumnDelete),
        ColumnMove(KanbanColumnMove),
        TicketAdd(KanbanTicketAdd),
        TicketUpdate(KanbanTicketUpdate),
        TicketMove(KanbanTicketMove),
        TicketDelete(KanbanTicketDelete),
        TicketDetach(KanbanTicketDetach),
        TicketAttach(KanbanTicketAttach),
    }
);

/// Sets a kanban's title.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KanbanUpdate {
    pub board: BoardId,
    pub item: Id,
    pub title: String,
}

/// Adds a column. Returns its id in `parts`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KanbanColumnAdd {
    pub board: BoardId,
    pub item: Id,
    pub name: String,
    /// 0 = first. Default: last.
    #[serde(default)]
    pub index: Option<usize>,
    #[serde(default)]
    pub color: Option<ColorRef>,
}

/// Renames a column or changes its colour.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KanbanColumnUpdate {
    pub board: BoardId,
    pub item: Id,
    pub column: ColumnId,
    #[serde(default)]
    pub name: Option<String>,
    /// `null` = no colour.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub color: Option<Option<ColorRef>>,
}

/// Deletes a column. Its tickets move to `tickets_to`, or are deleted when it is left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KanbanColumnDelete {
    pub board: BoardId,
    pub item: Id,
    pub column: ColumnId,
    /// The column that receives the tickets (at its end).
    #[serde(default)]
    pub tickets_to: Option<ColumnId>,
}

/// Moves a column to another position.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KanbanColumnMove {
    pub board: BoardId,
    pub item: Id,
    pub column: ColumnId,
    /// New position (0 = first), counted after taking the column out.
    pub index: usize,
}

/// Adds a ticket to a column. Returns its id in `parts`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KanbanTicketAdd {
    pub board: BoardId,
    pub item: Id,
    pub column: ColumnId,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// Position in the column (0 = top). Default: bottom.
    #[serde(default)]
    pub index: Option<usize>,
}

/// Edits a ticket (its detail view), in a kanban or on its own as a ticket card.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KanbanTicketUpdate {
    pub board: BoardId,
    /// The kanban, or the ticket card.
    pub item: Id,
    /// The ticket in the kanban. Leave out (or 0) when `item` is a ticket card.
    #[serde(default)]
    pub ticket: TicketId,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    /// Replaces the labels.
    #[serde(default)]
    pub labels: Option<Vec<LabelId>>,
    /// `YYYY-MM-DD`. `null` removes it.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub due_date: Option<Option<String>>,
    /// `HH:MM`. `null` removes it.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub due_time: Option<Option<String>>,
    /// `YYYY-MM-DDTHH:MM`. `null` removes it. The app offers 09:00 on the due day or the day before (DR8.2).
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub reminder: Option<Option<String>>,
    /// Replaces the assignees (person ids from `board_read`'s `people`).
    #[serde(default)]
    pub assignees: Option<Vec<PersonId>>,
    /// `null` = no colour.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub color: Option<Option<ColorRef>>,
}

/// Moves a ticket to a column and position (dragging it). It keeps all its data.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KanbanTicketMove {
    pub board: BoardId,
    pub item: Id,
    pub ticket: TicketId,
    pub column: ColumnId,
    /// Position in the column (0 = top), counted after taking the ticket out. Default: bottom.
    #[serde(default)]
    pub index: Option<usize>,
}

/// Deletes tickets.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KanbanTicketDelete {
    pub board: BoardId,
    pub item: Id,
    pub tickets: Vec<TicketId>,
}

/// Pulls a ticket out of the kanban onto the board, as a ticket card of its own (dragging it out of the kanban).
/// It keeps all its data. Returns the new card in `items`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KanbanTicketDetach {
    pub board: BoardId,
    /// The kanban.
    pub item: Id,
    pub ticket: TicketId,
    /// Centre of the new card (world units).
    pub pos: V2,
}

/// Puts a ticket card into a kanban column (dropping the card on the kanban). The card is removed; the ticket keeps
/// all its data and gets a new id in the kanban, returned in `parts`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KanbanTicketAttach {
    pub board: BoardId,
    /// The kanban.
    pub item: Id,
    /// The ticket card.
    pub card: Id,
    pub column: ColumnId,
    /// Position in the column (0 = top). Default: bottom.
    #[serde(default)]
    pub index: Option<usize>,
}

impl Ticket {
    /// Checks a new ticket card's data.
    pub(super) fn check(&self) -> Result<(), CommandError> {
        check_date("due_date", &Some(self.due_date.clone()))?;
        check_format("due_time", &Some(self.due_time.clone()), is_time, "HH:MM")?;
        check_format("reminder", &Some(self.reminder.clone()), is_date_time, "YYYY-MM-DDTHH:MM")
    }
}

pub(crate) fn apply(doc: &mut Document, cmd: &KanbanCommand) -> Result<Outcome, CommandError> {
    match cmd {
        KanbanCommand::Update(update) => {
            kanban_mut(doc, update.item)?.title = update.title.clone();
            Ok(Outcome::default())
        }
        KanbanCommand::ColumnAdd(add) => add_column(kanban_mut(doc, add.item)?, add),
        KanbanCommand::ColumnUpdate(update) => {
            let kanban = kanban_mut(doc, update.item)?;
            let index = kanban.column_index(update.column)?;
            let column = &mut kanban.columns[index];
            patch::set(&mut column.name, &update.name);
            patch::set(&mut column.color, &update.color);
            Ok(Outcome::default())
        }
        KanbanCommand::ColumnDelete(delete) => delete_column(kanban_mut(doc, delete.item)?, delete),
        KanbanCommand::ColumnMove(column_move) => {
            let kanban = kanban_mut(doc, column_move.item)?;
            let index = kanban.column_index(column_move.column)?;
            move_to(&mut kanban.columns, index, column_move.index);
            Ok(Outcome::default())
        }
        KanbanCommand::TicketAdd(add) => add_ticket(kanban_mut(doc, add.item)?, add),
        KanbanCommand::TicketUpdate(update) => update_ticket(doc, update),
        KanbanCommand::TicketMove(ticket_move) => {
            let kanban = kanban_mut(doc, ticket_move.item)?;
            kanban.column_index(ticket_move.column)?;
            let index = kanban.ticket_index(ticket_move.ticket)?;
            let mut ticket = kanban.tickets.remove(index);
            ticket.column = ticket_move.column;
            let slot = kanban.slot(ticket_move.column, ticket_move.index);
            kanban.tickets.insert(slot, ticket);
            Ok(Outcome::default())
        }
        KanbanCommand::TicketDelete(delete) => {
            let kanban = kanban_mut(doc, delete.item)?;
            for ticket in &delete.tickets {
                kanban.ticket_index(*ticket)?;
            }
            kanban.tickets.retain(|ticket| !delete.tickets.contains(&ticket.id));
            Ok(Outcome::default())
        }
        KanbanCommand::TicketDetach(detach) => detach_ticket(doc, detach),
        KanbanCommand::TicketAttach(attach) => attach_ticket(doc, attach),
    }
}

fn kanban_mut(doc: &mut Document, item: Id) -> Result<&mut Kanban, CommandError> {
    match kind_mut(doc, item)? {
        ItemKind::Kanban(kanban) => Ok(kanban),
        other => Err(wrong_kind(item, "kanban", other)),
    }
}

fn add_column(kanban: &mut Kanban, add: &KanbanColumnAdd) -> Result<Outcome, CommandError> {
    let id = ColumnId(next_part_id(kanban.columns.iter().map(|c| c.id.0)));
    let index = add.index.unwrap_or(kanban.columns.len()).min(kanban.columns.len());
    kanban.columns.insert(index, KanbanColumn { id, name: add.name.clone(), color: add.color });
    Ok(Outcome { parts: vec![id.0], ..Default::default() })
}

fn delete_column(kanban: &mut Kanban, delete: &KanbanColumnDelete) -> Result<Outcome, CommandError> {
    let index = kanban.column_index(delete.column)?;
    match delete.tickets_to {
        Some(target) if target == delete.column => return error("tickets_to must be another column"),
        Some(target) => {
            kanban.column_index(target)?;
            // Moved tickets go to the end of the target column, in their order.
            let (moved, kept): (Vec<Ticket>, Vec<Ticket>) =
                std::mem::take(&mut kanban.tickets).into_iter().partition(|t| t.column == delete.column);
            kanban.tickets = kept;
            for mut ticket in moved {
                ticket.column = target;
                let slot = kanban.slot(target, None);
                kanban.tickets.insert(slot, ticket);
            }
        }
        None => kanban.tickets.retain(|ticket| ticket.column != delete.column),
    }
    kanban.columns.remove(index);
    Ok(Outcome::default())
}

fn add_ticket(kanban: &mut Kanban, add: &KanbanTicketAdd) -> Result<Outcome, CommandError> {
    kanban.column_index(add.column)?;
    let id = TicketId(next_part_id(kanban.tickets.iter().map(|t| t.id.0)));
    let ticket = Ticket {
        id,
        column: add.column,
        title: add.title.clone(),
        description: add.description.clone(),
        ..Default::default()
    };
    let slot = kanban.slot(add.column, add.index);
    kanban.tickets.insert(slot, ticket);
    Ok(Outcome { parts: vec![id.0], ..Default::default() })
}

/// Edits a ticket of a kanban, or the ticket of a ticket card.
fn update_ticket(doc: &mut Document, update: &KanbanTicketUpdate) -> Result<Outcome, CommandError> {
    check_date("due_date", &update.due_date)?;
    check_format("due_time", &update.due_time, is_time, "HH:MM")?;
    check_format("reminder", &update.reminder, is_date_time, "YYYY-MM-DDTHH:MM")?;
    let ticket = match kind_mut(doc, update.item)? {
        ItemKind::Kanban(kanban) => {
            let index = kanban.ticket_index(update.ticket)?;
            &mut kanban.tickets[index]
        }
        ItemKind::Ticket(ticket) => ticket,
        other => return Err(wrong_kind(update.item, "kanban or a ticket", other)),
    };
    patch::set(&mut ticket.title, &update.title);
    patch::set(&mut ticket.description, &update.description);
    patch::set(&mut ticket.labels, &update.labels);
    patch::set(&mut ticket.due_date, &update.due_date);
    patch::set(&mut ticket.due_time, &update.due_time);
    patch::set(&mut ticket.reminder, &update.reminder);
    patch::set(&mut ticket.assignees, &update.assignees);
    patch::set(&mut ticket.color, &update.color);
    Ok(Outcome::default())
}

/// Takes a ticket out of its kanban and puts it on the board as a ticket card. Returns the card in `items`.
fn detach_ticket(doc: &mut Document, detach: &KanbanTicketDetach) -> Result<Outcome, CommandError> {
    let kanban = kanban_mut(doc, detach.item)?;
    let index = kanban.ticket_index(detach.ticket)?;
    let mut ticket = kanban.tickets.remove(index);
    ticket.column = ColumnId::default();
    let card = doc.add_item(ItemKind::Ticket(ticket), detach.pos, TICKET_CARD_SIZE);
    Ok(Outcome { items: vec![card], ..Default::default() })
}

/// Puts a ticket card into a kanban column and removes the card. Returns the ticket's new id in `parts`.
fn attach_ticket(doc: &mut Document, attach: &KanbanTicketAttach) -> Result<Outcome, CommandError> {
    let Some(card) = doc.item(attach.card) else {
        return error(format!("item {} does not exist on this board", attach.card));
    };
    let ItemKind::Ticket(ticket) = &card.kind else {
        return Err(wrong_kind(attach.card, "ticket card", &card.kind));
    };
    // The card disappears, so a locked card stays where it is, like a delete.
    if card.is_locked {
        return error(format!("item {} is locked; unlock it first (items_lock)", attach.card));
    }
    let mut ticket = ticket.clone();
    let was_in_wall = card.parent.is_some();
    let kanban = kanban_mut(doc, attach.item)?;
    kanban.column_index(attach.column)?;
    let id = TicketId(next_part_id(kanban.tickets.iter().map(|t| t.id.0)));
    ticket.id = id;
    ticket.column = attach.column;
    let slot = kanban.slot(attach.column, attach.index);
    kanban.tickets.insert(slot, ticket);
    // ponytail: drawings stuck to the card stay on the board; take them along when the trash (DR11.4) exists.
    doc.remove(&[attach.card]);
    if was_in_wall {
        wall::layout(doc);
    }
    Ok(Outcome { parts: vec![id.0], ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{V2, v2};
    use serde_json::json;

    fn kanban_of(doc: &Document, item: Id) -> &Kanban {
        match &doc.item(item).unwrap().kind {
            ItemKind::Kanban(kanban) => kanban,
            other => panic!("{other:?}"),
        }
    }

    fn titles_in(kanban: &Kanban, column: ColumnId) -> Vec<&str> {
        kanban.tickets.iter().filter(|t| t.column == column).map(|t| t.title.as_str()).collect()
    }

    fn new_board() -> (Document, Id, ColumnId, ColumnId) {
        let json = json!({ "columns": [{ "name": "To do" }, { "name": "Done" }],
            "tickets": [{ "column": 0, "title": "Script" }, { "column": 0, "title": "Storyboard" }] });
        let mut kanban: Kanban = serde_json::from_value(json).unwrap();
        kanban.prepare_new().unwrap();
        let (todo, done) = (kanban.columns[0].id, kanban.columns[1].id);
        let mut doc = Document::default();
        let item = doc.add_item(ItemKind::Kanban(kanban), V2::ZERO, v2(480.0, 320.0));
        (doc, item, todo, done)
    }

    #[test]
    fn tickets_move_between_columns_at_a_position() {
        let (mut doc, item, todo, done) = new_board();
        let storyboard = kanban_of(&doc, item).tickets[1].id;
        let to_done = KanbanTicketMove { board: 1, item, ticket: storyboard, column: done, index: None };
        apply(&mut doc, &KanbanCommand::TicketMove(to_done)).unwrap();
        let title = "Pitch".to_owned();
        let add = KanbanTicketAdd { board: 1, item, column: done, title, index: Some(0), ..Default::default() };
        apply(&mut doc, &KanbanCommand::TicketAdd(add)).unwrap();
        let kanban = kanban_of(&doc, item);
        assert_eq!(titles_in(kanban, todo), ["Script"]);
        assert_eq!(titles_in(kanban, done), ["Pitch", "Storyboard"]);
    }

    #[test]
    fn deleting_a_column_moves_or_deletes_its_tickets() {
        let (mut doc, item, todo, done) = new_board();
        let delete = KanbanColumnDelete { board: 1, item, column: todo, tickets_to: Some(done) };
        apply(&mut doc, &KanbanCommand::ColumnDelete(delete)).unwrap();
        assert_eq!(titles_in(kanban_of(&doc, item), done), ["Script", "Storyboard"]);
        let delete = KanbanColumnDelete { board: 1, item, column: done, tickets_to: None };
        apply(&mut doc, &KanbanCommand::ColumnDelete(delete)).unwrap();
        assert!(kanban_of(&doc, item).tickets.is_empty());
    }

    #[test]
    fn columns_are_added_renamed_coloured_and_reordered() {
        let (mut doc, item, todo, done) = new_board();
        let add = KanbanColumnAdd { board: 1, item, name: "Doing".into(), index: Some(1), color: None };
        let doing = ColumnId(apply(&mut doc, &KanbanCommand::ColumnAdd(add)).unwrap().parts[0]);
        let red = ColorRef::Palette { name: crate::color::palette::PaletteColor::Red };
        let name = Some("Ideas".to_owned());
        let update = KanbanColumnUpdate { board: 1, item, column: todo, name, color: Some(Some(red)) };
        apply(&mut doc, &KanbanCommand::ColumnUpdate(update)).unwrap();
        let column_move = KanbanColumnMove { board: 1, item, column: done, index: 0 };
        apply(&mut doc, &KanbanCommand::ColumnMove(column_move)).unwrap();
        let kanban = kanban_of(&doc, item);
        let order: Vec<ColumnId> = kanban.columns.iter().map(|column| column.id).collect();
        assert_eq!(order, [done, todo, doing]);
        assert_eq!((kanban.columns[1].name.as_str(), kanban.columns[1].color), ("Ideas", Some(red)));
    }

    #[test]
    fn a_detached_ticket_becomes_a_card_and_attaching_it_puts_it_back_with_its_data() {
        let (mut doc, item, todo, done) = new_board();
        let script = kanban_of(&doc, item).tickets[0].id;
        let update = KanbanTicketUpdate {
            board: 1,
            item,
            ticket: script,
            due_date: Some(Some("2026-10-31".into())),
            ..Default::default()
        };
        apply(&mut doc, &KanbanCommand::TicketUpdate(update)).unwrap();
        let detach = KanbanTicketDetach { board: 1, item, ticket: script, pos: v2(900.0, 0.0) };
        let card = apply(&mut doc, &KanbanCommand::TicketDetach(detach)).unwrap().items[0];
        assert_eq!(titles_in(kanban_of(&doc, item), todo), ["Storyboard"]);
        let card_item = doc.item(card).unwrap();
        assert_eq!(card_item.transform.pos, v2(900.0, 0.0));
        let ItemKind::Ticket(ticket) = &card_item.kind else { panic!("{:?}", card_item.kind) };
        assert_eq!((ticket.title.as_str(), ticket.due_date.as_deref()), ("Script", Some("2026-10-31")));

        let attach = KanbanTicketAttach { board: 1, item, card, column: done, index: None };
        apply(&mut doc, &KanbanCommand::TicketAttach(attach)).unwrap();
        assert!(doc.item(card).is_none(), "the card is gone once its ticket is back in a column");
        let kanban = kanban_of(&doc, item);
        assert_eq!(titles_in(kanban, done), ["Script"]);
        let back = kanban.tickets.iter().find(|ticket| ticket.title == "Script").unwrap();
        assert_eq!(back.due_date.as_deref(), Some("2026-10-31"));
    }

    #[test]
    fn a_ticket_card_is_edited_with_ticket_update() {
        let mut doc = Document::default();
        let card = doc.add_item(ItemKind::Ticket(Ticket::default()), V2::ZERO, TICKET_CARD_SIZE);
        let title = Some("Fog machine".to_owned());
        let update = KanbanTicketUpdate { board: 1, item: card, title, ..Default::default() };
        apply(&mut doc, &KanbanCommand::TicketUpdate(update)).unwrap();
        let ItemKind::Ticket(ticket) = &doc.item(card).unwrap().kind else { panic!() };
        assert_eq!(ticket.title, "Fog machine");
        let due_date = Some(Some("31/10".to_owned()));
        let bad_date = KanbanTicketUpdate { board: 1, item: card, due_date, ..Default::default() };
        assert!(apply(&mut doc, &KanbanCommand::TicketUpdate(bad_date)).is_err());
    }

    #[test]
    fn a_locked_ticket_card_is_not_attached() {
        let (mut doc, item, todo, _) = new_board();
        let card = doc.add_item(ItemKind::Ticket(Ticket::default()), V2::ZERO, TICKET_CARD_SIZE);
        doc.item_mut(card).unwrap().is_locked = true;
        let attach = KanbanTicketAttach { board: 1, item, card, column: todo, index: None };
        assert!(apply(&mut doc, &KanbanCommand::TicketAttach(attach)).is_err());
        assert!(doc.item(card).is_some());
        assert_eq!(kanban_of(&doc, item).tickets.len(), 2);
    }

    #[test]
    fn only_a_ticket_card_can_be_attached() {
        let (mut doc, item, todo, _) = new_board();
        let note = doc.add_item(ItemKind::Note { text: "boo".into() }, V2::ZERO, v2(100.0, 50.0));
        let attach = KanbanTicketAttach { board: 1, item, card: note, column: todo, index: None };
        assert!(apply(&mut doc, &KanbanCommand::TicketAttach(attach)).is_err());
        assert!(doc.item(note).is_some());
    }
}

#[cfg(test)]
mod workspace_tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{Command, ItemCreate, apply};
    use crate::workspace::Workspace;

    fn create_ticket(ticket: Ticket) -> (Workspace, Result<Outcome, CommandError>, BoardId) {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let create = ItemCreate {
            board,
            kind: ItemKind::Ticket(ticket),
            pos: Some(V2::ZERO),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let outcome = apply(&mut ws, &Command::ItemCreate(create), &Stamp::new(Author::User, 1_000));
        (ws, outcome, board)
    }

    #[test]
    fn item_create_makes_a_ticket_card_of_the_ticket_size() {
        let (ws, outcome, board) = create_ticket(Ticket { title: "Rent a hearse".into(), ..Default::default() });
        let card = outcome.unwrap().items[0];
        let item = ws.board(board).unwrap().doc.item(card).unwrap();
        assert_eq!(item.transform.size, TICKET_CARD_SIZE);
        assert!(matches!(&item.kind, ItemKind::Ticket(ticket) if ticket.title == "Rent a hearse"));
    }

    #[test]
    fn a_ticket_card_with_an_unknown_label_or_person_is_refused() {
        let (_, outcome, _) = create_ticket(Ticket { labels: vec![LabelId(99)], ..Default::default() });
        assert!(outcome.is_err());
        let (_, outcome, _) = create_ticket(Ticket { assignees: vec![PersonId(99)], ..Default::default() });
        assert!(outcome.is_err());
    }

    #[test]
    fn a_checkbox_in_a_ticket_cards_description_ticks_like_a_notes() {
        use crate::richtext::{RichTextCheckToggle, RichTextCommand};
        let ticket = Ticket { description: "Props\n- [ ] fog".into(), ..Default::default() };
        let (mut ws, outcome, board) = create_ticket(ticket);
        let card = outcome.unwrap().items[0];
        let toggle = Command::RichText(RichTextCommand::CheckToggle(RichTextCheckToggle { board, item: card, line: 1 }));
        apply(&mut ws, &toggle, &Stamp::new(Author::User, 2_000)).unwrap();
        let item = ws.board(board).unwrap().doc.item(card).unwrap();
        assert!(matches!(&item.kind, ItemKind::Ticket(ticket) if ticket.description == "Props\n- [x] fog"));
    }
}
