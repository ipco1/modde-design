//! Search (DR12): every project's board names and every item's words, with filters, sort, snippets, search links,
//! recents, find in one board and descriptions for images.
//!
//! - [`index`]: [`SearchIndex`], rebuilt when the workspace changes, reparsing only changed items.
//! - [`rank`]: [`run`] a [`SearchArgs`] over an index: filter, match, score, sort, snippet.
//! - [`extract`]: which texts of each item kind are searched.
//! - [`fold`]: case and accent folding, and mapping a match back to the text as written.
//! - [`link`]: a search as an `fc://search?…` link (DR12.1.5).
//! - [`describe`]: `item_describe`, words and tags that say what an image shows (DR12.3).
//!
//! The app keeps one index and refreshes it when its document revision changes; fc-mcp builds one per call
//! offline ([`search`]) or asks the running app (live mode).

pub mod args;
pub mod describe;
pub mod extract;
pub mod fold;
pub mod index;
pub mod link;
pub mod rank;

pub use args::{PersonFilter, SearchArgs, SearchOpen, SearchSort};
pub use describe::{Description, ItemDescribe};
pub use extract::FieldKind;
pub use index::SearchIndex;
pub use rank::{run, terms as query_terms};

use crate::model::Id;
use crate::query::Crumb;
use crate::view_state::{PersonView, Recent, RecentTarget};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// What a search found.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SearchResults {
    /// The results, in the order asked for, at most `limit`.
    pub hits: Vec<SearchHit>,
    /// How many results there are before the limit.
    pub total: usize,
    /// The query and filters were empty, so these are the boards and documents opened lately.
    pub is_recent: bool,
    /// The search as a link (`fc://search?…`) to share or paste back in the search box.
    pub link: String,
}

/// One result: a board (its name matched) or an item on a board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SearchHit {
    pub board: BoardId,
    /// The item, when the match is in an item rather than in the board's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<Id>,
    /// The item's kind as the app names it ("Note", "Image", "To-do", ...), or "Project", "Board" or "Folder".
    pub kind: String,
    /// Project → … → the board (the board itself included).
    pub path: Vec<Crumb>,
    /// Which part of the item matched. `None` for a recent entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<FieldKind>,
    /// A short piece of the matching text, on one line.
    pub snippet: String,
    /// Byte ranges of `snippet` that match the query's words.
    pub highlights: Vec<Highlight>,
    /// Higher is a better match. 0 for recents and filter-only lists.
    pub score: f32,
    /// When it last changed (ms since the Unix epoch), if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_at_ms: Option<u64>,
    /// When the user last opened its board or document (ms since the Unix epoch), if they did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen_at_ms: Option<u64>,
    /// `fc://board/<board>` or `fc://item/<board>/<item>`.
    pub link: String,
}

/// A byte range of a snippet: `snippet[start..end]` matched.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Highlight {
    pub start: usize,
    pub end: usize,
}

/// What the user opened and when, from the view state (`view_state.rs`): the order "last seen" and the recents.
#[derive(Clone, Debug, Default)]
pub struct LastSeen {
    /// Newest opening of each board (ms since the Unix epoch).
    pub boards: HashMap<BoardId, u64>,
    /// Newest opening of each document (page) in the large editor.
    pub documents: HashMap<(BoardId, Id), u64>,
    /// Boards and documents opened lately, newest first.
    pub recent: Vec<Recent>,
}

impl LastSeen {
    /// From one person's view state; empty when they have none.
    pub fn of(view: Option<&PersonView>) -> LastSeen {
        match view {
            Some(view) => LastSeen::from_recent(&view.recent),
            None => LastSeen::default(),
        }
    }

    /// From a recent list, newest first (`PersonView::recent`).
    pub fn from_recent(recent_list: &[Recent]) -> LastSeen {
        let mut seen = LastSeen { recent: recent_list.to_vec(), ..Default::default() };
        for recent in recent_list {
            let board = recent.target.board();
            let newest = seen.boards.entry(board).or_insert(recent.at_ms);
            *newest = (*newest).max(recent.at_ms);
            if let RecentTarget::Document { board, item } = recent.target {
                let newest = seen.documents.entry((board, item)).or_insert(recent.at_ms);
                *newest = (*newest).max(recent.at_ms);
            }
        }
        seen
    }
}

/// Searches `ws` once (fc-mcp offline): builds an index and runs `args` over it.
pub fn search(ws: &Workspace, args: &SearchArgs, seen: &LastSeen) -> SearchResults {
    run(&SearchIndex::build(ws, None), args, seen)
}

#[cfg(test)]
mod tests;
