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

use crate::Rgba;
use serde::{Deserialize, Serialize};

/// Minimum WCAG contrast for text (AGENTS.md design rules).
pub const MIN_TEXT_CONTRAST: f32 = 4.5;

/// Light theme note background and text. Same values as the app's `theme::ISLAND` and `theme::TEXT`.
pub const LIGHT_BACKGROUND: Rgba = Rgba::rgb(0xFF, 0xFF, 0xFF);
pub const LIGHT_TEXT: Rgba = Rgba::rgb(0x18, 0x18, 0x1B);
/// Dark theme note background and text. ponytail: zinc-900 / zinc-100, my call until the dark theme (DR13.5).
pub const DARK_BACKGROUND: Rgba = Rgba::rgb(0x18, 0x18, 0x1B);
pub const DARK_TEXT: Rgba = Rgba::rgb(0xF4, 0xF4, 0xF5);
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
pub enum SwatchGroup {
    Solid,
    /// Pastels and neutrals.
    Soft,
}

/// One palette entry: its fill in each theme.
#[derive(Clone, Copy, Debug)]
pub struct Swatch {
    pub color: PaletteColor,
    pub name: &'static str,
    pub group: SwatchGroup,
    pub light: Rgba,
    pub dark: Rgba,
}

const fn swatch(color: PaletteColor, name: &'static str, group: SwatchGroup, light: u32, dark: u32) -> Swatch {
    Swatch { color, name, group, light: hex(light), dark: hex(dark) }
}

const fn hex(value: u32) -> Rgba {
    Rgba::rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

use PaletteColor as P;
use SwatchGroup::{Soft, Solid};

/// The palette, in picker order. Solid light fills are Milanote's element colours (docs/research/milanote.md).
/// ponytail: the dark fills and the seven soft tones are my call, until a design pass on the dark theme.
pub const PALETTE: [Swatch; 19] = [
    swatch(P::Blue, "blue", Solid, 0x4EBAFD, 0x1A6CA3),
    swatch(P::Cobalt, "cobalt", Solid, 0x5882F8, 0x3355C4),
    swatch(P::Teal, "teal", Solid, 0x62DBC8, 0x1D7A6C),
    swatch(P::Green, "green", Solid, 0x7CD651, 0x3D7A22),
    swatch(P::Yellow, "yellow", Solid, 0xFFD14D, 0x8A6A0F),
    swatch(P::Orange, "orange", Solid, 0xFF8D48, 0xA84B12),
    swatch(P::Red, "red", Solid, 0xFF5757, 0xB02A2A),
    swatch(P::Pink, "pink", Solid, 0xFF6ED4, 0xA23383),
    swatch(P::Purple, "purple", Solid, 0xAD6FFF, 0x6B37B8),
    swatch(P::Brown, "brown", Solid, 0xCA896F, 0x7D4F3D),
    swatch(P::Charcoal, "charcoal", Solid, 0x5F6672, 0x4A505A),
    swatch(P::Grey, "grey", Solid, 0xBBBEC3, 0x6B6F77),
    swatch(P::White, "white", Soft, 0xFFFFFF, 0x27272A),
    swatch(P::Paper, "paper", Soft, 0xF7F7F8, 0x2E2E33),
    swatch(P::Mist, "mist", Soft, 0xE4E6E8, 0x3F3F46),
    swatch(P::Butter, "butter", Soft, 0xFFF4C2, 0x4A4220),
    swatch(P::Mint, "mint", Soft, 0xDDF5E3, 0x1F3D2A),
    swatch(P::Sky, "sky", Soft, 0xDCEEFF, 0x1E3550),
    swatch(P::Blush, "blush", Soft, 0xFDE2E4, 0x4A2328),
];

/// The six text colours offered in the text toolbar (DR6.3). Any palette colour or HEX is accepted in the source.
pub const TEXT_COLORS: [PaletteColor; 6] = [P::Red, P::Orange, P::Green, P::Blue, P::Purple, P::Grey];
/// The six highlight colours offered in the text toolbar (DR6.3). `==text==` is the first one.
pub const HIGHLIGHT_COLORS: [PaletteColor; 6] = [P::Yellow, P::Green, P::Blue, P::Pink, P::Purple, P::Orange];
/// The highlight `==text==` gives.
pub const DEFAULT_HIGHLIGHT: PaletteColor = P::Yellow;

impl PaletteColor {
    pub fn swatch(self) -> &'static Swatch {
        PALETTE.iter().find(|swatch| swatch.color == self).expect("every PaletteColor has a PALETTE entry")
    }

    pub fn name(self) -> &'static str {
        self.swatch().name
    }

    pub fn from_name(name: &str) -> Option<Self> {
        PALETTE.iter().find(|swatch| swatch.name == name).map(|swatch| swatch.color)
    }

    pub fn fill(self, theme: Theme) -> Rgba {
        let swatch = self.swatch();
        match theme {
            Theme::Light => swatch.light,
            Theme::Dark => swatch.dark,
        }
    }
}

/// A colour as rich text and items refer to it.
///
/// In the Markdown source and in JSON it is one string: a palette name (`red`), `#rrggbb`, or `project-N` for the
/// N-th project colour (0-based).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String")]
pub enum ColorRef {
    Palette(PaletteColor),
    /// A custom colour. Its alpha is always 255.
    Hex(Rgba),
    /// An index into the project's colours (DR5.11.4).
    Project(u16),
}

