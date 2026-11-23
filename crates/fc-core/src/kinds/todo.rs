//! To-do list (DR5.13): an optional title and tasks with text, done, indent (subtasks), due date,
//! time, reminder and assignees (DR8).
//!
//! The list is flat: a task's subtasks are the tasks right under it with a deeper indent, as in an outline. Moving
//! a task (in its list or to another list) takes its subtasks along.

pub mod dates;
mod title;

pub use title::SUGGEST_TITLE_AFTER;

use super::{check_date, check_format, error, is_date_time, is_time, kind_command, kind_mut, wrong_kind};
use crate::command::{CommandError, Outcome};
use crate::ids::{PersonId, TaskId, next_part_id};
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Deepest subtask level (0 = top level).
// ponytail: 4 levels is the lead's guess at what fits a card; the spec gives no limit.
pub const MAX_INDENT: u8 = 4;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TodoList {
    /// Optional (DR5.13.3).
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub tasks: Vec<Task>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Task {
    /// Given by the list; leave out (or 0) when creating.
    #[serde(default)]
    pub id: TaskId,
    /// Rich text as Markdown.
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub is_done: bool,
    /// Subtask level, 0 to 4 (DR5.13.2).
    #[serde(default)]
    pub indent: u8,
    /// `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    /// `HH:MM`, with a due date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_time: Option<String>,
    /// `YYYY-MM-DDTHH:MM`, local time (DR8.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminder: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<PersonId>,
    /// The kanban ticket this task is shared with (DR8.6, `task_link`): the task takes the ticket's column as its
    /// state, and edits on either side copy to the other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket: Option<crate::tasks::TicketAt>,
}

/// How many of a task's subtasks are done (DR5.13.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

impl TodoList {
    /// Gives every task an id and checks its fields.
    pub(super) fn prepare_new(&mut self) -> Result<(), CommandError> {
        for index in 0..self.tasks.len() {
            let task = &self.tasks[index];
            check_task(task.indent, &task.due_date, &task.due_time, &task.reminder)?;
            let is_duplicate = self.tasks[..index].iter().any(|other| other.id == task.id);
            if task.id.0 == 0 || is_duplicate {
                self.tasks[index].id = self.next_task_id();
            }
        }
        Ok(())
    }

    /// Every person assigned to a task, for reference checks.
    pub fn assignees(&self) -> impl Iterator<Item = PersonId> + '_ {
        self.tasks.iter().flat_map(|task| task.assignees.iter().copied())
    }

    /// The id the next added task gets (`todo_task_add` returns it too). The app reads it to keep editing the task
    /// it is adding.
    pub fn next_task_id(&self) -> TaskId {
        TaskId(next_part_id(self.tasks.iter().map(|task| task.id.0)))
    }

    /// Position of `task` in the list.
    pub fn position(&self, task: TaskId) -> Option<usize> {
        self.tasks.iter().position(|other| other.id == task)
    }

    /// The index right after the task at `index` and its subtasks.
    pub fn subtree_end(&self, index: usize) -> usize {
        let Some(root) = self.tasks.get(index) else { return self.tasks.len() };
        let after = &self.tasks[index + 1..];
        let subtasks = after.iter().take_while(|task| task.indent > root.indent).count();
        index + 1 + subtasks
    }

    /// Done subtasks of the task at `index` (at any depth), or `None` when it has none.
    pub fn progress(&self, index: usize) -> Option<Progress> {
        let subtasks = self.tasks.get(index + 1..self.subtree_end(index))?;
        if subtasks.is_empty() {
            return None;
        }
        let done = subtasks.iter().filter(|task| task.is_done).count();
        Some(Progress { done, total: subtasks.len() })
    }

    /// The deepest level the task at `index` can take with Tab: one under the task above it, at most
    /// [`MAX_INDENT`]. The first task stays at the top level.
    pub fn deepest_indent_at(&self, index: usize) -> u8 {
        match index.checked_sub(1).and_then(|above| self.tasks.get(above)) {
            Some(above) => (above.indent + 1).min(MAX_INDENT),
            None => 0,
        }
    }

    /// Tasks marked done (DR5.13.4: "delete completed" shows when there are some).
    pub fn done_count(&self) -> usize {
        self.tasks.iter().filter(|task| task.is_done).count()
    }

    fn index_of(&self, task: TaskId) -> Result<usize, CommandError> {
        match self.position(task) {
            Some(index) => Ok(index),
            None => error(format!("task {task} does not exist in this list")),
        }
    }
}

