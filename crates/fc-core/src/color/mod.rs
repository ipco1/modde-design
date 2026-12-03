//! Colour values and references.
//!
//! - [`Color16`] is the high-precision value of a project colour (16-bit sRGB per channel, DR5.11).
//! - [`ColorRef`] is how boards, labels, links, kanban parts and rich text point at a colour: a named slot of
//!   the shared [`palette`] (DR6.1, which also gives it a dark-theme variant), a project colour
//!   (DR5.11.4), or a custom value.
//! - [`palette`]: the shared palette and the contrast rules.
//! - [`css`]: CSS colour strings (`rgb()`, `hsl()`, names) and the picker's format field.
//! - [`convert`]: HSL, CMYK and OKLab values of a [`Color16`] (what a swatch shows, perceptual distances).
//! - [`names`]: the readable name proposed for a colour (DR5.11.1).
//! - [`extract`]: the main colours of an image's pixels (DR5.11.3).
//!
//! Item `Style` colours stay plain [`Rgba`]; they are the inspector's direct values.

pub mod convert;
pub mod css;
pub mod extract;
pub mod names;
pub mod palette;

use crate::ids::ColorId;
use crate::model::Rgba;
use crate::project_info::ProjectColor;
use palette::{PaletteColor, Theme};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A colour with 16 bits per channel, sRGB, straight (not premultiplied) alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Color16 {
    pub r: u16,
    pub g: u16,
    pub b: u16,
    /// 65535 = opaque.
    pub a: u16,
}

impl Color16 {
    /// Parses `#RGB`, `#RRGGBB` or `#RRGGBBAA` (the `#` is optional, case-insensitive).
    pub fn from_hex(text: &str) -> Option<Color16> {
        let hex = text.trim().trim_start_matches('#');
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let channel = |i: usize, width: usize| u8::from_str_radix(hex.get(i * width..(i + 1) * width)?, 16).ok();
        let [r, g, b, a] = match hex.len() {
            3 => {
                let short = |i| channel(i, 1).map(|v| v * 17);
                [short(0)?, short(1)?, short(2)?, 255]
            }
            6 => [channel(0, 2)?, channel(1, 2)?, channel(2, 2)?, 255],
            8 => [channel(0, 2)?, channel(1, 2)?, channel(2, 2)?, channel(3, 2)?],
            _ => return None,
        };
        Some(Color16::from(Rgba([r, g, b, a])))
    }

    /// `#RRGGBB`, or `#RRGGBBAA` when not opaque.
    pub fn to_hex(self) -> String {
        let Rgba([r, g, b, a]) = Rgba::from(self);
        if a == 255 { format!("#{r:02X}{g:02X}{b:02X}") } else { format!("#{r:02X}{g:02X}{b:02X}{a:02X}") }
    }
}

impl From<Rgba> for Color16 {
    /// Widens each 8-bit channel exactly (`0xAB` → `0xABAB`).
    fn from(Rgba([r, g, b, a]): Rgba) -> Self {
        let widen = |v: u8| u16::from(v) * 257;
        Color16 { r: widen(r), g: widen(g), b: widen(b), a: widen(a) }
    }
}

impl From<Color16> for Rgba {
    /// Rounds each channel to the nearest 8-bit value.
    fn from(color: Color16) -> Self {
        let narrow = |v: u16| u8::try_from((u32::from(v) + 128) / 257).unwrap_or(u8::MAX);
        Rgba([narrow(color.r), narrow(color.g), narrow(color.b), narrow(color.a)])
    }
}

/// A colour choice. Serialized as `{"type": "palette", "name": "red"}`, `{"type": "project",
/// "color": 12}` or `{"type": "custom", "rgba": [r, g, b, a]}`.
///
/// In rich text's Markdown source the same choice is one word (see [`ColorRef::parse`] and its `Display`): a
/// palette name (`red`), `#rrggbb` (or `#rrggbbaa`), or `project-<id>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ColorRef {
    /// A named slot of the shared palette (DR6.1). The app resolves it to the light or dark variant.
    Palette { name: PaletteColor },
    /// A colour of the project (`ProjectInfo::colors`).
    Project { color: ColorId },
    /// A custom value (the palette's HEX field).
    Custom { rgba: Rgba },
}

/// Prefix of a project colour in the Markdown spelling: `project-12` is `ColorRef::Project { color: ColorId(12) }`.
const PROJECT_PREFIX: &str = "project-";

