//! A small colour picker over the shared palette (DR6.1) and the project's palette colours (DR5.11.4), plus a
//! HEX field for a custom value and an eyedropper. Every area that picks a colour (board colour, text colour,
//! kanban labels, ...) calls [`pick`] instead of drawing its own swatches.
//!
//! The widget only edits the `ColorRef` it is given; the caller turns a change into its `Command`. Swatches paint as
//! the cards do (`theme::content_surface`): a palette colour shows its dark variant in dark mode. The HEX field shows
//! the stored (light) value.

use crate::theme;
use crate::widgets::{self, TooltipExt};
use eframe::egui::{self, Sense, Stroke, StrokeKind, Vec2};
use fc_core::color::ColorRef;
use fc_core::color::palette::{PALETTE, PaletteGroup, Theme};
use fc_core::project_info::ProjectInfo;

/// Side of one swatch (screen points), on the 4 px grid: the kit's D-03 swatch.
const SWATCH_SIDE: f32 = 24.0;
/// Gap between swatches, in a row and between rows.
const SWATCH_GAP: f32 = 8.0;
/// Swatches in a row (D-03): a row is 184 points wide, which fits the properties panel (208 inside its padding).
const SWATCHES_PER_ROW: usize = 6;
const SWATCH_RADIUS: f32 = 4.0;
/// Width of the ring around the chosen swatch.
const CHOSEN_RING: f32 = 2.0;
/// Width of the HEX field.
const HEX_FIELD_WIDTH: f32 = 96.0;

/// Shows the palette rows (solid colours, then soft ones), the project's palette colours, and a HEX field.
/// Returns true when the user picked another colour, which is then in `color`.
pub fn pick(ui: &mut egui::Ui, color: &mut ColorRef, project: &ProjectInfo) -> bool {
    let mut is_changed = false;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(SWATCH_GAP);
        for group in [PaletteGroup::Solid, PaletteGroup::Soft] {
            let in_group = PALETTE.iter().filter(|entry| entry.group == group);
            let choices: Vec<ColorRef> = in_group.map(|entry| ColorRef::Palette { name: entry.color }).collect();
            is_changed |= swatch_rows(ui, color, project, &choices);
        }
        let project_choices: Vec<ColorRef> = project
            .colors
            .iter()
            .filter(|project_color| project_color.is_in_palette)
            .map(|project_color| ColorRef::Project { color: project_color.id })
            .collect();
        is_changed |= swatch_rows(ui, color, project, &project_choices);
    });
    ui.horizontal(|ui| {
        is_changed |= hex_field(ui, color, project);
        is_changed |= eyedropper(ui, color);
    });
    is_changed
}

/// The eyedropper next to the HEX field (DR5.11.2): the picked pixel becomes a custom colour.
fn eyedropper(ui: &mut egui::Ui, color: &mut ColorRef) -> bool {
    let owner = ui.make_persistent_id("fc-color-picker-eyedropper");
    let Some(rgba) = crate::swatch_font::eyedropper::button(ui, owner) else { return false };
    let custom = ColorRef::Custom { rgba };
    if custom == *color {
        return false;
    }
    *color = custom;
    true
}

/// `choices` as swatches, [`SWATCHES_PER_ROW`] to a row. Returns true when one was clicked.
fn swatch_rows(ui: &mut egui::Ui, color: &mut ColorRef, project: &ProjectInfo, choices: &[ColorRef]) -> bool {
    let mut is_changed = false;
    for row in choices.chunks(SWATCHES_PER_ROW) {
        is_changed |= swatch_row(ui, color, project, row);
    }
    is_changed
}

/// One row of swatches. Returns true when one was clicked.
fn swatch_row(ui: &mut egui::Ui, color: &mut ColorRef, project: &ProjectInfo, choices: &[ColorRef]) -> bool {
    let mut is_changed = false;
    ui.horizontal(|ui| {
        for &choice in choices {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(SWATCH_SIDE), Sense::click());
            // Stored colours are light values; the swatch paints what a card of that colour shows in this theme.
            let fill = theme::color(theme::content_surface(choice.fill(Theme::Light, &project.colors)), 1.0);
            ui.painter().rect_filled(rect, SWATCH_RADIUS, fill);
            ui.painter().rect_stroke(rect, SWATCH_RADIUS, Stroke::new(1.0, theme::border()), StrokeKind::Inside);
            if choice == *color {
                let ring = Stroke::new(CHOSEN_RING, theme::accent());
                let ring_radius = SWATCH_RADIUS + CHOSEN_RING;
                ui.painter().rect_stroke(rect.expand(CHOSEN_RING), ring_radius, ring, StrokeKind::Inside);
            }
            let response = response.tooltip(&choice.to_string());
            if response.clicked() && choice != *color {
                *color = choice;
                is_changed = true;
            }
        }
    });
    is_changed
}

