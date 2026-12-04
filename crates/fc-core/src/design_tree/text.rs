//! How a Design text label measures and wraps (`text_metrics.rs` with the label's family, weight, size, letter
//! spacing and line height), and how its box follows its text by its resizing mode: auto width hugs the text, auto
//! height (fixed width) wraps at the width and takes the text's height, fixed keeps the box.
//!
//! The SVG export and `design_check` use the same [`lines`], so what is measured is what is drawn and checked.

use crate::color::palette::Theme;
use crate::math::v2;
use crate::model::{Item, ItemKind};
use crate::richtext::{Span, SpanStyle};
use crate::text_metrics::{self, Measured, TextSetting};
use crate::typography::TextResize;
use crate::Rgba;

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
    let setting = setting(item)?;
    if let Some(styled) = styled(item) {
        let lines = styled.rows.iter().map(StyledRow::text).collect();
        return Some(Measured { lines, width: styled.width, height: styled.height });
    }
    let text = plain(item)?;
    Some(text_metrics::measure(&text, &setting, wrap_width(item)))
}

/// The width the label wraps at: none when it grows with its text.
fn wrap_width(item: &Item) -> Option<f32> {
    match resize(item) {
        TextResize::AutoWidth => None,
        TextResize::AutoHeight | TextResize::Fixed => Some(item.transform.size.x),
    }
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

/// One piece of a row drawn in its own look.
#[derive(Clone, Debug, PartialEq)]
pub struct StyledPiece {
    pub text: String,
    /// World units.
    pub font_size: f32,
    pub weight: u16,
    /// The span's own family; `None` keeps the label's.
    pub family: Option<String>,
    /// The span's own letter spacing (world units); `None` keeps the label's.
    pub letter_spacing: Option<f32>,
    pub is_italic: bool,
    pub is_underlined: bool,
    pub is_struck: bool,
    /// The span's own text colour; `None` keeps the label's.
    pub color: Option<Rgba>,
}

/// One drawn row: its pieces and the distance to the next baseline.
#[derive(Clone, Debug, PartialEq)]
pub struct StyledRow {
    pub pieces: Vec<StyledPiece>,
    /// World units.
    pub line_height: f32,
}

impl StyledRow {
    /// The row's words without styling.
    pub fn text(&self) -> String {
        self.pieces.iter().map(|piece| piece.text.as_str()).collect()
    }
}

/// A label's rows when its spans are set in different looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Styled {
    pub rows: Vec<StyledRow>,
    pub width: f32,
    pub height: f32,
}

/// Whether the span looks different from plain text in a way that changes how it is set or drawn.
fn is_styled(style: &SpanStyle) -> bool {
    style.has_font_override() || style.is_bold || style.is_italic || style.is_underlined || style.is_struck
        || style.color.is_some()
}

/// The Markdown source when it holds any formatting at all (a mark, size, weight, colour, link, block style…), so
/// `design_read` can hand it back as `rich_text`. `None` for plain words.
pub fn formatted_source(source: &str) -> Option<String> {
    let plain = crate::richtext::plain_text(source);
    (crate::richtext::escape_plain(&plain) != source).then(|| source.to_owned())
}

/// The label measured with each span in its own size and weight, when any span asks for one (a size, a weight, bold,
/// italic, underline, strike or a colour). `None` for a label whose spans are all plain: it is set as one text.
///
/// ponytail: the label's case setting applies to each run on its own, and a project colour in a span resolves
/// as the palette colour of the same name only (no project colour list here). Block styles (headings, lists)
/// don't change the size, as in the plain path.
pub fn styled(item: &Item) -> Option<Styled> {
    let ItemKind::Text { text: source, .. } = &item.kind else { return None };
    let tree = crate::richtext::parse(source);
    let lines = tree.span_lines();
    if !lines.iter().flatten().any(|span| is_styled(&span.style)) {
        return None;
    }
    let setting = setting(item)?;
    let case = item.typeface.as_ref().map(|typeface| typeface.typography.case).unwrap_or_default();
    let paragraphs: Vec<Vec<text_metrics::Run>> =
        lines.iter().map(|spans| spans.iter().map(|span| run_of(span, &setting, case)).collect()).collect();
    let measured = text_metrics::measure_runs(&paragraphs, &setting, wrap_width(item));
    let rows = measured
        .rows
        .iter()
        .map(|row| StyledRow {
            line_height: row.line_height,
            pieces: row
                .pieces
                .iter()
                .map(|(run, text)| piece_of(&lines[row.paragraph][*run], text, &paragraphs[row.paragraph][*run]))
                .collect(),
        })
        .collect();
    Some(Styled { rows, width: measured.width, height: measured.height })
}

/// A span set in its size, weight, family and spacing: the label's where the span names none, bold's 700 for `**`.
/// A span's letter spacing is a percent of the span's own size.
fn run_of(span: &Span, setting: &TextSetting<'_>, case: crate::typography::TextCase) -> text_metrics::Run {
    let style = &span.style;
    let font_size = style.font_size.map_or(setting.font_size, f32::from);
    text_metrics::Run {
        text: crate::typography::apply_case(&span.display_text(), case),
        font_size,
        weight: style.effective_weight().unwrap_or(setting.weight),
        family: style.font_family.clone(),
        letter_spacing: style.letter_spacing.map(|percent| f32::from(percent) / 100.0 * font_size),
    }
}

fn piece_of(span: &Span, text: &str, run: &text_metrics::Run) -> StyledPiece {
    let style = &span.style;
    StyledPiece {
        text: text.to_owned(),
        font_size: run.font_size,
        weight: run.weight,
        family: run.family.clone(),
        letter_spacing: run.letter_spacing,
        is_italic: style.is_italic,
        is_underlined: style.is_underlined,
        is_struck: style.is_struck,
        color: style.color.map(|color| color.fill(Theme::Light, &[])),
    }
}
