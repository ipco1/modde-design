//! Tools for tasks across to-do lists and kanbans (DR8, `Command::Task`): edit any task the same way, assign a new
//! person in one step, share a to-do task with a kanban, and the read behind My tasks and the calendar
//! (`task_list`).

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::kinds::todo::dates;
use fc_core::remote::Request;
use fc_core::tasks::{self, TaskAssignNew, TaskCommand, TaskLink, TaskListArgs, TaskUnlink, TaskUpdate};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("task_update", Task, TaskCommand::Update, TaskUpdate),
        kind_tool!("task_assign_new", Task, TaskCommand::AssignNew, TaskAssignNew),
        kind_tool!("task_link", Task, TaskCommand::Link, TaskLink),
        kind_tool!("task_unlink", Task, TaskCommand::Unlink, TaskUnlink),
        Tool {
            name: "task_list",
            desc: Desc::Schema("Lists to-do tasks and kanban tickets like My tasks."),
            schema: || schemars::schema_for!(TaskListArgs),
            run: |server, args| {
                let args = parse::<TaskListArgs>(args)?;
                let request = Request::TaskList { args: args.clone() };
                server.query(&request, |ws| to_json(tasks::task_list(ws, None, &args, &today_utc())?))
            },
        },
    ]
}

/// Today's date in UTC, for `task_list` without `today` when the app isn't running (the app uses its local date).
// ponytail: UTC, so near midnight the offline groups can be a day off the app's; pass `today` to be exact.
fn today_utc() -> String {
    let now_ms = i64::try_from(fc_core::author::unix_ms_now()).unwrap_or(i64::MAX);
    dates::date_from_unix_ms(now_ms)
}

/// MCP tool name of a task command.
pub(super) fn tool_name(cmd: &TaskCommand) -> &'static str {
    match cmd {
        TaskCommand::Update(_) => "task_update",
        TaskCommand::AssignNew(_) => "task_assign_new",
        TaskCommand::Link(_) => "task_link",
        TaskCommand::Unlink(_) => "task_unlink",
    }
}
