//! Tools for link cards and web videos (DR5.4).

use super::{Tool, kind_tool};
use fc_core::kinds::bookmark::BookmarkUpdate;
use fc_core::kinds::BookmarkCommand;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("bookmark_update", Bookmark, BookmarkCommand::Update, BookmarkUpdate),
    ]
}

/// MCP tool name of a bookmark command.
pub(super) fn tool_name(cmd: &BookmarkCommand) -> &'static str {
    match cmd {
        BookmarkCommand::Update(_) => "bookmark_update",
    }
}
