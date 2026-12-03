//! The words of an item's text that a comment thread is about (DR10.5.1: a comment on a text range).
//!
//! A thread anchored to a note or a text card can quote some of its words. What is saved is the words themselves and
//! where they began when the thread was made, not offsets that every edit has to keep in step. Whoever edits the text
//! (the user typing, an agent, later another replica) doesn't need to know comments exist, and [`quote_range`] finds
//! the words again whenever they are needed: the nearest copy of them to where they began. A thread whose words were
//! edited away keeps its item and its quote, and marks nothing.

use crate::command::CommandError;
use crate::model::{Document, Id, ItemKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::Range;

/// Longest quote, in characters. The app quotes the first characters of a longer selection.
pub const MAX_QUOTE_CHARS: usize = 500;

/// The words a comment thread is about.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TextQuote {
    /// The words, copied exactly from the item's text as `board_read` shows it, Markdown marks included (`**too
    /// dark**` is quoted with its asterisks, or as `too dark` inside them). Spaces and line breaks at either end are
    /// dropped. At most 500 characters.
    pub text: String,
    /// Where the words begin, in characters from the start of the item's text. Leave out to take the first place
    /// the words appear. The thread keeps the place the words really begin at; if the text changes later, the
    /// thread follows the copy of the words nearest to that place.
    #[serde(default)]
    pub start: usize,
}

/// The text of a note or a text card, the items a comment can quote. Other kinds have no single text to point at.
// ponytail: pages (their editor is a separate window) and guide steps can't be quoted yet; add them here, and the
// editor that shows them marks the range like `canvas/comment_quotes.rs` does for notes.
pub fn quotable_text(kind: &ItemKind) -> Option<&str> {
    if let ItemKind::Note { text } | ItemKind::Text { text, .. } = kind { Some(text) } else { None }
}

/// Where `quote` is in `text` now, as a range of characters: the place the words appear nearest to where they began
/// (the earlier one when two are as near). `None` when the words are not in the text any more, or are longer than
/// a quote may be (only a hand-edited file holds one).
// ponytail: copies that overlap ("aa" in "aaa") count once; a quote of one repeated letter may mark the copy next to
// the one that was selected.
pub fn quote_range(text: &str, quote: &TextQuote) -> Option<Range<usize>> {
    let word_chars = quote.text.chars().take(MAX_QUOTE_CHARS + 1).count();
    if word_chars == 0 || word_chars > MAX_QUOTE_CHARS {
        return None;
    }
    let mut nearest: Option<usize> = None;
    let mut chars_before = 0;
    let mut scanned_to = 0;
    for (at, _) in text.match_indices(quote.text.as_str()) {
        // `at` and `scanned_to` come from `text` itself, so both are character boundaries.
        chars_before += text[scanned_to..at].chars().count();
        scanned_to = at;
        if nearest.is_none_or(|best| chars_before.abs_diff(quote.start) < best.abs_diff(quote.start)) {
            nearest = Some(chars_before);
        }
        // The copies come in order: after the first one at or past the start, each is farther.
        if chars_before >= quote.start {
            break;
        }
    }
    nearest.map(|start| start..start + word_chars)
}

/// The quote to save for `quote` on `target`: refused when it is blank, too long, or not in the item's text. Spaces
/// at its ends are dropped, and `start` is the place its words really begin.
pub(super) fn checked_quote(doc: &Document, target: Id, quote: &TextQuote) -> Result<TextQuote, CommandError> {
    let Some(item) = doc.item(target) else {
        return Err(CommandError(format!("item {target} does not exist on this board")));
    };
    let words = quote.text.trim();
    check_words(words)?;
    let Some(text) = quotable_text(&item.kind) else {
        let label = item.kind.label();
        return Err(CommandError(format!("a {label} has no text to quote: quote the words of a note or a text card")));
    };
    let leading_chars = quote.text.chars().take_while(|character| character.is_whitespace()).count();
    let asked = TextQuote { text: words.to_owned(), start: quote.start.saturating_add(leading_chars) };
    match quote_range(text, &asked) {
        Some(range) => Ok(TextQuote { start: range.start, ..asked }),
        None => Err(CommandError(format!(
            "those words are not in item {target}'s text: copy them exactly as the text has them, \
             Markdown marks included"
        ))),
    }
}

/// A quote needs words, and not a page of them.
pub(super) fn check_words(words: &str) -> Result<(), CommandError> {
    if words.trim().is_empty() {
        return Err(CommandError("a quote needs words".to_owned()));
    }
    if words.chars().take(MAX_QUOTE_CHARS + 1).count() > MAX_QUOTE_CHARS {
        return Err(CommandError(format!("a quote is at most {MAX_QUOTE_CHARS} characters")));
    }
    Ok(())
}

/// The words one open thread is about, found in the text now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuoteMark {
    /// The thread's comment card.
    pub thread: Id,
    /// The words, as characters of the item's text.
    pub range: Range<usize>,
}

