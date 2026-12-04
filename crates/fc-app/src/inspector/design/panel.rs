//! The frame of the Design properties panel (kit `RightPanel/Design`): the header with its "Design" tab and the
//! collapse button, and the sections under it, each a 216 point column with a hairline above (`widgets::panel`).
//!
//! The sections are drawn by many files that can't pass a column along, so the column lives in the context's memory
//! for the frame: [`begin`] starts it, every [`section`] after it takes its turn. A section's rows are 24 high, 8
//! apart, and its title is 32 high (kit `PanelSection`), with up to two icon buttons on the right.

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::panel::{Column, HeaderAction, section_header_titled, section_header_with};
use crate::widgets::{self, ButtonKind};
use eframe::egui::{self, Id, Response, Ui, vec2};

/// Room under a section's last row, above the next hairline (kit `PanelSection`: 12).
const SECTION_PADDING_BOTTOM: f32 = 12.0;
/// Space between the rows of a section and under its title (kit: 8).
pub(in crate::inspector) const ROW_GAP: f32 = 8.0;

fn column_id() -> Id {
    Id::unique("fc-design-panel-column")
}

/// The header (the "Design" tab and the button that hides the panel) and a fresh column for the sections that follow.
pub(in crate::inspector) fn header(app: &mut FrankApp, ui: &mut Ui) {
    if widgets::panel::header(ui, "Design", "design-props", true) {
        app.show_inspector = false;
    }
    widgets::separator(ui);
    ui.data_mut(|data| data.insert_temp(column_id(), Column::new(SECTION_PADDING_BOTTOM)));
}

/// Runs `add` as the next section of the frame's column.
fn in_column<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let stored = ui.data(|data| data.get_temp::<Column>(column_id()));
    let mut column = stored.unwrap_or_else(|| Column::new(SECTION_PADDING_BOTTOM));
    let result = column.section(ui, name, |ui| {
        ui.spacing_mut().item_spacing = vec2(ROW_GAP, ROW_GAP);
        add(ui)
    });
    ui.data_mut(|data| data.insert_temp(column_id(), column));
    result
}

/// A section: its title, then `add`'s rows.
pub(in crate::inspector) fn section<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    in_column(ui, title, |ui| {
        section_header_with(ui, title, &[]);
        add(ui)
    })
}

/// A section whose title has an icon button on the right ("+" to add a fill). `add` gets the button's response.
pub(in crate::inspector) fn section_with_action<R>(
    ui: &mut Ui,
    title: &str,
    action: (Icon, &str),
    add: impl FnOnce(&mut Ui, &Response) -> R,
) -> R {
    section_with_actions(ui, title, &[HeaderAction::new(action.0, action.1)], |ui, responses| add(ui, &responses[0]))
}

/// A section with several icon buttons on its title, the first rightmost. `add` gets their responses in order.
pub(in crate::inspector) fn section_with_actions<R>(
    ui: &mut Ui,
    title: &str,
    actions: &[HeaderAction<'_>],
    add: impl FnOnce(&mut Ui, &[Response]) -> R,
) -> R {
    in_column(ui, title, |ui| {
        let responses = section_header_with(ui, title, actions);
        add(ui, &responses)
    })
}

/// A section whose title is `color` (a component's name is violet) with icon buttons on the right, the first
/// rightmost. `add` gets the buttons' responses in the order given.
pub(in crate::inspector) fn titled_section<R>(
    ui: &mut Ui,
    title: (&str, egui::Color32),
    actions: &[HeaderAction<'_>],
    add: impl FnOnce(&mut Ui, &[Response]) -> R,
) -> R {
    in_column(ui, title.0, |ui| {
        let responses = section_header_titled(ui, title.0, title.1, actions);
        add(ui, &responses)
    })
}

/// A section that starts folded (what the kit has no place for: the rest of what a layer can have). Its title has a
/// caret; a click unfolds it, and the session remembers which are open.
pub(in crate::inspector) fn folded_section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    in_column(ui, title, |ui| {
        widgets::collapsible_section(ui, ("fc-design-folded", title), title, false, |ui| {
            add(ui);
        });
    });
}

/// Secondary text for hints and empty states inside a section.
pub(in crate::inspector) fn hint(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
}

/// A full-width secondary button ("Open variables"), greyed out unless `is_enabled`. Returns true when clicked.
pub(in crate::inspector) fn wide_button(ui: &mut Ui, label: &str, is_enabled: bool) -> bool {
    let button = ui.add_enabled_ui(is_enabled, |ui| widgets::wide_button(ui, ButtonKind::Secondary, label));
    button.inner.clicked()
}