fn check_task(
    indent: u8,
    due_date: &Option<String>,
    due_time: &Option<String>,
    reminder: &Option<String>,
) -> Result<(), CommandError> {
    check_indent(indent)?;
    check_date("due_date", &Some(due_date.clone()))?;
    check_format("due_time", &Some(due_time.clone()), is_time, "HH:MM")?;
    check_format("reminder", &Some(reminder.clone()), is_date_time, "YYYY-MM-DDTHH:MM")
}

fn check_indent(indent: u8) -> Result<(), CommandError> {
    if indent > MAX_INDENT {
        return error(format!("indent must be 0–{MAX_INDENT}"));
    }
    Ok(())
}

kind_command!(
    /// Edits a to-do list.
    TodoCommand {
        Update(TodoUpdate),
        TaskAdd(TodoTaskAdd),
        TaskUpdate(TodoTaskUpdate),
        TaskDelete(TodoTaskDelete),
        TaskMove(TodoTaskMove),
        TaskTransfer(TodoTaskTransfer),
        ClearDone(TodoClearDone),
    }
);

impl TodoCommand {
    /// The lists the command changes: the edited one, and the target of a transfer.
    pub fn edited_items(&self) -> Vec<Id> {
        match self {
            TodoCommand::TaskTransfer(transfer) => vec![transfer.item, transfer.to],
            other => vec![other.item()],
        }
    }
}

/// Sets a to-do list's title (empty = no title). `todo_suggest_title` gives the title the app suggests.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TodoUpdate {
    pub board: BoardId,
    pub item: Id,
    pub title: String,
}

/// Adds a task to a to-do list (Enter after a task). Returns the task id in `parts`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TodoTaskAdd {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub text: String,
    /// Position in the list (0 = first). Default: end.
    #[serde(default)]
    pub index: Option<usize>,
    /// Subtask level, 0–4.
    #[serde(default)]
    pub indent: u8,
}

/// Edits a task: text, done (its checkbox), indent (Tab, Shift+Tab), due date and time, reminder, assignees (the
/// task's right-click menu).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TodoTaskUpdate {
    pub board: BoardId,
    pub item: Id,
    pub task: TaskId,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub is_done: Option<bool>,
    #[serde(default)]
    pub indent: Option<u8>,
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
}

/// Deletes tasks from a to-do list. Their subtasks stay.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TodoTaskDelete {
    pub board: BoardId,
    pub item: Id,
    pub tasks: Vec<TaskId>,
}

/// Moves a task and its subtasks (the tasks under it with a deeper indent) to another position in its list, like
/// dragging it by its handle.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TodoTaskMove {
    pub board: BoardId,
    pub item: Id,
    pub task: TaskId,
    /// New position (0 = first), counted after taking the task and its subtasks out.
    pub index: usize,
    /// The moved task's new level, 0–4; its subtasks keep their depth under it. Default: unchanged.
    #[serde(default)]
    pub indent: Option<u8>,
}

/// Moves a task and its subtasks into another to-do list on the same board, like dragging it onto that list. The
/// moved tasks get new ids there, returned in `parts` (the task first, then its subtasks).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TodoTaskTransfer {
    pub board: BoardId,
    /// The list the task is in now.
    pub item: Id,
    pub task: TaskId,
    /// The to-do list it goes to.
    pub to: Id,
    /// Position in that list (0 = first). Default: end.
    #[serde(default)]
    pub index: Option<usize>,
    /// The moved task's level there, 0–4; its subtasks keep their depth under it. Default: unchanged.
    #[serde(default)]
    pub indent: Option<u8>,
}

/// Deletes the done tasks of a to-do list (DR5.13.4: the bin in the list's title row).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TodoClearDone {
    pub board: BoardId,
    pub item: Id,
}

