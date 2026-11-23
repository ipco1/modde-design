//! Shared tasks (DR8.6): after a command edits a to-do list, a kanban or a ticket card, every shared task it holds
//! copies its text, done state, dates and assignees to its partner on the other side.
//!
//! Both sides name each other (`Task::ticket`, `Ticket::task`). A side whose partner names someone else isn't
//! shared: a duplicated list keeps the names, not the sharing. When one side moves and gets a new address (a ticket
//! dragged out of its kanban or into one, a task moved to another list), it still names its partner, and the
//! partner's name for it points at something that doesn't name the partner back. The moved side then claims its
//! partner again, so sharing survives the move.

use super::command::{find_ticket, find_todo_task, move_ticket, ticket_mut, todo_task_mut};
use super::{TaskCommand, TicketAt, TodoTaskAt, column_for_done, is_done_column};
use crate::author::Stamp;
use crate::command::{Command, Outcome};
use crate::ids::{PersonId, TicketId};
use crate::kinds::{Kanban, Ticket};
use crate::model::{Id, ItemKind};
use crate::richtext;
use crate::workspace::{BoardId, Workspace};

/// What a shared task and its ticket hold in common.
#[derive(Clone, Debug, PartialEq)]
struct Shared {
    /// Plain text: the ticket's title, the to-do task's text without markup.
    title: String,
    due_date: Option<String>,
    due_time: Option<String>,
    reminder: Option<String>,
    assignees: Vec<PersonId>,
    /// `None` for a ticket that has no done state (a ticket card, a kanban with one column).
    is_done: Option<bool>,
}

/// One copy to make, from the side the command edited to its partner.
enum Copy {
    TaskToTicket { ticket: TicketAt, task: TodoTaskAt, shared: Shared, is_claim: bool },
    TicketToTask { task: TodoTaskAt, ticket: TicketAt, shared: Shared, is_claim: bool },
}

/// Copies the shared tasks of what `cmd` edited to their partners, and stamps each partner that changed.
pub(crate) fn sync_after(ws: &mut Workspace, cmd: &Command, outcome: &Outcome, stamp: &Stamp) {
    let (board, items) = match cmd {
        Command::Todo(todo) => (todo.board(), todo.edited_items()),
        Command::Kanban(kanban) => {
            // A ticket dragged out of a kanban lands in a new ticket card.
            let mut items = vec![kanban.item()];
            items.extend(&outcome.items);
            (kanban.board(), items)
        }
        Command::Task(task @ (TaskCommand::Update(_) | TaskCommand::AssignNew(_))) => (task.board(), vec![task.item()]),
        _ => return,
    };
    let mut copies = Vec::new();
    for item in items {
        plan(ws, board, item, &mut copies);
    }
    for copy in copies {
        if let Some((board, item)) = make(ws, copy) {
            stamp_item(ws, board, item, stamp);
        }
    }
}

/// Marks `item` as edited by `stamp`.
pub(super) fn stamp_item(ws: &mut Workspace, board: BoardId, item: Id, stamp: &Stamp) {
    if let Some(found) = ws.board_mut(board).and_then(|found| found.doc.item_mut(item)) {
        found.edited = Some(stamp.clone());
    }
}

/// The copies the shared tasks of `item` call for.
fn plan(ws: &Workspace, board: BoardId, item: Id, copies: &mut Vec<Copy>) {
    let Some(kind) = ws.board(board).and_then(|found| found.doc.item(item)).map(|found| &found.kind) else { return };
    match kind {
        ItemKind::Todo(list) => {
            for task in &list.tasks {
                let Some(ticket) = task.ticket else { continue };
                let at = TodoTaskAt { board, item, task: task.id };
                let Some(is_claim) = ticket_partnership(ws, ticket, at) else { continue };
                let shared = Shared {
                    title: richtext::plain_text(&task.text),
                    due_date: task.due_date.clone(),
                    due_time: task.due_time.clone(),
                    reminder: task.reminder.clone(),
                    assignees: task.assignees.clone(),
                    is_done: Some(task.is_done),
                };
                copies.push(Copy::TaskToTicket { ticket, task: at, shared, is_claim });
            }
        }
        ItemKind::Kanban(kanban) => {
            for ticket in &kanban.tickets {
                let at = TicketAt { board, item, ticket: ticket.id };
                plan_ticket(ws, at, ticket, Some(kanban), copies);
            }
        }
        ItemKind::Ticket(ticket) => {
            let at = TicketAt { board, item, ticket: TicketId::default() };
            plan_ticket(ws, at, ticket, None, copies);
        }
        _ => {}
    }
}