/// The words the open threads of each item are about (DR10.5.1), as ranges of characters of the item's text, sorted
/// by where they start. Resolved threads, words that were edited away and items without a text are left out. The
/// canvas marks these ranges; it asks again only when the board changes.
pub fn open_quote_marks(doc: &Document) -> BTreeMap<Id, Vec<QuoteMark>> {
    let mut wanted: Vec<(Id, Id, &TextQuote)> = Vec::new();
    for item in &doc.items {
        let ItemKind::Comment(thread) = &item.kind else { continue };
        if let Some((target, quote)) = thread.anchored_quote()
            && !thread.is_resolved
        {
            wanted.push((item.id, target, quote));
        }
    }
    // Most boards have no quoted thread: they stop here without reading a single text.
    if wanted.is_empty() {
        return BTreeMap::new();
    }
    // The text of each quoted item, found in one pass over the board; `texts[n]` belongs to `targets[n]`.
    let mut targets: Vec<Id> = wanted.iter().map(|(_, target, _)| *target).collect();
    targets.sort_unstable();
    targets.dedup();
    let mut texts: Vec<Option<&str>> = vec![None; targets.len()];
    for item in &doc.items {
        if let Ok(slot) = targets.binary_search(&item.id)
            && texts[slot].is_none()
        {
            texts[slot] = quotable_text(&item.kind);
        }
    }
    let mut marks: BTreeMap<Id, Vec<QuoteMark>> = BTreeMap::new();
    for (thread, target, quote) in wanted {
        let Ok(slot) = targets.binary_search(&target) else { continue };
        let Some(text) = texts[slot] else { continue };
        if let Some(range) = quote_range(text, quote) {
            marks.entry(target).or_default().push(QuoteMark { thread, range });
        }
    }
    for list in marks.values_mut() {
        list.sort_by_key(|mark| (mark.range.start, mark.range.end, mark.thread));
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::comment::CommentThread;
    use crate::math::{V2, v2};

    fn quote(text: &str, start: usize) -> TextQuote {
        TextQuote { text: text.to_owned(), start }
    }

    #[test]
    fn a_quote_is_found_where_it_began() {
        assert_eq!(quote_range("too dark for the cover", &quote("dark", 4)), Some(4..8));
        assert_eq!(quote_range("too dark for the cover", &quote("too dark for the cover", 0)), Some(0..22));
    }

    #[test]
    fn with_several_copies_the_one_nearest_to_where_it_began_wins_and_a_tie_goes_to_the_earlier() {
        let text = "ab ab ab ab";
        assert_eq!(quote_range(text, &quote("ab", 0)), Some(0..2));
        assert_eq!(quote_range(text, &quote("ab", 7)), Some(6..8), "the copy at 6 is nearer to 7 than the one at 9");
        assert_eq!(quote_range(text, &quote("ab", 40)), Some(9..11), "far past the end, the last copy");
        assert_eq!(quote_range(text, &quote("ab", 4)), Some(3..5), "3 and 6 are not equally near: 3 is");
        assert_eq!(quote_range("ab xx ab", &quote("ab", 3)), Some(0..2), "as near on both sides: the earlier");
    }

    #[test]
    fn a_quote_follows_its_words_when_the_text_before_them_changes() {
        let quote = quote("dark", 4);
        assert_eq!(quote_range("too dark", &quote), Some(4..8));
        assert_eq!(quote_range("much too dark", &quote), Some(9..13));
        assert_eq!(quote_range("far too bright", &quote), None, "words edited away mark nothing");
    }

    #[test]
    fn a_quote_counts_characters_not_bytes() {
        let text = "ñandú oscuro, ñandú claro";
        assert_eq!(quote_range(text, &quote("claro", 0)), Some(20..25));
        assert_eq!(quote_range(text, &quote("ñandú", 8)), Some(14..19), "the second copy is nearer to 8");
        assert_eq!(quote_range("😀 a 😀", &quote("😀", 5)), Some(4..5));
    }

    #[test]
    fn an_empty_quote_a_long_one_or_a_start_past_the_end_never_panic() {
        assert_eq!(quote_range("text", &quote("", 0)), None);
        assert_eq!(quote_range("", &quote("x", 0)), None);
        assert_eq!(quote_range("ab", &quote("abc", 0)), None);
        assert_eq!(quote_range("ab", &quote("b", usize::MAX)), Some(1..2));
        assert_eq!(quote_range("é", &quote("é", usize::MAX)), Some(0..1));
    }

    #[test]
    fn a_stored_quote_longer_than_a_quote_may_be_marks_nothing() {
        let long = "x".repeat(MAX_QUOTE_CHARS + 1);
        assert_eq!(quote_range(&long, &quote(&long, 0)), None, "a hand-edited file can't make the scan slow");
        let longest = "x".repeat(MAX_QUOTE_CHARS);
        assert_eq!(quote_range(&longest, &quote(&longest, 0)), Some(0..MAX_QUOTE_CHARS));
    }

    #[test]
    fn only_notes_and_text_cards_have_words_to_quote() {
        assert_eq!(quotable_text(&ItemKind::Note { text: "Bat".into() }), Some("Bat"));
        assert_eq!(quotable_text(&ItemKind::Text { text: "Title".into(), font_size: 24.0 }), Some("Title"));
        assert_eq!(quotable_text(&ItemKind::Wall { title: "Refs".into() }), None);
        assert_eq!(quotable_text(&ItemKind::Ellipse), None);
    }

    #[test]
    fn a_checked_quote_takes_the_place_its_words_really_begin_at() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "too dark, too dark".into() }, V2::ZERO, v2(100.0, 100.0));
        assert_eq!(checked_quote(&doc, note, &quote("dark", 0)).unwrap(), quote("dark", 4));
        assert_eq!(checked_quote(&doc, note, &quote("dark", 13)).unwrap(), quote("dark", 14), "the nearest copy");
    }

    #[test]
    fn a_checked_quote_drops_the_spaces_at_its_ends_and_keeps_the_place_of_the_words() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "ab    ab".into() }, V2::ZERO, v2(100.0, 100.0));
        // The selection began at character 2, on the first of four spaces: the words begin at 6, not at 0.
        let asked = quote("    ab \n", 2);
        assert_eq!(checked_quote(&doc, note, &asked).unwrap(), quote("ab", 6));
    }

    #[test]
    fn a_quote_is_refused_when_blank_too_long_missing_or_on_an_item_with_no_text() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "too dark".into() }, V2::ZERO, v2(100.0, 100.0));
        let wall = doc.add_item(ItemKind::Wall { title: "Refs".into() }, V2::ZERO, v2(100.0, 100.0));
        assert!(checked_quote(&doc, note, &quote(" \n", 0)).is_err(), "blank");
        let long = "x".repeat(MAX_QUOTE_CHARS + 1);
        assert!(checked_quote(&doc, note, &quote(&long, 0)).is_err(), "too long");
        let message = checked_quote(&doc, note, &quote("bright", 0)).unwrap_err().to_string();
        assert!(message.contains("not in item"), "{message}");
        let message = checked_quote(&doc, wall, &quote("Refs", 0)).unwrap_err().to_string();
        assert!(message.contains("no text to quote"), "{message}");
        assert!(checked_quote(&doc, 999, &quote("dark", 0)).is_err(), "a missing item");
    }

    #[test]
    fn open_quote_marks_skip_resolved_threads_words_that_are_gone_and_items_without_text() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "too dark and too small".into() }, V2::ZERO, v2(100.0, 100.0));
        let wall = doc.add_item(ItemKind::Wall { title: "Refs".into() }, V2::ZERO, v2(100.0, 100.0));
        let thread = |anchor: Id, words: &str, start: usize, is_resolved: bool| {
            let quote = Some(quote(words, start));
            ItemKind::Comment(CommentThread { anchor: Some(anchor), quote, is_resolved, ..Default::default() })
        };
        let small = doc.add_item(thread(note, "small", 17, false), V2::ZERO, v2(10.0, 10.0));
        let dark = doc.add_item(thread(note, "dark", 4, false), V2::ZERO, v2(10.0, 10.0));
        let dark_again = doc.add_item(thread(note, "dark", 4, false), V2::ZERO, v2(10.0, 10.0));
        doc.add_item(thread(note, "and", 9, true), V2::ZERO, v2(10.0, 10.0));
        doc.add_item(thread(note, "bright", 0, false), V2::ZERO, v2(10.0, 10.0));
        doc.add_item(thread(wall, "Refs", 0, false), V2::ZERO, v2(10.0, 10.0));
        let marks = open_quote_marks(&doc);
        let mark = |thread: Id, range: Range<usize>| QuoteMark { thread, range };
        let expected = vec![mark(dark, 4..8), mark(dark_again, 4..8), mark(small, 17..22)];
        assert_eq!(marks, BTreeMap::from([(note, expected)]), "sorted by place, one mark for each open thread");
    }

    #[test]
    fn a_quote_on_a_thread_with_no_item_marks_nothing() {
        let mut doc = Document::default();
        doc.add_item(ItemKind::Note { text: "too dark".into() }, V2::ZERO, v2(100.0, 100.0));
        let free = CommentThread { quote: Some(quote("dark", 4)), ..Default::default() };
        doc.add_item(ItemKind::Comment(free), V2::ZERO, v2(10.0, 10.0));
        assert!(open_quote_marks(&doc).is_empty(), "a quote belongs to the item the thread is anchored to");
    }

    #[test]
    fn a_board_with_no_quoted_thread_reads_no_text() {
        let mut doc = Document::default();
        doc.add_item(ItemKind::Note { text: "too dark".into() }, V2::ZERO, v2(100.0, 100.0));
        let on_the_item = CommentThread { anchor: Some(1), ..Default::default() };
        doc.add_item(ItemKind::Comment(on_the_item), V2::ZERO, v2(10.0, 10.0));
        assert!(open_quote_marks(&doc).is_empty());
    }
}
