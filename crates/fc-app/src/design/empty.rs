//! The empty design space (kit G-01): "Start designing" in the middle of the canvas with the three frame presets
//! (Desktop, Tablet, Phone). A click on a preset adds a frame of that size (`item_create`). Shown only while the
//! space has no items, so it never covers a design.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use fc_core::kinds::frame::{FRAME_PRESETS, FramePreset};

/// One preset card, its gap, and the outline of the frame drawn inside it (kit G-01).
const PRESET_SIZE: Vec2 = vec2(176.0, 188.0);
const PRESET_GAP: f32 = 16.0;
/// Room for the preset's outline: the card minus its two text lines and padding.
const OUTLINE_BOX: Vec2 = vec2(144.0, 112.0);
const CARD_PADDING: f32 = 16.0;
const ICON_SIZE: f32 = 24.0;
/// Vertical gaps between the icon, the title, the text and the cards.
const TITLE_GAP: f32 = 12.0;
const TEXT_GAP: f32 = 8.0;
const CARDS_GAP: f32 = 32.0;

/// Draws the empty state over the canvas while the open design space has no items.
pub fn show(app: &mut FrankApp, ui: &mut Ui, canvas: Rect) {
    if !super::is_design_board(app) || !app.doc.items.is_empty() {
        return;
    }
    let ctx = ui.ctx().clone();
    let width = PRESET_SIZE.x * FRAME_PRESETS.len() as f32 + PRESET_GAP * (FRAME_PRESETS.len() as f32 - 1.0);
    let top = canvas.center().y - PRESET_SIZE.y;
    let mut picked: Option<&FramePreset> = None;
    egui::Area::new(egui::Id::unique("fc-design-empty"))
        .order(egui::Order::Middle)
        .fixed_pos(pos2(canvas.center().x - width / 2.0, top))
        .show(&ctx, |ui| {
            ui.set_width(width);
            heading(ui, width);
            ui.add_space(CARDS_GAP);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = PRESET_GAP;
                for preset in FRAME_PRESETS {
                    if preset_card(ui, preset).clicked() {
                        picked = Some(preset);
                    }
                }
            });
        });
    if let Some(preset) = picked {
        super::add_preset_frame(app, preset);
    }
}

/// The frame icon, "Start designing" and the line under it, centred.
fn heading(ui: &mut Ui, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, ICON_SIZE), Sense::hover());
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(ICON_SIZE));
    icons::paint(ui.painter(), icon_rect, Icon::Hash, theme::icon_secondary());
    ui.add_space(TITLE_GAP);
    ui.vertical_centered(|ui| {
        let title = egui::RichText::new("Start designing").font(theme::semibold(theme::UI_LG));
        ui.label(title.color(theme::text_primary()));
        ui.add_space(TEXT_GAP);
        let text = "Pick a frame size, or press F and draw one on the canvas.";
        ui.label(egui::RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    });
}

/// One preset: its shape drawn to scale, its name and its size.
fn preset_card(ui: &mut Ui, preset: &FramePreset) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(PRESET_SIZE, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let palette = theme::palette();
    let border = if response.hovered() { palette.accent } else { theme::border() };
    let painter = ui.painter();
    painter.rect(rect, theme::RADIUS_LG, palette.bg_panel, Stroke::new(1.0, border), StrokeKind::Inside);
    let scale = (OUTLINE_BOX.x / preset.size.x).min(OUTLINE_BOX.y / preset.size.y);
    let outline_size = vec2(preset.size.x * scale, preset.size.y * scale);
    let outline_center = pos2(rect.center().x, rect.top() + CARD_PADDING + OUTLINE_BOX.y / 2.0);
    let outline = Rect::from_center_size(outline_center, outline_size);
    painter.rect(outline, theme::RADIUS_MD, palette.bg_canvas, Stroke::new(1.0, theme::border()), StrokeKind::Inside);
    let name_pos = pos2(rect.center().x, outline.bottom().max(rect.top() + CARD_PADDING + OUTLINE_BOX.y) + 16.0);
    painter.text(name_pos, Align2::CENTER_CENTER, preset.name, theme::semibold(theme::UI_SM), theme::text_primary());
    let size_text = format!("{} × {}", preset.size.x, preset.size.y);
    let size_pos = name_pos + vec2(0.0, 16.0);
    painter.text(size_pos, Align2::CENTER_CENTER, size_text, theme::regular(theme::UI_XS), theme::text_secondary());
    response
}
