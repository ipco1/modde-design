//! Tools for comment cards (DR5.18) and comments anchored to items, to some of their words or to a place on them
//! (DR10.5.1, DR16.5.12).

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::kinds::CommentCommand;
use fc_core::kinds::comment::{
    CommentAdd, CommentAnchor, CommentDelete, CommentEdit, CommentResolve, CommentStart, list_threads, open_counts,
};
use fc_core::{BoardId, Id};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Which comment threads of a board to list.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
pub struct CommentListArgs {
    pub board: BoardId,
    /// Only the threads about this item (a note, an image...). Leave out for every thread of the board.
    #[serde(default)]
    pub item: Option<Id>,
    /// Skip resolved threads.
    #[serde(default)]
    pub open_only: bool,
}

/// What `comment_list` answers.
#[derive(Clone, Debug, Serialize)]
struct CommentList {
    threads: Vec<fc_core::kinds::comment::ThreadSummary>,
    /// Unresolved threads per item, for the items that have any (the count the canvas shows on each item).
    open_counts: std::collections::BTreeMap<Id, usize>,
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("comment_add", Comment, CommentCommand::Add, CommentAdd),
        kind_tool!("comment_edit", Comment, CommentCommand::Edit, CommentEdit),
        kind_tool!("comment_delete", Comment, CommentCommand::Delete, CommentDelete),
        kind_tool!("comment_resolve", Comment, CommentCommand::Resolve, CommentResolve),
        kind_tool!("comment_start", Comment, CommentCommand::Start, CommentStart),
        kind_tool!("comment_anchor", Comment, CommentCommand::Anchor, CommentAnchor),
        Tool {
            name: "comment_list",
            desc: Desc::Hand(
                "Lists the comment threads of a board, like the comments on the canvas: for each thread its card, the \
                 item it is anchored to, the words of that item it quotes (and whether they are still in its text) or \
                 the place on it that it points at, whether it is resolved, how many messages it has, who started it \
                 (an agent's review comment says so), the first message and the people it mentions. `item` keeps the \
                 threads about one item, `open_only` skips resolved ones, and `open_counts` is the number of open \
                 threads on each item.",
            ),
            schema: || schemars::schema_for!(CommentListArgs),
            run: |server, args| {
                let args = parse::<CommentListArgs>(args)?;
                // Live mode reads the app's board, so the threads are what the user sees right now.
                let (doc, _) = server.board_doc(args.board)?;
                let threads = list_threads(&doc, args.item, args.open_only);
                to_json(CommentList { threads, open_counts: open_counts(&doc) })
            },
        },
    ]
}

/// MCP tool name of a comment command.
pub(super) fn tool_name(cmd: &CommentCommand) -> &'static str {
    match cmd {
        CommentCommand::Add(_) => "comment_add",
        CommentCommand::Edit(_) => "comment_edit",
        CommentCommand::Delete(_) => "comment_delete",
        CommentCommand::Resolve(_) => "comment_resolve",
        CommentCommand::Start(_) => "comment_start",
        CommentCommand::Anchor(_) => "comment_anchor",
    }
}
