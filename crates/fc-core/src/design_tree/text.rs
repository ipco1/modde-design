//! How a Design text label measures and wraps (`text_metrics.rs` with the label's family, weight, size, letter
//! spacing and line height), and how its box follows its text by its resizing mode: auto width hugs the text, auto
//! height (fixed width) wraps at the width and takes the text's height, fixed keeps the box.
//!
//! The SVG export and `design_check` use the same [`lines`], so what is measured is what is drawn and checked.

use crate::math::v2;
use crate::model::{Item, ItemKind};
use crate::text_metrics::{self, Measured, TextSetting};
use crate::typography::TextResize;

/// Smallest side a measured label gets (world units), so an empty label can still be picked.
pub const MIN_SIDE: f32 = 1.0;

/// The label's text as plain lines, cased, before wrapping.
fn plain(item: &Item) -> Option<String> {
    let ItemKind::Text { text, .. } = &item.kind else { return None };
    let typography = item.typeface.as_ref().map(|typeface| typeface.typography.case).unwrap_or_default();
    Some(crate::typography::apply_case(&crate::richtext::plain_text(text), typography))
}

/// How the label's text is set, in world units.
pub fn setting(item: &Item) -> Option<TextSetting<'_>> {
    let ItemKind::Text { font_size, .. } = &item.kind else { return None };
    let typeface = item.typeface.as_ref();
    let weight = typeface.map_or(crate::typeface::DEFAULT_WEIGHT, |typeface| typeface.weight);
    let typography = typeface.map(|typeface| &typeface.typography);
    let line_height_ratio = typography
        .and_then(|typography| typography.line_height_percent)
        .map_or(text_metrics::DEFAULT_LINE_HEIGHT, |percent| percent / 100.0);
    let letter_spacing = typography.map_or(0.0, |typography| typography.letter_spacing_percent) / 100.0 * font_size;
    Some(TextSetting {
        family: typeface.and_then(|typeface| typeface.family.as_deref()),
        weight,
        font_size: *font_size,
        letter_spacing,
        line_height: line_height_ratio * font_size,
    })
}

/// The label's resizing mode.
pub fn resize(item: &Item) -> TextResize {
    item.typeface.as_ref().map(|typeface| typeface.typography.resize).unwrap_or_default()
}

/// The label measured as it is drawn: wrapped at its width unless it grows with its text. `None` for other kinds.
pub fn measure(item: &Item) -> Option<Measured> {
    let text = plain(item)?;
    let setting = setting(item)?;
    let wrap_width = match resize(item) {
        TextResize::AutoWidth => None,
        TextResize::AutoHeight | TextResize::Fixed => Some(item.transform.size.x),
    };
    Some(text_metrics::measure(&text, &setting, wrap_width))
}

/// The lines the label draws (wrapped, before truncation). Empty for other kinds.
pub fn lines(item: &Item) -> Vec<String> {
    measure(item).map(|measured| measured.lines).unwrap_or_default()
}

/// Sizes the label's box to its text by its resizing mode, keeping its top-left corner. Returns whether it changed.
pub fn fit(item: &mut Item) -> bool {
    let Some(measured) = measure(item) else { return false };
    let size = item.transform.size;
    let fitted = match resize(item) {
        TextResize::AutoWidth => v2(measured.width.ceil().max(MIN_SIDE), measured.height.max(MIN_SIDE)),
        TextResize::AutoHeight => v2(size.x, measured.height.max(MIN_SIDE)),
        TextResize::Fixed => return false,
    };
    if (fitted - size).length() < 0.01 {
        return false;
    }
    let corner = item.transform.pos - size * 0.5;
    item.transform.size = fitted;
    item.transform.pos = corner + fitted * 0.5;
    true
}
