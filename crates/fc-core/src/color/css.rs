//! CSS colour strings (Design's colour fields, `design_apply` colours): `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`,
//! `rgb()` / `rgba()`, `hsl()` / `hsla()` (comma or space separated, alpha after `/` or as a fourth value), the
//! CSS colour names and `transparent`. [`ColorFormat`] is the picker's format select: what its one text field
//! shows and accepts.
//!
//! Parsing never panics on outside text: anything longer than [`MAX_CSS_COLOR_CHARS`] or not ASCII is refused.

use super::Color16;
use crate::model::Rgba;

/// Longest text read as a colour. The longest real one, `hsla(360deg, 100%, 100%, 100%)`, is under 40.
pub const MAX_CSS_COLOR_CHARS: usize = 64;

/// The colour models of the picker's format select.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ColorFormat {
    #[default]
    Hex,
    Rgb,
    Hsl,
}

impl ColorFormat {
    pub const ALL: [ColorFormat; 3] = [ColorFormat::Hex, ColorFormat::Rgb, ColorFormat::Hsl];

    pub fn label(self) -> &'static str {
        match self {
            ColorFormat::Hex => "Hex",
            ColorFormat::Rgb => "RGB",
            ColorFormat::Hsl => "HSL",
        }
    }

    /// The colour's channels as the field shows them, without opacity (the picker has its own field):
    /// `F08C2E`, `240, 140, 46` or `29, 87%, 56%`.
    pub fn show(self, color: Rgba) -> String {
        let [red, green, blue, _] = color.0;
        match self {
            ColorFormat::Hex => format!("{red:02X}{green:02X}{blue:02X}"),
            ColorFormat::Rgb => format!("{red}, {green}, {blue}"),
            ColorFormat::Hsl => {
                let hsl = Color16::from(color).to_hsl();
                format!("{:.0}, {:.0}%, {:.0}%", hsl.hue, hsl.saturation, hsl.lightness)
            }
        }
    }

    /// Reads what the field holds: the format's own shorthand (`F08C2E`, `240, 140, 46`) or any CSS colour
    /// (`rgb(240 140 46 / 50%)`, `tomato`, `#f08c2e80`). Keeps `current`'s opacity unless the text gives one.
    pub fn read(self, text: &str, current: Rgba) -> Option<Rgba> {
        let text = text.trim();
        let parsed = parse(text).or_else(|| self.read_shorthand(text))?;
        let is_hex_with_alpha = text.starts_with('#') && matches!(text.len(), 5 | 9);
        if is_hex_with_alpha || text.contains('(') || text.eq_ignore_ascii_case("transparent") {
            return Some(parsed);
        }
        Some(Rgba([parsed.0[0], parsed.0[1], parsed.0[2], current.0[3]]))
    }

    fn read_shorthand(self, text: &str) -> Option<Rgba> {
        match self {
            ColorFormat::Hex => parse(&format!("#{}", text.trim_start_matches('#'))),
            ColorFormat::Rgb => parse(&format!("rgb({text})")),
            ColorFormat::Hsl => parse(&format!("hsl({text})")),
        }
    }
}

/// `rgb(240 140 46)`, or `rgb(240 140 46 / 50%)` when not opaque.
pub fn to_rgb_string(color: Rgba) -> String {
    let [red, green, blue, alpha] = color.0;
    if alpha == u8::MAX {
        return format!("rgb({red} {green} {blue})");
    }
    format!("rgb({red} {green} {blue} / {}%)", alpha_percent(alpha))
}

/// `hsl(29 87% 56%)`, or `hsl(29 87% 55% / 50%)` when not opaque.
pub fn to_hsl_string(color: Rgba) -> String {
    let hsl = Color16::from(color).to_hsl();
    let (hue, saturation, lightness) = (hsl.hue.round(), hsl.saturation.round(), hsl.lightness.round());
    let alpha = color.0[3];
    if alpha == u8::MAX {
        return format!("hsl({hue} {saturation}% {lightness}%)");
    }
    format!("hsl({hue} {saturation}% {lightness}% / {}%)", alpha_percent(alpha))
}

