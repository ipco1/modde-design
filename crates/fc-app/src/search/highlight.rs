//! The matching words inside a card (DR12.1.4): a background behind every word of the query, on the cards the find
//! bar matched and on the result that was just opened.
//!
//! Once per frame [`publish`] says which words to mark and on which items (egui's memory holds it for the card
//! painters, which have no access to the app). A card that shows rich text asks [`words_in`] for its item and paints
//! [`paint_words`] under its text: the words are found in the text as laid out, so the marks line up with what is
//! on screen whatever the Markdown around it. Only cards that match cost anything, and only while a search is
//! marking.
//!
//! The marks use the same folding as the search (case and accents ignored) and the same words as the results'
//! snippets (`fc_core::search::query_terms`).

use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Galley, Painter, Pos2, Rect};
use fc_core::Id;
use fc_core::search::fold::{fold, original_range};
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

/// Words marked in one card, at most, so a card full of the word costs the same as one with a few.
const MAX_MARKS_PER_CARD: usize = 64;
/// Opacity of the mark's colour over the card.
// ponytail: the accent at 30 % behind the words; check it against the pen once search marks have a frame there.
const MARK_OPACITY: f32 = 0.3;
const MARK_RADIUS: f32 = 2.0;

/// What to mark this frame.
pub struct FrameWords {
    /// The query's words, folded.
    terms: Vec<String>,
    /// The items whose text gets marked.
    items: Arc<HashSet<Id>>,
    /// 1 while a find bar marks, fading with the ring of an opened result.
    opacity: f32,
}

fn memory_id() -> egui::Id {
    egui::Id::unique("fc-search-frame-words")
}

/// Works out what to mark this frame and leaves it in egui's memory for the cards. Call before the canvas paints.
pub fn publish(app: &FrankApp, ctx: &egui::Context) {
    let words = frame_words(app, ctx);
    ctx.data_mut(|data| match words {
        Some(words) => {
            data.insert_temp(memory_id(), Arc::new(words));
        }
        None => {
            data.remove::<Arc<FrameWords>>(memory_id());
        }
    });
}

fn frame_words(app: &FrankApp, ctx: &egui::Context) -> Option<FrameWords> {
    if let Some(find) = &app.search_ui.find
        && !find.terms().is_empty()
    {
        return Some(FrameWords { terms: find.terms().to_vec(), items: find.matched(), opacity: 1.0 });
    }
    let now = ctx.input(|input| input.time);
    let opacity = super::mark::opacity(app, now, theme::prefers_reduced_motion(ctx))?;
    let mark = app.search_ui.mark.as_ref().filter(|mark| !mark.terms.is_empty())?;
    Some(FrameWords { terms: mark.terms.clone(), items: Arc::new(HashSet::from([mark.item])), opacity })
}

/// The words to mark in `item`'s text, if a search is marking it.
pub fn words_in(ctx: &egui::Context, item: Id) -> Option<Arc<FrameWords>> {
    let words: Arc<FrameWords> = ctx.data(|data| data.get_temp(memory_id()))?;
    words.items.contains(&item).then_some(words)
}

/// Paints the marks behind `galley`, whose top-left corner is at `origin`. Call before the text itself.
pub fn paint_words(painter: &Painter, galley: &Galley, origin: Pos2, words: &FrameWords, card_opacity: f32) {
    let ranges = match_ranges(galley.text(), &words.terms);
    if ranges.is_empty() {
        return;
    }
    let color = theme::accent().gamma_multiply(MARK_OPACITY * words.opacity * card_opacity);
    for rect in range_rects(galley, &ranges) {
        painter.rect_filled(rect.translate(origin.to_vec2()), MARK_RADIUS, color);
    }
}

