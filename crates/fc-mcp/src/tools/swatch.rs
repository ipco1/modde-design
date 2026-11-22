//! Tools for swatches (DR5.11).

use super::{Tool, kind_tool};
use fc_core::kinds::swatch::SwatchUpdate;
use fc_core::kinds::SwatchCommand;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("swatch_update", Swatch, SwatchCommand::Update, SwatchUpdate),
    ]
}

/// MCP tool name of a swatch command.
pub(super) fn tool_name(cmd: &SwatchCommand) -> &'static str {
    match cmd {
        SwatchCommand::Update(_) => "swatch_update",
    }
}
