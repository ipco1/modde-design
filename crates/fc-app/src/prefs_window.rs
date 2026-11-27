//! The Preferences window (DR18), the shortcuts reference (`?`), and the undo and redo buttons it can show.
//!
//! The preferences themselves are `prefs.rs`. The shortcuts window lists every tool key and every binding from
//! `shortcuts.rs` by the keys that fire it, with a switch per row that turns it off (DR18 "Turn each keyboard
//! shortcut on or off"). A binding has no description of its own, so the common ones are named in [`DESCRIPTIONS`].

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::shortcuts::{Binding, Keys, Scope};
use crate::theme;
use crate::tool::TOOLS;
use crate::widgets::{self, IconButtonSize};
use eframe::egui::{self, Key, KeyboardShortcut, ModifierNames};
use fc_core::remote::PrefsSet;

/// `?` opens the shortcuts reference.
pub const BINDINGS: &[Binding] =
    &[Binding { keys: Keys::Pressed(&[Key::Questionmark]), scope: Scope::Canvas, run: open_shortcuts }];

/// Names of the common shortcuts, by the keys the window shows. Others show their keys only.
// ponytail: hand-written list; give `Binding` a description field when the owner settles appendix A.
const DESCRIPTIONS: &[(&str, &str)] = &[
    ("Ctrl+S", "Save"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+Shift+Z / Ctrl+Y", "Redo"),
    ("Ctrl+C", "Copy"),
    ("Ctrl+X", "Cut"),
    ("Ctrl+V", "Paste"),
    ("Ctrl+D", "Duplicate"),
    ("Ctrl+A", "Select all"),
    ("Ctrl+K", "Search"),
    ("Ctrl+F", "Find in the board"),
    ("Delete / Backspace", "Delete"),
    ("Ctrl+Alt+P", "Present"),
    ("Ctrl+Shift+L", "Lock or unlock"),
    ("Alt+ArrowUp", "Parent board"),
    ("Alt+ArrowLeft", "Back"),
    ("Alt+ArrowRight", "Forward"),
    ("Shift+1", "Fit the board"),
    ("Shift+2", "Fit the selection"),
    ("Shift+0", "Zoom to 100 %"),
    ("Ctrl+\\", "Hide the interface"),
    ("?", "Shortcuts"),
];

/// Gap between the undo and redo buttons and the canvas corner (screen points).
const UNDO_PILL_MARGIN: f32 = 12.0;
/// The shortcuts window's height when it opens (screen points).
const SHORTCUTS_HEIGHT: f32 = 480.0;

/// Which of the windows are open.
#[derive(Default)]
pub struct PrefsWindowState {
    pub is_prefs_open: bool,
    pub is_shortcuts_open: bool,
}

fn open_shortcuts(app: &mut FrankApp) {
    app.prefs_ui.is_shortcuts_open = true;
}

/// Opens the Preferences window (canvas menu "Preferences…").
pub fn open_prefs(app: &mut FrankApp) {
    app.prefs_ui.is_prefs_open = true;
}

/// How the shortcuts window writes the keys of a binding, which is also how `prefs.json` names a turned-off one.
pub fn keys_label(keys: Keys) -> String {
    let shortcut = |shortcut: &KeyboardShortcut| shortcut.format(&ModifierNames::NAMES, false);
    match keys {
        Keys::Consume(shortcuts) | Keys::Exact(shortcuts) => {
            shortcuts.iter().map(shortcut).collect::<Vec<_>>().join(" / ")
        }
        Keys::Pressed(keys) => keys.iter().map(|key| key.symbol_or_name().to_owned()).collect::<Vec<_>>().join(" / "),
        Keys::Shift(key) => format!("Shift+{}", key.symbol_or_name()),
        Keys::Plain(key) => key.symbol_or_name().to_owned(),
    }
}

/// The key that picks a tool, as the shortcuts window writes it.
pub fn tool_key_label(key: Key) -> String {
    key.symbol_or_name().to_owned()
}

/// The windows, once per frame.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    if app.prefs_ui.is_prefs_open {
        let mut is_open = true;
        egui::Window::new("Preferences").open(&mut is_open).resizable(false).collapsible(false).show(ctx, |ui| {
            prefs_body(app, ui);
        });
        app.prefs_ui.is_prefs_open = is_open;
    }
    if app.prefs_ui.is_shortcuts_open {
        let mut is_open = true;
        let window = egui::Window::new("Keyboard shortcuts").open(&mut is_open).collapsible(false);
        window.default_height(SHORTCUTS_HEIGHT).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, shortcuts_body);
        });
        app.prefs_ui.is_shortcuts_open = is_open;
    }
}

