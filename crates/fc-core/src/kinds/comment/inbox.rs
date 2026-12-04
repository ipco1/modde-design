//! The comment list (DR10.5, kit `52 · Collaboration`): which threads a person sees under All, Open, Unread, Mine and
//! Resolved, what is unread for them, the link to a thread, and the agents that took part.
//!
//! What a person has read is local state (`view_state::CommentRead`, in `view-state.json`), never part of the
//! project: the same thread can be read for one person and unread for another. A message is unread when it is newer
//! than the person's read mark and someone else wrote it, so your own messages never count.

use super::{Area, Comment, CommentThread, Presentation};
use crate::author::{Author, Stamp};
use crate::deep_link::DeepLink;
use crate::ids::CommentId;
use crate::math::V2;
use crate::model::{Document, Id, Item, ItemKind};
use crate::project_info::Person;
use crate::view_state::{CommentRead, PersonView};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod search;
pub use search::ThreadSort;

/// Characters of a thread's first message `comment_list` quotes.
const SUMMARY_PREVIEW_CHARS: usize = 160;

/// Which threads the comment list shows (its tabs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThreadFilter {
    /// Every thread.
    #[default]
    All,
    /// Threads that aren't resolved.
    Open,
    /// Threads with a message you haven't read, written by someone else.
    Unread,
    /// Threads you started or wrote in.
    Mine,
    Resolved,
}

/// What `comment_list` and the comments panel ask for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThreadQuery {
    /// Only the threads about this item.
    pub anchor: Option<Id>,
    pub filter: ThreadFilter,
    /// The panel's search box: words in a message, or a person's name (`@name` limits it to people, `@me` is you: the
    /// threads you wrote in or that mention you). Not case sensitive. Empty: no search.
    pub text: String,
    /// The order of the answer.
    pub sort: ThreadSort,
    /// The people list, to know the names authors are shown with (`author_name`). Empty: the local person is "Me".
    pub people: Vec<Person>,
}

/// The newest message id of `thread` that `reads` marks read, if any.
pub fn read_up_to(reads: &[CommentRead], board: BoardId, thread: Id) -> Option<CommentId> {
    reads
        .iter()
        .find(|read| read.board == board && read.thread == thread)
        .map(|read| read.last_read)
}

/// How many messages of `thread` the person hasn't read: newer than `read_up_to`, and not their own.
pub fn unread_count(thread: &CommentThread, read_up_to: Option<CommentId>) -> usize {
    let is_unread = |message: &&Comment| message.posted.by != Author::User && Some(message.id) > read_up_to;
    thread.messages.iter().filter(is_unread).count()
}

/// Whether the local person started `thread` or wrote in it. An empty thread is the person's own card.
pub fn is_mine(thread: &CommentThread) -> bool {
    thread.messages.is_empty() || thread.messages.iter().any(|message| message.posted.by == Author::User)
}

/// Whether the item `thread` is about is gone from the board (deleted, in the trash). A thread that isn't anchored
/// has nothing to lose.
pub fn anchor_is_deleted(doc: &Document, thread: &CommentThread) -> bool {
    thread.anchor.is_some_and(|target| doc.item(target).is_none())
}

/// The link that opens `board` with the thread's card in the middle (`fc://item/<board>/<thread>`).
pub fn thread_link(board: BoardId, thread: Id) -> String {
    DeepLink::Item { board, item: thread }.to_link()
}

