//! Tools for the workspace's people list (`Command::People`): add someone so tasks and tickets can be assigned to
//! them, rename someone, remove someone. `board_read` lists the people.

use super::{Tool, kind_tool};
use fc_core::people::{PeopleCommand, PersonAdd, PersonRemove, PersonRename};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("people_add", People, PeopleCommand::Add, PersonAdd),
        kind_tool!("people_rename", People, PeopleCommand::Rename, PersonRename),
        kind_tool!("people_remove", People, PeopleCommand::Remove, PersonRemove),
    ]
}

/// MCP tool name of a people command.
pub(super) fn tool_name(cmd: &PeopleCommand) -> &'static str {
    match cmd {
        PeopleCommand::Add(_) => "people_add",
        PeopleCommand::Rename(_) => "people_rename",
        PeopleCommand::Remove(_) => "people_remove",
    }
}