/// An 8-bit alpha as a whole percentage.
fn alpha_percent(alpha: u8) -> u32 {
    (u32::from(alpha) * 100 + 127) / 255
}

/// Reads one CSS colour. `None` for anything else, including bare hex digits (`F08C2E`: no `#`) and `currentcolor`.
pub fn parse(text: &str) -> Option<Rgba> {
    let text = text.trim();
    if text.is_empty() || text.len() > MAX_CSS_COLOR_CHARS || !text.is_ascii() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if let Some(digits) = lower.strip_prefix('#') {
        return parse_hex(digits);
    }
    if let Some(open) = lower.find('(') {
        let arguments = lower[open + 1..].strip_suffix(')')?;
        return parse_function(lower[..open].trim(), arguments);
    }
    if lower == "transparent" {
        return Some(Rgba::TRANSPARENT);
    }
    NAMES.iter().find(|(name, _)| *name == lower).map(|(_, rgb)| {
        let [_, red, green, blue] = rgb.to_be_bytes();
        Rgba::rgb(red, green, blue)
    })
}

/// `rgb` (3, 4, 6 or 8 digits, the `#` already cut). A fourth or eighth digit group is the alpha.
fn parse_hex(digits: &str) -> Option<Rgba> {
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    if digits.len() == 4 {
        let expanded: String = digits.chars().flat_map(|digit| [digit, digit]).collect();
        return Color16::from_hex(&expanded).map(Rgba::from);
    }
    if !matches!(digits.len(), 3 | 6 | 8) {
        return None;
    }
    Color16::from_hex(digits).map(Rgba::from)
}

fn parse_function(name: &str, arguments: &str) -> Option<Rgba> {
    let arguments = arguments.replace([',', '/'], " ");
    let parts: Vec<&str> = arguments.split_whitespace().collect();
    let [first, second, third] = parts.get(..3)? else { return None };
    let alpha = match parts.len() {
        3 => 1.0,
        4 => unit_alpha(parts[3])?,
        _ => return None,
    };
    let (red, green, blue) = match name {
        "rgb" | "rgba" => (rgb_channel(first)?, rgb_channel(second)?, rgb_channel(third)?),
        "hsl" | "hsla" => hsl_to_rgb(hue_degrees(first)?, percent(second)?, percent(third)?),
        _ => return None,
    };
    Some(Rgba([red, green, blue, (alpha * 255.0).round() as u8]))
}

/// A channel: `0`–`255`, or `0%`–`100%`.
fn rgb_channel(token: &str) -> Option<u8> {
    let value = match token.strip_suffix('%') {
        Some(percent) => finite(percent)? * 2.55,
        None => finite(token)?,
    };
    Some(value.round().clamp(0.0, 255.0) as u8)
}

/// An opacity: `0`–`1`, or `0%`–`100%`.
fn unit_alpha(token: &str) -> Option<f32> {
    let value = match token.strip_suffix('%') {
        Some(percent) => finite(percent)? / 100.0,
        None => finite(token)?,
    };
    Some(value.clamp(0.0, 1.0))
}

/// Saturation or lightness as 0–1. A plain number counts as a percentage.
fn percent(token: &str) -> Option<f32> {
    let value = finite(token.strip_suffix('%').unwrap_or(token))?;
    Some((value / 100.0).clamp(0.0, 1.0))
}

/// A hue in degrees: `29`, `29deg`, `0.08turn`, `0.5rad` or `32grad`.
fn hue_degrees(token: &str) -> Option<f32> {
    let degrees = if let Some(turns) = token.strip_suffix("turn") {
        finite(turns)? * 360.0
    } else if let Some(radians) = token.strip_suffix("rad") {
        finite(radians)?.to_degrees()
    } else if let Some(gradians) = token.strip_suffix("grad") {
        finite(gradians)? * 0.9
    } else {
        finite(token.strip_suffix("deg").unwrap_or(token))?
    };
    Some(degrees.rem_euclid(360.0))
}

fn finite(token: &str) -> Option<f32> {
    token.parse::<f32>().ok().filter(|value| value.is_finite())
}

