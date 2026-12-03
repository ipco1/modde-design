//! Text styles (Figma's text styles, Pencil's typography tokens): a named set of font settings (family, weight,
//! size, line height, letter spacing) in the project. A text binds one as `text_style` (`TokenBindings`); the style's
//! values are written into the text on every resolve, so editing the style reaches every text that uses it. Setting
//! a font property by hand on the text detaches it (`design_apply`), as in Figma.

use crate::command::CommandError;
use crate::model::{Id, Item, ItemKind};
use crate::workspace::{BoardId, Workspace};
use crate::typeface::Typeface;
use crate::typography::{LETTER_SPACING_PERCENT, LINE_HEIGHT_PERCENT};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most text styles a project holds.
pub const MAX_TEXT_STYLES: usize = 500;
/// Sizes a text style can have (world units).
const FONT_SIZES: std::ops::RangeInclusive<f32> = 1.0..=1_000.0;

/// A named set of font settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TextStyle {
    /// `heading/lg`, `body`, `label`.
    pub name: String,
    /// `None`: the default family (Inter).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    pub font_weight: u16,
    pub font_size: f32,
    /// A multiple of the font size; `None`: the font's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f32>,
    /// World units (negative tightens).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter_spacing: Option<f32>,
}

/// A text style to add, or the fields of one to change.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TextStyleSpec {
    pub name: String,
    /// Take the font settings from this text of the board: family, weight, size, line height and letter spacing, as
    /// the "+" of the Assets tab does with the selected text. Fields given beside it win over the text's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_item: Option<Id>,
    #[serde(default)]
    pub font_family: Option<String>,
    /// 100–900. Default for a new style 400.
    #[serde(default)]
    pub font_weight: Option<u16>,
    /// Default for a new style 14.
    #[serde(default)]
    pub font_size: Option<f32>,
    /// A multiple of the font size; `0` returns to the font's own line height.
    #[serde(default)]
    pub line_height: Option<f32>,
    #[serde(default)]
    pub letter_spacing: Option<f32>,
}

impl TextStyle {
    /// Writes the style's settings into a text item.
    pub fn apply_to(&self, item: &mut Item) {
        let ItemKind::Text { font_size, .. } = &mut item.kind else { return };
        *font_size = self.font_size;
        let typeface = item.typeface.get_or_insert_with(Typeface::default);
        typeface.family = self.font_family.clone();
        typeface.weight = self.font_weight;
        let typography = &mut typeface.typography;
        typography.line_height_percent = self
            .line_height
            .map(|ratio| (ratio * 100.0).clamp(*LINE_HEIGHT_PERCENT.start(), *LINE_HEIGHT_PERCENT.end()));
        let spacing = self.letter_spacing.unwrap_or_default() / self.font_size.max(1.0) * 100.0;
        typography.letter_spacing_percent =
            spacing.clamp(*LETTER_SPACING_PERCENT.start(), *LETTER_SPACING_PERCENT.end());
    }
}

impl TextStyleSpec {
    /// A spec that sets every setting of `item` (a text label), or `None` for other items.
    pub fn of_text(name: &str, item: &Item) -> Option<TextStyleSpec> {
        let ItemKind::Text { font_size, .. } = &item.kind else { return None };
        let typeface = item.typeface.clone().unwrap_or_default();
        let typography = &typeface.typography;
        Some(TextStyleSpec {
            name: name.to_owned(),
            from_item: None,
            font_family: Some(typeface.family.unwrap_or_default()),
            font_weight: Some(typeface.weight),
            font_size: Some(*font_size),
            line_height: typography.line_height_percent.map(|percent| percent / 100.0),
            letter_spacing: Some(typography.letter_spacing_percent / 100.0 * font_size),
        })
    }
}

/// `specs` with every `from_item` replaced by that text's settings (the spec's own fields win). Refuses an id that
/// isn't a text of `board`.
pub(super) fn expand_from_items(
    ws: &Workspace,
    board: BoardId,
    specs: &[TextStyleSpec],
) -> Result<Vec<TextStyleSpec>, CommandError> {
    let mut expanded = Vec::with_capacity(specs.len());
    for spec in specs {
        let Some(id) = spec.from_item else {
            expanded.push(spec.clone());
            continue;
        };
        let item = ws.board(board).and_then(|board| board.doc.item(id));
        let Some(mut base) = item.and_then(|item| TextStyleSpec::of_text(&spec.name, item)) else {
            return Err(CommandError(format!("text style `{}`: item {id} is not a text of board {board}", spec.name)));
        };
        base.font_family = spec.font_family.clone().or(base.font_family);
        base.font_weight = spec.font_weight.or(base.font_weight);
        base.font_size = spec.font_size.or(base.font_size);
        base.line_height = spec.line_height.or(base.line_height);
        base.letter_spacing = spec.letter_spacing.or(base.letter_spacing);
        expanded.push(base);
    }
    Ok(expanded)
}