/// One thread of a board, as `comment_list` and the comments panel show it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ThreadSummary {
    /// The thread's comment card.
    pub thread: Id,
    /// The item it is about; `None` for a free comment card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Id>,
    /// The item it was about is gone (deleted; it comes back with the item if it is restored from the trash).
    pub anchor_is_deleted: bool,
    /// The words of the item's text it is about, if it quotes some.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote: Option<super::TextQuote>,
    /// Whether the quoted words are still in the item's text (the canvas marks them only then); present with `quote`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_quote_in_text: Option<bool>,
    /// The place on the item it points at, if it points at one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spot: Option<super::Spot>,
    /// `card` or `pin`.
    #[serde(default)]
    pub presentation: Presentation,
    /// The rectangle a pin is about (fractions of `anchor`'s item, or world units without an anchor).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<Area>,
    /// Where a pin sits, in world units (a pin follows its item, so this is where it is drawn now). Pins only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<V2>,
    /// The moment of the frame's composition it is about (MO24), if it is a timed comment: its composition, instant
    /// (or stretch) and layer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<super::TimeAnchor>,
    pub is_resolved: bool,
    /// Has a message by someone else that the local person hasn't read.
    pub is_unread: bool,
    pub unread_count: usize,
    /// The local person started it or wrote in it.
    pub is_mine: bool,
    pub message_count: usize,
    /// Images on all its messages.
    pub attachment_count: usize,
    /// Who started the thread and when (an agent's review comment says so here).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started: Option<Stamp>,
    /// The newest message's time, ms since the Unix epoch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_message_at_ms: Option<u64>,
    /// The first message without markup, cut at 160 characters.
    pub first_message: String,
    /// The names the thread mentions with `@`, as written, in order of first mention.
    pub mentions: Vec<String>,
    /// `fc://item/<board>/<thread>`: opens the board on the thread.
    pub link: String,
}

/// Lists the comment threads of `board`, in board order unless `query.sort` says otherwise, the way the comments
/// panel does: `query` keeps the threads about one item, the ones its filter lets through and the ones its search
/// finds. `reads` are the local person's read marks.
pub fn list_threads(doc: &Document, board: BoardId, query: &ThreadQuery, reads: &[CommentRead]) -> Vec<ThreadSummary> {
    let mut threads = collect_threads(doc, board, query, reads);
    search::sort_threads(&mut threads, query.sort, |thread| thread);
    threads
}

/// The threads `query` keeps, in board order.
fn collect_threads(doc: &Document, board: BoardId, query: &ThreadQuery, reads: &[CommentRead]) -> Vec<ThreadSummary> {
    let search = search::Search::new(query);
    let mut threads = Vec::new();
    for item in &doc.items {
        let ItemKind::Comment(thread) = &item.kind else {
            continue;
        };
        if query.anchor.is_some() && thread.anchor != query.anchor {
            continue;
        }
        let unread = unread_count(thread, read_up_to(reads, board, item.id));
        if !passes(query.filter, thread, unread) || !search.matches(thread) {
            continue;
        }
        threads.push(summarize(doc, board, item, thread, unread));
    }
    threads
}

/// One thread of a project, with the board it is on (the project-wide comment list, I3.7).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectThread {
    /// The board the thread's card is on.
    pub board: BoardId,
    pub board_name: String,
    #[serde(flatten)]
    pub thread: ThreadSummary,
}

/// Every board of the project that holds `board`, the project's own board first, then each board below it in card
/// order (a board's children before the next sibling).
pub fn project_boards(ws: &Workspace, board: BoardId) -> Vec<BoardId> {
    let mut boards = Vec::new();
    let mut pending = vec![ws.project_of(board)];
    while let Some(next) = pending.pop() {
        if boards.contains(&next) || ws.board(next).is_none() {
            continue;
        }
        boards.push(next);
        // Children come from the board cards, in card order. The open board's document in the workspace is stale
        // while it is open, so a board made since has no card there yet: its `parent` still names it.
        let mut children = ws.children(next);
        let late = ws.boards.values().filter(|child| child.parent == Some(next) && !children.contains(&child.id));
        let late: Vec<BoardId> = late.map(|child| child.id).collect();
        children.extend(late);
        // The stack pops the last pushed first, so push the children backwards to visit them in order.
        pending.extend(children.into_iter().rev());
    }
    boards
}

/// Lists the comment threads of every board of the project that holds `board`, like [`list_threads`] does for one
/// board: the boards in [`project_boards`] order, each board's threads in board order. `open` is the board on screen
/// with its live document (the workspace doesn't hold it while it is open). `anchor` of the query is ignored: an
/// item id is only unique within its board.
pub fn list_project_threads(
    ws: &Workspace,
    open: Option<(BoardId, &Document)>,
    board: BoardId,
    query: &ThreadQuery,
    reads: &[CommentRead],
) -> Vec<ProjectThread> {
    let boards = project_boards(ws, board).into_iter().filter_map(|id| {
        let found = ws.board(id)?;
        let doc = match open {
            Some((open_id, open_doc)) if open_id == id => open_doc,
            _ => &found.doc,
        };
        Some((id, found.name.as_str(), doc))
    });
    list_threads_of_boards(boards, query, reads)
}

