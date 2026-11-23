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
                server.query(&request, |ws| to_json(tasks::task_list(ws, None, &args, &local_today())?))
            },
        },
    ]
}

/// Today's local date, for `task_list` without `today` when the app isn't running (the app uses the same clock).
fn local_today() -> String {
    let now_ms = i64::try_from(fc_core::author::unix_ms_now()).unwrap_or(i64::MAX);
    dates::date_from_unix_ms(now_ms + offset_seconds(now_ms / 1_000) * 1_000)
}

/// Seconds east of UTC of the local zone at `unix_seconds` (the app's `clock.rs` does the same).
#[cfg(unix)]
#[cfg_attr(
    target_pointer_width = "64",
    expect(clippy::useless_conversion, reason = "`tm_gmtoff` is a `c_long`: `i64` here, `i32` on 32-bit Unix")
)]
fn offset_seconds(unix_seconds: i64) -> i64 {
    // `time_t` is 64 bits on every platform we ship for; a 32-bit one would wrap after 2038.
    let time = unix_seconds as libc::time_t;
    // SAFETY: `localtime_r` only writes the `tm` we pass and is thread-safe; a zeroed `tm` is a valid value.
    let mut local = unsafe { std::mem::zeroed::<libc::tm>() };
    let result = unsafe { libc::localtime_r(&time, &mut local) };
    if result.is_null() {
        return 0;
    }
    i64::from(local.tm_gmtoff)
}

// ponytail: UTC elsewhere than Unix; pass `today` to be exact.
#[cfg(not(unix))]
fn offset_seconds(_unix_seconds: i64) -> i64 {
    0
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
