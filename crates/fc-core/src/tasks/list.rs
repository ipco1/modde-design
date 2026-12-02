//! The task list behind My tasks (DR8.4), the calendar (DR8.5) and the `task_list` tool: every to-do task and
//! ticket of the workspace with its dates, assignees and state, filtered, grouped by date and sorted.
//!
//! A to-do task shared with a ticket (DR8.6) is listed once, as the to-do task with the ticket's column as its
//! state.

use super::{TaskRef, TicketAt, TodoTaskAt, is_done_column};
use crate::ids::{PersonId, TicketId};
use crate::kinds::Ticket;
use crate::kinds::todo::dates::days_from_date;
use crate::model::{Document, ItemKind};
use crate::remote::WeekStart;
use crate::richtext;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// One task as the lists show it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TaskEntry {
    pub task: TaskRef,
    pub project: BoardId,
    pub project_name: String,
    /// The board the to-do list, kanban or ticket card is on.
    pub board_name: String,
    /// Plain text: a to-do task's text, or a ticket's title.
    pub title: String,
    /// A ticked to-do task, or a ticket in the last column of its kanban.
    pub is_done: bool,
    /// `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    /// `HH:MM`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_time: Option<String>,
    /// `YYYY-MM-DDTHH:MM`, local time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminder: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<PersonId>,
    /// The kanban column of a ticket, or of the ticket a to-do task is shared with (DR8.6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
}

/// When a task is due, as My tasks groups them (DR8.4). Listed in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DateGroup {
    /// Before today and not done.
    Overdue,
    Today,
    /// After today, up to the last day of this week (Sunday when weeks start on Monday).
    ThisWeek,
    /// After this week.
    Later,
    NoDate,
    /// Before today and done (only listed with `include_done`).
    Earlier,
}

impl DateGroup {
    pub const ALL: [DateGroup; 6] = [
        DateGroup::Overdue,
        DateGroup::Today,
        DateGroup::ThisWeek,
        DateGroup::Later,
        DateGroup::NoDate,
        DateGroup::Earlier,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DateGroup::Overdue => "Overdue",
            DateGroup::Today => "Today",
            DateGroup::ThisWeek => "This week",
            DateGroup::Later => "Later",
            DateGroup::NoDate => "No date",
            DateGroup::Earlier => "Earlier",
        }
    }
}

/// Lists tasks like My tasks: by default the open tasks assigned to the local user ("Me") in every project, grouped
/// by due date (overdue, today, this week, later, no date) and sorted by date and time. `everyone` lists every task,
/// assigned or not; `from` and `to` keep the tasks due in a range, as the calendar shows a month or a week. Each
/// task names its to-do list or kanban (`task`), which `task_update` edits and `selection_set` selects.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TaskListArgs {
    /// Whose tasks. Default: the local user ("Me").
    #[serde(default)]
    pub person: Option<PersonId>,
    /// Every task, assigned or not (My tasks' "All tasks" filter). `person` is then ignored.
    #[serde(default)]
    pub everyone: bool,
    /// Also the tasks marked done.
    #[serde(default)]
    pub include_done: bool,
    /// Only this project's tasks.
    #[serde(default)]
    pub project: Option<BoardId>,
    /// Only tasks due on or after this date (`YYYY-MM-DD`).
    #[serde(default)]
    pub from: Option<String>,
    /// Only tasks due on or before this date (`YYYY-MM-DD`).
    #[serde(default)]
    pub to: Option<String>,
    /// The day the date groups count from (`YYYY-MM-DD`). Default: today on the machine that answers.
    #[serde(default)]
    pub today: Option<String>,
    /// The first day of the week, where the "This week" group ends: Settings › Language and region › First day of
    /// the week. Default: the app's setting when the app is running, Monday otherwise.
    #[serde(default)]
    pub week_start: Option<WeekStart>,
}

/// One listed task and its date group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ListedTask {
    #[serde(flatten)]
    pub entry: TaskEntry,
    pub group: DateGroup,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TaskList {
    /// The day the groups were counted from.
    pub today: String,
    pub tasks: Vec<ListedTask>,
}

