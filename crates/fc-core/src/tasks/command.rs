//! [`TaskCommand`]: one way to edit any task (DR8), wrapped by `Command::Task` and serialized as
//! `{"type": "task", "op": "update", ...}`; the MCP tool of an op is `task_<op>`.
//!
//! The edits reuse the kinds' own commands (`TodoCommand::TaskUpdate`, `KanbanCommand::TicketUpdate` and
//! `TicketMove`), so their checks hold here too. Everything is checked before the first write, so an error changes
//! nothing.

use super::link::stamp_item;
use super::{TaskRef, TicketAt, TodoTaskAt, column_for_done, is_done_column};
use crate::author::Stamp;
use crate::command::{CommandError, Outcome};
use crate::ids::{ColumnId, PersonId, TicketId};
use crate::kinds::kanban::{KanbanTicketAdd, KanbanTicketMove, KanbanTicketUpdate};
use crate::kinds::todo::{TodoTaskUpdate, dates};
use crate::kinds::{Kanban, KanbanCommand, Task, Ticket, TodoCommand};
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::people::{PeopleCommand, PersonAdd};
use crate::richtext;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TaskCommand {
    Update(TaskUpdate),
    AssignNew(TaskAssignNew),
    Link(TaskLink),
    Unlink(TaskUnlink),
}

impl TaskCommand {
    pub fn board(&self) -> BoardId {
        match self {
            TaskCommand::Update(update) => update.task.board(),
            TaskCommand::AssignNew(assign) => assign.task.board(),
            TaskCommand::Link(link) => link.task.board,
            TaskCommand::Unlink(unlink) => unlink.task.board(),
        }
    }

    /// The to-do list, kanban or ticket card the command edits.
    pub fn item(&self) -> Id {
        match self {
            TaskCommand::Update(update) => update.task.item(),
            TaskCommand::AssignNew(assign) => assign.task.item(),
            TaskCommand::Link(link) => link.task.item,
            TaskCommand::Unlink(unlink) => unlink.task.item(),
        }
    }
}

/// Edits a to-do task or a ticket the same way, as a row of My tasks does: done (its checkbox), due date and time,
/// reminder, assignees and state. Marking a ticket done moves it to the last column of its kanban, and not done to
/// the first. `state` is a column of the ticket's kanban; a to-do task has one once it is shared with a kanban
/// (`task_link`). The app refuses past due dates when the user picks one; this tool takes any date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TaskUpdate {
    pub task: TaskRef,
    #[serde(default)]
    pub is_done: Option<bool>,
    /// `YYYY-MM-DD`. `null` removes it.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub due_date: Option<Option<String>>,
    /// `HH:MM`. `null` removes it.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub due_time: Option<Option<String>>,
    /// `YYYY-MM-DDTHH:MM`, local time. `null` removes it. The app offers 09:00 on the due day or the day before.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub reminder: Option<Option<String>>,
    /// Replaces the assignees (person ids from `board_read`'s `people`).
    #[serde(default)]
    pub assignees: Option<Vec<PersonId>>,
    /// The kanban column to move the ticket to (`board_read` lists the columns).
    #[serde(default)]
    pub state: Option<ColumnId>,
}

impl TaskUpdate {
    /// An update of `task` that changes nothing yet.
    pub fn new(task: TaskRef) -> Self {
        TaskUpdate {
            task,
            is_done: None,
            due_date: None,
            due_time: None,
            reminder: None,
            assignees: None,
            state: None,
        }
    }

    /// The update that sets (or, with `None`, clears) the due date of a task whose due date and reminder are
    /// `due_date` and `reminder` now, as the date menus do: clearing the date also clears its time and reminder, and
    /// a preset reminder (09:00 on the day or the day before) moves with the date.
    pub fn due_change(task: TaskRef, due_date: Option<&str>, reminder: Option<&str>, new_date: Option<String>) -> Self {
        let Some(new_date) = new_date else {
            return TaskUpdate { due_date: Some(None), due_time: Some(None), reminder: Some(None), ..Self::new(task) };
        };
        let preset = due_date.zip(reminder).and_then(|(old, reminder)| dates::reminder_preset(old, reminder));
        let reminder = preset.map(|preset| dates::reminder_at(&new_date, preset));
        TaskUpdate { due_date: Some(Some(new_date)), reminder, ..Self::new(task) }
    }
}

