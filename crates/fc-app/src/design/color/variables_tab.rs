//! The colour variables of the project as a list (the picker's Variables tab, and the list the inspector's
//! "Apply a variable" button opens): a chip with the colour in the item's mode, and the name. A click picks one.

use crate::icons::Icon;
use crate::theme;
use crate::widgets;
use eframe::egui::{self, Sense, Ui, vec2};
use fc_core::Rgba;
use fc_core::variables::{Palette, VariableKind};

/// A row: height, chip side, inset (screen points).
const ROW_HEIGHT: f32 = 28.0;
const CHIP_SIDE: f32 = 14.0;
const ROW_INSET: f32 = 8.0;
/// Most rows the list shows before it scrolls.
const MAX_LIST_HEIGHT: f32 = 240.0;

/// What the list asks for.
pub enum Choice {
    /// Bind to this variable.
    Variable(String),
    /// Go back to the plain colour the layer shows.
    Detach,
}

/// The project's colour variables with their colour in `mode`; `bound` is the one the field follows, which is
/// drawn as chosen, with "Detach variable" under the list. Returns what was clicked.
pub fn list(ui: &mut Ui, palette: &Palette, mode: &str, bound: Option<&str>) -> Option<Choice> {
    let mut names: Vec<&String> = palette
        .variables
        .values()
        .filter(|variable| variable.kind == VariableKind::Color)
        .map(|variable| &variable.name)
        .collect();
    names.sort();
    if names.is_empty() {
        let empty = "No colour variables yet. Add them in Local variables.";
        ui.label(egui::RichText::new(empty).color(theme::text_secondary()));
    }
    let mut choice = None;
    egui::ScrollArea::vertical().max_height(MAX_LIST_HEIGHT).auto_shrink([false, true]).show(ui, |ui| {
        for name in &names {
            let swatch = palette.color(name, mode).unwrap_or(Rgba([0, 0, 0, 0]));
            if row(ui, name, swatch, bound == Some(name.as_str())).clicked() {
                choice = Some(Choice::Variable((*name).clone()));
            }
        }
    });
    if bound.is_some() {
        widgets::separator(ui);
        let detach = widgets::menu_row(ui, widgets::MenuRowKind::Default, Some(Icon::LinkBreak), "Detach variable", "");
        if detach.clicked() {
            choice = Some(Choice::Detach);
        }
    }
    choice
}

/// One variable: its colour chip and its name, accent when it is the bound one.
fn row(ui: &mut Ui, name: &str, swatch: Rgba, is_bound: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    if is_bound {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::accent_subtle());
    } else if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    let center = egui::pos2(rect.left() + ROW_INSET + CHIP_SIDE / 2.0, rect.center().y);
    let chip_rect = egui::Rect::from_center_size(center, egui::Vec2::splat(CHIP_SIDE));
    let [red, green, blue, alpha] = swatch.0;
    let chip = egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha);
    widgets::paint_color_chip(ui.painter(), chip_rect, chip, theme::bg_panel());
    let text_pos = egui::pos2(chip_rect.right() + ROW_INSET, rect.center().y);
    let color = if is_bound { theme::accent_text() } else { theme::text_primary() };
    ui.painter().text(text_pos, egui::Align2::LEFT_CENTER, name, theme::regular(theme::UI_SM), color);
    response
}
