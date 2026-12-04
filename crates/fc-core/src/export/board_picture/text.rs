//! Text in the board picture: measured with the faces the picture is drawn with (`crate::text_metrics`), so a line
//! breaks where the picture breaks it. Words are cut to a width with "…", wrapped into lines, and given the baseline
//! that puts them in the middle of their line box. The laid-out rich text of notes and pages is `rich.rs`.

use crate::text_metrics::{self, TextSetting};

pub(super) const REGULAR: u16 = 400;
pub(super) const MEDIUM: u16 = 500;
pub(super) const SEMIBOLD: u16 = 600;
/// The family code is set in.
pub(super) const MONO_FAMILY: &str = "Geist Mono";

/// Inter's ascent and the height of its content area, as shares of the font size: they put a baseline so the text
/// sits in the middle of its line box.
const ASCENT: f32 = 0.969;
const CONTENT_HEIGHT: f32 = 1.21;
/// Characters of one text the picture lays out. A card shows far fewer, and a text of a million characters must not
/// make the picture slow.
pub(super) const MAX_LAYOUT_CHARS: usize = 4_000;
const ELLIPSIS: char = '…';

/// The first [`MAX_LAYOUT_CHARS`] characters of `text`.
pub(super) fn capped(text: &str) -> &str {
    match text.char_indices().nth(MAX_LAYOUT_CHARS) {
        Some((end, _)) => &text[..end],
        None => text,
    }
}

/// The y of a baseline that puts text of `size` in the middle of a line box of `line_height` starting at `top`.
pub(super) fn baseline(top: f32, line_height: f32, size: f32) -> f32 {
    top + (line_height - size * CONTENT_HEIGHT) * 0.5 + size * ASCENT
}

fn setting(size: f32, weight: u16, family: Option<&str>) -> TextSetting<'_> {
    TextSetting {
        family,
        weight,
        font_size: size,
        letter_spacing: 0.0,
        line_height: size * 1.2,
    }
}

/// How wide `text` is on one line (world units).
pub(super) fn width_of(text: &str, size: f32, weight: u16, family: Option<&str>) -> f32 {
    text_metrics::measure(text, &setting(size, weight, family), None).width
}

/// `text` broken into lines no wider than `width`, at spaces, and between letters inside a word wider than that.
pub(super) fn wrap(text: &str, size: f32, weight: u16, family: Option<&str>, width: f32) -> Vec<String> {
    let setting = setting(size, weight, family);
    text_metrics::measure(capped(text), &setting, Some(width.max(size))).lines
}

/// The first line of `text` on one line no wider than `width`: cut with "…" when it doesn't fit.
pub(super) fn cut(text: &str, size: f32, weight: u16, family: Option<&str>, width: f32) -> String {
    let line = capped(text).lines().next().unwrap_or_default().trim();
    if width_of(line, size, weight, family) <= width {
        return line.to_owned();
    }
    let characters: Vec<char> = line.chars().collect();
    let with_ellipsis = |count: usize| {
        let mut shown: String = characters[..count].iter().collect();
        shown = shown.trim_end().to_owned();
        shown.push(ELLIPSIS);
        shown
    };
    // The longest prefix that still fits with the ellipsis; the width grows with the length, so search by halving.
    let (mut fits, mut too_long) = (0, characters.len());
    while fits + 1 < too_long {
        let middle = (fits + too_long) / 2;
        if width_of(&with_ellipsis(middle), size, weight, family) <= width {
            fits = middle;
        } else {
            too_long = middle;
        }
    }
    with_ellipsis(fits)
}

/// `text` as one line that ends with "…" and fits `width`.
pub(super) fn ending_in_ellipsis(text: &str, size: f32, weight: u16, family: Option<&str>, width: f32) -> String {
    let marked = format!("{}{ELLIPSIS}", text.trim_end());
    cut(&marked, size, weight, family, width)
}