/// Adds someone to the people list and assigns them to a task in one step (typing a new name in a task's
/// "Assign someone new" field). Returns the new person's id in `people`.
// ponytail: inviting a real member by email comes with accounts (DR10); here the person is a name in the list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TaskAssignNew {
    pub task: TaskRef,
    /// The new person's name. Not empty.
    pub name: String,
}

/// Shares a to-do task with a kanban (the task's "…" menu, "Share with a kanban"): adds a ticket with the task's
/// text, dates and assignees to the kanban. From then on the task shows the ticket's column as its state, and an edit
/// on either side (text and title, done and the last column, dates, assignees) is copied to the other. Returns the
/// ticket id in `parts`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TaskLink {
    pub task: TodoTaskAt,
    /// The kanban's board. Default: the task's board.
    #[serde(default)]
    pub kanban_board: Option<BoardId>,
    pub kanban: Id,
    /// The ticket's column. Default: the first column, or the last when the task is done.
    #[serde(default)]
    pub column: Option<ColumnId>,
}

/// Stops sharing a to-do task with its ticket (either side's "Stop sharing"). Both stay, with what they hold now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TaskUnlink {
    pub task: TaskRef,
}

/// Applies a task command. On error nothing is changed.
/// `stamp` marks the partner a link or unlink also changes (the command's own item is stamped by `apply`).
pub(crate) fn apply(ws: &mut Workspace, command: &TaskCommand, stamp: &Stamp) -> Result<Outcome, CommandError> {
    match command {
        TaskCommand::Update(update) => apply_update(ws, update),
        TaskCommand::AssignNew(assign) => assign_new(ws, assign),
        TaskCommand::Link(link) => {
            let outcome = apply_link(ws, link)?;
            stamp_item(ws, link.kanban_board.unwrap_or(link.task.board), link.kanban, stamp);
            Ok(outcome)
        }
        TaskCommand::Unlink(unlink) => {
            if let Some((board, item)) = apply_unlink(ws, unlink)? {
                stamp_item(ws, board, item, stamp);
            }
            Ok(Outcome::default())
        }
    }
}

fn apply_update(ws: &mut Workspace, update: &TaskUpdate) -> Result<Outcome, CommandError> {
    check_people(ws, update.assignees.as_deref().unwrap_or_default())?;
    match update.task {
        TaskRef::Todo(at) => update_todo_task(ws, at, update),
        TaskRef::Ticket(at) => update_ticket(ws, at, update),
    }
}

fn update_todo_task(ws: &mut Workspace, at: TodoTaskAt, update: &TaskUpdate) -> Result<Outcome, CommandError> {
    todo_task(ws, at)?;
    // A state moves the shared ticket, and the task is done when that column is the last one.
    let mut is_done = update.is_done;
    let mut ticket_move = None;
    if let Some(column) = update.state {
        let Some(ticket) = shared_ticket(ws, at) else {
            return error("this task has no state; share it with a kanban first (task_link)");
        };
        let kanban = kanban(ws, ticket)?;
        check_column(kanban, column)?;
        is_done = Some(is_done_column(kanban, column));
        ticket_move = Some((ticket, column));
    }
    let todo_update = TodoTaskUpdate {
        board: at.board,
        item: at.item,
        task: at.task,
        is_done,
        due_date: update.due_date.clone(),
        due_time: update.due_time.clone(),
        reminder: update.reminder.clone(),
        assignees: update.assignees.clone(),
        ..Default::default()
    };
    crate::kinds::todo::apply(doc_mut(ws, at.board)?, &TodoCommand::TaskUpdate(todo_update))?;
    if let Some((ticket, column)) = ticket_move {
        move_ticket(ws, ticket, column)?;
    }
    Ok(Outcome::default())
}

fn update_ticket(ws: &mut Workspace, at: TicketAt, update: &TaskUpdate) -> Result<Outcome, CommandError> {
    let current = ticket(ws, at)?;
    let column = match (update.state, update.is_done) {
        (None, None) => None,
        (Some(column), _) => Some(column),
        (None, Some(is_done)) => {
            let kanban = kanban(ws, at)?;
            let is_done_now = is_done_column(kanban, current.column);
            match column_for_done(kanban, is_done) {
                Some(column) if is_done != is_done_now => Some(column),
                Some(_) => None,
                None => return error("this kanban has fewer than two columns, so its tickets have no done state"),
            }
        }
    };
    if let Some(column) = column {
        check_column(kanban(ws, at)?, column)?;
    }
    let ticket_update = KanbanTicketUpdate {
        board: at.board,
        item: at.item,
        ticket: at.ticket,
        due_date: update.due_date.clone(),
        due_time: update.due_time.clone(),
        reminder: update.reminder.clone(),
        assignees: update.assignees.clone(),
        ..Default::default()
    };
    crate::kinds::kanban::apply(doc_mut(ws, at.board)?, &KanbanCommand::TicketUpdate(ticket_update))?;
    if let Some(column) = column {
        move_ticket(ws, at, column)?;
    }
    Ok(Outcome::default())
}