/// The threads of several boards, each with its board id and name, in the order given. The boards come from the
/// workspace or, for an MCP server talking to the running app, from the app's live documents.
pub fn list_threads_of_boards<'a>(
    boards: impl IntoIterator<Item = (BoardId, &'a str, &'a Document)>,
    query: &ThreadQuery,
    reads: &[CommentRead],
) -> Vec<ProjectThread> {
    let query = ThreadQuery { anchor: None, ..query.clone() };
    let mut threads = Vec::new();
    for (board, board_name, doc) in boards {
        for thread in collect_threads(doc, board, &query, reads) {
            threads.push(ProjectThread { board, board_name: board_name.to_owned(), thread });
        }
    }
    // One order for the whole project, not one per board.
    search::sort_threads(&mut threads, query.sort, |found| &found.thread);
    threads
}

fn passes(filter: ThreadFilter, thread: &CommentThread, unread: usize) -> bool {
    match filter {
        ThreadFilter::All => true,
        ThreadFilter::Open => !thread.is_resolved,
        ThreadFilter::Unread => unread > 0,
        ThreadFilter::Mine => is_mine(thread),
        ThreadFilter::Resolved => thread.is_resolved,
    }
}

fn summarize(doc: &Document, board: BoardId, item: &Item, thread: &CommentThread, unread: usize) -> ThreadSummary {
    let card = item.id;
    let first = thread.messages.first();
    let preview: String = first
        .map(|message| crate::richtext::plain_text(&message.text))
        .unwrap_or_default();
    let mut mentions: Vec<String> = Vec::new();
    for message in &thread.messages {
        for name in crate::people::mention_names(&message.text) {
            if !mentions.iter().any(|known| known.to_lowercase() == name.to_lowercase()) {
                mentions.push(name);
            }
        }
    }
    ThreadSummary {
        thread: card,
        anchor: thread.anchor,
        anchor_is_deleted: anchor_is_deleted(doc, thread),
        quote: thread.anchored_quote().map(|(_, quote)| quote.clone()),
        is_quote_in_text: thread.anchored_quote().map(|(target, quote)| super::is_quote_in_text(doc, target, quote)),
        spot: thread.anchored_spot().map(|(_, spot)| spot),
        presentation: thread.presentation,
        area: thread.area,
        at: thread.is_pin().then_some(item.transform.pos),
        time: thread.anchored_time().map(|(_, time)| time),
        is_resolved: thread.is_resolved,
        is_unread: unread > 0,
        unread_count: unread,
        is_mine: is_mine(thread),
        message_count: thread.messages.len(),
        attachment_count: thread.messages.iter().map(|message| message.attachments.len()).sum(),
        started: first.map(|message| message.posted.clone()),
        last_message_at_ms: thread.messages.last().map(|message| message.posted.at_ms),
        first_message: preview.chars().take(SUMMARY_PREVIEW_CHARS).collect(),
        mentions,
        link: thread_link(board, card),
    }
}

/// What a pin on an item shows: its open threads and whether one has messages the person hasn't read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PinInfo {
    pub open: usize,
    pub has_unread: bool,
}

/// The corner pin of each item that exists on the board and has an open card thread. Resolved threads, pin threads
/// (they are drawn at their own place) and threads whose item is gone (in the trash) count for nothing; otherwise the
/// same rule as `open_counts`, plus the unread mark.
pub fn pin_info(doc: &Document, board: BoardId, reads: &[CommentRead]) -> BTreeMap<Id, PinInfo> {
    let mut pins: BTreeMap<Id, PinInfo> = BTreeMap::new();
    for item in &doc.items {
        let ItemKind::Comment(thread) = &item.kind else {
            continue;
        };
        // A pin thread has its own pin at its place (`comment_mode` in the app), not a count on its item's corner.
        let Some(target) = thread.anchor.filter(|_| !thread.is_resolved && !thread.is_pin()) else {
            continue;
        };
        let pin = pins.entry(target).or_default();
        pin.open += 1;
        pin.has_unread |= unread_count(thread, read_up_to(reads, board, item.id)) > 0;
    }
    pins.retain(|target, _| doc.item(*target).is_some());
    pins
}