pub(crate) fn apply(doc: &mut Document, cmd: &TodoCommand) -> Result<Outcome, CommandError> {
    if let TodoCommand::TaskTransfer(transfer) = cmd {
        return transfer_task(doc, transfer);
    }
    let list = list_mut(doc, cmd.item())?;
    match cmd {
        TodoCommand::Update(update) => list.title = update.title.clone(),
        TodoCommand::TaskAdd(add) => {
            check_indent(add.indent)?;
            let id = list.next_task_id();
            let task = Task { id, text: add.text.clone(), indent: add.indent, ..Default::default() };
            let index = add.index.unwrap_or(list.tasks.len()).min(list.tasks.len());
            list.tasks.insert(index, task);
            return Ok(Outcome { parts: vec![id.0], ..Default::default() });
        }
        TodoCommand::TaskUpdate(update) => {
            let index = list.index_of(update.task)?;
            check_indent(update.indent.unwrap_or(0))?;
            check_date("due_date", &update.due_date)?;
            check_format("due_time", &update.due_time, is_time, "HH:MM")?;
            check_format("reminder", &update.reminder, is_date_time, "YYYY-MM-DDTHH:MM")?;
            let task = &mut list.tasks[index];
            patch::set(&mut task.text, &update.text);
            patch::set(&mut task.is_done, &update.is_done);
            patch::set(&mut task.indent, &update.indent);
            patch::set(&mut task.due_date, &update.due_date);
            patch::set(&mut task.due_time, &update.due_time);
            patch::set(&mut task.reminder, &update.reminder);
            patch::set(&mut task.assignees, &update.assignees);
        }
        TodoCommand::TaskDelete(delete) => {
            for task in &delete.tasks {
                list.index_of(*task)?;
            }
            list.tasks.retain(|task| !delete.tasks.contains(&task.id));
        }
        TodoCommand::TaskMove(task_move) => {
            check_indent(task_move.indent.unwrap_or(0))?;
            let index = list.index_of(task_move.task)?;
            let moved = take_subtree(list, index);
            put_subtree(&mut list.tasks, moved, task_move.index, task_move.indent);
        }
        TodoCommand::ClearDone(_) => list.tasks.retain(|task| !task.is_done),
        TodoCommand::TaskTransfer(_) => unreachable!("transfers are applied above"),
    }
    Ok(Outcome::default())
}

fn list_mut(doc: &mut Document, item: Id) -> Result<&mut TodoList, CommandError> {
    match kind_mut(doc, item)? {
        ItemKind::Todo(list) => Ok(list),
        other => Err(wrong_kind(item, "to-do list", other)),
    }
}

/// Moves a task and its subtasks to another list, with fresh ids there. Every check runs before anything moves.
fn transfer_task(doc: &mut Document, transfer: &TodoTaskTransfer) -> Result<Outcome, CommandError> {
    if transfer.to == transfer.item {
        return error("the task is already in that list; use `todo_task_move` to reorder it");
    }
    check_indent(transfer.indent.unwrap_or(0))?;
    list_mut(doc, transfer.to)?;
    let source = list_mut(doc, transfer.item)?;
    let index = source.index_of(transfer.task)?;
    let mut moved = take_subtree(source, index);
    let target = list_mut(doc, transfer.to)?;
    let mut new_ids = Vec::with_capacity(moved.len());
    for task in &mut moved {
        let taken = target.tasks.iter().map(|other| other.id.0).chain(new_ids.iter().copied());
        task.id = TaskId(next_part_id(taken));
        new_ids.push(task.id.0);
    }
    let index = transfer.index.unwrap_or(target.tasks.len());
    put_subtree(&mut target.tasks, moved, index, transfer.indent);
    Ok(Outcome { parts: new_ids, ..Default::default() })
}

/// Takes the task at `index` and its subtasks out of the list.
fn take_subtree(list: &mut TodoList, index: usize) -> Vec<Task> {
    let end = list.subtree_end(index);
    list.tasks.drain(index..end).collect()
}

