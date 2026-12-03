//! The set select of Settings › Keyboard shortcuts (MO27.1.5): the sets to switch between, and Save as…, Rename… and
//! Delete for the one in use. The default set ("After Effects") can't be renamed or deleted; changing it makes the
//! named copy the other sets are built on (`shortcuts::user_set`).
//!
//! Every change is a `PrefsSet` (`active_shortcut_set`, `saves_shortcut_set_as`, `renames_shortcut_set`,
//! `deletes_shortcut_set`) applied through `super::super::apply`, the path `prefs_set` takes.

use crate::app::FrankApp;
use crate::prefs::Prefs;
use crate::shortcuts::user_set::{self, MAX_SET_NAME_CHARS};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, FieldSize, MenuRowKind};
use eframe::egui::{self, Align, Id, Layout, RichText, Ui};
use fc_core::remote::PrefsSet;

/// The name dialog (pen `Settings/Confirm`'s frame with a field): 400 wide, padding 20 (16 at the bottom).
const DIALOG_WIDTH: f32 = 400.0;
const DIALOG_PADDING: egui::Margin = egui::Margin { left: 20, right: 20, top: 20, bottom: 16 };
const DIALOG_GAP: f32 = 8.0;
const DIALOG_ACTIONS_GAP: f32 = 12.0;

/// What the set menu asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetAction {
    Switch(String),
    SaveAs,
    Rename,
    Delete,
}

/// What a name dialog does when the user confirms it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameKind {
    SaveAs,
    Rename,
}

/// The open name dialog: its field's text and why the last name was refused.
pub struct NameDialog {
    pub kind: NameKind,
    text: String,
    error: Option<String>,
    wants_focus: bool,
}

impl NameDialog {
    /// A dialog for `kind`, with `text` in the field (the set's name when renaming).
    pub fn new(kind: NameKind, text: String) -> Self {
        NameDialog { kind, text, error: None, wants_focus: true }
    }
}

/// The select of sets with its menu. Returns what was picked.
pub fn set_select(ui: &mut Ui, prefs: &Prefs, width: f32) -> Option<SetAction> {
    let active = user_set::active_set_name(prefs).to_owned();
    let names = user_set::set_names(prefs);
    let is_default = active == user_set::DEFAULT_SET_NAME;
    let mut picked = None;
    let label = user_set::set_label(&active).to_owned();
    widgets::select_menu(ui, "fc-shortcut-set", &label, width, |ui| {
        for name in &names {
            let kind = if *name == active { MenuRowKind::Checked } else { MenuRowKind::Default };
            if widgets::menu_row(ui, kind, None, user_set::set_label(name), "").clicked() {
                picked = Some(SetAction::Switch(name.clone()));
                ui.close();
            }
        }
        widgets::menu_separator(ui);
        if widgets::menu_row(ui, MenuRowKind::Default, None, "Save as…", "").clicked() {
            picked = Some(SetAction::SaveAs);
            ui.close();
        }
        // ponytail: Save as…, Rename… and Delete are my additions to the set menu; Rename and Delete grey out while
        // the default set is in use, and act on the set made by editing it (or by Save as).
        ui.add_enabled_ui(!is_default, |ui| {
            if widgets::menu_row(ui, MenuRowKind::Default, None, "Rename…", "").clicked() {
                picked = Some(SetAction::Rename);
                ui.close();
            }
            if widgets::menu_row(ui, MenuRowKind::Danger, None, "Delete this set", "").clicked() {
                picked = Some(SetAction::Delete);
                ui.close();
            }
        });
    });
    picked
}

/// Runs what the set menu picked: a switch is applied at once, the others open their dialog.
pub fn run(app: &mut FrankApp, action: SetAction, prefs: &Prefs) {
    let state = &mut app.settings.keyboard;
    state.conflict = None;
    state.refusal = None;
    match action {
        SetAction::Switch(name) => {
            let set = PrefsSet { active_shortcut_set: Some(name), ..Default::default() };
            super::super::apply(app, &set);
        }
        SetAction::SaveAs => state.name_dialog = Some(NameDialog::new(NameKind::SaveAs, String::new())),
        SetAction::Rename => {
            let current = prefs.shortcut_set_name.clone();
            state.name_dialog = Some(NameDialog::new(NameKind::Rename, current));
        }
        SetAction::Delete => state.is_confirming_delete = true,
    }
}