/// The character ranges of `text` where a term matches, sorted and merged. Case and accents don't matter.
fn match_ranges(text: &str, terms: &[String]) -> Vec<Range<usize>> {
    let folded = fold(text);
    let mut bytes: Vec<Range<usize>> = Vec::new();
    for term in terms.iter().filter(|term| !term.is_empty()) {
        for (at, _) in folded.match_indices(term.as_str()).take(MAX_MARKS_PER_CARD) {
            bytes.push(original_range(text, at..at + term.len()));
        }
    }
    bytes.sort_unstable_by_key(|range| (range.start, range.end));
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in bytes {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged.truncate(MAX_MARKS_PER_CARD);
    merged.into_iter().map(|range| chars_before(text, range.start)..chars_before(text, range.end)).collect()
}

/// How many characters come before byte offset `at` of `text`.
fn chars_before(text: &str, at: usize) -> usize {
    text.get(..at).map_or_else(|| text.chars().count(), |before| before.chars().count())
}

/// The boxes (from the galley's top-left corner) that cover `ranges` of characters, one per row they touch.
fn range_rects(galley: &Galley, ranges: &[Range<usize>]) -> Vec<Rect> {
    let mut rects = Vec::new();
    let mut row_start = 0;
    for placed in &galley.rows {
        let glyphs = &placed.row.glyphs;
        let row_end = row_start + glyphs.len();
        for range in ranges {
            let start = range.start.max(row_start);
            let end = range.end.min(row_end);
            if start >= end {
                continue;
            }
            let (Some(first), Some(last)) = (glyphs.get(start - row_start), glyphs.get(end - row_start - 1)) else {
                continue;
            };
            let left = placed.pos.x + first.pos.x;
            let right = placed.pos.x + last.pos.x + last.advance_width;
            let (top, bottom) = (placed.pos.y, placed.pos.y + placed.row.size.y);
            rects.push(Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, bottom)));
        }
        // A newline ends the paragraph and takes one character that has no glyph.
        row_start = row_end + usize::from(placed.ends_with_newline);
    }
    rects
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{FontId, text::LayoutJob};

    fn terms(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    fn galley(ctx: &egui::Context, text: &str, wrap_width: f32) -> Arc<Galley> {
        let mut galley = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let job = LayoutJob::simple(text.to_owned(), FontId::proportional(14.0), egui::Color32::BLACK, wrap_width);
            galley = Some(ui.painter().layout_job(job));
        });
        output.textures_delta.clear();
        galley.expect("the frame ran")
    }

    #[test]
    fn words_match_without_case_or_accents_and_overlaps_merge() {
        let ranges = match_ranges("Café con leche, CAFE?", &terms(&["cafe", "con"]));
        assert_eq!(ranges, vec![0..4, 5..8, 16..20]);
        let overlapping = match_ranges("forest", &terms(&["fore", "rest"]));
        assert_eq!(overlapping, vec![0..6]);
    }

    #[test]
    fn a_card_full_of_the_word_is_marked_a_bounded_number_of_times() {
        let text = "ab ".repeat(1_000);
        let ranges = match_ranges(&text, &terms(&["ab"]));
        assert_eq!(ranges.len(), MAX_MARKS_PER_CARD);
    }

    #[test]
    fn marks_count_characters_not_bytes() {
        let ranges = match_ranges("ñandú ñandú", &terms(&["nandu"]));
        assert_eq!(ranges, vec![0..5, 6..11]);
    }

    #[test]
    fn an_empty_term_or_text_marks_nothing() {
        assert!(match_ranges("", &terms(&["a"])).is_empty());
        assert!(match_ranges("some text", &terms(&[""])).is_empty());
        assert!(match_ranges("some text", &[]).is_empty());
    }

    #[test]
    fn a_word_on_one_row_gets_one_box_inside_the_row() {
        let ctx = egui::Context::default();
        let galley = galley(&ctx, "dark forest at night", 10_000.0);
        let rects = range_rects(&galley, std::slice::from_ref(&(5..11)));
        assert_eq!(rects.len(), 1);
        let row = galley.rows[0].rect();
        assert!(rects[0].left() > row.left() && rects[0].right() < row.right());
        assert_eq!((rects[0].top(), rects[0].bottom()), (row.top(), row.bottom()));
    }

    #[test]
    fn a_word_after_a_newline_is_found_on_the_next_row() {
        let ctx = egui::Context::default();
        let galley = galley(&ctx, "first line\nsecond line", 10_000.0);
        assert_eq!(galley.rows.len(), 2);
        let ranges = match_ranges(galley.text(), &terms(&["second"]));
        let rects = range_rects(&galley, &ranges);
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].top(), galley.rows[1].rect().top());
    }

    #[test]
    fn a_word_that_wraps_gets_a_box_on_each_row() {
        let ctx = egui::Context::default();
        let galley = galley(&ctx, "aaaa bbbb cccc dddd", 60.0);
        assert!(galley.rows.len() > 1, "the narrow width wraps the text");
        let whole_text = 0..galley.text().chars().count();
        let rects = range_rects(&galley, std::slice::from_ref(&whole_text));
        assert_eq!(rects.len(), galley.rows.len(), "one box per row");
    }
}
