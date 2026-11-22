//! Rich text for the page and comment cards: display layouts and word counts, cached in egui's memory so a board
//! of many pages and threads parses and lays out each text once, not every frame.
//!
//! Layouts go through a `richtext::cache::LayoutCache` of their own, with its budget and eviction. Word counts use
//! an egui `FrameCache`: an entry not drawn in a frame is dropped, so a culled card costs nothing.
// ponytail: these cards keep their own layout cache until the canvas hands every card the app's shared one; then
// `layout` calls that instead.

use crate::richtext::cache::LayoutCache;
use crate::richtext::layout::{LayoutParams, RichLayout};
use eframe::egui::{self, mutex::Mutex};
use fc_core::richtext::RichText;
use std::sync::Arc;

/// Source bytes the cards' layout cache keeps. Page previews are cut to `PREVIEW_MAX_BYTES` and comments are
/// short, so 200 pages and 100 threads at two zoom steps fit. At about 170 B per laid-out character (see
/// `richtext::cache`), this is about 25 MB.
const CACHED_BYTES: usize = 150_000;
/// Entries kept, whatever their size.
const CACHED_ENTRIES: usize = 1_024;

/// The display layout of `source` (a card's rich text) at `params`.
pub fn layout(ctx: &egui::Context, source: &str, params: &LayoutParams) -> Arc<RichLayout> {
    let cache = ctx.data_mut(|data| {
        let id = egui::Id::unique("fc-card-text-layouts");
        data.get_temp_mut_or_insert_with(id, || Arc::new(Mutex::new(LayoutCache::with_budget(CACHED_BYTES, CACHED_ENTRIES))))
            .clone()
    });
    cache.lock().get(ctx, source, params)
}

/// Words a reader sees in `source` (Markdown), counted once while the card stays on screen.
pub fn word_count(ctx: &egui::Context, source: &str) -> usize {
    ctx.memory_mut(|memory| *memory.caches.cache::<WordCounts>().get(source))
}

#[derive(Default)]
struct WordCounter;

impl egui::cache::ComputerMut<&str, usize> for WordCounter {
    fn compute(&mut self, source: &str) -> usize {
        RichText::parse(source).word_count()
    }
}

type WordCounts = egui::cache::FrameCache<usize, WordCounter>;

/// The first lines of `source`, at most `max_bytes` long, cut at a line break when there is one (a preview only
/// shows the start, and laying out a whole long page for it would cost the whole page).
pub fn start_of(source: &str, max_bytes: usize) -> &str {
    if source.len() <= max_bytes {
        return source;
    }
    let cut = &source[..source.floor_char_boundary(max_bytes)];
    match cut.rfind('\n') {
        Some(line_end) if line_end > 0 => &cut[..line_end],
        _ => cut,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_of_a_long_text_ends_at_a_line_break_within_the_budget() {
        assert_eq!(start_of("short", 100), "short");
        assert_eq!(start_of("one\ntwo\nthree", 9), "one\ntwo");
        assert_eq!(start_of("ééé", 3), "é", "never inside a character");
    }
}
