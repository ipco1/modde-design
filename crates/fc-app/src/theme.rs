//! Design tokens for light and dark, the egui style built from them, fonts, and small conversions between core and
//! egui types.
//!
//! Token names and values come from the variables of `kiroween thing.pen` (frame `01 · Fundamentos`, light `XG72E`,
//! dark `J0MIuW`). A pen variable `bg/canvas` is the function `bg_canvas()` here. Chrome is grey; colour only means
//! something (content, people, state) plus the one accent.
//!
//! Tokens are functions, not constants, because their value depends on the active [`ThemeMode`]. Reading one is an
//! atomic load and a field read, so they are cheap enough to call per widget per frame. Switch the mode with
//! [`set_mode`], which also restyles egui.
//!
//! Contrast: `text_tertiary` (#A3A3A3 light) is below 4.5:1 on white and is for disabled text only. Meta text,
//! counts and hints use `text_secondary` (#6B6B6B, 5.3:1 on white, 4.9:1 on `bg_canvas`).

#![expect(dead_code, reason = "tokens and sizes for the interface pass that the UI modules are switching to")]

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2, Stroke, TextStyle,
    Vec2, epaint::Shadow,
};
use fc_core::{Rgba, V2, v2};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

// ---------------------------------------------------------------------------------------------------------------
// Mode and palette
// ---------------------------------------------------------------------------------------------------------------

/// Light or dark chrome (the pen's `mode` theme axis).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
}

/// Every colour token of one theme. Field names follow the pen variables (`border/default` is `border_default`).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg_canvas: Color32,
    pub bg_canvas_dot: Color32,
    pub bg_panel: Color32,
    pub bg_elevated: Color32,
    pub bg_hover: Color32,
    pub bg_pressed: Color32,
    pub bg_input: Color32,
    pub bg_tooltip: Color32,
    /// Board sections (zones on the mood board). Not a pen variable.
    pub bg_section: Color32,
    /// Wall (column) body on the mood board. Not a pen variable.
    pub bg_wall: Color32,
    pub overlay_scrim: Color32,
    pub border_default: Color32,
    pub border_subtle: Color32,
    pub border_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_tertiary: Color32,
    /// Text on the accent fill (primary buttons, selected segment).
    pub text_on_accent: Color32,
    pub icon_default: Color32,
    pub icon_secondary: Color32,
    pub icon_disabled: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_pressed: Color32,
    pub accent_subtle: Color32,
    pub accent_text: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub success: Color32,
    pub selection_box: Color32,
    pub selection_component: Color32,
    pub shadow_sm: Color32,
    pub shadow_md: Color32,
    pub shadow_lg: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// `#RRGGBBAA` as the pen writes it, unmultiplied.
