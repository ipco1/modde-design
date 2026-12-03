//! Tools for comment cards (DR5.18) and comments anchored to items (DR10.5.1, DR16.5.12).

use super::{Tool, kind_tool};
use fc_core::kinds::comment::{CommentAdd, CommentAnchor, CommentDelete, CommentEdit, CommentResolve, CommentStart};
use fc_core::kinds::CommentCommand;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("comment_add", Comment, CommentCommand::Add, CommentAdd),
        kind_tool!("comment_edit", Comment, CommentCommand::Edit, CommentEdit),
        kind_tool!("comment_delete", Comment, CommentCommand::Delete, CommentDelete),
        kind_tool!("comment_resolve", Comment, CommentCommand::Resolve, CommentResolve),
        kind_tool!("comment_on_item", Comment, CommentCommand::Start, CommentStart),
        kind_tool!("comment_anchor", Comment, CommentCommand::Anchor, CommentAnchor),
    ]
}

/// MCP tool name of a comment command.
pub(super) fn tool_name(cmd: &CommentCommand) -> &'static str {
    match cmd {
        CommentCommand::Add(_) => "comment_add",
        CommentCommand::Edit(_) => "comment_edit",
        CommentCommand::Delete(_) => "comment_delete",
        CommentCommand::Resolve(_) => "comment_resolve",
        CommentCommand::Start(_) => "comment_on_item",
        CommentCommand::Anchor(_) => "comment_anchor",
    }
}
