//! Cards that size themselves to their content take that size before the picture is drawn, as the app gives it when
//! it shows the board: a note asks for the height its words need while it paints, and the command that applies it
//! stacks the wall again. Without this, a note an agent made with a guessed size would show cut-off words here and
//! the right size to the user.
//!
//! Only notes do it. A media card keeps the size it was imported or cropped at.

use super::look::{BODY_LINE, PADDING};
use super::rich::{self, RichStyle};
use crate::model::{Document, Item, ItemKind};
use crate::wall;

/// A note is never shorter than this (world units, as in the app).
const MIN_NOTE_HEIGHT: f32 = 48.0;
/// A note's height snaps to this grid, as in the app.
const HEIGHT_GRID: f32 = 4.0;
/// What the footer of label and reaction chips adds under a note's words: a gap and a chip.
const FOOTER_HEIGHT: f32 = 28.0;
/// A change smaller than this is not one: float noise from measuring.
const SAME_HEIGHT: f32 = 0.5;

/// Sets every note to the height its words need (around its centre, as the app grows it), then stacks the walls
/// again when a note changed.
pub(super) fn fit_notes(doc: &mut Document) {
    let mut has_changed = false;
    for item in &mut doc.items {
        let ItemKind::Note { text } = &item.kind else { continue };
        if item.is_hidden {
            continue;
        }
        let width = (item.transform.size.x - PADDING * 2.0).max(1.0);
        let rows = rich::layout(text, width, &RichStyle::body(item.style.text_color));
        let height = note_height(rich::height_of(&rows).max(BODY_LINE) + footer_height(item));
        if (height - item.transform.size.y).abs() > SAME_HEIGHT {
            item.transform.size.y = height;
            has_changed = true;
        }
    }
    if has_changed {
        wall::layout(doc);
    }
}

/// The room a card's footer of label and reaction chips takes under its content (world units): none without any.
pub(super) fn footer_height(item: &Item) -> f32 {
    if item.labels.is_empty() && item.reactions.is_empty() {
        0.0
    } else {
        FOOTER_HEIGHT
    }
}

/// A note's height for words `text_height` high: padding around them, on the grid, never below the minimum.
fn note_height(text_height: f32) -> f32 {
    let padded = text_height + PADDING * 2.0;
    ((padded / HEIGHT_GRID).ceil() * HEIGHT_GRID).max(MIN_NOTE_HEIGHT)
}