const fn rgba(hex: u32) -> Color32 {
    Color32::from_rgba_unmultiplied_const((hex >> 24) as u8, (hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const LIGHT: Palette = Palette {
    bg_canvas: rgb(0xF5F5F5),
    bg_canvas_dot: rgba(0x00000014),
    bg_panel: rgb(0xFFFFFF),
    bg_elevated: rgb(0xFFFFFF),
    bg_hover: rgba(0x0000000D),
    bg_pressed: rgba(0x0000001A),
    bg_input: rgb(0xF5F5F5),
    bg_tooltip: rgb(0x1E1E1E),
    // ponytail: section and wall greys are not pen variables; one step off the canvas until the cards pass picks
    // them from `04 · Componentes Draft`.
    bg_section: rgb(0xEBEBEB),
    bg_wall: rgb(0xFAFAFA),
    overlay_scrim: rgba(0x00000066),
    border_default: rgb(0xE6E6E6),
    border_subtle: rgb(0xF0F0F0),
    border_strong: rgb(0xB3B3B3),
    text_primary: rgb(0x1E1E1E),
    text_secondary: rgb(0x6B6B6B),
    text_tertiary: rgb(0xA3A3A3),
    text_on_accent: rgb(0xFFFFFF),
    icon_default: rgb(0x2C2C2C),
    icon_secondary: rgb(0x757575),
    icon_disabled: rgb(0xC7C7C7),
    accent: rgb(0x0070D6),
    accent_hover: rgb(0x005FB8),
    accent_pressed: rgb(0x00519E),
    accent_subtle: rgba(0x0070D61A),
    accent_text: rgb(0x0068C7),
    danger: rgb(0xF24822),
    warning: rgb(0xF2A60C),
    success: rgb(0x14AE5C),
    selection_box: rgb(0x0D99FF),
    selection_component: rgb(0x9747FF),
    // ponytail: shadow colours guessed (the pen names sm/md/lg offsets and blurs; alpha read off the exports).
    shadow_sm: rgba(0x00000014),
    shadow_md: rgba(0x0000001F),
    shadow_lg: rgba(0x00000029),
};

pub const DARK: Palette = Palette {
    bg_canvas: rgb(0x1E1E1E),
    bg_canvas_dot: rgba(0xFFFFFF14),
    bg_panel: rgb(0x2C2C2C),
    bg_elevated: rgb(0x383838),
    bg_hover: rgba(0xFFFFFF14),
    bg_pressed: rgba(0xFFFFFF24),
    bg_input: rgb(0x383838),
    bg_tooltip: rgb(0x4A4A4A),
    bg_section: rgb(0x262626),
    bg_wall: rgb(0x252525),
    overlay_scrim: rgba(0x00000099),
    border_default: rgb(0x444444),
    border_subtle: rgb(0x3A3A3A),
    border_strong: rgb(0x6B6B6B),
    text_primary: rgb(0xF5F5F5),
    text_secondary: rgb(0xB3B3B3),
    text_tertiary: rgb(0x7A7A7A),
    text_on_accent: rgb(0xFFFFFF),
    icon_default: rgb(0xE6E6E6),
    icon_secondary: rgb(0xA6A6A6),
    icon_disabled: rgb(0x5C5C5C),
    accent: rgb(0x0070D6),
    accent_hover: rgb(0x0075D9),
    accent_pressed: rgb(0x0062B8),
    accent_subtle: rgba(0x3D9BFF33),
    accent_text: rgb(0x4DB5FF),
    danger: rgb(0xFF6A4D),
    warning: rgb(0xFFC233),
    success: rgb(0x3CCB7F),
    selection_box: rgb(0x0D99FF),
    selection_component: rgb(0xA866FF),
    shadow_sm: rgba(0x00000052),
    shadow_md: rgba(0x00000066),
    shadow_lg: rgba(0x0000007A),
};

static IS_DARK: AtomicBool = AtomicBool::new(false);

/// The active mode.
pub fn mode() -> ThemeMode {
    if IS_DARK.load(Ordering::Relaxed) { ThemeMode::Dark } else { ThemeMode::Light }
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
    IS_DARK.store(mode == ThemeMode::Dark, Ordering::Relaxed);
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
    border_default,
    border_subtle,
    /// Strong borders: inputs, focus-less outlines, minimap box.
    border_strong,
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
    /// The one accent: selection, primary action, focus.
    accent,
    accent_hover,
    accent_pressed,
    /// Selected rows, text selection, accent tints.
    accent_subtle,
    /// Accent-coloured text and links (meets 4.5:1).
    accent_text,
    /// Errors, delete, overdue.
    danger,
    warning,
    success,
    /// Marquee and selection outlines on the canvas.
    selection_box,
    /// Component selection (Design mode).
    selection_component,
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
/// Canvas type scale (pen `font/canvas-*`), world units.
pub const CANVAS_BODY: f32 = 14.0;
pub const CANVAS_H2: f32 = 18.0;
pub const CANVAS_H1: f32 = 24.0;
pub const CANVAS_DISPLAY: f32 = 32.0;

// ---------------------------------------------------------------------------------------------------------------
// Fonts
// ---------------------------------------------------------------------------------------------------------------

pub const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const GEIST_MONO: &[u8] = include_bytes!("../assets/fonts/GeistMono-Regular.ttf");

/// Named font family for Inter Medium (500).
pub const FAMILY_MEDIUM: &str = "Inter-Medium";
/// Named font family for Inter SemiBold (600).
pub const FAMILY_SEMIBOLD: &str = "Inter-SemiBold";

/// Inter Regular (400) at `size`.
pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Inter Medium (500) at `size`.
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_MEDIUM.into()))
}

/// Inter SemiBold (600) at `size`.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_SEMIBOLD.into()))
}