/// The tasks `args` asks for, grouped against `today` (`YYYY-MM-DD`; `args.today` wins when set) in weeks that start
/// on `args.week_start` (Monday when unset). `open` is the board the app has open, whose document isn't in the
/// workspace meanwhile.
pub fn task_list(
    ws: &Workspace,
    open: Option<(BoardId, &Document)>,
    args: &TaskListArgs,
    today: &str,
) -> Result<TaskList, String> {
    let today = args.today.as_deref().unwrap_or(today);
    for (field, value) in [("today", Some(today)), ("from", args.from.as_deref()), ("to", args.to.as_deref())] {
        if let Some(date) = value
            && days_from_date(date).is_none()
        {
            return Err(format!("`{field}` must be YYYY-MM-DD, got `{date}`"));
        }
    }
    let person = args.person.unwrap_or(PersonId::LOCAL);
    let week_start = args.week_start.unwrap_or_default();
    let is_listed = |entry: &TaskEntry| {
        let is_in_range = match entry.due_date.as_deref() {
            Some(due) => {
                let is_after_from = args.from.as_deref().is_none_or(|from| due >= from);
                is_after_from && args.to.as_deref().is_none_or(|to| due <= to)
            }
            None => args.from.is_none() && args.to.is_none(),
        };
        (args.everyone || entry.assignees.contains(&person))
            && (args.include_done || !entry.is_done)
            && args.project.is_none_or(|project| entry.project == project)
            && is_in_range
    };
    let mut tasks: Vec<ListedTask> = entries(ws, open)
        .into_iter()
        .filter(is_listed)
        .map(|entry| {
            let group = date_group(entry.due_date.as_deref(), entry.is_done, today, week_start);
            ListedTask { entry, group }
        })
        .collect();
    sort(ws, &mut tasks);
    Ok(TaskList { today: today.to_owned(), tasks })
}

/// By group, then due date, then due time (tasks without a time after the timed ones of their day), then the
/// sidebar's project order. The sort is stable, so ties keep the board order.
fn sort(ws: &Workspace, tasks: &mut [ListedTask]) {
    let project_position: HashMap<BoardId, usize> =
        ws.projects.iter().enumerate().map(|(position, project)| (*project, position)).collect();
    tasks.sort_by(|a, b| {
        let key = |task: &ListedTask| {
            let entry = &task.entry;
            let position = project_position.get(&entry.project).copied().unwrap_or(usize::MAX);
            (task.group, entry.due_date.clone(), entry.due_time.is_none(), entry.due_time.clone(), position)
        };
        key(a).cmp(&key(b))
    });
}

/// Which group a task due on `due_date` falls in, seen from `today`, in weeks that start on `week_start` (the
/// caller's: fc-core reads no preferences).
pub fn date_group(due_date: Option<&str>, is_done: bool, today: &str, week_start: WeekStart) -> DateGroup {
    let (Some(due), Some(now)) = (due_date.and_then(days_from_date), days_from_date(today)) else {
        return DateGroup::NoDate;
    };
    let days_into_week = (i64::from(weekday_of_days(now)) - i64::from(week_start.days_from_monday())).rem_euclid(7);
    let end_of_week = now + 6 - days_into_week;
    if due < now {
        return if is_done { DateGroup::Earlier } else { DateGroup::Overdue };
    }
    if due == now {
        return DateGroup::Today;
    }
    if due <= end_of_week { DateGroup::ThisWeek } else { DateGroup::Later }
}

/// Day of the week of `date`, 0 = Monday ... 6 = Sunday.
pub fn weekday(date: &str) -> Option<u8> {
    days_from_date(date).map(weekday_of_days)
}

fn weekday_of_days(days: i64) -> u8 {
    // 1970-01-01 was a Thursday (3 when Monday is 0).
    u8::try_from((days + 3).rem_euclid(7)).expect("a remainder of 7 fits a u8")
}

/// Every task in the workspace, in board order. `open` is the board the app has open (see [`task_list`]).
pub fn entries(ws: &Workspace, open: Option<(BoardId, &Document)>) -> Vec<TaskEntry> {
    let mut found = Found::default();
    for (board_id, board) in &ws.boards {
        let doc = match open {
            Some((open_board, open_doc)) if open_board == *board_id => open_doc,
            _ => &board.doc,
        };
        let project = ws.project_of(*board_id);
        let place = Place {
            board: *board_id,
            project,
            project_name: ws.board(project).map(|found| found.name.clone()).unwrap_or_default(),
            board_name: board.name.clone(),
        };
        collect_board(doc, &place, &mut found);
    }
    found.resolve_links()
}

