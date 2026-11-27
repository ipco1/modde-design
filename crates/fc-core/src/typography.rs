//! How a text label sets its text (Design properties panel, Text section; inventory E2–E4): line height, letter
//! and paragraph spacing, horizontal and vertical alignment, how the box resizes, letter case, italics and the
//! number of lines before the text is cut with "…".
//!
//! Stored in `Typeface::typography` on the item, next to the family and weight, and changed with one command,
//! [`TextTypography`] (`Command::TextTypography`, MCP `text_typography`). Every field of the command is optional,
//! so two people changing different settings of one label both keep their change.
//!
//! The app draws these settings (`canvas/cards/text.rs`, `richtext/layout.rs`) and the SVG export writes them
//! (`export/svg.rs`). Sizes are world units, which are CSS pixels in Design.

use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id, ItemKind};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Line heights a label accepts, in percent of its font size.
pub const LINE_HEIGHT_PERCENT: std::ops::RangeInclusive<f32> = 50.0..=500.0;
/// Letter spacing a label accepts, in percent of its font size (Figma's unit).
pub const LETTER_SPACING_PERCENT: std::ops::RangeInclusive<f32> = -50.0..=200.0;
/// Paragraph spacing a label accepts (world units).
pub const PARAGRAPH_SPACING: std::ops::RangeInclusive<f32> = 0.0..=1_000.0;
/// Most lines a truncated label can keep.
pub const MAX_LINES: u32 = 1_000;

/// Where the lines of a label sit across its box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
    /// Every wrapped line but the last of a paragraph fills the width.
    Justify,
}

/// Where the text sits in a box taller than it (fixed size only).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VerticalAlign {
    #[default]
    Top,
    Middle,
    Bottom,
}

/// How a label's box follows its text (Figma's resizing modes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TextResize {
    /// The box hugs the text: lines only break where the text does. Resizing scales the font.
    #[default]
    AutoWidth,
    /// The width is set; lines wrap at it and the height follows the text.
    AutoHeight,
    /// Width and height are set; the text wraps and may overflow.
    Fixed,
}

/// How letters are cased when drawn. The stored text is never changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TextCase {
    #[default]
    Original,
    Upper,
    Lower,
    /// The first letter of every word upper case.
    Title,
}

/// A label's text settings. The default is how a label looks without any.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Typography {
    /// Line height in percent of the font size. `None`: the font's own (about 143 % for body text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height_percent: Option<f32>,
    /// Extra room between letters, in percent of the font size (negative tightens).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub letter_spacing_percent: f32,
    /// Extra room between paragraphs (world units).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub paragraph_spacing: f32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub align: TextAlign,
    #[serde(default, skip_serializing_if = "is_default")]
    pub vertical_align: VerticalAlign,
    #[serde(default, skip_serializing_if = "is_default")]
    pub resize: TextResize,
    #[serde(default, skip_serializing_if = "is_default")]
    pub case: TextCase,
    /// Draw the font's italic face.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_italic: bool,
    /// Keep at most this many lines and end the last with "…" (Figma's truncate with max lines).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_lines: Option<u32>,
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

impl Typography {
    pub fn is_default(&self) -> bool {
        *self == Typography::default()
    }
}

/// Changes how a text label sets its text (Design properties panel, Text section: line height, letter spacing,
/// paragraph spacing, alignment buttons, resizing buttons, case, italic, truncate). Only the fields given change.
/// Text labels only; their family and weight are `item_style` (`font_family`, `font_weight`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TextTypography {
    pub board: BoardId,
    pub item: Id,
    /// Line height in percent of the font size, 50–500. `0` goes back to the font's own line height.
    #[serde(default)]
    pub line_height_percent: Option<f32>,
    /// Letter spacing in percent of the font size, -50–200.
    #[serde(default)]
    pub letter_spacing_percent: Option<f32>,
    /// Space between paragraphs in world units, 0–1000.
    #[serde(default)]
    pub paragraph_spacing: Option<f32>,
    #[serde(default)]
    pub align: Option<TextAlign>,
    #[serde(default)]
    pub vertical_align: Option<VerticalAlign>,
    /// `auto_width` (box hugs the text), `auto_height` (fixed width, wraps) or `fixed`. Resize the box with
    /// `item_transform`.
    #[serde(default)]
    pub resize: Option<TextResize>,
    #[serde(default)]
    pub case: Option<TextCase>,
    #[serde(default)]
    pub is_italic: Option<bool>,
    /// Keep at most this many lines (1–1000) and cut the rest with "…". `0` shows every line.
    #[serde(default)]
    pub max_lines: Option<u32>,
}

