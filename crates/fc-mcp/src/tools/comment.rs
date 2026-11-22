//! Tools for comment cards (DR5.18).

use super::{Tool, kind_tool};
use fc_core::kinds::comment::{CommentAdd, CommentDelete, CommentEdit, CommentResolve};
use fc_core::kinds::CommentCommand;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("comment_add", Comment, CommentCommand::Add, CommentAdd),
        kind_tool!("comment_edit", Comment, CommentCommand::Edit, CommentEdit),
        kind_tool!("comment_delete", Comment, CommentCommand::Delete, CommentDelete),
        kind_tool!("comment_resolve", Comment, CommentCommand::Resolve, CommentResolve),
    ]
}

/// MCP tool name of a comment command.
pub(super) fn tool_name(cmd: &CommentCommand) -> &'static str {
    match cmd {
        CommentCommand::Add(_) => "comment_add",
        CommentCommand::Edit(_) => "comment_edit",
        CommentCommand::Delete(_) => "comment_delete",
        CommentCommand::Resolve(_) => "comment_resolve",
    }
}
