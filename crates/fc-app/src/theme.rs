//! Design tokens for light and dark, the egui style built from them, fonts, and small conversions between core and
//! egui types.
//!
//! Token names and values come from the variables of `modde ui.pen` (frame `01 · Fundamentos`, light `XG72E`,
//! dark `J0MIuW`). A pen variable `bg/canvas` is the function `bg_canvas()` here. Chrome is grey; colour only means
//! something (content, people, state) plus the one accent.
//!
//! Tokens are functions, not constants, because their value depends on the active [`ThemeMode`]. Reading one is an
//! atomic load and a field read, so they are cheap enough to call per widget per frame. Switch the mode with
//! [`set_mode`], which also restyles egui.
//!
//! Contrast: `text_tertiary` (#A3A3A3 light) is below 4.5:1 on white and is for disabled text only. Meta text,
//! counts and hints use `text_secondary` (#6B6B6B, 5.3:1 on white, 4.9:1 on `bg_canvas`).
//!
//! This file holds the active mode, the token functions, the sizes and the conversions. The colour values are in
//! `theme/palette.rs`, the fonts in `theme/fonts.rs` and the egui style in `theme/style.rs`; all three are re-exported
//! here, so everything stays `theme::<name>`.

use eframe::egui::{self, Color32, Pos2, Vec2};
use fc_core::{Rgba, V2, v2};
#[cfg(not(test))]
use std::sync::atomic::{AtomicBool, Ordering};

// Explicit paths: `examples/richtext.rs` includes this file with `#[path]`, where a plain `mod` would look
// next to it instead of under `theme/`.
#[path = "theme/fonts.rs"]
mod fonts;
#[path = "theme/palette.rs"]
mod palette;
#[path = "theme/style.rs"]
mod style;

pub use fonts::*;
pub use palette::{DARK, LIGHT, Palette};
pub use style::*;

// ---------------------------------------------------------------------------------------------------------------
// Mode and tokens
// ---------------------------------------------------------------------------------------------------------------

/// Light or dark chrome (the pen's `mode` theme axis). The same type is the `theme` of the live `view_set`, so the
/// app and an agent name the modes the same way.
pub use fc_core::remote::ThemeMode;

/// Whether the dark palette is active. One flag for the app's one window; the tests keep one per thread, so a test
/// that switches the mode never changes the palette another test is reading.
#[cfg(not(test))]
static IS_DARK: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
thread_local! {
    static IS_DARK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn is_dark() -> bool {
    #[cfg(not(test))]
    return IS_DARK.load(Ordering::Relaxed);
    #[cfg(test)]
    return IS_DARK.with(std::cell::Cell::get);
}

fn store_is_dark(is_dark: bool) {
    #[cfg(not(test))]
    IS_DARK.store(is_dark, Ordering::Relaxed);
    #[cfg(test)]
    IS_DARK.with(|flag| flag.set(is_dark));
}

/// The active mode.
pub fn mode() -> ThemeMode {
    if is_dark() { ThemeMode::Dark } else { ThemeMode::Light }
}

/// The palette of the active mode.
pub fn palette() -> &'static Palette {
    match mode() {
        ThemeMode::Light => &LIGHT,
        ThemeMode::Dark => &DARK,
    }
}

/// Switches every token and egui's style to `mode`. Cheap; the next frame paints in the new colours.
pub fn set_mode(ctx: &egui::Context, mode: ThemeMode) {
    store_is_dark(mode == ThemeMode::Dark);
    install_style(ctx);
}

macro_rules! tokens {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        $(
            $(#[$doc])*
            pub fn $name() -> Color32 {
                palette().$name
            }
        )*
    };
}

