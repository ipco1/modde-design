//! Tasks across item kinds (DR8): the tasks of to-do lists and the tickets of kanbans and ticket cards, read as one
//! list ("My tasks", the calendar, `task_list`) and edited through one command ([`TaskCommand`], `task_*` tools).
//!
//! - [`TaskRef`] names one task wherever it lives: a to-do task ([`TodoTaskAt`]) or a ticket ([`TicketAt`]).
//! - `list.rs` collects them with their dates, assignees and state, groups them by date and filters them.
//! - `command.rs` edits any of them the same way (done, due date and time, reminder, assignees, state) and adds a
//!   person and assigns them in one step (DR8.3).
//! - `link.rs` shares a to-do task with a kanban ticket (DR8.6): the task takes the ticket's column as its state,
//!   and every edit on one side is copied to the other after the command runs.
//!
//! A ticket counts as done when it sits in the last column of a kanban with two or more columns, the usual
//! "To do / Doing / Done" board.
// ponytail: "the last column is done" is the lead's convention; a per-column "done" flag would let a kanban say
// so itself. Change it if owners keep a column after Done (an archive).

mod command;
mod link;
mod list;

pub use command::{TaskAssignNew, TaskCommand, TaskLink, TaskUnlink, TaskUpdate};
pub use list::{DateGroup, ListedTask, TaskEntry, TaskList, TaskListArgs, date_group, entries, task_list, weekday};

pub(crate) use command::apply;
pub(crate) use link::sync_after;

use crate::ids::{TaskId, TicketId};
use crate::kinds::Kanban;
use crate::model::Id;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Where a to-do task lives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct TodoTaskAt {
    pub board: BoardId,
    /// The to-do list.
    pub item: Id,
    pub task: TaskId,
}

/// Where a ticket lives: in a kanban (`item` is the kanban, `ticket` its id there) or on its own as a ticket card
/// (`item` is the card, `ticket` left out or 0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct TicketAt {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub ticket: TicketId,
}

/// One task: a to-do task or a ticket. JSON: `{"kind": "todo", "board": 1, "item": 7, "task": 2}` or
/// `{"kind": "ticket", "board": 1, "item": 9, "ticket": 3}` (`ticket` left out for a ticket card).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TaskRef {
    Todo(TodoTaskAt),
    Ticket(TicketAt),
}

impl TaskRef {
    pub fn board(&self) -> BoardId {
        match self {
            TaskRef::Todo(at) => at.board,
            TaskRef::Ticket(at) => at.board,
        }
    }

    /// The to-do list, kanban or ticket card that holds the task.
    pub fn item(&self) -> Id {
        match self {
            TaskRef::Todo(at) => at.item,
            TaskRef::Ticket(at) => at.item,
        }
    }
}

/// Whether a ticket in `column` of `kanban` is done: the last column of a kanban with two or more columns.
pub fn is_done_column(kanban: &Kanban, column: crate::ids::ColumnId) -> bool {
    kanban.columns.len() >= 2 && kanban.columns.last().is_some_and(|last| last.id == column)
}

/// The column a ticket moves to when it is marked done (`true`: the last) or not done (`false`: the first), or
/// `None` when the kanban has fewer than two columns, so it has no done state.
pub fn column_for_done(kanban: &Kanban, is_done: bool) -> Option<crate::ids::ColumnId> {
    if kanban.columns.len() < 2 {
        return None;
    }
    let column = if is_done { kanban.columns.last() } else { kanban.columns.first() };
    column.map(|column| column.id)
}

#[cfg(test)]
mod tests;
