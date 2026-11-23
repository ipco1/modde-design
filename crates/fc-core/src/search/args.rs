//! What a search asks for: the words, the filters (DR12.1.3), the order (DR12.1.2) and how many results.

use crate::author::Author;
use crate::ids::{LabelId, PersonId};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Results a search returns when it doesn't say.
pub const DEFAULT_LIMIT: usize = 50;
/// Most results one search returns. The app's list shows 200 and scrolls; more is never readable.
pub const MAX_LIMIT: usize = 500;

/// Searches every project like the search box (Ctrl+K): board and project names and the words of every item
/// (notes, headings, pages, to-do tasks, table cells, kanban tickets, captions, comments, link previews, place
/// names, file names, labels and image descriptions). Every word of `query` must match, in any order, ignoring
/// case and accents. Each result has the board path, the item's kind, a snippet with the matches marked and a link
/// to open it (`board_open` + `view_set` centre on it, like clicking the result). With an empty `query` and no
/// filter it lists what the user opened lately; with filters only, every item that passes them. Pass `board` to
/// search one board, like Ctrl+F (find in the board).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SearchArgs {
    /// Words to find. Empty lists recent boards and documents, or with filters every item that passes them.
    #[serde(default)]
    pub query: String,
    /// Only these kinds, named as `board_read` and the app name them: "Note", "Image", "GIF", "Video", "Page",
    /// "To-do", "Table", "Kanban", "Ticket", "Link", "Map", "File", "Comment", "Wall", ... and "Project", "Board" or
    /// "Folder" for board names. Case doesn't matter. Empty: every kind.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<String>,
    /// Only items with one of these project labels (on the item or on one of its tickets).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<LabelId>,
    /// Only what this person changed, or what is assigned to them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<PersonFilter>,
    /// Only what changed at or after this time (ms since the Unix epoch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_after_ms: Option<u64>,
    /// Only what changed before this time (ms since the Unix epoch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_before_ms: Option<u64>,
    /// Only this project and the boards inside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<BoardId>,
    /// Only the items of this one board (not its sub-boards), like find in the board (Ctrl+F).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<BoardId>,
    /// `true`: only items with a description for search (`item_describe`); `false`: only items without one, such
    /// as images still to describe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_described: Option<bool>,
    #[serde(default, skip_serializing_if = "is_default_sort")]
    pub sort: SearchSort,
    /// How many results to return, 1 to 500. Default 50.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

/// Opens the app's search box (Ctrl+K) with this search, like pasting a search link in it, so the user sees the
/// results. Live mode only. To search without showing it, use `search`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SearchOpen {
    #[serde(flatten)]
    pub search: SearchArgs,
}

/// A person a search is limited to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PersonFilter {
    /// Created or last changed by this author: `{"type": "user"}` for the person at the app, or
    /// `{"type": "agent", "client": "kiro"}` for an agent.
    ChangedBy { author: Author },
    /// Tasks or tickets assigned to this person (an id of the people list, `board_read`'s `people`).
    AssignedTo { person: PersonId },
}

/// The order of the results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SearchSort {
    /// Best matches first: names and titles before body text, whole words before parts of words.
    #[default]
    Relevance,
    /// What the user opened most recently first (by board, or by document for pages).
    LastSeen,
    /// What changed most recently first.
    LastChanged,
}

impl SearchSort {
    pub const ALL: [SearchSort; 3] = [SearchSort::Relevance, SearchSort::LastSeen, SearchSort::LastChanged];

    /// The name the app shows.
    pub fn label(self) -> &'static str {
        match self {
            SearchSort::Relevance => "Relevance",
            SearchSort::LastSeen => "Last seen",
            SearchSort::LastChanged => "Last changed",
        }
    }
}

fn is_default_sort(sort: &SearchSort) -> bool {
    *sort == SearchSort::Relevance
}

impl SearchArgs {
    /// A search for `query` with no filter.
    pub fn words(query: &str) -> SearchArgs {
        SearchArgs { query: query.to_owned(), ..Default::default() }
    }

    /// Whether any filter is set (the order and the limit aren't filters).
    pub fn has_filters(&self) -> bool {
        !self.kinds.is_empty()
            || !self.labels.is_empty()
            || self.person.is_some()
            || self.changed_after_ms.is_some()
            || self.changed_before_ms.is_some()
            || self.project.is_some()
            || self.board.is_some()
            || self.is_described.is_some()
    }

    /// Whether a filter applies to items only, so board names can't pass it.
    pub(crate) fn has_item_only_filters(&self) -> bool {
        !self.labels.is_empty()
            || matches!(self.person, Some(PersonFilter::AssignedTo { .. }))
            || self.is_described.is_some()
            || self.board.is_some()
    }

    /// The number of results to return.
    pub fn result_limit(&self) -> usize {
        self.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
    }
}
