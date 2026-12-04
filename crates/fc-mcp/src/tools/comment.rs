//! Tools for comment cards (DR5.18) and comments anchored to items, to some of their words or to a place on them
//! (DR10.5.1, DR16.5.12).

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::kinds::CommentCommand;
use fc_core::kinds::comment::inbox::{CommentsRead, ThreadFilter, ThreadQuery};
use fc_core::kinds::comment::{
    CommentAdd, CommentAnchor, CommentAttach, CommentDelete, CommentEdit, CommentReact, CommentResolve, CommentStart,
    list_threads, open_counts,
};
use fc_core::ids::PersonId;
use fc_core::remote::{Request, ViewCommand};
use fc_core::view_state::ViewState;
use fc_core::{BoardId, Id};
use serde_json::Value;
use std::path::Path;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Which comment threads of a board to list.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
pub struct CommentListArgs {
    pub board: BoardId,
    /// Only the threads about this item (a note, an image...). Leave out for every thread of the board.
    #[serde(default)]
    pub item: Option<Id>,
    /// Skip resolved threads. Same as `filter: "open"`.
    #[serde(default)]
    pub open_only: bool,
    /// The comments panel's tab: `all` (default), `open`, `unread` (a message by someone else you haven't read),
    /// `mine` (you started it or wrote in it) or `resolved`.
    #[serde(default)]
    pub filter: ThreadFilter,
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
        kind_tool!("comment_react", Comment, CommentCommand::React, CommentReact),
        kind_tool!("comment_attach", Comment, CommentCommand::Attach, CommentAttach),
        Tool {
            name: "comment_read",
            desc: Desc::Schema(
                "Marks comment threads read for the user, like opening them or Mark all as read in the comments \
                 panel. This is the user's own view state (it is not part of the board and doesn't undo); \
                 `comment_list` then stops counting those messages as unread.",
            ),
            schema: || schemars::schema_for!(CommentsRead),
            run: |server, args| {
                let read = parse::<CommentsRead>(args)?;
                let root = server.root().to_owned();
                let request = Request::View { view: ViewCommand::CommentsRead(read.clone()) };
                server.query(&request, |ws| mark_read_offline(&root, ws, &read))
            },
        },
        Tool {
            name: "comment_list",
            desc: Desc::Hand(
                "Lists the comment threads of a board, like the comments panel: for each thread its card, the item it \
                 is anchored to (and whether that item was deleted), the words of that item it quotes (and whether \
                 they are still in its text) or the place on it that it points at, whether it is resolved, how many \
                 messages it has, whether the user has unread ones, who started it (an agent's review comment says \
                 so), the first message, the people it mentions and its link. `item` keeps the threads about one \
                 item, `filter` the panel's tabs (all, open, unread, mine, resolved), and `open_counts` is the number \
                 of open threads on each item.",
            ),
            schema: || schemars::schema_for!(CommentListArgs),
            run: |server, args| {
                let args = parse::<CommentListArgs>(args)?;
                // Live mode reads the app's board, so the threads are what the user sees right now.
                let (doc, _) = server.board_doc(args.board)?;
                let is_open_only = args.open_only && args.filter == ThreadFilter::All;
                let filter = if is_open_only { ThreadFilter::Open } else { args.filter };
                let query = ThreadQuery { anchor: args.item, filter };
                // The app saves the read marks within a second of a change.
                let state = ViewState::load(server.root());
                let reads = state.person(PersonId::LOCAL).map_or(&[][..], |person| person.comment_reads.as_slice());
                let threads = list_threads(&doc, args.board, &query, reads);
                to_json(CommentList { threads, open_counts: open_counts(&doc) })
            },
        },
    ]
}

/// `comment_read` without a running app: edits `<root>/view-state.json`, which the app reads when it opens.
fn mark_read_offline(root: &Path, ws: &fc_core::Workspace, read: &CommentsRead) -> Result<Value, String> {
    let Some(board) = ws.board(read.board) else { return Err(format!("board {} does not exist", read.board)) };
    #[cfg(windows)]
    let _writer = fc_core::project::WriterLease::acquire(root)?;
    let mut state = ViewState::load(root);
    let marked = fc_core::kinds::comment::inbox::mark_read(state.person_mut(PersonId::LOCAL), &board.doc, read)?;
    if marked.marked > 0 {
        fc_core::view_state::write(root, &state.to_json()).map_err(|error| format!("could not save: {error}"))?;
    }
    to_json(marked)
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
        CommentCommand::React(_) => "comment_react",
        CommentCommand::Attach(_) => "comment_attach",
    }
}
