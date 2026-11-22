//! Tools for file cards (DR5.7).

use super::{Tool, kind_tool};
use fc_core::kinds::file::FileUpdate;
use fc_core::kinds::FileCommand;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("file_update", File, FileCommand::Update, FileUpdate),
    ]
}

/// MCP tool name of a file command.
pub(super) fn tool_name(cmd: &FileCommand) -> &'static str {
    match cmd {
        FileCommand::Update(_) => "file_update",
    }
}
