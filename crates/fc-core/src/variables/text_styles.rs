//! Text styles (Figma's text styles, Pencil's typography tokens): a named set of font settings (family, weight,
//! size, line height, letter spacing) in the project. A text binds one as `text_style` (`TokenBindings`); the style's
//! values are written into the text on every resolve, so editing the style reaches every text that uses it. Setting
//! a font property by hand on the text detaches it (`design_apply`), as in Figma.

use crate::command::CommandError;
use crate::model::{Item, ItemKind};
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
    #[serde(default)]
    pub font_family: Option<String>,
    /// 100–900. Default for a new style 400.
    #[serde(default)]
    pub font_weight: Option<u16>,
    /// Default for a new style 14.
    #[serde(default)]
    pub font_size: Option<f32>,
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
            if !ratio.is_finite() || ratio <= 0.0 {
                return Err(CommandError(format!("text style `{name}`: line_height is a positive multiple")));
            }
            style.line_height = Some(ratio);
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
