//! Tools for comment cards (DR5.18) and comments anchored to items, to some of their words or to a place on them
//! (DR10.5.1, DR16.5.12).

use super::{Desc, Tool, kind_tool, parse, to_json};
use crate::Server;
use fc_core::kinds::CommentCommand;
use fc_core::kinds::comment::inbox::{
    CommentsRead, ProjectThread, ThreadFilter, ThreadQuery, ThreadSort, list_threads_of_boards, project_boards,
};
use fc_core::kinds::comment::{
    CommentAdd, CommentAnchor, CommentAttach, CommentDelete, CommentDeleteThread, CommentEdit, CommentMove,
    CommentReact, CommentResolve, CommentStart, list_threads, open_counts,
};
use fc_core::project_info::Person;
use fc_core::ids::PersonId;
use fc_core::remote::{Request, ViewCommand};
use fc_core::view_state::ViewState;
use fc_core::{BoardId, Id};
use serde_json::Value;
use std::path::Path;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How far `comment_list` looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CommentScope {
    /// The threads of `board` only.
    #[default]
    Board,
    /// The threads of every board of the project that holds `board`, each with its board and board name: the
    /// comments panel's project-wide list.
    Project,
}

/// Which comment threads of a board to list.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
pub struct CommentListArgs {
    /// The board to list, or with `scope: "project"` any board of the project.
    pub board: BoardId,
    /// `board` (default) or `project`. A project list can't be narrowed with `item`: an item id is only unique
    /// within its board.
    #[serde(default)]
    pub scope: CommentScope,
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
    /// The panel's search box: words in a message or a person's name; `@name` only people, `@me` your threads.
    #[serde(default)]
    pub query: Option<String>,
    /// `board` (default, creation order), `newest` or `unread` (unread first).
    #[serde(default)]
    pub sort: ThreadSort,
}

/// What `comment_list` answers with `scope: "project"`.
#[derive(Clone, Debug, Serialize)]
struct ProjectCommentList {
    threads: Vec<ProjectThread>,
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
        kind_tool!("comment_move", Comment, CommentCommand::Move, CommentMove),
        kind_tool!("comment_delete_thread", Comment, CommentCommand::DeleteThread, CommentDeleteThread),
        Tool {
            name: "comment_read",
            desc: Desc::Schema(
                "Marks comment threads read for the user, like opening them or Mark all as read in the comments \
                 panel, or with `unread` marks them unread. This is the user's own view state (it is not part of \
                 the board and doesn't undo); `comment_list` then counts those messages as read or unread.",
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
                 of open threads on each item. `scope: \"project\"` lists the threads of every board of the project \
                 instead, each with its `board` and `board_name`, like the comments panel's project-wide list. `query` \
                 searches messages and names, `sort` orders the answer. A pin thread shows its `presentation`, \
                 `area` and world place `at`.",
            ),
            schema: || schemars::schema_for!(CommentListArgs),
            run: |server, args| {
                let args = parse::<CommentListArgs>(args)?;
                let is_open_only = args.open_only && args.filter == ThreadFilter::All;
                let filter = if is_open_only { ThreadFilter::Open } else { args.filter };
                if args.scope == CommentScope::Project {
                    if args.item.is_some() {
                        return Err("`item` only works with scope \"board\": an item id is only unique within its board".into());
                    }
                    return list_project(server, args.board, filter, args.query, args.sort);
                }
                // Live mode reads the app's board, so the threads are what the user sees right now.
                let (doc, _) = server.board_doc(args.board)?;
                let people = server.store.read(|ws| Ok(ws.people.clone()))?;
                let query = ThreadQuery {
                    anchor: args.item,
                    filter,
                    text: args.query.unwrap_or_default(),
                    sort: args.sort,
                    people,
                };
                // The app saves the read marks within a second of a change.
                let state = ViewState::load(server.root());
                let reads = state.person(PersonId::LOCAL).map_or(&[][..], |person| person.comment_reads.as_slice());
                let threads = list_threads(&doc, args.board, &query, reads);
                to_json(CommentList { threads, open_counts: open_counts(&doc) })
            },
        },
    ]
}

/// `comment_list` for the whole project: the boards come from the project on disk, each board's threads from the
/// live app when it runs (`board_doc`), so they are what the user sees right now.
fn list_project(
    server: &mut Server,
    board: BoardId,
    filter: ThreadFilter,
    text: Option<String>,
    sort: ThreadSort,
) -> Result<Value, String> {
    let (names, people): (Vec<(BoardId, String)>, Vec<Person>) = server.store.read(|ws| {
        if ws.board(board).is_none() {
            return Err(format!("board {board} does not exist"));
        }
        let named = project_boards(ws, board).into_iter();
        let names = named.map(|id| (id, ws.board(id).map(|found| found.name.clone()).unwrap_or_default())).collect();
        Ok((names, ws.people.clone()))
    })?;
    let mut documents = Vec::new();
    for (id, name) in names {
        let (doc, _) = server.board_doc(id)?;
        documents.push((id, name, doc));
    }
    let state = ViewState::load(server.root());
    let reads = state.person(PersonId::LOCAL).map_or(&[][..], |person| person.comment_reads.as_slice());
    let boards = documents.iter().map(|(id, name, doc)| (*id, name.as_str(), doc));
    let query = ThreadQuery { anchor: None, filter, text: text.unwrap_or_default(), sort, people };
    let threads = list_threads_of_boards(boards, &query, reads);
    to_json(ProjectCommentList { threads })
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
        CommentCommand::Move(_) => "comment_move",
        CommentCommand::DeleteThread(_) => "comment_delete_thread",
    }
}