fn assign_new(ws: &mut Workspace, assign: &TaskAssignNew) -> Result<Outcome, CommandError> {
    let mut assignees = match assign.task {
        TaskRef::Todo(at) => todo_task(ws, at)?.assignees.clone(),
        TaskRef::Ticket(at) => ticket(ws, at)?.assignees.clone(),
    };
    let added = crate::people::apply(ws, &PeopleCommand::Add(PersonAdd { name: assign.name.clone() }))?;
    assignees.extend(added.people.iter().copied());
    let update = TaskUpdate { assignees: Some(assignees), ..TaskUpdate::new(assign.task) };
    apply_update(ws, &update)?;
    Ok(Outcome { people: added.people, ..Default::default() })
}

fn apply_link(ws: &mut Workspace, link: &TaskLink) -> Result<Outcome, CommandError> {
    let task = todo_task(ws, link.task)?.clone();
    if shared_ticket(ws, link.task).is_some() {
        return error("this task is already shared with a kanban; stop sharing it first (task_unlink)");
    }
    let kanban_board = link.kanban_board.unwrap_or(link.task.board);
    let kanban_at = TicketAt { board: kanban_board, item: link.kanban, ticket: TicketId::default() };
    let kanban = kanban(ws, kanban_at)?;
    let column = match link.column {
        Some(column) => {
            check_column(kanban, column)?;
            column
        }
        None => match column_for_done(kanban, task.is_done).or_else(|| kanban.columns.first().map(|c| c.id)) {
            Some(column) => column,
            None => return error("this kanban has no columns; add one first (kanban_column_add)"),
        },
    };
    let title = richtext::plain_text(&task.text);
    let add = KanbanTicketAdd { board: kanban_board, item: link.kanban, column, title, ..Default::default() };
    let outcome = crate::kinds::kanban::apply(doc_mut(ws, kanban_board)?, &KanbanCommand::TicketAdd(add))?;
    let ticket_id = TicketId(outcome.parts.first().copied().expect("a ticket add returns the ticket's id"));
    let ticket_at = TicketAt { ticket: ticket_id, ..kanban_at };
    let ticket = ticket_mut(ws, ticket_at).expect("the ticket was just added");
    ticket.due_date = task.due_date.clone();
    ticket.due_time = task.due_time.clone();
    ticket.reminder = task.reminder.clone();
    ticket.assignees = task.assignees.clone();
    ticket.task = Some(link.task);
    todo_task_mut(ws, link.task).expect("the task was read above").ticket = Some(ticket_at);
    Ok(outcome)
}

/// Clears both sides' names for each other. Returns the partner's item when it changed.
fn apply_unlink(ws: &mut Workspace, unlink: &TaskUnlink) -> Result<Option<(BoardId, Id)>, CommandError> {
    match unlink.task {
        TaskRef::Todo(at) => {
            let ticket_at = todo_task(ws, at)?.ticket;
            todo_task_mut(ws, at).expect("the task was read above").ticket = None;
            let Some(ticket_at) = ticket_at else { return Ok(None) };
            match ticket_mut(ws, ticket_at) {
                Some(ticket) if ticket.task == Some(at) => {
                    ticket.task = None;
                    Ok(Some((ticket_at.board, ticket_at.item)))
                }
                _ => Ok(None),
            }
        }
        TaskRef::Ticket(at) => {
            let task_at = ticket(ws, at)?.task;
            ticket_mut(ws, at).expect("the ticket was read above").task = None;
            let Some(task_at) = task_at else { return Ok(None) };
            match todo_task_mut(ws, task_at) {
                Some(task) if task.ticket == Some(at) => {
                    task.ticket = None;
                    Ok(Some((task_at.board, task_at.item)))
                }
                _ => Ok(None),
            }
        }
    }
}

/// The ticket a to-do task is shared with, when the ticket names the task back.
pub(super) fn shared_ticket(ws: &Workspace, at: TodoTaskAt) -> Option<TicketAt> {
    let ticket_at = find_todo_task(ws, at)?.ticket?;
    let ticket = find_ticket(ws, ticket_at)?;
    (ticket.task == Some(at)).then_some(ticket_at)
}

