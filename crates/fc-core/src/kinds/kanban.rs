//! Kanban: columns of tickets inside one item (DR5.15). Column order is the order of `columns`;
//! ticket order inside a column is the order of `tickets` filtered by that column.

use super::{check_date, error, kind_command, kind_mut, move_to, wrong_kind};
use crate::color::ColorRef;
use crate::command::{CommandError, Outcome};
use crate::ids::{ColumnId, LabelId, PersonId, TicketId, next_part_id};
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<PersonId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorRef>,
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
            check_date("due_date", &Some(ticket.due_date.clone()))?;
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

/// Edits a ticket (its detail view).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KanbanTicketUpdate {
    pub board: BoardId,
    pub item: Id,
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

pub(crate) fn apply(doc: &mut Document, cmd: &KanbanCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let kanban = match kind_mut(doc, item)? {
        ItemKind::Kanban(kanban) => kanban,
        other => return Err(wrong_kind(item, "kanban", other)),
    };
    match cmd {
        KanbanCommand::Update(update) => kanban.title = update.title.clone(),
        KanbanCommand::ColumnAdd(add) => {
            let id = ColumnId(next_part_id(kanban.columns.iter().map(|c| c.id.0)));
            let index = add.index.unwrap_or(kanban.columns.len()).min(kanban.columns.len());
            kanban.columns.insert(index, KanbanColumn { id, name: add.name.clone(), color: add.color.clone() });
            return Ok(Outcome { parts: vec![id.0], ..Default::default() });
        }
        KanbanCommand::ColumnUpdate(update) => {
            let index = kanban.column_index(update.column)?;
            let column = &mut kanban.columns[index];
            patch::set(&mut column.name, &update.name);
            patch::set(&mut column.color, &update.color);
        }
        KanbanCommand::ColumnDelete(delete) => {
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
        }
        KanbanCommand::ColumnMove(column_move) => {
            let index = kanban.column_index(column_move.column)?;
            move_to(&mut kanban.columns, index, column_move.index);
        }
        KanbanCommand::TicketAdd(add) => {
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
            return Ok(Outcome { parts: vec![id.0], ..Default::default() });
        }
        KanbanCommand::TicketUpdate(update) => {
            let index = kanban.ticket_index(update.ticket)?;
            check_date("due_date", &update.due_date)?;
            let ticket = &mut kanban.tickets[index];
            patch::set(&mut ticket.title, &update.title);
            patch::set(&mut ticket.description, &update.description);
            patch::set(&mut ticket.labels, &update.labels);
            patch::set(&mut ticket.due_date, &update.due_date);
            patch::set(&mut ticket.assignees, &update.assignees);
            patch::set(&mut ticket.color, &update.color);
        }
        KanbanCommand::TicketMove(ticket_move) => {
            kanban.column_index(ticket_move.column)?;
            let index = kanban.ticket_index(ticket_move.ticket)?;
            let mut ticket = kanban.tickets.remove(index);
            ticket.column = ticket_move.column;
            let slot = kanban.slot(ticket_move.column, ticket_move.index);
            kanban.tickets.insert(slot, ticket);
        }
        KanbanCommand::TicketDelete(delete) => {
            for ticket in &delete.tickets {
                kanban.ticket_index(*ticket)?;
            }
            kanban.tickets.retain(|ticket| !delete.tickets.contains(&ticket.id));
        }
    }
    Ok(Outcome::default())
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
        let add = KanbanTicketAdd { board: 1, item, column: done, title: "Pitch".into(), index: Some(0), ..Default::default() };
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
}