/// The name dialog while it is open.
// ponytail: this is `Settings/Confirm`'s frame with an `Input` in it, my layout (the pen file wasn't opened for
// this; check it for a rename dialog). Enter or the button confirms, Esc or Cancel closes it; a refused name keeps it
/// open with the reason.
pub fn name_dialog(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(dialog) = app.settings.keyboard.name_dialog.as_mut() else { return };
    let (title, button) = match dialog.kind {
        NameKind::SaveAs => ("Save the shortcut set as", "Save"),
        NameKind::Rename => ("Rename the shortcut set", "Rename"),
    };
    let mut is_confirmed = false;
    let mut is_cancelled = false;
    let modal = egui::Modal::new(Id::unique("fc-shortcut-set-name"))
        .frame(widgets::modal_frame().inner_margin(DIALOG_PADDING))
        .backdrop_color(theme::overlay_scrim())
        .show(ctx, |ui| {
            ui.set_width(DIALOG_WIDTH - f32::from(DIALOG_PADDING.left) - f32::from(DIALOG_PADDING.right));
            ui.spacing_mut().item_spacing.y = DIALOG_GAP;
            ui.label(RichText::new(title).font(theme::semibold(theme::UI_MD)).color(theme::text_primary()));
            let field = widgets::Input::new(&mut dialog.text)
                .hint("Name")
                .size(FieldSize::Large)
                .width(ui.available_width())
                .id_salt("fc-shortcut-set-name-field")
                .show(ui);
            if dialog.wants_focus {
                dialog.wants_focus = false;
                field.request_focus();
            }
            if dialog.text.chars().count() > MAX_SET_NAME_CHARS {
                dialog.text = dialog.text.chars().take(MAX_SET_NAME_CHARS).collect();
            }
            if let Some(error) = &dialog.error {
                ui.label(RichText::new(error).font(theme::regular(theme::UI_XS)).color(theme::danger()));
            }
            let is_enter = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            ui.add_space(DIALOG_ACTIONS_GAP);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, button).clicked() || is_enter {
                    is_confirmed = true;
                }
                if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked() {
                    is_cancelled = true;
                }
            });
        });
    if is_confirmed {
        confirm_name(app);
    } else if is_cancelled || modal.should_close() {
        app.settings.keyboard.name_dialog = None;
    }
}

/// Applies the dialog's name; the dialog closes when it was accepted.
fn confirm_name(app: &mut FrankApp) {
    let Some(dialog) = app.settings.keyboard.name_dialog.as_ref() else { return };
    let name = dialog.text.trim().to_owned();
    let mut set = PrefsSet::default();
    match dialog.kind {
        NameKind::SaveAs => set.saves_shortcut_set_as = Some(name),
        NameKind::Rename => set.renames_shortcut_set = Some(name),
    }
    let result = crate::prefs::check(&set);
    match result {
        Ok(()) => {
            super::super::apply(app, &set);
            app.settings.keyboard.name_dialog = None;
        }
        Err(message) => {
            if let Some(dialog) = app.settings.keyboard.name_dialog.as_mut() {
                dialog.error = Some(message);
                dialog.wants_focus = true;
            }
        }
    }
}

/// "Delete the set?" while it is asked.
pub fn delete_confirm(app: &mut FrankApp, ctx: &egui::Context, prefs: &Prefs) {
    if !app.settings.keyboard.is_confirming_delete {
        return;
    }
    let name = prefs.shortcut_set_name.clone();
    let body = format!("“{name}” and its keys are removed. The After Effects set stays as it is.");
    let question = super::super::rows::Confirm {
        title: "Delete this shortcut set?",
        body: &body,
        confirm_label: "Delete",
        is_danger: true,
    };
    let Some(answer) = super::super::rows::confirm(ctx, "delete-shortcut-set", &question) else { return };
    app.settings.keyboard.is_confirming_delete = false;
    if answer == super::super::rows::ConfirmAnswer::Confirmed {
        let set = PrefsSet { deletes_shortcut_set: Some(name), ..Default::default() };
        super::super::apply(app, &set);
    }
}
