//! The shared colour palette (DR6.1), used by notes, boards, lines, table cells and rich text.
//!
//! Twelve solid colours, seven soft tones (pastels and neutrals), a custom HEX and a slot for the project's own
//! colours (DR5.11.4). Every palette colour has a fill for the light theme and one for the dark theme.
//!
//! Contrast (AGENTS.md: text ≥ 4.5:1) is guaranteed by functions, not by hand-picked pairs:
//! - [`text_on`] picks the text colour to put on a fill (dark ink or white), ≥ 4.5:1 on every palette fill.
//! - [`readable`] moves a text colour toward black or white until it reaches 4.5:1 on its background. Coloured text
//!   and custom HEX go through it, so no user choice can produce unreadable text.
//! - [`highlight_fill`] tints a colour toward the theme background far enough that the theme's text stays readable.

use super::ColorRef;
use crate::Rgba;
use crate::project_info::ProjectColor;
use serde::{Deserialize, Serialize};

/// Minimum WCAG contrast for text (AGENTS.md design rules).
pub const MIN_TEXT_CONTRAST: f32 = 4.5;

/// Light theme note background and text. Same values as the app's `theme::ISLAND` and `theme::TEXT`.
pub const LIGHT_BACKGROUND: Rgba = Rgba::rgb(0xFF, 0xFF, 0xFF);
pub const LIGHT_TEXT: Rgba = Rgba::rgb(0x18, 0x18, 0x1B);
/// Dark theme background and text: the pen's dark `bg/canvas` and `text/primary` (`01 · Fundamentos`), so tints
/// and readable text are worked out against the board the app paints.
pub const DARK_BACKGROUND: Rgba = Rgba::rgb(0x1E, 0x1E, 0x1E);
pub const DARK_TEXT: Rgba = Rgba::rgb(0xF5, 0xF5, 0xF5);
const WHITE: Rgba = Rgba::rgb(0xFF, 0xFF, 0xFF);
const BLACK: Rgba = Rgba::rgb(0x00, 0x00, 0x00);

/// How far a highlight moves from its colour toward the theme background (0 = the colour, 1 = the background).
/// 0.6 keeps the theme text above 4.5:1 on every palette colour, in both themes (tested).
const HIGHLIGHT_TINT: f32 = 0.6;
/// Step of the search in [`readable`]: 5 % closer to black or white each time.
const READABLE_STEP: f32 = 0.05;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

impl Theme {
    pub fn background(self) -> Rgba {
        match self {
            Theme::Light => LIGHT_BACKGROUND,
            Theme::Dark => DARK_BACKGROUND,
        }
    }

    pub fn text(self) -> Rgba {
        match self {
            Theme::Light => LIGHT_TEXT,
            Theme::Dark => DARK_TEXT,
        }
    }
}

/// A named colour of the shared palette. The name is what the Markdown source and MCP use (`{color=red}`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PaletteColor {
    Blue,
    Cobalt,
    Teal,
    Green,
    Yellow,
    Orange,
    Red,
    Pink,
    Purple,
    Brown,
    Charcoal,
    Grey,
    White,
    Paper,
    Mist,
    Butter,
    Mint,
    Sky,
    Blush,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteGroup {
    Solid,
    /// Pastels and neutrals.
    Soft,
}

/// One palette entry: its fill in each theme.
#[derive(Clone, Copy, Debug)]
pub struct PaletteEntry {
    pub color: PaletteColor,
    pub name: &'static str,
    pub group: PaletteGroup,
    pub light: Rgba,
    pub dark: Rgba,
}

const fn entry(color: PaletteColor, name: &'static str, group: PaletteGroup, light: u32, dark: u32) -> PaletteEntry {
    PaletteEntry { color, name, group, light: hex(light), dark: hex(dark) }
}

