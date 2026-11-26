//! The panel for several selected items (`RightPanel/Draft/multiple`, D-04): what is selected, align and
//! distribute, layouts with their spacing and columns, connect, and grouping.
//!
//! Every button emits the same `Command::Arrange` as the context menu's Arrange and Connect submenus, built from
//! the same tables (`canvas::arrange_menu`), so both stay in step. Locked items are left out of what moves.

use super::{header, kind_count, section};
use crate::app::FrankApp;
use crate::canvas::arrange_menu::{
    self, ALIGN_CHOICES, CONNECT_CHOICES, Choice, DISTRIBUTE_CHOICES, LAYOUT_CHOICES, LayoutSettings, MAX_SPACING,
    Targets,
};
use crate::canvas::{self, image_menu, menu};
use crate::clipboard;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui;
use fc_core::arrange::ArrangeCommand;
use fc_core::{Command, Id};
use std::collections::HashSet;

/// Kinds named in the header before the rest is cut off with "…".
const MAX_KINDS_NAMED: usize = 4;
/// Gap between icon buttons in a row (4 px grid).
const ICON_GAP: f32 = 4.0;
/// Width of a number field in a property row.
const NUMBER_FIELD_WIDTH: f32 = 96.0;

pub(super) fn panel(app: &mut FrankApp, ui: &mut egui::Ui) {
    let title = kind_count("Item", app.sel.items.len());
    let subtitle = kinds_text(app);
    let targets = Targets::of(app);
    let board = app.current;
    let mut commands: Vec<ArrangeCommand> = Vec::new();
    header(ui, &title, &subtitle, |ui| selection_menu(app, ui));
    section(ui, "Align and distribute", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = ICON_GAP;
            for align in &ALIGN_CHOICES {
                let command = targets.align(board, align.value);
                choice_button(ui, align, targets.can_line_up(), "Select two or more free items", command, &mut commands);
            }
            for distribute in &DISTRIBUTE_CHOICES {
                let command = targets.distribute(board, distribute.value);
                let why = "Select three or more free items";
                choice_button(ui, distribute, targets.can_distribute(), why, command, &mut commands);
            }
        });
    });
    section(ui, "Auto layout", |ui| layout_rows(ui, &targets, board, &mut commands));
    section(ui, "Connect", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = ICON_GAP;
            for (connect, minimum) in &CONNECT_CHOICES {
                let command = targets.connect(board, connect.value);
                let why = "Select more items to connect";
                choice_button(ui, connect, targets.can_connect(*minimum), why, command, &mut commands);
            }
            let disconnect = ui.add_enabled_ui(targets.has_links, |ui| {
                widgets::icon_button(ui, Icon::LinkBreak, IconButtonSize::Small, false, "Disconnect")
            });
            if disconnect.inner.clicked() {
                commands.push(targets.disconnect(board));
            }
        });
    });
    let mut wants_wrap = false;
    let mut wants_stack = false;
    section(ui, "Group", |ui| {
        wants_wrap = wide_button(ui, "Wrap in a wall", targets.can_wrap());
        if wide_button(ui, "Swap positions", targets.can_swap()) {
            commands.push(targets.swap(board));
        }
        if image_menu::can_stack(app) {
            wants_stack = wide_button(ui, "Stack images", true);
        }
    });
    for command in commands {
        canvas::emit(app, Command::Arrange(command));
    }
    if wants_wrap {
        arrange_menu::wrap(app, &targets);
    }
    if wants_stack {
        image_menu::stack_selection(app);
    }
}