/// Applies [`TextTypography`]. Every value is checked before anything changes.
pub(crate) fn apply(doc: &mut Document, update: &TextTypography) -> Result<Outcome, CommandError> {
    let line_height = update.line_height_percent.map(check_line_height).transpose()?;
    let letter_spacing = update
        .letter_spacing_percent
        .map(|value| check_range(value, LETTER_SPACING_PERCENT, "letter spacing"))
        .transpose()?;
    let paragraph_spacing = update
        .paragraph_spacing
        .map(|value| check_range(value, PARAGRAPH_SPACING, "paragraph spacing"))
        .transpose()?;
    let max_lines = update.max_lines.map(check_max_lines).transpose()?;
    let Some(item) = doc.item_mut(update.item) else {
        return Err(CommandError(format!("item {} does not exist", update.item)));
    };
    if !matches!(item.kind, ItemKind::Text { .. }) {
        return Err(CommandError(format!(
            "item {} is a {}; text settings are for text labels",
            update.item,
            item.kind.label()
        )));
    }
    let typography = &mut item.typeface.get_or_insert_with(Default::default).typography;
    if let Some(line_height) = line_height {
        typography.line_height_percent = line_height;
    }
    if let Some(spacing) = letter_spacing {
        typography.letter_spacing_percent = spacing;
    }
    if let Some(spacing) = paragraph_spacing {
        typography.paragraph_spacing = spacing;
    }
    if let Some(align) = update.align {
        typography.align = align;
    }
    if let Some(align) = update.vertical_align {
        typography.vertical_align = align;
    }
    if let Some(resize) = update.resize {
        typography.resize = resize;
    }
    if let Some(case) = update.case {
        typography.case = case;
    }
    if let Some(is_italic) = update.is_italic {
        typography.is_italic = is_italic;
    }
    if let Some(max_lines) = max_lines {
        typography.max_lines = max_lines;
    }
    Ok(Outcome::default())
}

/// `0` is "the font's own"; anything else must be a percentage in range.
fn check_line_height(value: f32) -> Result<Option<f32>, CommandError> {
    if value == 0.0 {
        return Ok(None);
    }
    check_range(value, LINE_HEIGHT_PERCENT, "line height").map(Some)
}

fn check_range(value: f32, range: std::ops::RangeInclusive<f32>, what: &str) -> Result<f32, CommandError> {
    if value.is_finite() && range.contains(&value) {
        return Ok(value);
    }
    Err(CommandError(format!("{what} must be between {} and {}, not {value}", range.start(), range.end())))
}

fn check_max_lines(value: u32) -> Result<Option<u32>, CommandError> {
    match value {
        0 => Ok(None),
        1..=MAX_LINES => Ok(Some(value)),
        _ => Err(CommandError(format!("a label keeps at most {MAX_LINES} lines"))),
    }
}