/// Marks comment threads read for the local person (opening a thread, the panel's "Mark all as read"). Local view
/// state, like `recent_remove`: it changes no board.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentsRead {
    pub board: BoardId,
    /// The threads (comment cards) to mark. Leave out to mark every thread on the board (not with `unread`).
    #[serde(default)]
    pub threads: Vec<Id>,
    /// `true` marks them unread instead ("Mark as unread"): the newest message by someone else, and the ones after
    /// it, count as unread again. Needs `threads`. A thread with no message by someone else can't be unread.
    #[serde(default)]
    pub unread: bool,
}

/// What `comment_read` answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommentsMarked {
    /// Threads whose read mark moved (threads already read, or without messages, don't count).
    pub marked: usize,
}

/// Moves the read mark of each asked thread of `doc` to its newest message, or with `unread` back to just before the
/// newest message by someone else. Asking for something that isn't a thread of the board is an error, and then
/// nothing is marked.
pub fn mark_read(view: &mut PersonView, doc: &Document, args: &CommentsRead) -> Result<CommentsMarked, String> {
    if args.unread && args.threads.is_empty() {
        return Err("`unread` needs `threads`: name the threads to mark unread".to_owned());
    }
    let cards: Vec<Id> = if args.threads.is_empty() {
        doc.items
            .iter()
            .filter(|item| matches!(item.kind, ItemKind::Comment(_)))
            .map(|item| item.id)
            .collect()
    } else {
        args.threads.clone()
    };
    for card in &cards {
        match doc.item(*card).map(|item| &item.kind) {
            Some(ItemKind::Comment(_)) => {}
            Some(other) => return Err(format!("item {card} is a {}, not a comment card", other.label())),
            None => return Err(format!("item {card} does not exist on board {}", args.board)),
        }
    }
    let mut marked = 0;
    for card in cards {
        let Some(ItemKind::Comment(thread)) = doc.item(card).map(|item| &item.kind) else {
            continue;
        };
        let is_changed = if args.unread {
            first_unread_mark(thread).is_some_and(|before| view.mark_comment_unread(args.board, card, before))
        } else {
            let newest = thread.messages.iter().map(|message| message.id).max();
            newest.is_some_and(|newest| view.mark_comment_read(args.board, card, newest))
        };
        if is_changed {
            marked += 1;
        }
    }
    Ok(CommentsMarked { marked })
}

/// The read mark that leaves the newest message by someone else unread: the id of the message before it (`0`, before
/// all of them, when it is the first). `None` when nobody else wrote in the thread, so nothing can be unread.
fn first_unread_mark(thread: &CommentThread) -> Option<CommentId> {
    let newest_other = thread.messages.iter().filter(|message| message.posted.by != Author::User).map(|m| m.id).max()?;
    let before = thread.messages.iter().map(|message| message.id).filter(|id| *id < newest_other).max();
    Some(before.unwrap_or(CommentId(0)))
}

/// The agents that wrote in a comment thread anywhere in the workspace, by client name, sorted: the agents the `@`
/// list offers next to the people. `open` is the board on screen, whose document the workspace doesn't hold while
/// it is open.
pub fn agents_in_comments(ws: &Workspace, open: Option<&Document>) -> Vec<String> {
    let mut clients: BTreeSet<String> = BTreeSet::new();
    let documents = ws.boards.values().map(|board| &board.doc).chain(open);
    for doc in documents {
        for item in &doc.items {
            let ItemKind::Comment(thread) = &item.kind else {
                continue;
            };
            for message in &thread.messages {
                if let Author::Agent { client } = &message.posted.by {
                    clients.insert(client.clone());
                }
            }
        }
    }
    clients.into_iter().collect()
}

#[cfg(test)]
mod tests;
