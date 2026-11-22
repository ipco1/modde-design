//! Kiroween palette + small conversions between core and egui types.

use eframe::egui::{self, Color32, Pos2, Vec2};
use fc_core::{Rgba, V2, v2};

pub const BG: Color32 = Color32::from_rgb(18, 15, 24);
pub const PANEL: Color32 = Color32::from_rgb(26, 22, 34);
pub const CANVAS: Color32 = Color32::from_rgb(14, 12, 19);
pub const GRID: Color32 = Color32::from_rgb(44, 37, 58);
pub const ACCENT: Color32 = Color32::from_rgb(160, 110, 255);
pub const SLIME: Color32 = Color32::from_rgb(124, 252, 138);
pub const PUMPKIN: Color32 = Color32::from_rgb(255, 140, 40);
pub const BLOOD: Color32 = Color32::from_rgb(255, 70, 90);
pub const TEXT_DIM: Color32 = Color32::from_rgb(150, 140, 170);

pub fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = PANEL;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = BG;
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.55);
    visuals.selection.stroke = egui::Stroke::new(1.0, ACCENT);
    visuals.hyperlink_color = SLIME;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    ctx.set_visuals(visuals);
}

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

/// White floating island (v2/v3 panels): 12 radius, hairline, soft shadow, 8 px outer margin.
/// OWNER: agent `theme-icons` (restyle freely, keep the signature).
pub fn island_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::WHITE)
        .corner_radius(12)
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(228, 228, 231)))
        .inner_margin(egui::Margin::same(10))
        .outer_margin(egui::Margin::same(8))
}
