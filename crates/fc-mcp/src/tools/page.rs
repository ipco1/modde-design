//! Tools for pages (the spec's Document, DR5.3).

use super::{Tool, kind_tool};
use fc_core::kinds::page::PageUpdate;
use fc_core::kinds::PageCommand;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("page_update", Page, PageCommand::Update, PageUpdate),
    ]
}

/// MCP tool name of a page command.
pub(super) fn tool_name(cmd: &PageCommand) -> &'static str {
    match cmd {
        PageCommand::Update(_) => "page_update",
    }
}