/// Geist Mono at `size` (numbers, code).
pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

/// Inter as Proportional, Geist Mono as Monospace, egui's default fonts kept after them as fallback for symbols.
fn fonts() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    for (name, bytes) in [
        ("Inter-Regular", INTER_REGULAR),
        (FAMILY_MEDIUM, INTER_MEDIUM),
        (FAMILY_SEMIBOLD, INTER_SEMIBOLD),
        ("GeistMono-Regular", GEIST_MONO),
    ] {
        defs.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }

    let proportional = defs.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "Inter-Regular".to_owned());
    let fallback = proportional.clone();

    defs.families.entry(FontFamily::Monospace).or_default().insert(0, "GeistMono-Regular".to_owned());

    for name in [FAMILY_MEDIUM, FAMILY_SEMIBOLD] {
        let mut list = vec![name.to_owned()];
        list.extend(fallback.iter().cloned());
        defs.families.insert(FontFamily::Name(name.into()), list);
    }
    defs
}

// ---------------------------------------------------------------------------------------------------------------
// Style
// ---------------------------------------------------------------------------------------------------------------

fn widget(fill: Color32, weak: Color32, border: Stroke, fg: Color32) -> egui::style::WidgetVisuals {
    egui::style::WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: weak,
        bg_stroke: border,
        corner_radius: CornerRadius::same(RADIUS_MD),
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    }
}

fn visuals(palette: &Palette, mode: ThemeMode) -> egui::Visuals {
    let mut visuals = match mode {
        ThemeMode::Light => egui::Visuals::light(),
        ThemeMode::Dark => egui::Visuals::dark(),
    };
    let hairline = Stroke::new(1.0, palette.border_default);
    let text = palette.text_primary;

    // Labels and separators.
    visuals.widgets.noninteractive = widget(palette.bg_panel, palette.bg_panel, hairline, text);
    // Idle buttons are flat (pen ghost/secondary); checkboxes and slider rails use the input fill.
    visuals.widgets.inactive = widget(palette.bg_input, palette.bg_panel, Stroke::NONE, text);
    visuals.widgets.hovered = widget(palette.bg_pressed, palette.bg_hover, Stroke::NONE, text);
    visuals.widgets.active = widget(palette.bg_pressed, palette.bg_pressed, Stroke::NONE, text);
    visuals.widgets.open = widget(palette.bg_hover, palette.bg_hover, Stroke::NONE, text);

    visuals.selection.bg_fill = palette.accent_subtle;
    visuals.selection.stroke = Stroke::new(1.0, palette.accent);
    visuals.hyperlink_color = palette.accent_text;
    visuals.weak_text_color = Some(palette.text_secondary);

    visuals.faint_bg_color = palette.bg_input;
    visuals.extreme_bg_color = palette.bg_input;
    visuals.text_edit_bg_color = Some(palette.bg_input);
    visuals.code_bg_color = palette.bg_input;
    visuals.warn_fg_color = palette.warning;
    visuals.error_fg_color = palette.danger;

    visuals.window_fill = palette.bg_elevated;
    visuals.panel_fill = palette.bg_panel;
    visuals.window_stroke = hairline;
    visuals.window_corner_radius = CornerRadius::same(RADIUS_XL);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_LG);
    visuals.window_shadow = shadow_lg();
    visuals.popup_shadow = shadow_md();
    visuals.window_highlight_topmost = false;

    visuals.text_cursor.stroke = Stroke::new(2.0, palette.accent);
    visuals.striped = false;
    visuals
}