fn prefs_body(app: &mut FrankApp, ui: &mut egui::Ui) {
    let prefs = crate::prefs::get();
    let mut set = PrefsSet::default();
    let mut shows_undo_redo = prefs.shows_undo_redo;
    if ui.checkbox(&mut shows_undo_redo, "Show undo and redo buttons").changed() {
        set.shows_undo_redo = Some(shows_undo_redo);
    }
    let mut uses_24 = prefs.uses_24_hour_clock;
    if ui.checkbox(&mut uses_24, "24 hour clock (21:30, not 9:30 PM)").changed() {
        set.uses_24_hour_clock = Some(uses_24);
    }
    ui.separator();
    ui.label(egui::RichText::new("New boards").strong());
    let mut shows_grid = prefs.new_board_shows_grid;
    if ui.checkbox(&mut shows_grid, "Show the dot grid").changed() {
        set.new_board_shows_grid = Some(shows_grid);
    }
    ui.horizontal(|ui| {
        ui.label("Start zoom");
        for (label, zoom) in [("100 %", None), ("50 %", Some(0.5)), ("200 %", Some(2.0))] {
            if ui.radio(prefs.new_board_start_zoom == zoom, label).clicked() {
                set.new_board_start_zoom = Some(zoom);
            }
        }
    });
    ui.separator();
    if ui.button("Keyboard shortcuts…").clicked() {
        app.prefs_ui.is_shortcuts_open = true;
    }
    if set != PrefsSet::default()
        && let Err(message) = crate::prefs::apply_set(&set)
    {
        app.status = message;
    }
}

fn shortcuts_body(ui: &mut egui::Ui) {
    let prefs = crate::prefs::get();
    let mut toggled: Option<String> = None;
    ui.label(egui::RichText::new("Untick a shortcut to turn it off.").color(theme::text_secondary()));
    egui::Grid::new("fc-shortcuts").num_columns(2).striped(true).show(ui, |ui| {
        for tool in TOOLS {
            let keys = tool_key_label(tool.key);
            shortcut_row(ui, &keys, tool.name, &prefs.disabled_shortcuts, &mut toggled);
        }
        let mut seen = std::collections::BTreeSet::new();
        for binding in crate::shortcuts::bindings() {
            let keys = keys_label(binding.keys);
            if !seen.insert(keys.clone()) {
                continue;
            }
            let what = DESCRIPTIONS.iter().find(|(label, _)| *label == keys).map_or("", |(_, what)| *what);
            shortcut_row(ui, &keys, what, &prefs.disabled_shortcuts, &mut toggled);
        }
    });
    if let Some(keys) = toggled {
        crate::prefs::update(|prefs| {
            if !prefs.disabled_shortcuts.remove(&keys) {
                prefs.disabled_shortcuts.insert(keys);
            }
        });
    }
}

fn shortcut_row(
    ui: &mut egui::Ui,
    keys: &str,
    what: &str,
    disabled: &std::collections::BTreeSet<String>,
    toggled: &mut Option<String>,
) {
    let mut is_on = !disabled.contains(keys);
    if ui.checkbox(&mut is_on, egui::RichText::new(keys).monospace()).changed() {
        *toggled = Some(keys.to_owned());
    }
    ui.label(what);
    ui.end_row();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_written_as_the_window_and_the_preferences_file_name_them() {
        const SAVE: &[KeyboardShortcut] = &[crate::shortcuts::command(Key::S)];
        assert_eq!(keys_label(Keys::Consume(SAVE)), "Ctrl+S");
        assert_eq!(keys_label(Keys::Shift(Key::Num1)), "Shift+1");
        assert_eq!(keys_label(Keys::Pressed(&[Key::Delete, Key::Backspace])), "Delete / Backspace");
    }
}