/// Inserts `moved` (a task, then its subtasks) at `index` (clamped to the end). With `indent`, the task takes that
/// level and its subtasks shift with it, staying within 0–`MAX_INDENT`.
fn put_subtree(tasks: &mut Vec<Task>, mut moved: Vec<Task>, index: usize, indent: Option<u8>) {
    if let (Some(indent), Some(root)) = (indent, moved.first()) {
        let shift = i16::from(indent) - i16::from(root.indent);
        for task in &mut moved {
            let shifted = (i16::from(task.indent) + shift).clamp(0, i16::from(MAX_INDENT));
            task.indent = u8::try_from(shifted).unwrap_or(MAX_INDENT);
        }
    }
    let index = index.min(tasks.len());
    tasks.splice(index..index, moved);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{V2, v2};

    fn list_with(doc: &mut Document, tasks: Vec<Task>) -> Id {
        let mut list = TodoList { title: String::new(), tasks };
        list.prepare_new().unwrap();
        doc.add_item(ItemKind::Todo(list), V2::ZERO, v2(240.0, 120.0))
    }

    fn list_of(doc: &Document, item: Id) -> &TodoList {
        match &doc.item(item).unwrap().kind {
            ItemKind::Todo(list) => list,
            other => panic!("{other:?}"),
        }
    }

    fn tasks(doc: &Document, item: Id) -> &[Task] {
        &list_of(doc, item).tasks
    }

    /// Tasks given as (text, indent).
    fn outline(entries: &[(&str, u8)]) -> Vec<Task> {
        let task = |(text, indent): &(&str, u8)| Task { text: (*text).into(), indent: *indent, ..Default::default() };
        entries.iter().map(task).collect()
    }

    /// The list as (text, indent), to compare with `outline`'s input.
    fn shape(doc: &Document, item: Id) -> Vec<(String, u8)> {
        tasks(doc, item).iter().map(|task| (task.text.clone(), task.indent)).collect()
    }

    fn texts(entries: &[(&str, u8)]) -> Vec<(String, u8)> {
        entries.iter().map(|(text, indent)| ((*text).to_owned(), *indent)).collect()
    }

    #[test]
    fn new_tasks_get_distinct_ids() {
        let mut doc = Document::default();
        let given = Task { id: TaskId(1), ..Default::default() };
        let item = list_with(&mut doc, vec![Task::default(), Task::default(), given]);
        let mut ids: Vec<u64> = tasks(&doc, item).iter().map(|t| t.id.0).collect();
        assert_eq!(ids[2], 1, "a given id is kept");
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 3);
        assert!(!ids.contains(&0));
    }

    #[test]
    fn add_update_move_and_clear_done() {
        let mut doc = Document::default();
        let item = list_with(&mut doc, Vec::new());
        let add = |text: &str| {
            TodoCommand::TaskAdd(TodoTaskAdd { board: 1, item, text: text.into(), ..Default::default() })
        };
        let first = TaskId(apply(&mut doc, &add("Buy candles")).unwrap().parts[0]);
        let second = TaskId(apply(&mut doc, &add("Carve pumpkin")).unwrap().parts[0]);
        let done = TodoTaskUpdate {
            board: 1,
            item,
            task: first,
            is_done: Some(true),
            due_date: Some(Some("2026-10-31".into())),
            ..Default::default()
        };
        apply(&mut doc, &TodoCommand::TaskUpdate(done)).unwrap();
        let task_move = TodoTaskMove { board: 1, item, task: second, index: 0, indent: None };
        apply(&mut doc, &TodoCommand::TaskMove(task_move)).unwrap();
        assert_eq!(tasks(&doc, item)[1].due_date.as_deref(), Some("2026-10-31"));
        apply(&mut doc, &TodoCommand::ClearDone(TodoClearDone { board: 1, item })).unwrap();
        assert_eq!(tasks(&doc, item).iter().map(|t| t.id).collect::<Vec<_>>(), [second]);
    }

    #[test]
    fn the_next_task_id_is_the_one_task_add_returns() {
        let mut doc = Document::default();
        let item = list_with(&mut doc, outline(&[("Fog", 0), ("Bats", 0)]));
        let predicted = list_of(&doc, item).next_task_id();
        let add = TodoTaskAdd { board: 1, item, index: Some(1), ..Default::default() };
        let outcome = apply(&mut doc, &TodoCommand::TaskAdd(add)).unwrap();
        assert_eq!(outcome.parts, [predicted.0]);
        assert_eq!(tasks(&doc, item)[1].id, predicted);
    }

    #[test]
    fn bad_dates_and_indents_are_refused() {
        let mut doc = Document::default();
        let item = list_with(&mut doc, vec![Task::default()]);
        let mut update = |change: TodoTaskUpdate| apply(&mut doc, &TodoCommand::TaskUpdate(change));
        let base = TodoTaskUpdate { board: 1, item, task: TaskId(1), ..Default::default() };
        assert!(update(TodoTaskUpdate { due_date: Some(Some("31/10".into())), ..base.clone() }).is_err());
        assert!(update(TodoTaskUpdate { indent: Some(9), ..base.clone() }).is_err());
        assert!(update(TodoTaskUpdate { task: TaskId(7), ..base }).is_err());
    }

    #[test]
    fn a_parent_counts_its_done_subtasks_at_any_depth() {
        let tasks = outline(&[("Party", 0), ("Food", 1), ("Cake", 2), ("Music", 1), ("Tidy up", 0)]);
        let mut list = TodoList { title: String::new(), tasks };
        list.tasks[2].is_done = true;
        assert_eq!(list.subtree_end(0), 4);
        assert_eq!(list.progress(0), Some(Progress { done: 1, total: 3 }));
        assert_eq!(list.progress(1), Some(Progress { done: 1, total: 1 }));
        assert_eq!(list.progress(3), None, "no subtasks");
        assert_eq!(list.progress(9), None, "no such task");
    }

    #[test]
    fn tab_goes_at_most_one_level_under_the_task_above() {
        let tasks = outline(&[("A", 0), ("B", 1), ("C", 0), ("D", 4), ("E", 0)]);
        let list = TodoList { title: String::new(), tasks };
        assert_eq!(list.deepest_indent_at(0), 0);
        assert_eq!(list.deepest_indent_at(1), 1);
        assert_eq!(list.deepest_indent_at(2), 2);
        assert_eq!(list.deepest_indent_at(4), MAX_INDENT);
    }

    #[test]
    fn moving_a_task_takes_its_subtasks_and_can_change_its_level() {
        let mut doc = Document::default();
        let item = list_with(&mut doc, outline(&[("Party", 0), ("Food", 1), ("Cake", 2), ("Music", 0)]));
        let party = tasks(&doc, item)[0].id;
        let task_move = TodoTaskMove { board: 1, item, task: party, index: 1, indent: Some(1) };
        apply(&mut doc, &TodoCommand::TaskMove(task_move)).unwrap();
        assert_eq!(shape(&doc, item), texts(&[("Music", 0), ("Party", 1), ("Food", 2), ("Cake", 3)]));
        let task_move = TodoTaskMove { board: 1, item, task: party, index: 0, indent: Some(4) };
        apply(&mut doc, &TodoCommand::TaskMove(task_move)).unwrap();
        assert_eq!(shape(&doc, item), texts(&[("Party", 4), ("Food", 4), ("Cake", 4), ("Music", 0)]), "clamped");
    }

    #[test]
    fn a_task_moves_to_another_list_with_its_subtasks_and_fresh_ids() {
        let mut doc = Document::default();
        let from = list_with(&mut doc, outline(&[("Party", 0), ("Food", 1), ("Music", 0)]));
        let to = list_with(&mut doc, outline(&[("Rent hall", 0), ("Invite", 0)]));
        let party = tasks(&doc, from)[0].id;
        let transfer = TodoTaskTransfer { board: 1, item: from, task: party, to, index: Some(1), indent: None };
        let outcome = apply(&mut doc, &TodoCommand::TaskTransfer(transfer.clone())).unwrap();
        assert_eq!(shape(&doc, from), texts(&[("Music", 0)]));
        assert_eq!(shape(&doc, to), texts(&[("Rent hall", 0), ("Party", 0), ("Food", 1), ("Invite", 0)]));
        assert_eq!(outcome.parts, [3, 4], "ids after the target's own");
        let ids: Vec<u64> = tasks(&doc, to).iter().map(|task| task.id.0).collect();
        assert_eq!(ids, [1, 3, 4, 2]);
        assert_eq!(TodoCommand::TaskTransfer(transfer).edited_items(), [from, to]);
    }

    #[test]
    fn a_transfer_to_the_same_list_or_a_non_list_changes_nothing() {
        let mut doc = Document::default();
        let from = list_with(&mut doc, outline(&[("Party", 0)]));
        let note = doc.add_item(ItemKind::Note { text: String::new() }, V2::ZERO, v2(220.0, 120.0));
        let party = tasks(&doc, from)[0].id;
        let to_self = TodoTaskTransfer { board: 1, item: from, task: party, to: from, index: None, indent: None };
        assert!(apply(&mut doc, &TodoCommand::TaskTransfer(to_self)).is_err());
        let to_note = TodoTaskTransfer { board: 1, item: from, task: party, to: note, index: None, indent: None };
        assert!(apply(&mut doc, &TodoCommand::TaskTransfer(to_note)).unwrap_err().0.contains("not a to-do list"));
        assert_eq!(shape(&doc, from), texts(&[("Party", 0)]));
    }
}