fn check_people(ws: &Workspace, people: &[PersonId]) -> Result<(), CommandError> {
    match people.iter().find(|person| !ws.people.iter().any(|known| known.id == **person)) {
        Some(person) => error(format!("person {person} is not in the people list")),
        None => Ok(()),
    }
}

fn check_column(kanban: &Kanban, column: ColumnId) -> Result<(), CommandError> {
    if !kanban.columns.iter().any(|known| known.id == column) {
        return error(format!("column {column} does not exist in this kanban"));
    }
    Ok(())
}

/// Moves a ticket of a kanban to the bottom of `column`.
pub(super) fn move_ticket(ws: &mut Workspace, at: TicketAt, column: ColumnId) -> Result<(), CommandError> {
    let ticket_move = KanbanTicketMove { board: at.board, item: at.item, ticket: at.ticket, column, index: None };
    crate::kinds::kanban::apply(doc_mut(ws, at.board)?, &KanbanCommand::TicketMove(ticket_move))?;
    Ok(())
}

fn doc(ws: &Workspace, board: BoardId) -> Result<&Document, CommandError> {
    match ws.board(board) {
        Some(found) => Ok(&found.doc),
        None => error(format!("board {board} does not exist")),
    }
}

fn doc_mut(ws: &mut Workspace, board: BoardId) -> Result<&mut Document, CommandError> {
    match ws.board_mut(board) {
        Some(found) => Ok(&mut found.doc),
        None => error(format!("board {board} does not exist")),
    }
}

fn item_kind(ws: &Workspace, board: BoardId, item: Id) -> Result<&ItemKind, CommandError> {
    match doc(ws, board)?.item(item) {
        Some(found) => Ok(&found.kind),
        None => error(format!("item {item} does not exist on board {board}")),
    }
}

fn todo_task(ws: &Workspace, at: TodoTaskAt) -> Result<&Task, CommandError> {
    let ItemKind::Todo(list) = item_kind(ws, at.board, at.item)? else {
        return error(format!("item {} is not a to-do list", at.item));
    };
    match list.tasks.iter().find(|task| task.id == at.task) {
        Some(task) => Ok(task),
        None => error(format!("task {} does not exist in this list", at.task)),
    }
}

/// The kanban that holds the ticket at `at`. A ticket card has none.
fn kanban(ws: &Workspace, at: TicketAt) -> Result<&Kanban, CommandError> {
    match item_kind(ws, at.board, at.item)? {
        ItemKind::Kanban(kanban) => Ok(kanban),
        ItemKind::Ticket(_) => {
            error("a ticket card on its own has no columns; put it in a kanban (kanban_ticket_attach)")
        }
        other => error(format!("item {} is a {}, not a kanban", at.item, other.label())),
    }
}

fn ticket(ws: &Workspace, at: TicketAt) -> Result<&Ticket, CommandError> {
    match item_kind(ws, at.board, at.item)? {
        ItemKind::Kanban(kanban) => match kanban.ticket(at.ticket) {
            Some(ticket) => Ok(ticket),
            None => error(format!("ticket {} does not exist in this kanban", at.ticket)),
        },
        ItemKind::Ticket(ticket) => Ok(ticket),
        other => error(format!("item {} is a {}, not a kanban or a ticket", at.item, other.label())),
    }
}

pub(super) fn find_todo_task(ws: &Workspace, at: TodoTaskAt) -> Option<&Task> {
    todo_task(ws, at).ok()
}

pub(super) fn find_ticket(ws: &Workspace, at: TicketAt) -> Option<&Ticket> {
    ticket(ws, at).ok()
}

pub(super) fn todo_task_mut(ws: &mut Workspace, at: TodoTaskAt) -> Option<&mut Task> {
    let item = ws.board_mut(at.board)?.doc.item_mut(at.item)?;
    let ItemKind::Todo(list) = &mut item.kind else { return None };
    list.tasks.iter_mut().find(|task| task.id == at.task)
}

pub(super) fn ticket_mut(ws: &mut Workspace, at: TicketAt) -> Option<&mut Ticket> {
    let item = ws.board_mut(at.board)?.doc.item_mut(at.item)?;
    match &mut item.kind {
        ItemKind::Kanban(kanban) => kanban.tickets.iter_mut().find(|ticket| ticket.id == at.ticket),
        ItemKind::Ticket(ticket) => Some(ticket),
        _ => None,
    }
}

fn error<T>(message: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(message.into()))
}