/// CSS Color 4's HSL to sRGB, with `saturation` and `lightness` in 0–1 and `hue` in degrees.
fn hsl_to_rgb(hue: f32, saturation: f32, lightness: f32) -> (u8, u8, u8) {
    let channel = |offset: f32| {
        let sector = (offset + hue / 30.0).rem_euclid(12.0);
        let amount = saturation * lightness.min(1.0 - lightness);
        let value = lightness - amount * (sector - 3.0).min(9.0 - sector).clamp(-1.0, 1.0);
        (value * 255.0).round().clamp(0.0, 255.0) as u8
    };
    (channel(0.0), channel(8.0), channel(4.0))
}

/// The CSS colour names, in lower case, with their `0xRRGGBB`.
const NAMES: &[(&str, u32)] = &[
    ("aliceblue", 0xF0F8FF),
    ("antiquewhite", 0xFAEBD7),
    ("aqua", 0x00FFFF),
    ("aquamarine", 0x7FFFD4),
    ("azure", 0xF0FFFF),
    ("beige", 0xF5F5DC),
    ("bisque", 0xFFE4C4),
    ("black", 0x000000),
    ("blanchedalmond", 0xFFEBCD),
    ("blue", 0x0000FF),
    ("blueviolet", 0x8A2BE2),
    ("brown", 0xA52A2A),
    ("burlywood", 0xDEB887),
    ("cadetblue", 0x5F9EA0),
    ("chartreuse", 0x7FFF00),
    ("chocolate", 0xD2691E),
    ("coral", 0xFF7F50),
    ("cornflowerblue", 0x6495ED),
    ("cornsilk", 0xFFF8DC),
    ("crimson", 0xDC143C),
    ("cyan", 0x00FFFF),
    ("darkblue", 0x00008B),
    ("darkcyan", 0x008B8B),
    ("darkgoldenrod", 0xB8860B),
    ("darkgray", 0xA9A9A9),
    ("darkgreen", 0x006400),
    ("darkgrey", 0xA9A9A9),
    ("darkkhaki", 0xBDB76B),
    ("darkmagenta", 0x8B008B),
    ("darkolivegreen", 0x556B2F),
    ("darkorange", 0xFF8C00),
    ("darkorchid", 0x9932CC),
    ("darkred", 0x8B0000),
    ("darksalmon", 0xE9967A),
    ("darkseagreen", 0x8FBC8F),
    ("darkslateblue", 0x483D8B),
    ("darkslategray", 0x2F4F4F),
    ("darkslategrey", 0x2F4F4F),
    ("darkturquoise", 0x00CED1),
    ("darkviolet", 0x9400D3),
    ("deeppink", 0xFF1493),
    ("deepskyblue", 0x00BFFF),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("dodgerblue", 0x1E90FF),
    ("firebrick", 0xB22222),
    ("floralwhite", 0xFFFAF0),
    ("forestgreen", 0x228B22),
    ("fuchsia", 0xFF00FF),
    ("gainsboro", 0xDCDCDC),
    ("ghostwhite", 0xF8F8FF),
    ("gold", 0xFFD700),
    ("goldenrod", 0xDAA520),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("greenyellow", 0xADFF2F),
    ("grey", 0x808080),
    ("honeydew", 0xF0FFF0),
    ("hotpink", 0xFF69B4),
    ("indianred", 0xCD5C5C),
    ("indigo", 0x4B0082),
    ("ivory", 0xFFFFF0),
    ("khaki", 0xF0E68C),
    ("lavender", 0xE6E6FA),
    ("lavenderblush", 0xFFF0F5),
    ("lawngreen", 0x7CFC00),
    ("lemonchiffon", 0xFFFACD),
    ("lightblue", 0xADD8E6),
    ("lightcoral", 0xF08080),
    ("lightcyan", 0xE0FFFF),
    ("lightgoldenrodyellow", 0xFAFAD2),
    ("lightgray", 0xD3D3D3),
    ("lightgreen", 0x90EE90),
    ("lightgrey", 0xD3D3D3),
    ("lightpink", 0xFFB6C1),
    ("lightsalmon", 0xFFA07A),
    ("lightseagreen", 0x20B2AA),
    ("lightskyblue", 0x87CEFA),
    ("lightslategray", 0x778899),
    ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xB0C4DE),
    ("lightyellow", 0xFFFFE0),
    ("lime", 0x00FF00),
    ("limegreen", 0x32CD32),
    ("linen", 0xFAF0E6),
    ("magenta", 0xFF00FF),
    ("maroon", 0x800000),
    ("mediumaquamarine", 0x66CDAA),
    ("mediumblue", 0x0000CD),
    ("mediumorchid", 0xBA55D3),
    ("mediumpurple", 0x9370DB),
    ("mediumseagreen", 0x3CB371),
    ("mediumslateblue", 0x7B68EE),
    ("mediumspringgreen", 0x00FA9A),
    ("mediumturquoise", 0x48D1CC),
    ("mediumvioletred", 0xC71585),
    ("midnightblue", 0x191970),
    ("mintcream", 0xF5FFFA),
    ("mistyrose", 0xFFE4E1),
    ("moccasin", 0xFFE4B5),
    ("navajowhite", 0xFFDEAD),
    ("navy", 0x000080),
    ("oldlace", 0xFDF5E6),
    ("olive", 0x808000),
    ("olivedrab", 0x6B8E23),
    ("orange", 0xFFA500),
    ("orangered", 0xFF4500),
    ("orchid", 0xDA70D6),
    ("palegoldenrod", 0xEEE8AA),
    ("palegreen", 0x98FB98),
    ("paleturquoise", 0xAFEEEE),
    ("palevioletred", 0xDB7093),
    ("papayawhip", 0xFFEFD5),
    ("peachpuff", 0xFFDAB9),
    ("peru", 0xCD853F),
    ("pink", 0xFFC0CB),
    ("plum", 0xDDA0DD),
    ("powderblue", 0xB0E0E6),
    ("purple", 0x800080),
    ("rebeccapurple", 0x663399),
    ("red", 0xFF0000),
    ("rosybrown", 0xBC8F8F),
    ("royalblue", 0x4169E1),
    ("saddlebrown", 0x8B4513),
    ("salmon", 0xFA8072),
    ("sandybrown", 0xF4A460),
    ("seagreen", 0x2E8B57),
    ("seashell", 0xFFF5EE),
    ("sienna", 0xA0522D),
    ("silver", 0xC0C0C0),
    ("skyblue", 0x87CEEB),
    ("slateblue", 0x6A5ACD),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("snow", 0xFFFAFA),
    ("springgreen", 0x00FF7F),
    ("steelblue", 0x4682B4),
    ("tan", 0xD2B48C),
    ("teal", 0x008080),
    ("thistle", 0xD8BFD8),
    ("tomato", 0xFF6347),
    ("turquoise", 0x40E0D0),
    ("violet", 0xEE82EE),
    ("wheat", 0xF5DEB3),
    ("white", 0xFFFFFF),
    ("whitesmoke", 0xF5F5F5),
    ("yellow", 0xFFFF00),
    ("yellowgreen", 0x9ACD32),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_css_syntax_reads_the_same_orange() {
        let orange = Rgba::rgb(240, 140, 46);
        for text in [
            "#f08c2e",
            "#F08C2E",
            "rgb(240, 140, 46)",
            "rgb(240 140 46)",
            "rgba(240,140,46,1)",
            "RGB(94% 55% 18%)",
            "hsl(29, 87%, 56%)",
            "hsl(29deg 87% 56%)",
            "hsl(0.0806turn 87% 56%)",
        ] {
            let parsed = parse(text).unwrap_or_else(|| panic!("`{text}` should parse"));
            for channel in 0..3 {
                let difference = i32::from(parsed.0[channel]) - i32::from(orange.0[channel]);
                // Rounded HSL and percentage channels lose up to 3 steps.
                assert!(difference.abs() <= 4, "`{text}` gave {parsed:?}");
            }
            assert_eq!(parsed.0[3], 255, "`{text}`");
        }
    }

    #[test]
    fn alpha_comes_from_the_hex_the_slash_or_the_fourth_value() {
        assert_eq!(parse("#f008"), Some(Rgba([255, 0, 0, 0x88])));
        assert_eq!(parse("#ff000080"), Some(Rgba([255, 0, 0, 0x80])));
        assert_eq!(parse("rgb(255 0 0 / 50%)"), Some(Rgba([255, 0, 0, 128])));
        assert_eq!(parse("rgba(255, 0, 0, 0.5)"), Some(Rgba([255, 0, 0, 128])));
        assert_eq!(parse("hsl(0 100% 50% / 0)"), Some(Rgba([255, 0, 0, 0])));
        assert_eq!(parse("transparent"), Some(Rgba::TRANSPARENT));
    }

    #[test]
    fn names_are_read_without_case() {
        assert_eq!(parse("Tomato"), Some(Rgba::rgb(255, 99, 71)));
        assert_eq!(parse(" rebeccapurple "), Some(Rgba::rgb(102, 51, 153)));
        assert_eq!(parse("grey"), parse("gray"));
    }

    #[test]
    fn what_is_not_a_colour_is_refused_without_a_panic() {
        let long = "a".repeat(MAX_CSS_COLOR_CHARS + 1);
        for text in [
            "", " ", "#", "#12", "#12345", "#ggg", "F08C2E", "rgb(", "rgb()", "rgb(1 2)", "rgb(1 2 3 4 5)", "rgb(a b c)",
            "rgb(NaN 0 0)", "rgb(inf 0 0)", "hsl(1 2 3", "lab(1 2 3)", "currentcolor", "é", "rgb(1 2 3) x", &long,
        ] {
            assert_eq!(parse(text), None, "`{text}`");
        }
    }

    #[test]
    fn out_of_range_channels_are_clamped() {
        assert_eq!(parse("rgb(300 -5 0)"), Some(Rgba::rgb(255, 0, 0)));
        assert_eq!(parse("hsl(720 150% 50%)"), Some(Rgba::rgb(255, 0, 0)));
        assert_eq!(parse("rgb(0 0 0 / 400%)"), Some(Rgba::rgb(0, 0, 0)));
    }

    #[test]
    fn the_format_field_shows_and_reads_its_own_shorthand() {
        let color = Rgba([240, 140, 46, 128]);
        assert_eq!(ColorFormat::Hex.show(color), "F08C2E");
        assert_eq!(ColorFormat::Rgb.show(color), "240, 140, 46");
        assert_eq!(ColorFormat::Hsl.show(color), "29, 87%, 56%");
        assert_eq!(ColorFormat::Hex.read("00FF00", color), Some(Rgba([0, 255, 0, 128])));
        assert_eq!(ColorFormat::Rgb.read("0, 0, 255", color), Some(Rgba([0, 0, 255, 128])));
        assert_eq!(ColorFormat::Hsl.read("120, 100%, 50%", color), Some(Rgba([0, 255, 0, 128])));
        // Any CSS colour pasted in any format; one that names its own opacity keeps it.
        assert_eq!(ColorFormat::Hex.read("rgb(0 0 255 / 25%)", color), Some(Rgba([0, 0, 255, 64])));
        assert_eq!(ColorFormat::Rgb.read("navy", color), Some(Rgba([0, 0, 128, 128])));
        assert_eq!(ColorFormat::Hex.read("#0f08", color), Some(Rgba([0, 255, 0, 0x88])));
        assert_eq!(ColorFormat::Hex.read("nonsense", color), None);
    }

    #[test]
    fn rgb_and_hsl_strings_read_back_to_the_same_colour() {
        let color = Rgba([37, 99, 235, 255]);
        assert_eq!(to_rgb_string(color), "rgb(37 99 235)");
        assert_eq!(parse(&to_rgb_string(Rgba([37, 99, 235, 128]))), Some(Rgba([37, 99, 235, 128])));
        assert_eq!(to_hsl_string(color), "hsl(221 83% 53%)");
    }
}
