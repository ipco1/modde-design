//! v3 light palette, egui style, fonts, plus small conversions between core and egui types.
//!
//! Token names and values come from `docs/design/frankencanvas-v2.md` (token table) and the v3 frame `T0uGix`.
//! Chrome is grey; colour only means something (content, people, state) plus the one blue accent.
//!
//! Measured contrast (WCAG): TEXT_3 `#71717A` is 4.83:1 on white, 4.51:1 on WALL_BG, but only 4.12:1 on CANVAS_BG and
//! 3.86:1 on SECTION_BG, so text placed straight on the canvas or a section should use TEXT_2 (6.58:1 on CANVAS_BG).

// ponytail: temporary; several tokens/helpers are for modules other agents are still writing. Remove once used.
#![allow(dead_code)]

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2, Stroke, TextStyle,
    Vec2, epaint::Shadow,
};
use fc_core::{Rgba, V2, v2};
use std::sync::Arc;

// ---------------------------------------------------------------------------------------------------------------
// v3 tokens
// ---------------------------------------------------------------------------------------------------------------

/// `fc-canvas`: the board background (Milanote's canvas grey).
pub const CANVAS_BG: Color32 = Color32::from_rgb(0xEB, 0xED, 0xEE);
/// `fc-island`: floating panels, cards, popups.
pub const ISLAND: Color32 = Color32::WHITE;
/// Hairline: island borders, separators, card outlines.
pub const LINE: Color32 = Color32::from_rgb(0xE4, 0xE4, 0xE7);
/// Stronger hairline: button and input borders.
pub const LINE_2: Color32 = Color32::from_rgb(0xD4, 0xD4, 0xD8);
/// Primary text (titles, body).
pub const TEXT: Color32 = Color32::from_rgb(0x18, 0x18, 0x1B);
/// Secondary text and idle icons.
pub const TEXT_2: Color32 = Color32::from_rgb(0x52, 0x52, 0x5B);
/// Tertiary text (meta, counts). 4.83:1 on white; don't use it on CANVAS_BG / SECTION_BG.
pub const TEXT_3: Color32 = Color32::from_rgb(0x71, 0x71, 0x7A);
/// One surface step up from white (hover).
pub const HOVER: Color32 = Color32::from_rgb(0xF4, 0xF4, 0xF5);
/// Pressed / selected surface.
pub const ACTIVE: Color32 = Color32::from_rgb(0xE4, 0xE4, 0xE7);
/// Soft accent surface (selected rows, text selection).
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0xEF, 0xF4, 0xFF);
/// Wall (column) background on the mood board.
pub const WALL_BG: Color32 = Color32::from_rgb(0xF7, 0xF7, 0xF8);
/// Section (Mood board / Story / Screens zone) background.
pub const SECTION_BG: Color32 = Color32::from_rgb(0xE4, 0xE6, 0xE8);

// ---------------------------------------------------------------------------------------------------------------
// Legacy names (used across the app). Values moved to the v3 palette.
// ---------------------------------------------------------------------------------------------------------------

/// App background behind the islands.
pub const BG: Color32 = CANVAS_BG;
/// Panels and islands.
pub const PANEL: Color32 = ISLAND;
/// The board.
pub const CANVAS: Color32 = CANVAS_BG;
/// Dot grid on the canvas. ponytail: `#D4D7DA` chosen so the dots read on CANVAS_BG without noise.
pub const GRID: Color32 = Color32::from_rgb(0xD4, 0xD7, 0xDA);
/// The one accent (`fc-accent`, 5.17:1 on white): selection, primary CTA.
pub const ACCENT: Color32 = Color32::from_rgb(0x25, 0x63, 0xEB);
/// Story meaning: Start, connections, `set` effects. ponytail: green-700 `#15803D` (5.02:1 on white).
pub const SLIME: Color32 = Color32::from_rgb(0x15, 0x80, 0x3D);
/// Story meaning: keyframes, `if` conditions, warnings. ponytail: amber-700 `#B45309` (5.02:1 on white).
pub const PUMPKIN: Color32 = Color32::from_rgb(0xB4, 0x53, 0x09);
/// Anomaly only: record, delete, errors. ponytail: red-600 `#DC2626` (4.83:1 on white).
pub const BLOOD: Color32 = Color32::from_rgb(0xDC, 0x26, 0x26);
/// Dim text = TEXT_3.
pub const TEXT_DIM: Color32 = TEXT_3;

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
        corner_radius: CornerRadius::same(8),
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    }
}

fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::light();
    let hair = Stroke::new(1.0, LINE_2);

    // Labels and separators.
    v.widgets.noninteractive = widget(ISLAND, ISLAND, Stroke::new(1.0, LINE), TEXT);
    // Idle buttons are white with a hairline (v3 "Pick route"); checkboxes / slider rails use HOVER.
    v.widgets.inactive = widget(HOVER, ISLAND, hair, TEXT);
    v.widgets.hovered = widget(ACTIVE, HOVER, hair, TEXT);
    v.widgets.active = widget(ACTIVE, ACTIVE, hair, TEXT);
    v.widgets.open = widget(HOVER, HOVER, hair, TEXT);

    v.selection.bg_fill = ACCENT_SOFT;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    v.weak_text_color = Some(TEXT_3);

    v.faint_bg_color = Color32::from_rgb(0xFA, 0xFA, 0xFA);
    v.extreme_bg_color = ISLAND;
    v.text_edit_bg_color = Some(HOVER);
    v.code_bg_color = HOVER;
    v.warn_fg_color = PUMPKIN;
    v.error_fg_color = BLOOD;

    v.window_fill = ISLAND;
    v.panel_fill = ISLAND;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    // ponytail: popup/window shadow values are my call (soft, neutral, no colour).
    v.window_shadow = Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(20) };
    v.popup_shadow = Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_black_alpha(20) };
    v.window_highlight_topmost = false;

    v.text_cursor.stroke = Stroke::new(2.0, ACCENT);
    v.striped = false;
    v
}

fn style() -> egui::Style {
    let mut s = egui::Style { visuals: visuals(), ..Default::default() };
    // ponytail: type scale is my call (13 body, 11 small, 16 heading), on the 4 px rhythm via line height.
    s.text_styles = [
        (TextStyle::Small, regular(11.0)),
        (TextStyle::Body, regular(13.0)),
        (TextStyle::Button, regular(13.0)),
        (TextStyle::Heading, semibold(16.0)),
        (TextStyle::Monospace, mono(12.0)),
    ]
    .into();

    let sp = &mut s.spacing;
    sp.item_spacing = egui::vec2(8.0, 6.0);
    sp.button_padding = egui::vec2(8.0, 4.0);
    sp.interact_size.y = 24.0; // targets ≥ 24×24 (isaac-dsgn §6.5)
    sp.window_margin = Margin::same(12);
    sp.menu_margin = Margin::same(6);
    sp.indent = 16.0;
    s
}

/// Installs the v3 light look: visuals, spacing, type scale and fonts. Call once at startup.
pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    let style = Arc::new(style());
    // Same style for both themes so a dark OS theme can't swap in egui's dark visuals.
    ctx.set_style_of(egui::Theme::Light, style.clone());
    ctx.set_style_of(egui::Theme::Dark, style);
    ctx.set_theme(egui::Theme::Light);
}

/// Card shadow: 0 1 3, ~10% black.
pub fn card_shadow() -> Shadow {
    Shadow { offset: [0, 1], blur: 3, spread: 0, color: Color32::from_black_alpha(26) }
}

/// White floating island (v2/v3 panels): 12 radius, hairline, soft shadow (0 1 3 6%), 8 px outer margin.
pub fn island_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(ISLAND)
        .corner_radius(12)
        .stroke(Stroke::new(1.0, LINE))
        .shadow(Shadow { offset: [0, 1], blur: 3, spread: 0, color: Color32::from_black_alpha(15) })
        .inner_margin(Margin::same(10))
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
}
