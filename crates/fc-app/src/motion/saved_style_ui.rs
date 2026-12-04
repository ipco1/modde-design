//! Saved animation styles in the quick animation menu (MO15.3, MO15.4), and the state of the properties panel's
//! Links form (MO19.1). The menu lists the board's saved styles (a click applies one to the selected layers at the
//! playhead; right-click deletes it) and "Save selected keys as style…", which opens a small dialog. Every change is
//! `edit::looks`'s operation.

use super::edit::looks as ops;
use crate::app::FrankApp;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, MenuRowKind};
use eframe::egui::{self, Ui};

const DIALOG_WIDTH: f32 = 320.0;

/// Choices and open dialogs of this part of Motion. View state.
#[derive(Default)]
pub struct LooksUi {
    /// The save-a-style dialog's name, while it is open.
    pub save_name: Option<String>,
    /// Apply saved styles linked (they follow the style when it is saved again) instead of as plain keys.
    pub is_style_linked: bool,
    /// The Links section's form.
    pub link: Option<ops::LinkDraft>,
    /// The form's pick whip is dragging: the next row it is dropped on is the link's source.
    pub is_picking_source: bool,
}

// ponytail: the kit's quick animation menu (pen X-series) has no rows for saved styles, the link toggle or the save
// dialog; they follow its menu rows and the options window's modal. Design them in the pen when the owner reviews.
/// The menu's saved-style rows: the linked toggle, one row per style, and Save. Nothing when there are none and no
/// keys are selected.
pub fn rows(app: &mut FrankApp, ui: &mut Ui) {
    let styles: Vec<String> = app.doc.timeline.saved_styles.iter().map(|style| style.name.clone()).collect();
    let has_keys = !app.motion_ui.timeline.selected_keys.is_empty();
    if styles.is_empty() && !has_keys {
        return;
    }
    widgets::menu_separator(ui);
    widgets::menu_header(ui, "Saved styles");
    if !styles.is_empty() {
        let kind = if app.motion_ui.looks_ui.is_style_linked { MenuRowKind::Checked } else { MenuRowKind::Unchecked };
        if widgets::menu_row(ui, kind, None, "Keep layers linked to the style", "").clicked() {
            app.motion_ui.looks_ui.is_style_linked = !app.motion_ui.looks_ui.is_style_linked;
        }
    }
    let mut applied = None;
    let mut deleted = None;
    for name in &styles {
        let response = widgets::menu_row(ui, MenuRowKind::Default, None, name, "");
        if response.clicked() {
            applied = Some(name.clone());
        }
        response.context_menu(|ui| {
            if widgets::menu_row(ui, MenuRowKind::Default, None, "Delete style", "").clicked() {
                deleted = Some(name.clone());
                ui.close();
            }
        });
    }
    if has_keys && widgets::menu_row(ui, MenuRowKind::Default, None, "Save selected keys as style…", "").clicked() {
        app.motion_ui.looks_ui.save_name = Some(String::new());
        ui.close();
    }
    if let Some(name) = applied {
        let linked = app.motion_ui.looks_ui.is_style_linked;
        ops::apply_saved_style(app, &name, linked);
        ui.close();
    }
    if let Some(name) = deleted {
        ops::delete_saved_style(app, &name);
    }
}

/// The save dialog, while it is open.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut name) = app.motion_ui.looks_ui.save_name.clone() else { return };
    let exists = app.doc.timeline.saved_styles.iter().any(|style| style.name.trim().eq_ignore_ascii_case(name.trim()));
    let (mut is_saved, mut is_cancelled) = (false, false);
    let modal = egui::Modal::new(egui::Id::NULL.with("fc-motion-save-style"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim());
    let shown = modal.show(ctx, |ui| {
        ui.set_width(DIALOG_WIDTH);
        if widgets::modal_title_bar(ui, "Save style").clicked() {
            is_cancelled = true;
        }
        widgets::property_row(ui, "Name", |ui| {
            ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY).hint_text("Name the style"));
        });
        let hint = if exists {
            "A style with this name exists: saving updates it, and the layers linked to it."
        } else {
            "The selected keys of the first selected layer, relative to the design."
        };
        ui.label(egui::RichText::new(hint).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
        widgets::modal_footer(ui, |ui| {
            let label = if exists { "Update style" } else { "Save style" };
            let save = ui.add_enabled_ui(!name.trim().is_empty(), |ui| {
                widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, label)
            });
            if save.inner.clicked() {
                is_saved = true;
            }
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked() {
                is_cancelled = true;
            }
        });
    });
    if shown.should_close() {
        is_cancelled = true;
    }
    if is_saved {
        if ops::save_style(app, name.trim(), exists) {
            app.motion_ui.looks_ui.save_name = None;
        }
    } else if is_cancelled {
        app.motion_ui.looks_ui.save_name = None;
    } else {
        app.motion_ui.looks_ui.save_name = Some(name);
    }
}

/// A pick whip dropped on layer `source` (the timeline calls this before it makes the drop a parent): when the
/// Links form is waiting for a source, `source` becomes the link's and the drop is used up.
pub fn take_whip(app: &mut FrankApp, child: fc_core::Id, source: fc_core::Id) -> bool {
    let ui = &mut app.motion_ui.looks_ui;
    let Some(draft) = ui.link.as_mut().filter(|draft| ui.is_picking_source && draft.node == child) else { return false };
    draft.source = Some(source);
    ui.is_picking_source = false;
    true
}
