//! Tools for the common fields of several items at once: locking (`Command::Items`).

use super::{Tool, kind_tool};
use fc_core::items::{ItemsCommand, ItemsLock};

pub(super) fn tools() -> Vec<Tool> {
    vec![kind_tool!("items_lock", Items, ItemsCommand::Lock, ItemsLock)]
}

/// MCP tool name of an items command.
pub(super) fn tool_name(cmd: &ItemsCommand) -> &'static str {
    match cmd {
        ItemsCommand::Lock(_) => "items_lock",
    }
}
