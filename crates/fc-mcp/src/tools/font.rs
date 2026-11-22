//! Tools for font cards (DR5.12).

use super::{Tool, kind_tool};
use fc_core::kinds::font::FontSampleUpdate;
use fc_core::kinds::FontCommand;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("font_update", Font, FontCommand::Update, FontSampleUpdate),
    ]
}

/// MCP tool name of a font command.
pub(super) fn tool_name(cmd: &FontCommand) -> &'static str {
    match cmd {
        FontCommand::Update(_) => "font_update",
    }
}
