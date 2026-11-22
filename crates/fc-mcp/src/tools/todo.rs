//! Tools for to-do lists (DR5.13).

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::kinds::TodoCommand;
use fc_core::kinds::todo::{
    TodoClearDone, TodoTaskAdd, TodoTaskDelete, TodoTaskMove, TodoTaskTransfer, TodoTaskUpdate, TodoUpdate,
};
use fc_core::{BoardId, Id, ItemKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Reads the title the app suggests for a to-do list without one: the word most of its tasks share, shown muted
/// in the list's title row (while the list is hovered or selected) once it has 3 tasks. `title` is absent when there is no suggestion. Set it with
/// `todo_update`, as the user does by pressing Enter in the empty title.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TodoSuggestTitleArgs {
    pub board: BoardId,
    pub item: Id,
}

#[derive(Serialize)]
struct SuggestedTitle {
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("todo_update", Todo, TodoCommand::Update, TodoUpdate),
        kind_tool!("todo_task_add", Todo, TodoCommand::TaskAdd, TodoTaskAdd),
        kind_tool!("todo_task_update", Todo, TodoCommand::TaskUpdate, TodoTaskUpdate),
        kind_tool!("todo_task_delete", Todo, TodoCommand::TaskDelete, TodoTaskDelete),
        kind_tool!("todo_task_move", Todo, TodoCommand::TaskMove, TodoTaskMove),
        kind_tool!("todo_task_transfer", Todo, TodoCommand::TaskTransfer, TodoTaskTransfer),
        kind_tool!("todo_clear_done", Todo, TodoCommand::ClearDone, TodoClearDone),
        Tool {
            name: "todo_suggest_title",
            desc: Desc::Schema("Reads the title the app suggests for a to-do list."),
            schema: || schemars::schema_for!(TodoSuggestTitleArgs),
            run: |server, args| {
                let args = parse::<TodoSuggestTitleArgs>(args)?;
                let (doc, _) = server.board_doc(args.board)?;
                let missing = || format!("item {} does not exist on this board", args.item);
                let item = doc.item(args.item).ok_or_else(missing)?;
                match &item.kind {
                    ItemKind::Todo(list) => to_json(SuggestedTitle { title: list.suggested_title() }),
                    other => Err(format!("item {} is a {}, not a to-do list", args.item, other.label())),
                }
            },
        },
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
        TodoCommand::TaskTransfer(_) => "todo_task_transfer",
        TodoCommand::ClearDone(_) => "todo_clear_done",
    }
}