/// The HEX field. Its text lives in egui's memory while the user types; a valid value becomes a custom colour.
fn hex_field(ui: &mut egui::Ui, color: &mut ColorRef, project: &ProjectInfo) -> bool {
    let id = ui.make_persistent_id("fc-color-picker-hex");
    let current = fc_core::color::Color16::from(color.fill(Theme::Light, &project.colors)).to_hex();
    let mut text = ui.data(|data| data.get_temp::<String>(id)).unwrap_or_else(|| current.clone());
    let response = widgets::Input::new(&mut text).hint("#RRGGBB").width(HEX_FIELD_WIDTH).id_salt(id).show(ui);
    let mut is_changed = false;
    if response.changed()
        && let Some(value) = fc_core::color::Color16::from_hex(&text)
    {
        let custom = ColorRef::Custom { rgba: value.into() };
        if custom != *color {
            *color = custom;
            is_changed = true;
        }
    }
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(id, text));
    } else {
        // Not typing: show the chosen colour's value next frame.
        ui.data_mut(|data| data.remove::<String>(id));
    }
    is_changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::color::palette::PaletteColor;

    /// One frame of the picker. Returns whether it changed the colour, and where its first swatch's centre is.
    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, color: &mut ColorRef) -> (bool, egui::Pos2) {
        let input = egui::RawInput { events, ..Default::default() };
        let mut is_changed = false;
        let mut first_swatch = egui::Pos2::ZERO;
        let mut output = ctx.run_ui(input, |ui| {
            first_swatch = ui.cursor().min + Vec2::splat(SWATCH_SIDE * 0.5);
            is_changed = pick(ui, color, &ProjectInfo::default());
        });
        output.textures_delta.clear(); // no renderer in tests
        (is_changed, first_swatch)
    }

    #[test]
    fn an_untouched_picker_changes_nothing() {
        let ctx = egui::Context::default();
        let mut color = ColorRef::Palette { name: PaletteColor::Red };
        assert!(!frame(&ctx, Vec::new(), &mut color).0);
        assert_eq!(color, ColorRef::Palette { name: PaletteColor::Red });
    }

    /// Clicks at `at` (press, then release) and says whether the picker changed the colour.
    fn click(ctx: &egui::Context, at: egui::Pos2, color: &mut ColorRef) -> bool {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(ctx, vec![egui::Event::PointerMoved(at), button(true)], color);
        frame(ctx, vec![button(false)], color).0
    }

    #[test]
    fn clicking_the_first_swatch_picks_the_first_palette_colour() {
        let ctx = egui::Context::default();
        let mut color = ColorRef::Palette { name: PaletteColor::Red };
        let (_, at) = frame(&ctx, Vec::new(), &mut color);
        assert!(click(&ctx, at, &mut color));
        assert_eq!(color, ColorRef::Palette { name: PALETTE[0].color });
    }

    #[test]
    fn swatches_are_24_points_six_to_a_row() {
        let ctx = egui::Context::default();
        let mut color = ColorRef::Palette { name: PaletteColor::Red };
        let (_, first) = frame(&ctx, Vec::new(), &mut color);
        assert_eq!(SWATCH_SIDE, 24.0);
        let step = SWATCH_SIDE + SWATCH_GAP;
        // The sixth swatch ends the first row.
        assert!(click(&ctx, first + egui::vec2(5.0 * step, 0.0), &mut color));
        assert_eq!(color, ColorRef::Palette { name: PALETTE[5].color });
        // The seventh is under the first, not beside the sixth.
        assert!(click(&ctx, first + egui::vec2(0.0, step), &mut color));
        assert_eq!(color, ColorRef::Palette { name: PALETTE[6].color });
        let mut untouched = color;
        assert!(!click(&ctx, first + egui::vec2(6.0 * step, 0.0), &mut untouched), "no seventh swatch in a row");
        assert_eq!(untouched, color);
    }
}
