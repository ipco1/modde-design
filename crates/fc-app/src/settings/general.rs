//! Settings › General (pen `WbZus`): open on start, restore zoom and position, projects folder, autosave, updates.
//!
//! MCP parity: every switch and select is a preference (`prefs_set`: `opens_on_start`, `restores_board_view`,
//! `projects_folder`, `checks_for_updates`). "Show in folder" and "Check now" are UI-only: one opens this
//! computer's file manager, the other reads the network for this computer; neither changes shared data.

use super::rows::{self, PillStatus};
use super::updates::{self, UpdateStatus};
use crate::app::FrankApp;
use crate::prefs::StartPlace;
use crate::widgets::{self, ButtonKind, ButtonSize, SelectOption};
use eframe::egui::Ui;
use fc_core::remote::PrefsSet;

/// Width of the Open on start select (pen: 176 px).
const SELECT_WIDTH: f32 = 176.0;

const START_PLACES: [SelectOption<'static, StartPlace>; 3] = [
    SelectOption { value: StartPlace::LastBoard, label: "The last board" },
    SelectOption { value: StartPlace::Home, label: "Home" },
    SelectOption { value: StartPlace::NewBoard, label: "A new board" },
];

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let prefs = crate::prefs::get();
    let mut set = PrefsSet::default();

    rows::section_title(ui, "Startup");
    let mut opens_on_start = prefs.opens_on_start;
    rows::row(ui, "Open on start", "What you see when the app opens.", |ui| {
        if widgets::select(ui, "fc-settings-open-on-start", &mut opens_on_start, &START_PLACES, SELECT_WIDTH).changed()
        {
            set.opens_on_start = Some(opens_on_start);
        }
    });
    let mut restores_board_view = prefs.restores_board_view;
    rows::row(ui, "Restore zoom and position", "Each board opens where you left it.", |ui| {
        if rows::switch(ui, &mut restores_board_view).changed() {
            set.restores_board_view = Some(restores_board_view);
        }
    });

    rows::section_title(ui, "Projects");
    if projects_folder_row(app, ui, prefs.projects_folder.as_deref()) {
        app.settings.wants_projects_folder = true;
    }
    rows::row(ui, "Autosave", "Every change is saved as you work.", |ui| {
        rows::status_pill(ui, PillStatus::Ok, "On");
    });

    rows::section_title(ui, "Links");
    links_row(app, ui);

    rows::section_title(ui, "Updates");
    let mut checks_for_updates = prefs.checks_for_updates;
    rows::row(ui, "Check for updates automatically", "", |ui| {
        if rows::switch(ui, &mut checks_for_updates).changed() {
            set.checks_for_updates = Some(checks_for_updates);
        }
    });
    version_row(app, ui);
    super::apply(app, &set);
}

/// The folder of every project, with "Show in folder" and "Change…". A new folder is used from the next start, so
/// the row says so until then. Returns whether Change… was clicked: the folder picker opens after the frame, over
/// the app's window ([`pick_projects_folder`]).
fn projects_folder_row(app: &FrankApp, ui: &mut Ui, saved: Option<&str>) -> bool {
    let open_now = app.root.display().to_string();
    let next_start = saved.filter(|folder| *folder != open_now);
    let description = match next_start {
        Some(folder) => format!("{open_now}. From the next start: {folder}"),
        None => open_now,
    };
    rows::row(ui, "Projects folder", &description, |ui| {
        let change = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Change…");
        let show = widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, "Show in folder");
        if show.clicked() {
            super::show_in_file_manager(&app.root);
        }
        change.clicked()
    })
}

/// The folder picker Change… asked for, if it did: a dialog over `window` (so the system centres it on the app,
/// not in a corner of the screen), starting at the open folder. The pick is the next start's projects folder.
// ponytail: blocking dialog, like `import::open_upload_dialog`; move it to a worker with the other dialogs.
pub(super) fn pick_projects_folder(app: &mut FrankApp, window: &eframe::Frame) {
    if !std::mem::take(&mut app.settings.wants_projects_folder) {
        return;
    }
    let dialog = rfd::FileDialog::new().set_title("Projects folder").set_directory(&app.root).set_parent(window);
    let Some(folder) = dialog.pick_folder() else { return };
    let set = PrefsSet { projects_folder: Some(Some(folder.display().to_string())), ..Default::default() };
    super::apply(app, &set);
}

/// Make `fc://` links open this app, or stop. Registering is the user's choice (`boards::scheme`): it writes the
/// current user's registry or desktop entries, never needs admin rights, and Remove undoes it. UI-only for MCP: it
/// changes this computer's settings, not the project.
fn links_row(app: &mut FrankApp, ui: &mut Ui) {
    let scheme = &mut app.boards_ui.scheme;
    scheme.poll(ui.ctx());
    let description = scheme.description();
    let label = scheme.button_label();
    let is_clicked = rows::row(ui, "Open Modde links", &description, |ui| match label {
        Some(label) => widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, label).clicked(),
        None => false,
    });
    if is_clicked {
        scheme.toggle(ui.ctx());
    }
}

/// "Version 0.1.2", what the last check found, and Check now (or the newer version's page).
fn version_row(app: &mut FrankApp, ui: &mut Ui) {
    let status = app.settings.updates.status.clone();
    let label = format!("Version {}", updates::VERSION);
    rows::row(ui, &label, &updates::status_text(&status), |ui| update_button(app, ui, &status));
}

/// Check now, or Download when the last check found a newer version. Shared with About's Updates row.
pub(super) fn update_button(app: &mut FrankApp, ui: &mut Ui, status: &UpdateStatus) {
    if let UpdateStatus::Newer { page, .. } = status {
        if widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, None, "Download").clicked() {
            super::open_link(ui, page);
        }
        return;
    }
    let is_checking = *status == UpdateStatus::Checking;
    let check = ui.add_enabled_ui(!is_checking, |ui| {
        widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Check now")
    });
    if check.inner.clicked() {
        updates::check_now(&mut app.settings.updates, ui.ctx());
    }
}