const fn hex(value: u32) -> Rgba {
    Rgba::rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

use PaletteColor as P;
use PaletteGroup::{Soft, Solid};

/// The palette, in picker order. Solid light fills are Milanote's element colours (docs/research/milanote.md).
/// The dark fills of the three neutrals are the pen's dark greys (white = `bg/panel`, paper = `card/pastel-1`,
/// mist = `bg/elevated`), so a white note in dark mode is a card like every other one.
/// ponytail: the other dark fills and the seven soft tones are my call, until a design pass on the dark theme.
pub const PALETTE: [PaletteEntry; 19] = [
    entry(P::Blue, "blue", Solid, 0x4EBAFD, 0x1A6CA3),
    entry(P::Cobalt, "cobalt", Solid, 0x5882F8, 0x3355C4),
    entry(P::Teal, "teal", Solid, 0x62DBC8, 0x1D7A6C),
    entry(P::Green, "green", Solid, 0x7CD651, 0x3D7A22),
    entry(P::Yellow, "yellow", Solid, 0xFFD14D, 0x8A6A0F),
    entry(P::Orange, "orange", Solid, 0xFF8D48, 0xA84B12),
    entry(P::Red, "red", Solid, 0xFF5757, 0xB02A2A),
    entry(P::Pink, "pink", Solid, 0xFF6ED4, 0xA23383),
    entry(P::Purple, "purple", Solid, 0xAD6FFF, 0x6B37B8),
    entry(P::Brown, "brown", Solid, 0xCA896F, 0x7D4F3D),
    entry(P::Charcoal, "charcoal", Solid, 0x5F6672, 0x4A505A),
    entry(P::Grey, "grey", Solid, 0xBBBEC3, 0x6B6F77),
    entry(P::White, "white", Soft, 0xFFFFFF, 0x2C2C2C),
    entry(P::Paper, "paper", Soft, 0xF7F7F8, 0x333333),
    entry(P::Mist, "mist", Soft, 0xE4E6E8, 0x383838),
    entry(P::Butter, "butter", Soft, 0xFFF4C2, 0x4A4220),
    entry(P::Mint, "mint", Soft, 0xDDF5E3, 0x1F3D2A),
    entry(P::Sky, "sky", Soft, 0xDCEEFF, 0x1E3550),
    entry(P::Blush, "blush", Soft, 0xFDE2E4, 0x4A2328),
];

/// The six text colours offered in the text toolbar (DR6.3). Any palette colour or HEX is accepted in the source.
pub const TEXT_COLORS: [PaletteColor; 6] = [P::Red, P::Orange, P::Green, P::Blue, P::Purple, P::Grey];
/// The six highlight colours offered in the text toolbar (DR6.3). `==text==` is the first one.
pub const HIGHLIGHT_COLORS: [PaletteColor; 6] = [P::Yellow, P::Green, P::Blue, P::Pink, P::Purple, P::Orange];
/// The highlight `==text==` gives.
pub const DEFAULT_HIGHLIGHT: PaletteColor = P::Yellow;

impl PaletteColor {
    pub fn entry(self) -> &'static PaletteEntry {
        PALETTE.iter().find(|entry| entry.color == self).expect("every PaletteColor has a PALETTE entry")
    }

    pub fn name(self) -> &'static str {
        self.entry().name
    }

    pub fn from_name(name: &str) -> Option<Self> {
        PALETTE.iter().find(|entry| entry.name == name).map(|entry| entry.color)
    }

    pub fn fill(self, theme: Theme) -> Rgba {
        let entry = self.entry();
        match theme {
            Theme::Light => entry.light,
            Theme::Dark => entry.dark,
        }
    }
}

/// The text colour to write on `fill`: the light theme's dark ink, or white, whichever contrasts more.
pub fn text_on(fill: Rgba) -> Rgba {
    if contrast(LIGHT_TEXT, fill) >= contrast(WHITE, fill) { LIGHT_TEXT } else { WHITE }
}

/// `color` as text on `background`: unchanged when it already reaches [`MIN_TEXT_CONTRAST`], otherwise moved toward
/// black (light backgrounds) or white (dark backgrounds) until it does.
pub fn readable(color: Rgba, background: Rgba) -> Rgba {
    if contrast(color, background) >= MIN_TEXT_CONTRAST {
        return color;
    }
    let target = if contrast(BLACK, background) >= contrast(WHITE, background) { BLACK } else { WHITE };
    let mut amount = READABLE_STEP;
    while amount < 1.0 {
        let candidate = mix(color, target, amount);
        if contrast(candidate, background) >= MIN_TEXT_CONTRAST {
            return candidate;
        }
        amount += READABLE_STEP;
    }
    target
}

