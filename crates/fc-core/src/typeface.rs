//! The font family and weight of a text label (Design properties panel, E3). Stored on the item as
//! `Item::typeface`, set through `item_style` (`font_family`, `font_weight`). The rest of how the label sets its
//! text (line height, spacing, alignment, resizing, case) is [`Typography`], set with `text_typography`.

use crate::command::CommandError;
pub use crate::typography::Typography;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Weights a label accepts, as in CSS (100 thin … 900 black).
pub const MIN_WEIGHT: u16 = 100;
pub const MAX_WEIGHT: u16 = 900;
/// The weight a label has before anyone picks one: the app draws labels semibold.
pub const DEFAULT_WEIGHT: u16 = 600;
/// Longest family name accepted (characters). Real family names stay far below.
pub const MAX_FAMILY_CHARS: usize = 128;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Typeface {
    /// Font family name, such as "Inter". `None`: the app font.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    /// 100–900, as in CSS.
    #[serde(default = "default_weight")]
    pub weight: u16,
    /// Line height, spacing, alignment, resizing, case, italics and truncation (`text_typography`).
    #[serde(default, skip_serializing_if = "Typography::is_default")]
    pub typography: Typography,
}

impl Default for Typeface {
    fn default() -> Self {
        Typeface { family: None, weight: DEFAULT_WEIGHT, typography: Typography::default() }
    }
}

fn default_weight() -> u16 {
    DEFAULT_WEIGHT
}

/// Checks a weight from outside: 100–900 in steps of 100, as CSS names them.
pub fn check_weight(weight: u16) -> Result<u16, CommandError> {
    if (MIN_WEIGHT..=MAX_WEIGHT).contains(&weight) && weight.is_multiple_of(100) {
        return Ok(weight);
    }
    Err(CommandError(format!("font weight must be 100, 200, … 900, not {weight}")))
}

/// CSS's name for a weight: 400 "Regular", 600 "Semibold". Weights between the hundreds round down to the name below.
pub fn weight_name(weight: u16) -> &'static str {
    match weight {
        0..=199 => "Thin",
        200..=299 => "Extra light",
        300..=399 => "Light",
        400..=499 => "Regular",
        500..=599 => "Medium",
        600..=699 => "Semibold",
        700..=799 => "Bold",
        800..=899 => "Extra bold",
        _ => "Black",
    }
}

/// Checks a family name from outside. An empty or blank name means the app font (`None`).
pub fn check_family(family: &str) -> Result<Option<String>, CommandError> {
    let trimmed = family.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > MAX_FAMILY_CHARS {
        return Err(CommandError(format!("a font family name has at most {MAX_FAMILY_CHARS} characters")));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(CommandError("a font family name can't hold control characters".into()));
    }
    Ok(Some(trimmed.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_are_css_hundreds_between_100_and_900() {
        assert_eq!(check_weight(700), Ok(700));
        assert!(check_weight(0).is_err());
        assert!(check_weight(650).is_err());
        assert!(check_weight(1000).is_err());
    }

    #[test]
    fn a_blank_family_is_the_app_font_and_a_huge_one_is_refused() {
        assert_eq!(check_family("  "), Ok(None));
        assert_eq!(check_family(" Inter "), Ok(Some("Inter".into())));
        assert!(check_family(&"é".repeat(MAX_FAMILY_CHARS + 1)).is_err());
        assert!(check_family("a\u{0}b").is_err());
    }
}
