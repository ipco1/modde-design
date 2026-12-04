//! The comments panel's search box and sort menu (K17): which threads a text finds, and in what order they come.

use super::{ThreadQuery, ThreadSummary, is_mine};
use crate::author::Author;
use crate::ids::PersonId;
use crate::kinds::comment::{CommentThread, author_name};
use crate::project_info::Person;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;

/// The order of the comment list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThreadSort {
    /// The order of the board (the order threads were made in).
    #[default]
    Board,
    /// The thread with the newest message first. Threads without messages come last.
    Newest,
    /// Threads with unread messages first, each group newest first.
    Unread,
}

/// Sorts `threads` (anything that holds a summary) in the order `sort` asks for. Stable: ties keep the order they had.
pub(super) fn sort_threads<T>(threads: &mut [T], sort: ThreadSort, summary: impl Fn(&T) -> &ThreadSummary) {
    match sort {
        ThreadSort::Board => {}
        ThreadSort::Newest => threads.sort_by_key(|thread| Reverse(summary(thread).last_message_at_ms)),
        ThreadSort::Unread => threads.sort_by_key(|thread| {
            let thread = summary(thread);
            (!thread.is_unread, Reverse(thread.last_message_at_ms))
        }),
    }
}

/// A search text, prepared once per list: lower case, and what `@me` means.
pub(super) struct Search<'a> {
    kind: Kind,
    people: &'a [Person],
}

enum Kind {
    /// No search: every thread.
    Everything,
    /// `@me`: threads the local person wrote in or that mention them.
    Me,
    /// `@name`: threads a person with this name wrote in or that mention them.
    Person(String),
    /// Anything else: the text is in a message, or in an author's name.
    Text(String),
}

impl<'a> Search<'a> {
    pub(super) fn new(query: &'a ThreadQuery) -> Search<'a> {
        let text = query.text.trim().to_lowercase();
        let name = text.strip_prefix('@').map(|name| name.trim().to_owned());
        let kind = match name.as_deref() {
            _ if text.is_empty() => Kind::Everything,
            Some("me") => Kind::Me,
            Some(name) if !name.is_empty() => Kind::Person(name.to_owned()),
            _ => Kind::Text(text),
        };
        Search { kind, people: &query.people }
    }

    /// Whether the search finds `thread`.
    pub(super) fn matches(&self, thread: &CommentThread) -> bool {
        match &self.kind {
            Kind::Everything => true,
            Kind::Me => is_mine(thread) || self.mentions(thread, &self.local_name().to_lowercase()),
            Kind::Person(name) => self.is_by(thread, name) || self.mentions(thread, name),
            Kind::Text(text) => self.is_by(thread, text) || says(thread, text),
        }
    }

    /// The local person's name, as the people list has it.
    fn local_name(&self) -> &str {
        let local = self.people.iter().find(|person| person.id == PersonId::LOCAL);
        local.map_or("Me", |person| person.name.as_str())
    }

    /// Whether a message of `thread` was written by someone whose name holds `name` (already lower case).
    fn is_by(&self, thread: &CommentThread, name: &str) -> bool {
        thread.messages.iter().any(|message| shown_name(&message.posted.by, self.people).contains(name))
    }

    /// Whether a message of `thread` mentions someone whose name holds `name` (already lower case).
    fn mentions(&self, thread: &CommentThread, name: &str) -> bool {
        let mut mentions = thread.messages.iter().flat_map(|message| crate::people::mention_names(&message.text));
        mentions.any(|mention| mention.to_lowercase().contains(name))
    }
}

/// The name an author is shown with, in lower case.
fn shown_name(author: &Author, people: &[Person]) -> String {
    author_name(author, people).to_lowercase()
}

/// Whether a message of `thread` says `text` (already lower case), markup aside.
fn says(thread: &CommentThread, text: &str) -> bool {
    thread.messages.iter().any(|message| crate::richtext::plain_text(&message.text).to_lowercase().contains(text))
}