// By hand because `Rgba` doesn't derive `Hash`; the layout cache hashes styles.
impl std::hash::Hash for ColorRef {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            ColorRef::Palette(color) => color.hash(state),
            ColorRef::Hex(rgba) => rgba.0.hash(state),
            ColorRef::Project(index) => index.hash(state),
        }
    }
}

const PROJECT_PREFIX: &str = "project-";

impl ColorRef {
    pub fn parse(text: &str) -> Option<ColorRef> {
        if let Some(digits) = text.strip_prefix('#') {
            return parse_hex(digits).map(ColorRef::Hex);
        }
        if let Some(index) = text.strip_prefix(PROJECT_PREFIX) {
            let is_canonical = !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit());
            let is_canonical = is_canonical && (index == "0" || !index.starts_with('0'));
            return if is_canonical { index.parse().ok().map(ColorRef::Project) } else { None };
        }
        PaletteColor::from_name(text).map(ColorRef::Palette)
    }

    /// The fill this colour shows in `theme`. A project colour index past the end reads as grey.
    pub fn fill(self, theme: Theme, project_colors: &[Rgba]) -> Rgba {
        match self {
            ColorRef::Palette(color) => color.fill(theme),
            ColorRef::Hex(rgba) => rgba,
            ColorRef::Project(index) => {
                project_colors.get(usize::from(index)).copied().unwrap_or_else(|| PaletteColor::Grey.fill(theme))
            }
        }
    }
}

impl std::fmt::Display for ColorRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ColorRef::Palette(color) => f.write_str(color.name()),
            ColorRef::Hex(Rgba([r, g, b, _])) => write!(f, "#{r:02x}{g:02x}{b:02x}"),
            ColorRef::Project(index) => write!(f, "{PROJECT_PREFIX}{index}"),
        }
    }
}

impl From<ColorRef> for String {
    fn from(color: ColorRef) -> String {
        color.to_string()
    }
}

impl TryFrom<String> for ColorRef {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let error = || format!("unknown colour {text:?}: use a palette name, #rrggbb or project-N");
        ColorRef::parse(&text).ok_or_else(error)
    }
}

/// `rrggbb`, either case. Exactly six hex digits.
fn parse_hex(digits: &str) -> Option<Rgba> {
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some(hex(value))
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
pub fn highlight_fill(color: ColorRef, theme: Theme, project_colors: &[Rgba]) -> Rgba {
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
        let solid = PALETTE.iter().filter(|swatch| swatch.group == SwatchGroup::Solid).count();
        let soft = PALETTE.iter().filter(|swatch| swatch.group == SwatchGroup::Soft).count();
        assert_eq!((solid, soft), (12, 7));
    }

    #[test]
    fn every_palette_colour_has_a_unique_name_that_reads_back() {
        for swatch in PALETTE {
            assert_eq!(PaletteColor::from_name(swatch.name), Some(swatch.color));
            assert_eq!(swatch.color.name(), swatch.name);
        }
    }

    #[test]
    fn text_on_any_palette_fill_reaches_four_and_a_half_to_one_in_both_themes() {
        for swatch in PALETTE {
            for theme in THEMES {
                let fill = swatch.color.fill(theme);
                let ratio = contrast(text_on(fill), fill);
                assert!(ratio >= MIN_TEXT_CONTRAST, "{} {theme:?}: {ratio:.2}", swatch.name);
            }
        }
    }

    #[test]
    fn coloured_text_is_readable_on_the_theme_background_for_every_palette_colour() {
        for swatch in PALETTE {
            for theme in THEMES {
                let ink = readable(swatch.color.fill(theme), theme.background());
                let ratio = contrast(ink, theme.background());
                assert!(ratio >= MIN_TEXT_CONTRAST, "{} {theme:?}: {ratio:.2}", swatch.name);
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
        for swatch in PALETTE {
            for theme in THEMES {
                let fill = highlight_fill(ColorRef::Palette(swatch.color), theme, &[]);
                let ratio = contrast(theme.text(), fill);
                assert!(ratio >= MIN_TEXT_CONTRAST, "{} {theme:?}: {ratio:.2}", swatch.name);
            }
        }
    }

    #[test]
    fn colour_refs_read_and_write_names_hex_and_project_slots() {
        for text in ["red", "#a1b2c3", "project-0", "project-12"] {
            assert_eq!(ColorRef::parse(text).unwrap().to_string(), text);
        }
        assert_eq!(ColorRef::parse("#A1B2C3"), ColorRef::parse("#a1b2c3"));
        for bad in ["crimson", "#abc", "#gggggg", "project-", "project-01", "project-x"] {
            assert_eq!(ColorRef::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_missing_project_colour_falls_back_to_grey() {
        let colors = [hex(0x123456)];
        assert_eq!(ColorRef::Project(0).fill(Theme::Light, &colors), hex(0x123456));
        assert_eq!(ColorRef::Project(5).fill(Theme::Light, &colors), PaletteColor::Grey.fill(Theme::Light));
    }

    #[test]
    fn colour_refs_are_plain_strings_in_json() {
        let json = serde_json::to_string(&ColorRef::Palette(PaletteColor::Mint)).unwrap();
        assert_eq!(json, "\"mint\"");
        assert!(serde_json::from_str::<ColorRef>("\"nope\"").is_err());
    }
}
