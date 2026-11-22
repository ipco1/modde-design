//! Tools for map cards (DR5.10).

use super::{Tool, kind_tool};
use fc_core::kinds::map::MapUpdate;
use fc_core::kinds::MapCommand;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("map_update", Map, MapCommand::Update, MapUpdate),
    ]
}

/// MCP tool name of a map command.
pub(super) fn tool_name(cmd: &MapCommand) -> &'static str {
    match cmd {
        MapCommand::Update(_) => "map_update",
    }
}