impl ColorRef {
    /// Reads the Markdown spelling: a palette name, `#rrggbb`, `#rrggbbaa` or `project-<id>` (canonical digits).
    pub fn parse(text: &str) -> Option<ColorRef> {
        if let Some(digits) = text.strip_prefix('#') {
            return parse_hex(digits).map(|rgba| ColorRef::Custom { rgba });
        }
        if let Some(id) = text.strip_prefix(PROJECT_PREFIX) {
            let is_canonical = !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
            let is_canonical = is_canonical && (id == "0" || !id.starts_with('0'));
            if !is_canonical {
                return None;
            }
            return id.parse().ok().map(|id| ColorRef::Project { color: ColorId(id) });
        }
        PaletteColor::from_name(text).map(|name| ColorRef::Palette { name })
    }

    /// The fill this colour shows in `theme`. A project colour that no longer exists reads as grey.
    pub fn fill(self, theme: Theme, project_colors: &[ProjectColor]) -> Rgba {
        match self {
            ColorRef::Palette { name } => name.fill(theme),
            ColorRef::Custom { rgba } => rgba,
            ColorRef::Project { color } => match project_colors.iter().find(|project| project.id == color) {
                Some(project) => Rgba::from(project.value),
                None => PaletteColor::Grey.fill(theme),
            },
        }
    }
}

impl std::fmt::Display for ColorRef {
    /// The Markdown spelling, which [`ColorRef::parse`] reads back.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ColorRef::Palette { name } => f.write_str(name.name()),
            ColorRef::Custom { rgba: Rgba([r, g, b, 255]) } => write!(f, "#{r:02x}{g:02x}{b:02x}"),
            ColorRef::Custom { rgba: Rgba([r, g, b, a]) } => write!(f, "#{r:02x}{g:02x}{b:02x}{a:02x}"),
            ColorRef::Project { color } => write!(f, "{PROJECT_PREFIX}{}", color.0),
        }
    }
}

/// `rrggbb` or `rrggbbaa`, either case.
fn parse_hex(digits: &str) -> Option<Rgba> {
    if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
    let alpha = if digits.len() == 8 { channel(6)? } else { u8::MAX };
    Some(Rgba([channel(0)?, channel(2)?, channel(4)?, alpha]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_refs_read_and_write_names_hex_and_project_ids() {
        for text in ["red", "#a1b2c3", "#a1b2c380", "project-0", "project-12"] {
            assert_eq!(ColorRef::parse(text).unwrap().to_string(), text);
        }
        assert_eq!(ColorRef::parse("#A1B2C3"), ColorRef::parse("#a1b2c3"));
        for bad in ["crimson", "#abc", "#gggggg", "project-", "project-01", "project-x"] {
            assert_eq!(ColorRef::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_project_colour_is_found_by_id_and_a_deleted_one_reads_as_grey() {
        let blue = Rgba::rgb(0x12, 0x34, 0x56);
        let colors = [ProjectColor { id: ColorId(7), name: "Brand".into(), value: blue.into(), is_in_palette: true }];
        assert_eq!(ColorRef::Project { color: ColorId(7) }.fill(Theme::Light, &colors), blue);
        let deleted = ColorRef::Project { color: ColorId(8) };
        assert_eq!(deleted.fill(Theme::Light, &colors), PaletteColor::Grey.fill(Theme::Light));
    }

    #[test]
    fn colour_refs_are_tagged_in_json_and_unknown_palette_names_are_refused() {
        let json = serde_json::to_string(&ColorRef::Palette { name: PaletteColor::Mint }).unwrap();
        assert_eq!(json, r#"{"type":"palette","name":"mint"}"#);
        assert!(serde_json::from_str::<ColorRef>(r#"{"type":"palette","name":"nope"}"#).is_err());
    }

    #[test]
    fn hex_parses_short_long_and_alpha_forms() {
        assert_eq!(Color16::from_hex("#fff"), Some(Color16::from(Rgba([255, 255, 255, 255]))));
        assert_eq!(Color16::from_hex("2563EB").map(Color16::to_hex), Some("#2563EB".into()));
        assert_eq!(Color16::from_hex("#2563eb80").map(Color16::to_hex), Some("#2563EB80".into()));
        assert_eq!(Color16::from_hex("#12345"), None);
        assert_eq!(Color16::from_hex("#zzzzzz"), None);
        assert_eq!(Color16::from_hex("#ééé"), None);
    }

    #[test]
    fn eight_bit_values_survive_the_round_trip() {
        for v in [0u8, 1, 127, 128, 254, 255] {
            let rgba = Rgba([v, v, v, v]);
            assert_eq!(Rgba::from(Color16::from(rgba)), rgba);
        }
    }
}
