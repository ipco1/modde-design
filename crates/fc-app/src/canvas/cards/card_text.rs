//! Rich text helpers for the page and comment cards: word counts cached while a card is on screen, and the start of
//! a long text for a preview. Their layouts go through the app's shared cache (`richtext::cache::shared_layout`),
//! like notes. A page preview lays out at most `PREVIEW_MAX_BYTES` (page.rs), so 200 previews take about 160 KB of
//! that cache's 300 KB budget at one zoom step.

use eframe::egui;
use fc_core::richtext::RichText;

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
