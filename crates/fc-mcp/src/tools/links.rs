//! Tools for links: arrows between items, and lines with free ends (DR5.16).

use super::{Tool, command_tool, kind_tool};
use fc_core::command as cmd;
use fc_core::link::{LinkCommand, LinkReconnect};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        command_tool!("link_create", LinkCreate, cmd::LinkCreate),
        command_tool!("link_update", LinkUpdate, cmd::LinkUpdate),
        command_tool!("link_delete", LinkDelete, cmd::LinkDelete),
        command_tool!("line_create", LineCreate, cmd::LineCreate),
        command_tool!("link_style", LinkStyle, cmd::LinkStyle),
        kind_tool!("link_reconnect", Link, LinkCommand::Reconnect, LinkReconnect),
    ]
}

/// MCP tool name of a link command.
pub(super) fn tool_name(cmd: &LinkCommand) -> &'static str {
    match cmd {
        LinkCommand::Reconnect(_) => "link_reconnect",
    }
}
