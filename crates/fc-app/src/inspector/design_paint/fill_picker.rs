//! The picker a fill row opens (kit G-07 `Popover/ColorPicker` with its fill types and gradient bar): the whole fill
//! is edited in the popover, so a solid colour can become a gradient and a gradient's stops move without leaving it.
//! The rows under the fill (kind select, angle, the selected stop) stay in the Fill section and show the same
//! fill.

use crate::design::color::{self, PickerContext};
use eframe::egui;
use fc_core::paint::FillKind;

/// The picker under a fill row's field. Returns the fill after a change, `None` while nothing changed. No Variables
/// tab: a stop's own row has the button that lists the variables.
pub(super) fn fill_picker(field: &egui::Response, fill: &FillKind) -> Option<FillKind> {
    let edited = super::super::popover(field, |ui| {
        let page_colors = color::current_page_colors(ui.ctx());
        let picker =
            PickerContext { id: field.id.with("picker"), page_colors: &page_colors, variables: None, text_contrast: None };
        color::show_fill(ui, &picker, fill)
    });
    edited.flatten()
}
