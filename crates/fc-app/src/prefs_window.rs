//! The `?` shortcut, which opens Settings › Keyboard shortcuts, and the undo and redo buttons in the canvas corner.
//!
//! The preferences are `prefs.rs`; the Settings window that edits them is `settings/`.

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::shortcuts::{Binding, Group, Keys, Scope};
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};

/// `?` and Ctrl+Alt+' open Settings › Keyboard shortcuts.
pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "app.keyboard_shortcuts",
        name: "Keyboard shortcuts",
        group: Group::App,
        keys: Keys::Pressed(&[Key::Questionmark]),
        scope: Scope::Canvas,
        run: open_shortcuts,
    },
    // After Effects' own key for its shortcut editor (MO27.1.2). It works in every mode.
    Binding {
        id: "app.shortcut_editor",
        name: "Shortcut editor",
        group: Group::App,
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::ALT), Key::Quote)]),
        scope: Scope::App,
        run: open_shortcuts,
    },
];

/// Gap between the undo and redo buttons and the canvas corner (screen points).
const UNDO_PILL_MARGIN: f32 = 12.0;

/// Nothing yet: the shortcuts list moved to Settings.
// ponytail: kept because `app.rs` (lead only) still holds `prefs_ui` and calls `show`; drop both with those lines.
#[derive(Default)]
pub struct PrefsWindowState {}

fn open_shortcuts(app: &mut FrankApp) {
    crate::settings::open_at(app, crate::settings::Section::Keyboard);
}

/// Nothing to draw: the shortcuts list is Settings › Keyboard shortcuts.
// ponytail: an empty stand-in for the call and the field in `app.rs` (lead only); the lead removes them and this.
pub fn show(app: &mut FrankApp, _ctx: &egui::Context) {
    let PrefsWindowState {} = &app.prefs_ui;
}

/// The undo and redo buttons in the canvas's top-left corner, when the preference shows them.
pub fn show_undo_redo(app: &mut FrankApp, ui: &mut egui::Ui, canvas: egui::Rect) {
    if !crate::prefs::get().shows_undo_redo || crate::present::is_locked(app) {
        return;
    }
    let can_undo = app.journal.can_undo_own(&fc_core::Author::User);
    let can_redo = app.journal.can_redo_own(&fc_core::Author::User);
    let corner = canvas.left_top() + egui::vec2(UNDO_PILL_MARGIN, UNDO_PILL_MARGIN);
    let mut action: Option<fn(&mut FrankApp)> = None;
    egui::Area::new(egui::Id::unique("fc-undo-redo"))
        .order(egui::Order::Middle)
        .fixed_pos(corner)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(theme::bg_panel())
                .corner_radius(theme::RADIUS_XL)
                .stroke(egui::Stroke::new(1.0, theme::border()))
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let undo = ui.add_enabled_ui(can_undo, |ui| {
                            let icon = Icon::ArrowCounterClockwise;
                            widgets::icon_button(ui, icon, IconButtonSize::Small, false, "Undo (Ctrl+Z)")
                        });
                        if undo.inner.clicked() {
                            action = Some(FrankApp::undo);
                        }
                        let redo = ui.add_enabled_ui(can_redo, |ui| {
                            let icon = Icon::ArrowClockwise;
                            widgets::icon_button(ui, icon, IconButtonSize::Small, false, "Redo (Ctrl+Shift+Z)")
                        });
                        if redo.inner.clicked() {
                            action = Some(FrankApp::redo);
                        }
                    });
                });
        });
    if let Some(run) = action {
        run(app);
    }
}
