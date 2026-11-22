//! To-do list (DR5.13): an optional title and tasks with text, done, indent (subtasks), due date,
//! time, reminder and assignees (DR8).

use super::{check_date, check_format, error, is_date_time, is_time, kind_command, kind_mut, move_to, wrong_kind};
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
}

impl TodoList {
    /// Gives every task an id and checks its fields.
    pub(super) fn prepare_new(&mut self) -> Result<(), CommandError> {
        for index in 0..self.tasks.len() {
            let task = &self.tasks[index];
            check_task(task.indent, &task.due_date, &task.due_time, &task.reminder)?;
            let is_duplicate = self.tasks[..index].iter().any(|other| other.id == task.id);
            if task.id.0 == 0 || is_duplicate {
                self.tasks[index].id = TaskId(next_part_id(self.tasks.iter().map(|t| t.id.0)));
            }
        }
        Ok(())
    }

    /// Every person assigned to a task, for reference checks.
    pub fn assignees(&self) -> impl Iterator<Item = PersonId> + '_ {
        self.tasks.iter().flat_map(|task| task.assignees.iter().copied())
    }

    fn index_of(&self, task: TaskId) -> Result<usize, CommandError> {
        match self.tasks.iter().position(|t| t.id == task) {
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
    if indent > MAX_INDENT {
        return error(format!("indent must be 0–{MAX_INDENT}"));
    }
    check_date("due_date", &Some(due_date.clone()))?;
    check_format("due_time", &Some(due_time.clone()), is_time, "HH:MM")?;
    check_format("reminder", &Some(reminder.clone()), is_date_time, "YYYY-MM-DDTHH:MM")
}

kind_command!(
    /// Edits a to-do list.
    TodoCommand {
        Update(TodoUpdate),
        TaskAdd(TodoTaskAdd),
        TaskUpdate(TodoTaskUpdate),
        TaskDelete(TodoTaskDelete),
        TaskMove(TodoTaskMove),
        ClearDone(TodoClearDone),
    }
);

/// Sets a to-do list's title (empty = no title).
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

/// Edits a task: text, done, indent (Tab, Shift+Tab), due date and time, reminder, assignees.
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
    /// `YYYY-MM-DDTHH:MM`. `null` removes it.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub reminder: Option<Option<String>>,
    /// Replaces the assignees (person ids from `board_read`'s `people`).
    #[serde(default)]
    pub assignees: Option<Vec<PersonId>>,
}

/// Deletes tasks from a to-do list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TodoTaskDelete {
    pub board: BoardId,
    pub item: Id,
    pub tasks: Vec<TaskId>,
}

/// Moves a task to another position in its list (dragging it).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TodoTaskMove {
    pub board: BoardId,
    pub item: Id,
    pub task: TaskId,
    /// New position (0 = first), counted after taking the task out.
    pub index: usize,
}

/// Deletes the done tasks of a to-do list (DR5.13.4).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TodoClearDone {
    pub board: BoardId,
    pub item: Id,
}

pub(crate) fn apply(doc: &mut Document, cmd: &TodoCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let list = match kind_mut(doc, item)? {
        ItemKind::Todo(list) => list,
        other => return Err(wrong_kind(item, "to-do list", other)),
    };
    match cmd {
        TodoCommand::Update(update) => list.title = update.title.clone(),
        TodoCommand::TaskAdd(add) => {
            check_task(add.indent, &None, &None, &None)?;
            let id = TaskId(next_part_id(list.tasks.iter().map(|t| t.id.0)));
            let task = Task { id, text: add.text.clone(), indent: add.indent, ..Default::default() };
            let index = add.index.unwrap_or(list.tasks.len()).min(list.tasks.len());
            list.tasks.insert(index, task);
            return Ok(Outcome { parts: vec![id.0], ..Default::default() });
        }
        TodoCommand::TaskUpdate(update) => {
            let index = list.index_of(update.task)?;
            check_task(update.indent.unwrap_or(0), &None, &None, &None)?;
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
            let index = list.index_of(task_move.task)?;
            move_to(&mut list.tasks, index, task_move.index);
        }
        TodoCommand::ClearDone(_) => list.tasks.retain(|task| !task.is_done),
    }
    Ok(Outcome::default())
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

    fn tasks(doc: &Document, item: Id) -> &[Task] {
        match &doc.item(item).unwrap().kind {
            ItemKind::Todo(list) => &list.tasks,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn new_tasks_get_distinct_ids() {
        let mut doc = Document::default();
        let item = list_with(&mut doc, vec![Task::default(), Task::default(), Task { id: TaskId(1), ..Default::default() }]);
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
        let add = |text: &str| TodoCommand::TaskAdd(TodoTaskAdd { board: 1, item, text: text.into(), ..Default::default() });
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
        apply(&mut doc, &TodoCommand::TaskMove(TodoTaskMove { board: 1, item, task: second, index: 0 })).unwrap();
        assert_eq!(tasks(&doc, item)[1].due_date.as_deref(), Some("2026-10-31"));
        apply(&mut doc, &TodoCommand::ClearDone(TodoClearDone { board: 1, item })).unwrap();
        assert_eq!(tasks(&doc, item).iter().map(|t| t.id).collect::<Vec<_>>(), [second]);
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
}