tokens!(
    /// The board background (`bg/canvas`).
    bg_canvas,
    /// Dot grid on the board.
    bg_canvas_dot,
    /// Panels, bars, cards' chrome (`bg/panel`).
    bg_panel,
    /// Menus, popovers, modals (`bg/elevated`).
    bg_elevated,
    /// Hover overlay, translucent, painted over a surface.
    bg_hover,
    /// Pressed or selected overlay, translucent.
    bg_pressed,
    /// Text fields and inputs.
    bg_input,
    /// Tooltip body.
    bg_tooltip,
    bg_section,
    bg_wall,
    /// Behind modals.
    overlay_scrim,
    /// The dark surface of menus (`overlay/bg`), the same in both themes.
    overlay_bg,
    /// Dividers in dark menus (`overlay/line`).
    overlay_line,
    /// A hovered button or row on the dark surface (`overlay/hover`).
    overlay_hover,
    /// A pressed or open button on the dark surface (`overlay/pressed`).
    overlay_pressed,
    /// A number or text field inside a dark menu (`overlay/field`).
    overlay_field,
    /// Text and icons on the dark surface (`overlay/text`).
    overlay_text,
    /// Shortcuts and headers in dark menus (`overlay/text-secondary`, 8.9:1 on `overlay/bg`).
    overlay_text_secondary,
    /// Disabled rows in dark menus (`overlay/text-disabled`; disabled text may fail 4.5:1).
    overlay_text_disabled,
    /// The dark surface's edge: none in the light theme, a faint white line in the dark one.
    overlay_border,
    overlay_shadow,
    border_subtle,
    /// Strong borders: inputs, focus-less outlines, minimap box.
    border_strong,
    /// The edge of a checkbox, a radio or a switch's track while off (3:1 on every surface).
    border_control,
    /// Titles and body text.
    text_primary,
    /// Labels, meta, hints, counts.
    text_secondary,
    /// Disabled text only (fails 4.5:1).
    text_tertiary,
    text_on_accent,
    icon_default,
    icon_secondary,
    icon_disabled,
    icon_on_accent,
    highlight_green,
    highlight_pink,
    text_color_green,
    text_color_red,
    text_color_orange,
    text_color_purple,
    card_purple,
    /// The one accent: selection, primary action, focus.
    accent,
    /// Selected rows, text selection, accent tints.
    accent_subtle,
    /// Accent-coloured text and links (meets 4.5:1).
    accent_text,
    /// An orange fill under white text (primary buttons, badges): `accent_fill`.
    accent_fill,
    /// Errors, delete, overdue.
    danger,
    warning,
    success,
    /// Draft's brand colour (`mode/draft`).
    mode_draft,
    /// Design's brand colour (`mode/design`).
    mode_design,
    /// Motion's brand colour (`mode/motion`).
    mode_motion,
    /// Marquee and selection outlines on the canvas.
    selection_box,
    /// Selection outlines of components and instances.
    selection_component,
    /// Component and instance names.
    text_component,
    /// Measurements, smart guides, auto layout bands (`measure/red`).
    measure_red,
    /// A selected component or instance row (`selection/component-subtle`).
    selection_component_subtle,
);

/// Default hairline (`border/default`).
pub fn border() -> Color32 {
    palette().border_default
}

// ---------------------------------------------------------------------------------------------------------------
// Sizes (pen `size/*`, `radius/*`, `space/*`)
// ---------------------------------------------------------------------------------------------------------------

pub const ICON_SIZE: f32 = 16.0;
pub const ICON_SIZE_LG: f32 = 20.0;
pub const ICON_BUTTON_SIZE: f32 = 24.0;
pub const TOOL_BUTTON_SIZE: f32 = 32.0;
pub const FIELD_HEIGHT: f32 = 24.0;
/// Fields in modals (`Input/lg`, H-05).
pub const FIELD_HEIGHT_LG: f32 = 32.0;
pub const LAYER_ROW_HEIGHT: f32 = 28.0;
pub const TOPBAR_HEIGHT: f32 = 44.0;
pub const PANEL_LEFT_WIDTH: f32 = 240.0;
pub const PANEL_RIGHT_WIDTH: f32 = 240.0;

pub const RADIUS_XS: u8 = 2;
pub const RADIUS_SM: u8 = 4;
pub const RADIUS_MD: u8 = 6;
pub const RADIUS_LG: u8 = 8;
pub const RADIUS_XL: u8 = 12;

/// Focus ring width and its offset outside the focused control.
pub const FOCUS_RING_WIDTH: f32 = 2.0;
pub const FOCUS_RING_OFFSET: f32 = 1.0;

/// UI type scale (pen `font/ui-*`).
pub const UI_XS: f32 = 11.0;
pub const UI_SM: f32 = 12.0;
pub const UI_MD: f32 = 13.0;
pub const UI_LG: f32 = 14.0;
/// Canvas heading size (pen `font/canvas-h2`), world units.
pub const CANVAS_H2: f32 = 18.0;


// ---------------------------------------------------------------------------------------------------------------
// Legibility of canvas marks
// ---------------------------------------------------------------------------------------------------------------

/// The contrast WCAG asks of small text.
pub const MIN_TEXT_CONTRAST: f32 = 4.5;

/// Share of the way to black or white each step of [`legible_on`] takes.
const LEGIBLE_STEP: f32 = 0.03;