fn plan_ticket(ws: &Workspace, at: TicketAt, ticket: &Ticket, kanban: Option<&Kanban>, copies: &mut Vec<Copy>) {
    let Some(task) = ticket.task else { return };
    let Some(is_claim) = task_partnership(ws, task, at) else { return };
    let has_done_state = kanban.is_some_and(|kanban| kanban.columns.len() >= 2);
    let is_done = kanban.filter(|_| has_done_state).map(|kanban| is_done_column(kanban, ticket.column));
    let shared = Shared {
        title: ticket.title.clone(),
        due_date: ticket.due_date.clone(),
        due_time: ticket.due_time.clone(),
        reminder: ticket.reminder.clone(),
        assignees: ticket.assignees.clone(),
        is_done,
    };
    copies.push(Copy::TicketToTask { task, ticket: at, shared, is_claim });
}

/// Whether the task at `task` is the partner of the ticket at `ticket`: `Some(false)` when the ticket names it back,
/// `Some(true)` when the ticket's own partner is gone (the task moved and claims it), `None` when it isn't shared.
fn ticket_partnership(ws: &Workspace, ticket: TicketAt, task: TodoTaskAt) -> Option<bool> {
    let partner = find_ticket(ws, ticket)?.task?;
    if partner == task {
        return Some(false);
    }
    let is_partner_gone = find_todo_task(ws, partner).is_none_or(|other| other.ticket != Some(ticket));
    is_partner_gone.then_some(true)
}

/// [`ticket_partnership`] seen from a ticket.
fn task_partnership(ws: &Workspace, task: TodoTaskAt, ticket: TicketAt) -> Option<bool> {
    let partner = find_todo_task(ws, task)?.ticket?;
    if partner == ticket {
        return Some(false);
    }
    let is_partner_gone = find_ticket(ws, partner).is_none_or(|other| other.task != Some(task));
    is_partner_gone.then_some(true)
}

/// Makes one copy. Returns the partner's item when it changed.
fn make(ws: &mut Workspace, copy: Copy) -> Option<(BoardId, Id)> {
    match copy {
        Copy::TaskToTicket { ticket: at, task, shared, is_claim } => {
            let ticket = ticket_mut(ws, at)?;
            let mut is_changed = is_claim;
            if is_claim {
                ticket.task = Some(task);
            }
            is_changed |= set(&mut ticket.title, shared.title);
            is_changed |= set(&mut ticket.due_date, shared.due_date);
            is_changed |= set(&mut ticket.due_time, shared.due_time);
            is_changed |= set(&mut ticket.reminder, shared.reminder);
            is_changed |= set(&mut ticket.assignees, shared.assignees);
            let column = ticket.column;
            if let Some(is_done) = shared.is_done {
                is_changed |= move_for_done(ws, at, column, is_done);
            }
            is_changed.then_some((at.board, at.item))
        }
        Copy::TicketToTask { task: at, ticket, shared, is_claim } => {
            let task = todo_task_mut(ws, at)?;
            let mut is_changed = is_claim;
            if is_claim {
                task.ticket = Some(ticket);
            }
            if richtext::plain_text(&task.text) != shared.title {
                task.text = richtext::escape_plain(&shared.title);
                is_changed = true;
            }
            is_changed |= set(&mut task.due_date, shared.due_date);
            is_changed |= set(&mut task.due_time, shared.due_time);
            is_changed |= set(&mut task.reminder, shared.reminder);
            is_changed |= set(&mut task.assignees, shared.assignees);
            if let Some(is_done) = shared.is_done {
                is_changed |= set(&mut task.is_done, is_done);
            }
            is_changed.then_some((at.board, at.item))
        }
    }
}

/// Moves a kanban ticket to the last column when its task is done, or to the first when it isn't and the ticket is
/// in the last. Returns whether it moved.
fn move_for_done(ws: &mut Workspace, at: TicketAt, column: crate::ids::ColumnId, is_done: bool) -> bool {
    let Some(ItemKind::Kanban(kanban)) = ws.board(at.board).and_then(|b| b.doc.item(at.item)).map(|i| &i.kind) else {
        return false;
    };
    if is_done_column(kanban, column) == is_done {
        return false;
    }
    let Some(target) = column_for_done(kanban, is_done) else { return false };
    move_ticket(ws, at, target).is_ok()
}

/// Sets `field` to `value`. Returns whether it changed.
fn set<T: PartialEq>(field: &mut T, value: T) -> bool {
    if *field == value {
        return false;
    }
    *field = value;
    true
}
