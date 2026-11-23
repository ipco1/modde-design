//! Tools for the trash (`Command::Trash`, DR11.4): list what was deleted, restore it, delete it for good, empty the
//! trash. `items_delete`, `board_delete` and deleting a project put things in the trash; the retention is
//! `project_update`'s `trash_retention_days`.

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::remote::Request;
use fc_core::trash::{self, TrashCommand, TrashDelete, TrashEmpty, TrashListArgs, TrashRestore};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "trash_list",
            desc: Desc::Hand(
                "Lists what was deleted, newest first, like the trash window: what it is, who deleted it and when, the \
                 board it was on, where a restore would put it and when it goes for good. Filter by project and by who \
                 deleted it (`me` = the user, `others` = agents). Entry ids go to trash_restore and trash_delete.",
            ),
            schema: || schemars::schema_for!(TrashListArgs),
            run: |server, args| {
                let args = parse::<TrashListArgs>(args)?;
                let request = Request::TrashList { args: args.clone() };
                server.query(&request, |ws| to_json(trash::list(ws, &args)))
            },
        },
        kind_tool!("trash_restore", Trash, TrashCommand::Restore, TrashRestore),
        kind_tool!("trash_delete", Trash, TrashCommand::Delete, TrashDelete),
        kind_tool!("trash_empty", Trash, TrashCommand::Empty, TrashEmpty),
    ]
}

/// MCP tool name of a trash command.
pub(super) fn tool_name(cmd: &TrashCommand) -> &'static str {
    match cmd {
        TrashCommand::Restore(_) => "trash_restore",
        TrashCommand::Delete(_) => "trash_delete",
        TrashCommand::Empty(_) => "trash_empty",
    }
}
