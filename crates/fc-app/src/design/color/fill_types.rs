//! The fill part of the picker's popover (kit G-07 `Fill types` and `Gradient bar`): the row of fill types and, for
//! a gradient, the bar with one handle per stop. The picker then edits the colour of the selected stop (or the solid
//! colour) with its square and tracks.
//!
//! The kit's row has eight types. The model has four colour fills (solid, linear, radial, angular); an image is
//! chosen from the Fill section's "+" because it needs a picture on the board, and diamond, video and pattern fills
//! don't exist in the model. The bar and the type conversion are the Fill section's own
//! (`inspector::design_paint::{gradient_bar, convert}`), so a stop moves and a type changes the same way in both.

use crate::icons::{self, Icon};
use crate::inspector::design_paint::{FillType, convert, gradient_bar};
use crate::theme;
use crate::widgets::TooltipExt;
use eframe::egui::{self, Sense, Ui, vec2};
use fc_core::Rgba;
use fc_core::paint::FillKind;

/// A type's button: its icon and what it says on hover. In the kit's order.
pub(super) const TYPES: [(FillType, Icon, &str); 4] = [
    (FillType::Solid, Icon::Square, "Solid"),
    (FillType::Linear, Icon::Gradient, "Linear gradient"),
    (FillType::Radial, Icon::Target, "Radial gradient"),
    (FillType::Angular, Icon::ChartPieSlice, "Angular gradient"),
];

/// Gap between the type buttons (the kit's 2 px).
const TYPE_GAP: f32 = 2.0;

/// The row of fill types, the current one pressed. Returns the kind after a click on another type.
pub(super) fn type_row(ui: &mut Ui, kind: &FillKind) -> Option<FillKind> {
    let current = FillType::of(kind);
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = TYPE_GAP;
        for (fill_type, icon, name) in TYPES {
            let response = type_button(ui, icon, fill_type == current).tooltip(name);
            super::surface::note_rect(ui, name, response.rect);
            if response.clicked() && fill_type != current {
                clicked = Some(convert(kind, fill_type));
            }
        }
    });
    clicked
}

/// One type button (`IconButton/24`): the pressed state, grey, marks the current type; the accent is for a tool
/// that is on, and a fill type is a choice.
fn type_button(ui: &mut Ui, icon: Icon, is_current: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(theme::ICON_BUTTON_SIZE), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if is_current || response.is_pointer_button_down_on() {
            theme::bg_pressed()
        } else if response.hovered() {
            theme::bg_hover()
        } else {
            egui::Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, theme::RADIUS_SM, fill);
        let icon_rect = egui::Rect::from_center_size(rect.center(), vec2(theme::ICON_SIZE, theme::ICON_SIZE));
        icons::paint(ui.painter(), icon_rect, icon, theme::icon_default());
    }
    response
}

/// The gradient bar of `kind` with the selected stop. Nothing for a solid colour. Returns whether the stops changed.
pub(super) fn bar(ui: &mut Ui, id: egui::Id, kind: &mut FillKind, selected: &mut usize) -> bool {
    match kind.stops_mut() {
        Some(stops) => gradient_bar(ui, id.with("gradient-bar"), stops, selected),
        None => false,
    }
}

/// The colour the picker edits: the solid colour, or the selected stop's (an image has none: a grey, as the picker
/// isn't opened for one).
pub(super) fn edited_color(kind: &FillKind, selected: usize) -> Rgba {
    match kind {
        FillKind::Solid { color } => *color,
        gradient => gradient
            .stops()
            .and_then(|stops| stops.get(selected.min(stops.len().saturating_sub(1))))
            .map_or(Rgba([128, 128, 128, 255]), |stop| stop.color),
    }
}

/// Sets the colour the picker edits. A stop that followed a variable stops following it: the user chose a colour.
pub(super) fn set_edited_color(kind: &mut FillKind, selected: usize, color: Rgba) {
    if let FillKind::Solid { color: solid } = kind {
        *solid = color;
        return;
    }
    if let Some(stops) = kind.stops_mut()
        && let Some(stop) = stops.get_mut(selected)
    {
        stop.color = color;
        stop.variable = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::paint::GradientStop;

    fn gradient() -> FillKind {
        let stops = vec![GradientStop::new(0.0, Rgba::rgb(255, 0, 0)), GradientStop::new(1.0, Rgba::rgb(0, 0, 255))];
        FillKind::Linear { angle_degrees: 90.0, stops }
    }

    #[test]
    fn the_popover_offers_the_four_colour_fills_in_the_kits_order() {
        let names: Vec<_> = TYPES.iter().map(|(_, _, name)| *name).collect();
        assert_eq!(names, ["Solid", "Linear gradient", "Radial gradient", "Angular gradient"]);
        let mut icons: Vec<_> = TYPES.iter().map(|(_, icon, _)| icon.slug()).collect();
        icons.sort_unstable();
        icons.dedup();
        assert_eq!(icons.len(), TYPES.len());
    }

    #[test]
    fn the_picker_edits_the_selected_stop_and_a_solid_colour() {
        let mut kind = gradient();
        assert_eq!(edited_color(&kind, 1), Rgba::rgb(0, 0, 255));
        kind.stops_mut().unwrap()[1].variable = Some("brand".into());
        set_edited_color(&mut kind, 1, Rgba::rgb(1, 2, 3));
        let stop = &kind.stops().unwrap()[1];
        assert_eq!((stop.color, stop.variable.as_deref()), (Rgba::rgb(1, 2, 3), None));
        assert_eq!(kind.stops().unwrap()[0].color, Rgba::rgb(255, 0, 0));
        let mut solid = FillKind::Solid { color: Rgba::rgb(9, 9, 9) };
        set_edited_color(&mut solid, 0, Rgba::rgb(4, 5, 6));
        assert_eq!(edited_color(&solid, 0), Rgba::rgb(4, 5, 6));
    }

    #[test]
    fn a_selected_stop_past_the_end_reads_the_last_one() {
        assert_eq!(edited_color(&gradient(), 9), Rgba::rgb(0, 0, 255));
    }
}
