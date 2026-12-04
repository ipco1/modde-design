//! What the canvas draws for the comment threads of the open board that has to be worked out from the board
//! (DR10.5.1, DR10.5.5): how many open threads each item has, the words they quote and the places they point at.
//!
//! The board is read again only when it changes (`doc_revision`), never per frame, and a board with no thread costs
//! one pass over its items. The painters then look an item up in a map: the pins in `comment_pins.rs`, the marks
//! inside notes in `comment_quotes.rs`.

use fc_core::kinds::comment::{QuoteMark, SpotMark, open_counts, open_quote_marks, open_spots};
use fc_core::{BoardId, Document, Id};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The open threads of the board, for as long as the board stays as it is.
#[derive(Default)]
pub struct ThreadMarks {
    key: Option<(BoardId, u64)>,
    counts: BTreeMap<Id, usize>,
    quotes: Arc<BTreeMap<Id, Vec<QuoteMark>>>,
    spots: BTreeMap<Id, Vec<SpotMark>>,
}

impl ThreadMarks {
    /// Reads the board's threads again if the board changed since the last call. `revision` is the app's
    /// `doc_revision`; a board that is another one counts as changed.
    pub fn refresh(&mut self, doc: &Document, board: BoardId, revision: u64) {
        if self.key == Some((board, revision)) {
            return;
        }
        self.key = Some((board, revision));
        self.counts = open_counts(doc);
        self.quotes = Arc::new(open_quote_marks(doc));
        self.spots = open_spots(doc);
    }

    /// How many open threads each item has, for the items that have any. The pins read `inbox::pin_info` instead
    /// (it knows the person's read marks); the tests check the counts against the quotes and spots.
    #[cfg(test)]
    pub fn counts(&self) -> &BTreeMap<Id, usize> {
        &self.counts
    }

    /// The words the open threads quote, per item, shared with the card painters.
    pub fn quotes(&self) -> &Arc<BTreeMap<Id, Vec<QuoteMark>>> {
        &self.quotes
    }

    /// The places the open threads point at, per item.
    pub fn spots(&self) -> &BTreeMap<Id, Vec<SpotMark>> {
        &self.spots
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::ItemKind;
    use fc_core::kinds::comment::{CommentThread, Spot, TextQuote};
    use fc_core::{V2, v2};

    fn thread(doc: &mut Document, item: Id, is_resolved: bool, quote: Option<TextQuote>, spot: Option<Spot>) -> Id {
        let thread = CommentThread { anchor: Some(item), is_resolved, quote, spot, ..Default::default() };
        doc.add_item(ItemKind::Comment(thread), V2::ZERO, v2(280.0, 120.0))
    }

    #[test]
    fn the_threads_are_read_again_only_when_the_board_changes() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "Bat".into() }, V2::ZERO, v2(100.0, 100.0));
        let mut marks = ThreadMarks::default();
        marks.refresh(&doc, 1, 1);
        assert!(marks.counts().is_empty());
        thread(&mut doc, note, false, None, None);
        marks.refresh(&doc, 1, 1);
        assert!(marks.counts().is_empty(), "same revision: what was read stands");
        marks.refresh(&doc, 1, 2);
        assert_eq!(marks.counts().get(&note), Some(&1));
        marks.refresh(&Document::default(), 2, 2);
        assert!(marks.counts().is_empty(), "another board is read from scratch");
    }

    #[test]
    fn counts_quotes_and_spots_cover_every_open_thread_of_an_item() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "too dark".into() }, V2::ZERO, v2(100.0, 100.0));
        let quote = TextQuote { text: "dark".into(), start: 4 };
        let words = thread(&mut doc, note, false, Some(quote), None);
        let place = thread(&mut doc, note, false, None, Some(Spot { x: 0.5, y: 0.5 }));
        thread(&mut doc, note, false, None, None);
        thread(&mut doc, note, true, None, Some(Spot { x: 0.1, y: 0.1 }));
        let mut marks = ThreadMarks::default();
        marks.refresh(&doc, 1, 1);
        assert_eq!(marks.counts().get(&note), Some(&3), "the resolved one doesn't count");
        let quoted: Vec<Id> = marks.quotes()[&note].iter().map(|mark| mark.thread).collect();
        assert_eq!(quoted, vec![words]);
        let placed: Vec<Id> = marks.spots()[&note].iter().map(|mark| mark.thread).collect();
        assert_eq!(placed, vec![place]);
    }
}