/// `text` in `case`, one character for each character, so byte and character offsets into the source stay valid
/// (the editor maps its caret through them). A letter whose other case is longer (ß → SS) is left as it is.
pub fn apply_case(text: &str, case: TextCase) -> String {
    if case == TextCase::Original {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut is_word_start = true;
    for character in text.chars() {
        let wants_upper = match case {
            TextCase::Upper => true,
            TextCase::Lower => false,
            TextCase::Title => is_word_start,
            TextCase::Original => unreachable!("returned above"),
        };
        out.push(same_length_case(character, wants_upper));
        is_word_start = !character.is_alphanumeric() && character != '\'';
    }
    out
}

fn same_length_case(character: char, wants_upper: bool) -> char {
    let cased: Vec<char> =
        if wants_upper { character.to_uppercase().collect() } else { character.to_lowercase().collect() };
    match cased.as_slice() {
        [single] if single.len_utf8() == character.len_utf8() => *single,
        _ => character,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate};
    use crate::math::v2;
    use crate::workspace::Workspace;

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    fn label_and_rect() -> (Workspace, BoardId, Id, Id) {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let mut create = |kind: ItemKind| {
            let pos = Some(v2(0.0, 0.0));
            let create = ItemCreate { board, kind, pos, size: None, name: None, wall: None, index: None };
            command::apply(&mut workspace, &Command::ItemCreate(create), &stamp()).unwrap().items[0]
        };
        let label = create(ItemKind::Text { text: "Title".into(), font_size: 24.0 });
        let rect = create(ItemKind::Rect { radius: 0.0 });
        (workspace, board, label, rect)
    }

    fn typography(workspace: &Workspace, board: BoardId, item: Id) -> Typography {
        let item = workspace.board(board).unwrap().doc.item(item).unwrap();
        item.typeface.clone().unwrap_or_default().typography
    }

    #[test]
    fn text_typography_changes_only_the_fields_it_names() {
        let (mut workspace, board, label, _) = label_and_rect();
        let first = TextTypography {
            board,
            item: label,
            line_height_percent: Some(120.0),
            align: Some(TextAlign::Right),
            ..Default::default()
        };
        command::apply(&mut workspace, &Command::TextTypography(first), &stamp()).unwrap();
        let second = TextTypography { board, item: label, resize: Some(TextResize::Fixed), ..Default::default() };
        command::apply(&mut workspace, &Command::TextTypography(second), &stamp()).unwrap();
        let typography = typography(&workspace, board, label);
        assert_eq!(typography.line_height_percent, Some(120.0));
        assert_eq!(typography.align, TextAlign::Right);
        assert_eq!(typography.resize, TextResize::Fixed);
        assert_eq!(typography.letter_spacing_percent, 0.0);
    }

    #[test]
    fn zero_line_height_and_zero_max_lines_go_back_to_the_default() {
        let (mut workspace, board, label, _) = label_and_rect();
        let line_height_percent = Some(150.0);
        let set = TextTypography { board, item: label, line_height_percent, max_lines: Some(2), ..Default::default() };
        command::apply(&mut workspace, &Command::TextTypography(set), &stamp()).unwrap();
        let (line_height_percent, max_lines) = (Some(0.0), Some(0));
        let clear = TextTypography { board, item: label, line_height_percent, max_lines, ..Default::default() };
        command::apply(&mut workspace, &Command::TextTypography(clear), &stamp()).unwrap();
        assert!(typography(&workspace, board, label).is_default());
    }

    #[test]
    fn out_of_range_or_non_finite_values_and_other_kinds_are_refused_without_a_change() {
        let (mut workspace, board, label, rect) = label_and_rect();
        let bad = [
            TextTypography { board, item: label, line_height_percent: Some(f32::NAN), ..Default::default() },
            TextTypography { board, item: label, letter_spacing_percent: Some(900.0), ..Default::default() },
            TextTypography { board, item: label, paragraph_spacing: Some(-1.0), ..Default::default() },
            TextTypography { board, item: label, max_lines: Some(MAX_LINES + 1), ..Default::default() },
            TextTypography { board, item: rect, align: Some(TextAlign::Center), ..Default::default() },
        ];
        for update in bad {
            assert!(command::apply(&mut workspace, &Command::TextTypography(update), &stamp()).is_err());
        }
        assert!(typography(&workspace, board, label).is_default());
    }

    #[test]
    fn case_changes_letters_one_for_one_and_keeps_byte_offsets() {
        assert_eq!(apply_case("hello wörld", TextCase::Upper), "HELLO WÖRLD");
        assert_eq!(apply_case("Hello World", TextCase::Lower), "hello world");
        assert_eq!(apply_case("the ghost's house", TextCase::Title), "The Ghost's House");
        let german = "straße";
        assert_eq!(apply_case(german, TextCase::Upper).len(), german.len());
        assert_eq!(apply_case("**bold** text", TextCase::Upper), "**BOLD** TEXT");
    }
}