fn relative_luminance(color: Color32) -> f32 {
    let channel = |value: u8| {
        let value = f32::from(value) / 255.0;
        if value <= 0.03928 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

/// WCAG contrast ratio of two opaque colours.
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let (first, second) = (relative_luminance(a), relative_luminance(b));
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

/// `color` moved toward black (when `surface` is lighter than it) or toward white (when darker), just far enough
/// to reach [`MIN_TEXT_CONTRAST`] against `surface`; unchanged when it already does. The canvas marks use it
/// where the kit's colour fails 4.5:1: the label fills under white text and the selected frame's title (the
/// kit's blue `#0D99FF` is 3:1 against white).
pub fn legible_on(color: Color32, surface: Color32) -> Color32 {
    let target = if relative_luminance(surface) > relative_luminance(color) { Color32::BLACK } else { Color32::WHITE };
    let mut legible = color;
    for _ in 0..40 {
        if contrast_ratio(legible, surface) >= MIN_TEXT_CONTRAST {
            break;
        }
        legible = legible.lerp_to_gamma(target, LEGIBLE_STEP);
    }
    legible
}

/// The fill of a mark's value label under white text: the kit's colour, darkened only as far as 4.5:1 needs.
pub fn label_fill(kit_color: Color32) -> Color32 {
    legible_on(kit_color, text_on_accent())
}

// ---------------------------------------------------------------------------------------------------------------
// Content colours
// ---------------------------------------------------------------------------------------------------------------

/// What a stored content colour (a note's, a wall's, a swatch's; stored as its light value) paints as in the active
/// mode: a palette colour's dark variant in dark mode (white notes become `bg/panel`), anything else as stored.
/// Alpha is kept, so a transparent note stays transparent. Cards and the colour picker both paint through it.
pub fn content_surface(fill: Rgba) -> Rgba {
    if mode() == ThemeMode::Light || fill.0[3] == 0 {
        return fill;
    }
    let [red, green, blue, alpha] = fill.0;
    let opaque = Rgba::rgb(red, green, blue);
    match fc_core::color::palette::PALETTE.iter().find(|entry| entry.light == opaque) {
        Some(entry) => Rgba([entry.dark.0[0], entry.dark.0[1], entry.dark.0[2], alpha]),
        None => fill,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Conversions
// ---------------------------------------------------------------------------------------------------------------

pub fn to_v2(p: Pos2) -> V2 {
    v2(p.x, p.y)
}

pub fn vec(p: V2) -> Vec2 {
    egui::vec2(p.x, p.y)
}

pub fn color(c: Rgba, opacity: f32) -> Color32 {
    let [r, g, b, a] = c.0;
    Color32::from_rgba_unmultiplied(r, g, b, a).gamma_multiply(opacity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_mode_switches_the_tokens() {
        let ctx = egui::Context::default();
        set_mode(&ctx, ThemeMode::Dark);
        assert_eq!(bg_canvas(), DARK.bg_canvas);
        set_mode(&ctx, ThemeMode::Light);
        assert_eq!(bg_canvas(), LIGHT.bg_canvas);
    }

    #[test]
    fn legible_on_darkens_on_a_light_surface_and_leaves_a_passing_colour_alone() {
        let blue = Color32::from_rgb(0x0D, 0x99, 0xFF);
        assert!(contrast_ratio(blue, Color32::WHITE) < MIN_TEXT_CONTRAST, "the kit's blue fails on white");
        let darker = legible_on(blue, Color32::WHITE);
        assert!(contrast_ratio(darker, Color32::WHITE) >= MIN_TEXT_CONTRAST);
        assert!(darker.g() < blue.g());
        assert_eq!(legible_on(Color32::BLACK, Color32::WHITE), Color32::BLACK);
    }

    #[test]
    fn legible_on_lightens_on_a_dark_surface() {
        let dark_violet = Color32::from_rgb(0x30, 0x10, 0x60);
        let surface = Color32::from_rgb(0x1E, 0x1E, 0x1E);
        assert!(contrast_ratio(dark_violet, surface) < MIN_TEXT_CONTRAST);
        let lighter = legible_on(dark_violet, surface);
        assert!(contrast_ratio(lighter, surface) >= MIN_TEXT_CONTRAST);
        assert!(lighter.b() > dark_violet.b());
    }

    #[test]
    fn the_measure_red_is_the_kits_in_both_themes() {
        let ctx = egui::Context::default();
        set_mode(&ctx, ThemeMode::Light);
        assert_eq!(measure_red(), Color32::from_rgb(0xF2, 0x48, 0x22));
        set_mode(&ctx, ThemeMode::Dark);
        assert_eq!(measure_red(), Color32::from_rgb(0xFF, 0x6A, 0x4D));
    }
}
