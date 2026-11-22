//! The title the app suggests for a to-do list that has none (DR5.13.3): the word most of its tasks share.

use super::TodoList;
use crate::richtext::plain_text;
use std::collections::HashMap;

/// A list gets a suggestion once it has this many tasks.
// ponytail: 3 is my threshold for "several tasks" (the spec says "varias"); tune it with the owner.
pub const SUGGEST_TITLE_AFTER: usize = 3;
/// Shorter words are never suggested ("to", "de", "a").
const MIN_WORD_CHARS: usize = 3;
/// Words that appear in many tasks but say nothing about the list.
// ponytail: English and Spanish, the two languages the owner writes in; other languages get no filtering.
const STOP_WORDS: &[&str] = &[
    "the", "and", "for", "with", "from", "into", "onto", "that", "this", "then", "than", "but", "not", "all", "any",
    "our", "your", "their", "its", "are", "was", "will", "can", "get", "new", "los", "las", "del", "con", "para",
    "por", "una", "uno", "unos", "unas", "que", "como", "más", "sin", "sobre", "entre", "todo", "toda", "todos",
];

/// What is known about one word over the list's tasks.
#[derive(Default)]
struct WordStats {
    /// Tasks the word appears in.
    task_count: usize,
    /// It appears somewhere other than a task's first word. First words are mostly verbs ("Buy", "Call").
    is_ever_inside: bool,
    /// Order of first appearance, for ties.
    first_seen: usize,
}

impl TodoList {
    /// The suggested title, or `None` when the list has a title, has fewer than [`SUGGEST_TITLE_AFTER`] tasks, or
    /// no word is shared by two tasks. The word is capitalized: "pumpkins" becomes "Pumpkins".
    pub fn suggested_title(&self) -> Option<String> {
        if !self.title.trim().is_empty() || self.tasks.len() < SUGGEST_TITLE_AFTER {
            return None;
        }
        let mut stats: HashMap<String, WordStats> = HashMap::new();
        for task in &self.tasks {
            let mut seen_in_task: Vec<String> = Vec::new();
            for (position, word) in words(&plain_text(&task.text)).into_iter().enumerate() {
                let next_order = stats.len();
                let new_word = || WordStats { first_seen: next_order, ..Default::default() };
                let entry = stats.entry(word.clone()).or_insert_with(new_word);
                entry.is_ever_inside |= position > 0;
                if !seen_in_task.contains(&word) {
                    entry.task_count += 1;
                    seen_in_task.push(word);
                }
            }
        }
        // Most tasks first, then a word inside the tasks over a leading verb, then the longer word, then the earlier.
        let rank = |(text, word): &(String, WordStats)| {
            (word.task_count, word.is_ever_inside, text.chars().count(), usize::MAX - word.first_seen)
        };
        let (best, _) = stats.into_iter().filter(|(_, word)| word.task_count >= 2).max_by_key(rank)?;
        Some(capitalize(&best))
    }
}

/// Lowercase words of `text` worth suggesting, in order.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|word| word.chars().count() >= MIN_WORD_CHARS)
        .filter(|word| !word.chars().all(|c| c.is_ascii_digit()))
        .filter(|word| !STOP_WORDS.contains(&word.as_str()))
        .collect()
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::Task;
    use super::*;

    fn list(texts: &[&str]) -> TodoList {
        let tasks = texts.iter().map(|text| Task { text: (*text).into(), ..Default::default() }).collect();
        TodoList { title: String::new(), tasks }
    }

    #[test]
    fn the_word_most_tasks_share_is_suggested_over_leading_verbs() {
        let tasks = list(&["Buy candles", "Buy **pumpkins**", "Carve pumpkins", "Call the florist"]);
        assert_eq!(tasks.suggested_title().as_deref(), Some("Pumpkins"));
    }

    #[test]
    fn short_lists_titled_lists_and_lists_without_a_shared_word_get_no_suggestion() {
        assert_eq!(list(&["Fog machine", "Fog juice"]).suggested_title(), None);
        let mut titled = list(&["Fog machine", "Fog juice", "Fog fan"]);
        assert_eq!(titled.suggested_title().as_deref(), Some("Fog"));
        titled.title = "Effects".into();
        assert_eq!(titled.suggested_title(), None);
        assert_eq!(list(&["Candles", "Bats", "Cobwebs"]).suggested_title(), None);
    }

    #[test]
    fn stop_words_numbers_and_short_words_are_never_suggested() {
        assert_eq!(list(&["Print the 100 flyers", "Fold the 100 menus", "Call the DJ at 10"]).suggested_title(), None);
        let spanish = list(&["Comprar las velas", "Encender las velas", "Apagar luces"]);
        assert_eq!(spanish.suggested_title().as_deref(), Some("Velas"));
    }
}
