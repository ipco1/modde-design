//! The properties panel's *Time* row for the selected keys (MO10.4.1): the time of the earliest selected key, typed
//! or dragged as a number. The keys move together so the earliest one lands on the time given, which is a
//! `keys_move` by the difference (MCP: the same call). The panel doesn't round it to the grid: a typed time is exact.

use super::super::edit;
use crate::app::FrankApp;
use crate::theme;
use crate::widgets;
use eframe::egui::{self, Ui};

/// Width of the field, as the panel's other number fields.
const FIELD_WIDTH: f32 = 120.0;
/// A difference smaller than this is the field's rounding, not a move.
const MIN_CHANGE_MS: f32 = 0.05;

// ponytail: the pen kit has no Time field for keys (MO6.4 draws only the Keyframe section's variables); a number row
// in the nearest component (`property_row` with a drag value) stands in.
/// The Time row of the selected keys; nothing when no key is selected.
pub fn section(app: &mut FrankApp, ui: &mut Ui) {
    let keys = app.motion_ui.timeline.selected_keys.clone();
    let earliest_ms = keys.iter().map(|key| key.time_ms).fold(f32::INFINITY, f32::min);
    if !earliest_ms.is_finite() {
        return;
    }
    let title = match keys.as_slice() {
        [key] => format!("Key · {}", key.property.name()),
        _ => format!("{} keys", keys.len()),
    };
    widgets::separator(ui);
    widgets::section_header(ui, &title, None);
    let mut time_ms = earliest_ms;
    let response = widgets::property_row(ui, "Time", |ui| {
        let drag = egui::DragValue::new(&mut time_ms).speed(1.0).max_decimals(1).suffix(" ms");
        widgets::drag_value(ui, drag, FIELD_WIDTH).on_hover_text("When the first selected key is; type a time")
    });
    // One move when a drag ends or a typed time is entered, not one per frame of the drag.
    let is_done = response.drag_stopped() || (response.changed() && !response.dragged());
    if is_done && (time_ms - earliest_ms).abs() > MIN_CHANGE_MS {
        let moved = edit::move_keys_to(app, &keys, time_ms);
        app.motion_ui.timeline.selected_keys = moved;
    }
    let text = "The keys move together, so their spacing stays.";
    ui.label(egui::RichText::new(text).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
}