/// "2 notes, 1 image, 1 link": the selected kinds in the order they come on the board. One pass over the items.
fn kinds_text(app: &FrankApp) -> String {
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let mut counts: Vec<(&'static str, usize)> = Vec::new();
    for item in app.doc.items.iter().filter(|item| selected.contains(&item.id)) {
        let label = item.kind.label();
        match counts.iter_mut().find(|(known, _)| *known == label) {
            Some((_, count)) => *count += 1,
            None => counts.push((label, 1)),
        }
    }
    let mut parts: Vec<String> = counts.iter().take(MAX_KINDS_NAMED).map(|(label, count)| kind_count(label, *count)).collect();
    if counts.len() > MAX_KINDS_NAMED {
        parts.push("…".to_owned());
    }
    parts.join(", ")
}

/// The header's "…" menu: the actions on the whole selection.
fn selection_menu(app: &mut FrankApp, ui: &mut egui::Ui) {
    if menu::entry(ui, "Duplicate", "Ctrl+D") {
        clipboard::duplicate_selection(app);
        ui.close();
    }
    let is_all_locked = app.sel.items.iter().all(|id| clipboard::is_locked(app, *id));
    let lock_label = if is_all_locked { "Unlock" } else { "Lock" };
    if menu::entry(ui, lock_label, "Ctrl+Shift+L") {
        clipboard::toggle_lock(app);
        ui.close();
    }
    menu::divider(ui);
    let has_unlocked = !is_all_locked;
    if menu::danger_entry(ui, has_unlocked, "Delete", "Del") {
        clipboard::delete_selection(app);
        ui.close();
    }
}

/// The layout shapes, then their spacing and columns (remembered for the session, also used by the menu).
fn layout_rows(ui: &mut egui::Ui, targets: &Targets, board: fc_core::BoardId, commands: &mut Vec<ArrangeCommand>) {
    let mut settings = arrange_menu::layout_settings(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = ICON_GAP;
        for layout in &LAYOUT_CHOICES {
            let command = targets.layout(board, layout.value, settings);
            let why = "Select two or more free items";
            choice_button(ui, layout, targets.can_line_up(), why, command, commands);
        }
    });
    let mut spacing = arrange_menu::shown_spacing(settings);
    let mut columns = settings.columns.unwrap_or(0);
    widgets::property_row(ui, "Spacing", |ui| {
        let field = egui::DragValue::new(&mut spacing).range(0.0..=MAX_SPACING).speed(1.0).suffix(" px");
        let width = NUMBER_FIELD_WIDTH.min(ui.available_width());
        if ui.add_sized([width, theme::FIELD_HEIGHT], field).changed() {
            settings.spacing = Some(spacing);
        }
    });
    widgets::property_row(ui, "Columns", |ui| {
        let width = NUMBER_FIELD_WIDTH.min(ui.available_width());
        let field = ui.add_sized([width, theme::FIELD_HEIGHT], arrange_menu::columns_field(&mut columns));
        if field.on_hover_text("Columns for Grid and Masonry; 0 is Auto").changed() {
            settings.columns = if columns == 0 { None } else { Some(columns) };
        }
    });
    if settings != arrange_menu::layout_settings(ui.ctx()) {
        arrange_menu::set_layout_settings(ui.ctx(), LayoutSettings { ..settings });
    }
}

/// An icon button for one arrange choice; a click queues `command`. Greyed out with `why_disabled` as its tooltip
/// unless `is_enabled`.
fn choice_button<T>(
    ui: &mut egui::Ui,
    choice: &Choice<T>,
    is_enabled: bool,
    why_disabled: &str,
    command: ArrangeCommand,
    commands: &mut Vec<ArrangeCommand>,
) {
    let button = ui.add_enabled_ui(is_enabled, |ui| {
        widgets::icon_button(ui, choice.icon, IconButtonSize::Small, false, choice.label)
    });
    if button.inner.on_disabled_hover_text(why_disabled).clicked() {
        commands.push(command);
    }
}

/// A full-width button (the kit's outlined panel action). Returns true when clicked.
fn wide_button(ui: &mut egui::Ui, label: &str, is_enabled: bool) -> bool {
    let width = ui.available_width();
    let button = egui::Button::new(egui::RichText::new(label).font(theme::regular(theme::UI_MD)));
    ui.add_enabled(is_enabled, button.min_size(egui::vec2(width, widgets::BUTTON_HEIGHT_MD))).clicked()
}