/// The board a task was found on, copied into its entry.
struct Place {
    board: BoardId,
    project: BoardId,
    project_name: String,
    board_name: String,
}

/// Entries gathered over the boards, before shared tasks are joined (DR8.6).
#[derive(Default)]
struct Found {
    entries: Vec<TaskEntry>,
    /// For each entry: the ticket a to-do task is shared with.
    shared_with: Vec<Option<TicketAt>>,
    /// Every ticket: its column name and the to-do task it says it is shared with.
    tickets: HashMap<TicketAt, (Option<String>, bool, Option<TodoTaskAt>)>,
}

impl Found {
    /// Gives a shared to-do task its ticket's state, and drops the ticket's own entry, when both name each other.
    fn resolve_links(self) -> Vec<TaskEntry> {
        let Found { mut entries, shared_with, tickets } = self;
        let mut represented: HashSet<TicketAt> = HashSet::new();
        for (entry, ticket) in entries.iter_mut().zip(&shared_with) {
            let (TaskRef::Todo(task), Some(ticket)) = (entry.task, ticket) else { continue };
            let Some((state, _, back)) = tickets.get(ticket) else { continue };
            if *back == Some(task) {
                entry.state = state.clone();
                represented.insert(*ticket);
            }
        }
        entries.retain(|entry| !matches!(entry.task, TaskRef::Ticket(at) if represented.contains(&at)));
        entries
    }

    fn push(&mut self, entry: TaskEntry, shared_with: Option<TicketAt>) {
        self.entries.push(entry);
        self.shared_with.push(shared_with);
    }

    fn push_ticket(&mut self, place: &Place, at: TicketAt, ticket: &Ticket, state: Option<String>, is_done: bool) {
        self.tickets.insert(at, (state.clone(), is_done, ticket.task));
        let entry = TaskEntry {
            task: TaskRef::Ticket(at),
            project: place.project,
            project_name: place.project_name.clone(),
            board_name: place.board_name.clone(),
            title: ticket.title.clone(),
            is_done,
            due_date: ticket.due_date.clone(),
            due_time: ticket.due_time.clone(),
            reminder: ticket.reminder.clone(),
            assignees: ticket.assignees.clone(),
            state,
        };
        self.push(entry, None);
    }
}

fn collect_board(doc: &Document, place: &Place, found: &mut Found) {
    for item in &doc.items {
        match &item.kind {
            ItemKind::Todo(list) => {
                for task in &list.tasks {
                    let title = richtext::plain_text(&task.text);
                    // The empty row a user is about to type in isn't a task yet.
                    if title.trim().is_empty() {
                        continue;
                    }
                    let at = TodoTaskAt { board: place.board, item: item.id, task: task.id };
                    let entry = TaskEntry {
                        task: TaskRef::Todo(at),
                        project: place.project,
                        project_name: place.project_name.clone(),
                        board_name: place.board_name.clone(),
                        title,
                        is_done: task.is_done,
                        due_date: task.due_date.clone(),
                        due_time: task.due_time.clone(),
                        reminder: task.reminder.clone(),
                        assignees: task.assignees.clone(),
                        state: None,
                    };
                    found.push(entry, task.ticket);
                }
            }
            ItemKind::Kanban(kanban) => {
                for ticket in &kanban.tickets {
                    let at = TicketAt { board: place.board, item: item.id, ticket: ticket.id };
                    let column = kanban.columns.iter().find(|column| column.id == ticket.column);
                    let state = column.map(|column| column.name.clone());
                    found.push_ticket(place, at, ticket, state, is_done_column(kanban, ticket.column));
                }
            }
            ItemKind::Ticket(ticket) => {
                let at = TicketAt { board: place.board, item: item.id, ticket: TicketId::default() };
                found.push_ticket(place, at, ticket, None, false);
            }
            _ => {}
        }
    }
}