/// The background of highlighted text: `color` tinted toward the theme background.
pub fn highlight_fill(color: ColorRef, theme: Theme, project_colors: &[ProjectColor]) -> Rgba {
    mix(color.fill(theme, project_colors), theme.background(), HIGHLIGHT_TINT)
}

/// Linear mix in sRGB: `amount` 0 is `a`, 1 is `b`.
pub fn mix(a: Rgba, b: Rgba, amount: f32) -> Rgba {
    let channel = |i: usize| {
        let value = f32::from(a.0[i]) + (f32::from(b.0[i]) - f32::from(a.0[i])) * amount;
        value.round().clamp(0.0, 255.0) as u8
    };
    Rgba::rgb(channel(0), channel(1), channel(2))
}

/// WCAG 2 contrast ratio between two opaque colours, 1 to 21.
pub fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (lighter, darker) = if la > lb { (la, lb) } else { (lb, la) };
    (lighter + 0.05) / (darker + 0.05)
}

fn relative_luminance(color: Rgba) -> f32 {
    let linear = |channel: u8| {
        let value = f32::from(channel) / 255.0;
        if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    };
    let [r, g, b, _] = color.0;
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const THEMES: [Theme; 2] = [Theme::Light, Theme::Dark];

    #[test]
    fn the_palette_has_twelve_solid_colours_and_seven_soft_tones() {
        let solid = PALETTE.iter().filter(|entry| entry.group == PaletteGroup::Solid).count();
        let soft = PALETTE.iter().filter(|entry| entry.group == PaletteGroup::Soft).count();
        assert_eq!((solid, soft), (12, 7));
    }

    #[test]
    fn every_palette_colour_has_a_unique_name_that_reads_back() {
        for entry in PALETTE {
            assert_eq!(PaletteColor::from_name(entry.name), Some(entry.color));
            assert_eq!(entry.color.name(), entry.name);
        }
    }

    #[test]
    fn text_on_any_palette_fill_reaches_four_and_a_half_to_one_in_both_themes() {
        for entry in PALETTE {
            for theme in THEMES {
                let fill = entry.color.fill(theme);
                let ratio = contrast(text_on(fill), fill);
                assert!(ratio >= MIN_TEXT_CONTRAST, "{} {theme:?}: {ratio:.2}", entry.name);
            }
        }
    }

    #[test]
    fn coloured_text_is_readable_on_the_theme_background_for_every_palette_colour() {
        for entry in PALETTE {
            for theme in THEMES {
                let ink = readable(entry.color.fill(theme), theme.background());
                let ratio = contrast(ink, theme.background());
                assert!(ratio >= MIN_TEXT_CONTRAST, "{} {theme:?}: {ratio:.2}", entry.name);
            }
        }
    }

    #[test]
    fn readable_leaves_colours_that_already_pass_unchanged() {
        assert_eq!(readable(LIGHT_TEXT, LIGHT_BACKGROUND), LIGHT_TEXT);
    }

    #[test]
    fn readable_fixes_any_custom_colour_on_any_background() {
        for value in (0..=0xFFFFFFu32).step_by(0x0F0F0F) {
            for background in [LIGHT_BACKGROUND, DARK_BACKGROUND, hex(0x808080), hex(value ^ 0xFFFFFF)] {
                let ratio = contrast(readable(hex(value), background), background);
                assert!(ratio >= MIN_TEXT_CONTRAST, "#{value:06x} on {background:?}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn theme_text_stays_readable_on_every_highlight() {
        for entry in PALETTE {
            for theme in THEMES {
                let fill = highlight_fill(ColorRef::Palette { name: entry.color }, theme, &[]);
                let ratio = contrast(theme.text(), fill);
                assert!(ratio >= MIN_TEXT_CONTRAST, "{} {theme:?}: {ratio:.2}", entry.name);
            }
        }
    }
}