fn style(palette: &Palette, mode: ThemeMode) -> egui::Style {
    let mut style = egui::Style { visuals: visuals(palette, mode), ..Default::default() };
    style.text_styles = [
        (TextStyle::Small, regular(UI_XS)),
        (TextStyle::Body, regular(UI_MD)),
        (TextStyle::Button, regular(UI_MD)),
        (TextStyle::Heading, semibold(UI_LG)),
        (TextStyle::Monospace, mono(UI_SM)),
    ]
    .into();

    let spacing = &mut style.spacing;
    spacing.item_spacing = egui::vec2(8.0, 4.0);
    spacing.button_padding = egui::vec2(8.0, 4.0);
    spacing.interact_size.y = FIELD_HEIGHT; // targets ≥ 24×24 (isaac-dsgn §6.5)
    spacing.window_margin = Margin::same(12);
    spacing.menu_margin = Margin::same(4);
    spacing.indent = 16.0;
    style
}

fn install_style(ctx: &egui::Context) {
    let mode = mode();
    let style = Arc::new(style(palette(), mode));
    // Same style for both egui themes so the OS theme can't swap in egui's own visuals; our mode decides.
    ctx.set_style_of(egui::Theme::Light, style.clone());
    ctx.set_style_of(egui::Theme::Dark, style);
    ctx.set_theme(match mode {
        ThemeMode::Light => egui::Theme::Light,
        ThemeMode::Dark => egui::Theme::Dark,
    });
}

/// Installs fonts and the style of the active mode. Call once at startup.
pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    install_style(ctx);
}

/// `shadow/sm`: cards at rest. 0 2 6.
pub fn shadow_sm() -> Shadow {
    Shadow { offset: [0, 2], blur: 6, spread: 0, color: palette().shadow_sm }
}

/// `shadow/md`: floating bars, popovers. 0 4 16.
pub fn shadow_md() -> Shadow {
    Shadow { offset: [0, 4], blur: 16, spread: 0, color: palette().shadow_md }
}

/// `shadow/lg`: modals. 0 12 32.
pub fn shadow_lg() -> Shadow {
    Shadow { offset: [0, 12], blur: 32, spread: 0, color: palette().shadow_lg }
}

/// Card shadow (`shadow/sm`).
pub fn card_shadow() -> Shadow {
    shadow_sm()
}

/// Floating island (panels and bars): panel fill, `radius/xl`, hairline, `shadow/md`, 8 px outer margin.
pub fn island_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(bg_panel())
        .corner_radius(RADIUS_XL)
        .stroke(Stroke::new(1.0, border()))
        .shadow(shadow_md())
        .inner_margin(Margin::same(8))
        .outer_margin(Margin::same(8))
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
    fn fonts_register_named_families() {
        let defs = fonts();
        assert_eq!(defs.families[&FontFamily::Proportional][0], "Inter-Regular");
        assert_eq!(defs.families[&FontFamily::Monospace][0], "GeistMono-Regular");
        assert!(defs.families.contains_key(&FontFamily::Name(FAMILY_MEDIUM.into())));
        assert!(defs.families.contains_key(&FontFamily::Name(FAMILY_SEMIBOLD.into())));
    }

    #[test]
    fn pen_hex_with_alpha_is_read_as_rrggbbaa() {
        let hover = rgba(0x0000000D);
        assert_eq!(hover.a(), 0x0D);
        assert_eq!(rgb(0x0070D6), Color32::from_rgb(0x00, 0x70, 0xD6));
    }

    #[test]
    fn set_mode_switches_the_tokens() {
        let ctx = egui::Context::default();
        set_mode(&ctx, ThemeMode::Dark);
        assert_eq!(bg_canvas(), DARK.bg_canvas);
        set_mode(&ctx, ThemeMode::Light);
        assert_eq!(bg_canvas(), LIGHT.bg_canvas);
    }
}