/// Texts of the project that were bound to a removed style keep their values and lose the binding, so a new style
/// with the same name doesn't take them over without being asked.
pub(super) fn unbind_removed(ws: &mut Workspace, board: BoardId, removed: &[String]) {
    if removed.is_empty() {
        return;
    }
    let project = ws.project_of(board);
    let boards: Vec<BoardId> = ws.boards.keys().copied().filter(|id| ws.project_of(*id) == project).collect();
    for id in boards {
        let Some(board) = ws.board_mut(id) else { continue };
        for item in board.doc.items.iter_mut() {
            let Some(tokens) = item.tokens.as_mut() else { continue };
            if tokens.text_style.as_deref().is_some_and(|name| removed.iter().any(|gone| gone.trim() == name)) {
                tokens.text_style = None;
            }
        }
    }
}

/// Swaps one font for another on a board and in the project's text styles (the missing-fonts list, E7.5).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FontReplace {
    /// Any board of the design space; the texts of this board change. Text styles are the project's, so a style that
    /// used the font changes for every text bound to it, on any board.
    pub board: BoardId,
    /// The family to replace, as the texts name it (case doesn't matter).
    pub from: String,
    /// The family to use instead: an installed, project or Google family, or one of Inter, Geist, Geist Mono.
    pub to: String,
}

/// Writes `to` over every text of the board and every text style that names `from`. Refuses when nothing does.
/// Texts bound to a style follow it when the project resolves afterwards.
pub(super) fn replace_font(ws: &mut Workspace, replace: &FontReplace) -> Result<usize, CommandError> {
    let from = replace.from.trim();
    let Some(to) = crate::typeface::check_family(&replace.to)? else {
        return Err(CommandError("give the family to use instead".into()));
    };
    if from.eq_ignore_ascii_case(&to) {
        return Err(CommandError("the font and its replacement are the same".into()));
    }
    let is_from = |family: &Option<String>| family.as_deref().is_some_and(|own| own.trim().eq_ignore_ascii_case(from));
    let mut changed = 0;
    let Some(board) = ws.board_mut(replace.board) else {
        return Err(CommandError(format!("board {} does not exist", replace.board)));
    };
    for item in board.doc.items.iter_mut() {
        if !matches!(item.kind, ItemKind::Text { .. }) {
            continue;
        }
        let Some(typeface) = item.typeface.as_mut().filter(|typeface| is_from(&typeface.family)) else { continue };
        typeface.family = Some(to.clone());
        crate::design_tree::text::fit(item);
        changed += 1;
    }
    let Some(info) = ws.project_info_mut(replace.board) else { return Ok(changed) };
    for style in info.text_styles.iter_mut().filter(|style| is_from(&style.font_family)) {
        style.font_family = Some(to.clone());
        changed += 1;
    }
    if changed == 0 {
        return Err(CommandError(format!("no text or text style uses the font `{from}`")));
    }
    Ok(changed)
}

/// The project's styles after `specs` (added or changed by name) and `removed`. Checked before anything changes.
pub(super) fn apply(
    styles: &[TextStyle],
    specs: &[TextStyleSpec],
    removed: &[String],
) -> Result<Vec<TextStyle>, CommandError> {
    let mut styles = styles.to_vec();
    styles.retain(|style| !removed.iter().any(|name| name.trim() == style.name));
    for spec in specs {
        let name = super::check_name(&spec.name, "text style")?;
        let index = match styles.iter().position(|style| style.name == name) {
            Some(index) => index,
            None => {
                styles.push(TextStyle {
                    name: name.clone(),
                    font_family: None,
                    font_weight: crate::typeface::DEFAULT_WEIGHT,
                    font_size: 14.0,
                    line_height: None,
                    letter_spacing: None,
                });
                styles.len() - 1
            }
        };
        let style = &mut styles[index];
        if let Some(family) = &spec.font_family {
            style.font_family = crate::typeface::check_family(family)?;
        }
        if let Some(weight) = spec.font_weight {
            style.font_weight = crate::typeface::check_weight(weight)?;
        }
        if let Some(size) = spec.font_size {
            if !FONT_SIZES.contains(&size) {
                return Err(CommandError(format!("text style `{name}`: a font size is 1–1000")));
            }
            style.font_size = size;
        }
        if let Some(ratio) = spec.line_height {
            if !ratio.is_finite() || ratio < 0.0 {
                return Err(CommandError(format!("text style `{name}`: line_height is a positive multiple, or 0")));
            }
            style.line_height = (ratio > 0.0).then_some(ratio);
        }
        if let Some(spacing) = spec.letter_spacing {
            if !spacing.is_finite() {
                return Err(CommandError(format!("text style `{name}`: letter_spacing must be a number")));
            }
            style.letter_spacing = Some(spacing);
        }
    }
    if styles.len() > MAX_TEXT_STYLES {
        return Err(CommandError(format!("a project holds at most {MAX_TEXT_STYLES} text styles")));
    }
    Ok(styles)
}
