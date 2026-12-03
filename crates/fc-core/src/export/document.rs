//! Rich text as a document file (DR14.2): a page's title and text as PDF ([`pdf`]) or Word ([`docx`]).
//!
//! Both writers are written here, without a PDF or Word library:
//! - **PDF** needs text set in real fonts. The app's bundled faces (Inter, Geist Mono) are already compiled into
//!   fc-core for text measurement (`text_metrics.rs`), and ttf-parser reads their glyphs and advances, so the
//!   writer embeds those faces and places every word itself. A PDF library would add a second font stack.
//! - **Word** (`.docx`) is a zip of a few XML files. The `zip` crate is already in fc-core (project archives).
//!
//! What a reader sees in the app is what goes out: headings, lists with their numbers, checkboxes, quotes,
//! callouts, code, dividers, toggles (open, since paper can't fold), tables, bold, italic, underline, strike, colour,
//! highlight and web links. Mentions and hashtags are their text. A video can't play on paper: it becomes a box with
//! its caption and address.

pub mod docx;
pub mod pdf;

use crate::color::ColorRef;
use crate::color::palette::{self, Theme};
use crate::model::Rgba;
use crate::project_info::ProjectColor;
use crate::richtext::{Block, BlockKind, RichText};

/// What a document file is made from.
#[derive(Clone, Copy, Debug)]
pub struct ExportDocument<'a> {
    /// Plain text, shown as the document's title. Empty: no title.
    pub title: &'a str,
    pub text: &'a RichText,
    /// The project's colours, for `[text]{color=project-3}`.
    pub project_colors: &'a [ProjectColor],
}

/// Paper is white: colours are the light theme's.
const PAPER: Rgba = Rgba([255, 255, 255, 255]);

impl ExportDocument<'_> {
    /// A text colour, made readable on white paper.
    fn text_color(&self, color: ColorRef) -> Rgba {
        palette::readable(color.fill(Theme::Light, self.project_colors), PAPER)
    }

    /// A highlight's background on white paper.
    fn highlight_color(&self, color: ColorRef) -> Rgba {
        palette::highlight_fill(color, Theme::Light, self.project_colors)
    }
}

/// The number each block of `blocks` shows when it is a numbered item: the list's first number, counting on
/// through items at the same indent. Deeper lines don't break a list; anything else at the same or a shallower
/// indent does (the same rule as the app, `richtext::lines::list_numbers`).
fn list_numbers(blocks: &[Block]) -> Vec<Option<u32>> {
    let mut next: Vec<Option<u32>> = vec![None; usize::from(crate::richtext::MAX_INDENT) + 1];
    blocks
        .iter()
        .map(|block| {
            let level = usize::from(block.indent.min(crate::richtext::MAX_INDENT));
            for deeper in next.iter_mut().skip(level + 1) {
                *deeper = None;
            }
            match block.kind {
                BlockKind::Numbered { number, .. } => {
                    let shown = next[level].unwrap_or(number);
                    next[level] = Some(shown.saturating_add(1));
                    Some(shown)
                }
                _ => {
                    next[level] = None;
                    None
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered_items_count_on_and_restart_after_other_blocks() {
        let text = RichText::parse("3. a\n  - deep\n1. b\nbreak\n1. c");
        assert_eq!(list_numbers(&text.blocks), [Some(3), None, Some(4), None, Some(1)]);
    }
}
