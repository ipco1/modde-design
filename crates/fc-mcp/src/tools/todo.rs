//! Tools for to-do lists (DR5.13).

use super::{Tool, kind_tool};
use fc_core::kinds::todo::{TodoClearDone, TodoTaskAdd, TodoTaskDelete, TodoTaskMove, TodoTaskUpdate, TodoUpdate};
use fc_core::kinds::TodoCommand;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("todo_update", Todo, TodoCommand::Update, TodoUpdate),
        kind_tool!("todo_task_add", Todo, TodoCommand::TaskAdd, TodoTaskAdd),
        kind_tool!("todo_task_update", Todo, TodoCommand::TaskUpdate, TodoTaskUpdate),
        kind_tool!("todo_task_delete", Todo, TodoCommand::TaskDelete, TodoTaskDelete),
        kind_tool!("todo_task_move", Todo, TodoCommand::TaskMove, TodoTaskMove),
        kind_tool!("todo_clear_done", Todo, TodoCommand::ClearDone, TodoClearDone),
    ]
}

/// MCP tool name of a todo command.
pub(super) fn tool_name(cmd: &TodoCommand) -> &'static str {
    match cmd {
        TodoCommand::Update(_) => "todo_update",
        TodoCommand::TaskAdd(_) => "todo_task_add",
        TodoCommand::TaskUpdate(_) => "todo_task_update",
        TodoCommand::TaskDelete(_) => "todo_task_delete",
        TodoCommand::TaskMove(_) => "todo_task_move",
        TodoCommand::ClearDone(_) => "todo_clear_done",
    }
}
