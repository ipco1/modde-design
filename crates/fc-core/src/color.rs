//! Colour values and references.
//!
//! - [`Color16`] is the high-precision value of a project colour (16-bit sRGB per channel, DR5.11).
//! - [`ColorRef`] is how boards, labels, links and kanban parts point at a colour: a named slot of
//!   the shared palette (DR6.1, which also gives it a dark-theme variant), a project colour
//!   (DR5.11.4), or a custom value.
//!
//! Item `Style` colours stay plain [`Rgba`]; they are the inspector's direct values.

use crate::ids::ColorId;
use crate::model::Rgba;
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ColorRef {
    /// A named slot of the shared palette (DR6.1), such as "red" or "pastel_blue". The app resolves
    /// the name to the light or dark variant; an unknown name draws the neutral default.
    Palette { name: String },
    /// A colour of the project (`ProjectInfo::colors`).
    Project { color: ColorId },
    /// A custom value (the palette's HEX field).
    Custom { rgba: Rgba },
}

#[cfg(test)]
mod tests {
    use super::*;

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
