//! Tools for arranging items relative to each other: aligning (`Command::Arrange`).

use super::{Tool, kind_tool};
use fc_core::arrange::{ArrangeCommand, ItemsAlign};

pub(super) fn tools() -> Vec<Tool> {
    vec![kind_tool!("arrange_align", Arrange, ArrangeCommand::Align, ItemsAlign)]
}

/// MCP tool name of an arrange command.
pub(super) fn tool_name(cmd: &ArrangeCommand) -> &'static str {
    match cmd {
        ArrangeCommand::Align(_) => "arrange_align",
    }
}
