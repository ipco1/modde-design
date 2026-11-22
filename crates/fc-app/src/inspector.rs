//! Right-hand inspector: content, style, transform (+ keyframe toggles), the item's common fields (lock, synced
//! copy, caption), its actions and who made it.
//!
//! MCP parity: widgets never bind to model fields. Each widget edits a local copy of the
//! current value (read fresh every frame) and, when it changes, the panel emits the matching
//! `fc_core::Command` through `app.dispatch`. `apply` is synchronous, so the next frame reads
//! back what the user typed; undo steps are still only committed when the user is at rest.
//!
//! The item panel is a list of sections, one function each, that push their commands into one list applied at the
//! end of the frame. The Content section, and whether Style shows a text colour and Transform shows W and H, come
//! from the item's card (`canvas::cards`), so a new item kind brings its own inspector content in its card file.

use crate::app::FrankApp;
use crate::canvas::{self, cards};
use crate::clipboard;
use crate::theme;
use eframe::egui::{self, RichText};
use fc_core::author::{Author, unix_ms_now};
use fc_core::command::{self, Order};
use fc_core::items::{ItemsCommand, ItemsLock};
use fc_core::ids::PersonId;
use fc_core::{BoardId, Command, Id, Item, ItemKind, Prop, Rgba, v2};

const MS_PER_MINUTE: u64 = 60_000;
const MS_PER_HOUR: u64 = 60 * MS_PER_MINUTE;
const MS_PER_DAY: u64 = 24 * MS_PER_HOUR;
/// Older changes show a date instead of "3 days ago".
const RELATIVE_DAYS: u64 = 7;
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub fn show(app: &mut FrankApp, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(6.0);
        if let Some(link) = app.sel.link {
            link_panel(app, ui, link);
        } else if let Some(id) = app.sel.single() {
            item_panel(app, ui, id);
        } else if !app.sel.items.is_empty() {
            selection_panel(app, ui);
        } else {
            board_panel(app, ui);
        }
    });
}

fn board_panel(app: &mut FrankApp, ui: &mut egui::Ui) {
    ui.heading("Board");
    ui.label(RichText::new(format!(
        "{} items · {} links · {} animated tracks",
        app.doc.items.len(),
        app.doc.links.len(),
        app.doc.timeline.tracks.len()
    ))
    .color(theme::TEXT_DIM));
    ui.add_space(8.0);
    ui.label(RichText::new("How the pieces fit").strong());
    for (who, what) in [
        ("Milanote", "Notes (N): double-click the canvas, type, drag around."),
        ("Storyflow", "Scenes (S) + Connect (C). Drop a link on empty space to branch. ▶ Play story."),
        ("Pen", "Rectangle (R), Ellipse (O), Pen (P), Text (T). Resize and rotate with handles."),
        ("Motion", "Toggle ◆ next to a property, or turn on ⏺ Record and move things at different times."),
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(who).color(theme::PUMPKIN).strong());
            ui.label(what);
        });
    }
    ui.add_space(8.0);
    ui.label(RichText::new("Shortcuts").strong());
    ui.label(
        "Space play/pause · Home rewind · F fit · Del delete\nCtrl+D duplicate · Ctrl+Z/Ctrl+Shift+Z undo/redo\nCtrl+S save · Ctrl+O open · Middle-drag pan · Ctrl+scroll zoom",
    );
    ui.label(
        "Ctrl+C/X/V copy, cut, paste · Ctrl+Alt+V paste style\nCtrl+Shift+L lock · Ctrl+Shift+↑/↓ bring forward, send backward",
    );
}

/// Several items selected: the actions that apply to all of them.
fn selection_panel(app: &mut FrankApp, ui: &mut egui::Ui) {
    ui.heading(format!("{} items", app.sel.items.len()));
    let is_all_locked = app.sel.items.iter().all(|id| clipboard::is_locked(app, *id));
    ui.horizontal(|ui| {
        if ui.button("Duplicate").clicked() {
            clipboard::duplicate_selection(app);
        }
        if ui.button(if is_all_locked { "Unlock" } else { "Lock" }).clicked() {
            clipboard::toggle_lock(app);
        }
        if ui.button(RichText::new("Delete").color(theme::BLOOD)).clicked() {
            clipboard::delete_selection(app);
        }
    });
}

fn link_panel(app: &mut FrankApp, ui: &mut egui::Ui, id: Id) {
    let board = app.current;
    let name = |end: fc_core::link::Endpoint| end.item_id().and_then(|i| app.doc.item(i)).map(|x| x.name.clone()).unwrap_or_default();
    let Some(link) = app.doc.links.iter().find(|l| l.id == id) else { return };
    let (from, to, mut label) = (name(link.from), name(link.to), link.label.clone());
    ui.heading("Link");
    ui.label(format!("{from}  ➡  {to}"));
    ui.add_space(6.0);
    ui.label("Choice label");
    if ui.text_edit_singleline(&mut label).changed() {
        canvas::emit(app, Command::LinkUpdate(command::LinkUpdate { board, link: id, label }));
    }
    ui.add_space(6.0);
    if ui.button("Delete link").clicked() {
        canvas::emit(app, Command::LinkDelete(command::LinkDelete { board, link: id }));
        app.sel.link = None;
    }
}

fn style(board: BoardId, item: Id) -> command::ItemStyle {
    command::ItemStyle { board, item, ..Default::default() }
}

fn item_panel(app: &mut FrankApp, ui: &mut egui::Ui, id: Id) {
    // A copy of the item as it is now: widgets edit locals and emit commands, never the model.
    let Some(item) = app.doc.item(id).cloned() else { return };
    let board = app.current;
    let mut cmds: Vec<Command> = Vec::new();

    header_section(ui, &item, board, &mut cmds);
    content_section(ui, &item, board, &mut cmds);
    style_section(ui, &item, board, &mut cmds);
    transform_section(app, ui, &item, board, &mut cmds);
    if let ItemKind::Scene { .. } = item.kind {
        choices_section(app, ui, &item, board, &mut cmds);
    }
    item_fields_section(ui, &item, board, &mut cmds);

    // Apply this frame's edits before the actions so they act on the edited item.
    for cmd in cmds {
        canvas::emit(app, cmd);
    }
    actions_section(app, ui, &item);
    authorship_section(app, ui, &item);
}

/// The kind and the layer name.
fn header_section(ui: &mut egui::Ui, item: &Item, board: BoardId, cmds: &mut Vec<Command>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(item.kind.label()).color(theme::PUMPKIN).strong());
        let is_board = matches!(item.kind, ItemKind::BoardRef { .. });
        if let Some(name) = name_field(ui, item.id, &item.name, is_board) {
            cmds.push(Command::ItemUpdate(command::ItemUpdate { name: Some(name), ..cards::update(board, item.id) }));
        }
    });
    ui.add_space(6.0);
}

/// What the item's card shows in its Content section.
fn content_section(ui: &mut egui::Ui, item: &Item, board: BoardId, cmds: &mut Vec<Command>) {
    let card = cards::card(&item.kind);
    egui::CollapsingHeader::new("Content").default_open(true).show(ui, |ui| {
        card.inspector(ui, item, board, cmds);
    });
}

/// Fill, stroke and, for cards with text, the text colour.
fn style_section(ui: &mut egui::Ui, item: &Item, board: BoardId, cmds: &mut Vec<Command>) {
    let id = item.id;
    let has_text_color = cards::card(&item.kind).has_text_color();
    egui::CollapsingHeader::new("Style").default_open(true).show(ui, |ui| {
        let (mut fill, mut stroke, mut width, mut text) =
            (item.style.fill.0, item.style.stroke.0, item.style.stroke_width, item.style.text_color.0);
        egui::Grid::new("style").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label("Fill");
            if ui.color_edit_button_srgba_unmultiplied(&mut fill).changed() {
                cmds.push(Command::ItemStyle(command::ItemStyle { fill: Some(Rgba(fill)), ..style(board, id) }));
            }
            ui.end_row();
            ui.label("Stroke");
            ui.horizontal(|ui| {
                if ui.color_edit_button_srgba_unmultiplied(&mut stroke).changed() {
                    cmds.push(Command::ItemStyle(command::ItemStyle { stroke: Some(Rgba(stroke)), ..style(board, id) }));
                }
                if ui.add(egui::DragValue::new(&mut width).speed(0.2).range(0.0..=40.0)).changed() {
                    cmds.push(Command::ItemStyle(command::ItemStyle { stroke_width: Some(width), ..style(board, id) }));
                }
            });
            ui.end_row();
            if has_text_color {
                ui.label("Text");
                if ui.color_edit_button_srgba_unmultiplied(&mut text).changed() {
                    cmds.push(Command::ItemStyle(command::ItemStyle { text_color: Some(Rgba(text)), ..style(board, id) }));
                }
                ui.end_row();
            }
        });
    });
}

/// Size (when the card allows it) and the animatable properties with their keyframe toggles.
fn transform_section(app: &FrankApp, ui: &mut egui::Ui, item: &Item, board: BoardId, cmds: &mut Vec<Command>) {
    let id = item.id;
    let is_size_editable = cards::card(&item.kind).is_size_editable();
    egui::CollapsingHeader::new("Transform").default_open(true).show(ui, |ui| {
        if is_size_editable {
            let mut size = item.transform.size;
            ui.horizontal(|ui| {
                ui.label("W");
                let w = ui.add(egui::DragValue::new(&mut size.x).speed(1.0).range(4.0..=10_000.0)).changed();
                ui.label("H");
                let h = ui.add(egui::DragValue::new(&mut size.y).speed(1.0).range(4.0..=10_000.0)).changed();
                if w || h {
                    cmds.push(Command::ItemTransform(command::ItemTransform { board, item: id, size: Some(size), ..Default::default() }));
                }
            });
        }
        ui.label(RichText::new("◆ = keyframe at playhead").small().color(theme::TEXT_DIM));
        egui::Grid::new("transform").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
            for prop in Prop::ALL {
                prop_row(app, ui, id, prop, cmds);
                ui.end_row();
            }
        });
    });
}

/// A scene's outgoing links as story choices.
fn choices_section(app: &FrankApp, ui: &mut egui::Ui, item: &Item, board: BoardId, cmds: &mut Vec<Command>) {
    egui::CollapsingHeader::new("Choices").default_open(true).show(ui, |ui| {
        let choices: Vec<(Id, String, String)> = app
            .doc
            .outgoing(item.id)
            .map(|l| (l.id, l.label.clone(), l.to.item_id().and_then(|to| app.doc.item(to)).map(|i| i.name.clone()).unwrap_or_default()))
            .collect();
        if choices.is_empty() {
            ui.label(RichText::new("Use Connect (C) or the green + handle to add choices.").color(theme::TEXT_DIM));
        }
        for (link, mut label, target) in choices {
            ui.horizontal(|ui| {
                if ui.add(egui::TextEdit::singleline(&mut label).hint_text("choice text").desired_width(130.0)).changed() {
                    cmds.push(Command::LinkUpdate(command::LinkUpdate { board, link, label }));
                }
                ui.label(format!("to {target}"));
                if ui.small_button("Remove").clicked() {
                    cmds.push(Command::LinkDelete(command::LinkDelete { board, link }));
                }
            });
        }
    });
}

/// The fields every item has: locked (DR4.8), synced copy (DR4.6) and caption.
fn item_fields_section(ui: &mut egui::Ui, item: &Item, board: BoardId, cmds: &mut Vec<Command>) {
    egui::CollapsingHeader::new("Item").default_open(true).show(ui, |ui| {
        let mut is_locked = item.is_locked;
        let lock_hint = "A locked item can't be moved, resized or deleted. Its content stays editable.";
        if ui.checkbox(&mut is_locked, "Locked").on_hover_text(lock_hint).changed() {
            let lock = ItemsLock { board, items: vec![item.id], is_locked };
            cmds.push(Command::Items(ItemsCommand::Lock(lock)));
        }
        if item.synced.is_some() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Synced copy").color(theme::TEXT_2));
                if ui.small_button("Break sync").clicked() {
                    let unsync = fc_core::items::ItemsUnsync { board, items: vec![item.id] };
                    cmds.push(Command::Items(ItemsCommand::Unsync(unsync)));
                }
            });
        }
        let mut caption = item.caption.clone();
        ui.label("Caption");
        if ui.add(egui::TextEdit::singleline(&mut caption).hint_text("Text under the card")).changed() {
            cmds.push(Command::ItemUpdate(command::ItemUpdate { caption: Some(caption), ..cards::update(board, item.id) }));
        }
    });
}

/// Layer order, duplicate, synced copy and delete.
fn actions_section(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("Bring forward").clicked() {
            clipboard::reorder(app, Order::Forward);
        }
        if ui.button("Send backward").clicked() {
            clipboard::reorder(app, Order::Backward);
        }
    });
    ui.horizontal(|ui| {
        if ui.button("Duplicate").clicked() {
            clipboard::duplicate_selection(app);
        }
        if fc_core::items::sync::can_sync(&item.kind) && ui.button("Synced copy").clicked() {
            clipboard::synced_copy_selection(app);
        }
        let delete = ui.add_enabled(!item.is_locked, egui::Button::new(RichText::new("Delete").color(theme::BLOOD)));
        if delete.on_disabled_hover_text("Unlock it to delete it").clicked() {
            clipboard::delete_selection(app);
        }
    });
}

fn authorship_section(app: &FrankApp, ui: &mut egui::Ui, item: &Item) {
    let lines = authorship_lines(app, item);
    if lines.is_empty() {
        return;
    }
    ui.add_space(8.0);
    for line in lines {
        ui.label(RichText::new(line).small().color(theme::TEXT_2));
    }
}

/// "Created by Me · 5 min ago" and, when someone changed it since, "Edited by Me via kiro · 22 Nov 2026" (DR4.16).
/// Empty for items from files written before authorship was stored.
pub fn authorship_lines(app: &FrankApp, item: &Item) -> Vec<String> {
    let now_ms = unix_ms_now();
    let mut lines = Vec::new();
    if let Some(created) = &item.created {
        lines.push(format!("Created by {} · {}", author_name(app, &created.by), when(created.at_ms, now_ms)));
    }
    if let Some(edited) = item.edited.as_ref().filter(|edited| item.created.as_ref() != Some(*edited)) {
        lines.push(format!("Edited by {} · {}", author_name(app, &edited.by), when(edited.at_ms, now_ms)));
    }
    lines
}

/// The local person's name, with the agent's client for changes made through MCP.
fn author_name(app: &FrankApp, author: &Author) -> String {
    let local = app.ws.people.iter().find(|person| person.id == PersonId::LOCAL).map(|person| person.name.as_str());
    let local = local.unwrap_or("Me");
    match author {
        Author::User => local.to_owned(),
        Author::Agent { client } => format!("{local} via {client}"),
    }
}

/// "just now", "5 min ago", "3 h ago", "2 days ago", then the date (UTC) for changes older than a week.
fn when(at_ms: u64, now_ms: u64) -> String {
    let age_ms = now_ms.saturating_sub(at_ms);
    match age_ms {
        age if age < MS_PER_MINUTE => "just now".to_owned(),
        age if age < MS_PER_HOUR => format!("{} min ago", age / MS_PER_MINUTE),
        age if age < MS_PER_DAY => format!("{} h ago", age / MS_PER_HOUR),
        age if age < RELATIVE_DAYS * MS_PER_DAY => {
            let days = age / MS_PER_DAY;
            if days == 1 { "yesterday".to_owned() } else { format!("{days} days ago") }
        }
        _ => utc_date(at_ms),
    }
}

/// "22 Nov 2026" for a time in milliseconds since the Unix epoch (UTC; the civil-from-days algorithm by Howard
/// Hinnant).
// ponytail: UTC, because the app has no time zone database; local dates come with one.
fn utc_date(at_ms: u64) -> String {
    let days = i64::try_from(at_ms / MS_PER_DAY).unwrap_or(i64::MAX) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let month_name = usize::try_from(month - 1).ok().and_then(|index| MONTHS.get(index)).copied().unwrap_or("?");
    format!("{day} {month_name} {year}")
}

/// The layer name field. Returns the new name when it should be dispatched.
///
/// A board card's name is the board's name, and `apply` trims it (empty → "Untitled"). Echoing
/// that back while the user types would eat trailing spaces, so for board cards the field keeps
/// its own text while focused and only sends non-empty names.
fn name_field(ui: &mut egui::Ui, item: Id, current: &str, is_board: bool) -> Option<String> {
    if !is_board {
        let mut name = current.to_owned();
        return ui.text_edit_singleline(&mut name).changed().then_some(name);
    }
    let edit_id = ui.make_persistent_id(("inspector-board-name", item));
    let buf_id = edit_id.with("buffer");
    let focused = ui.memory(|m| m.has_focus(edit_id));
    let mut name = focused.then(|| ui.data(|d| d.get_temp::<String>(buf_id))).flatten().unwrap_or_else(|| current.to_owned());
    let r = ui.add(egui::TextEdit::singleline(&mut name).id(edit_id));
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(buf_id, name.clone()));
    } else {
        ui.data_mut(|d| d.remove::<String>(buf_id));
    }
    (r.changed() && !name.trim().is_empty() && name.trim() != current).then_some(name)
}

fn prop_row(app: &FrankApp, ui: &mut egui::Ui, id: Id, prop: Prop, cmds: &mut Vec<Command>) {
    let (board, time, record) = (app.current, app.time, app.record);
    let Some(item) = app.doc.item(id) else { return };
    let now = app.doc.transform_at(item, time);
    let value = now.get(prop);
    let track = app.doc.timeline.track(id, prop);
    let animated = track.is_some();
    let has_key = track.and_then(|t| t.key_at(time)).is_some();

    ui.label(prop.label());
    let mut shown = match prop {
        Prop::Rotation => value.to_degrees(),
        Prop::Opacity => value * 100.0,
        _ => value,
    };
    let drag = match prop {
        Prop::X | Prop::Y => egui::DragValue::new(&mut shown).speed(1.0).fixed_decimals(0),
        Prop::Rotation => egui::DragValue::new(&mut shown).speed(1.0).suffix("°").fixed_decimals(1),
        Prop::Scale => egui::DragValue::new(&mut shown).speed(0.01).range(0.01..=50.0).fixed_decimals(2),
        Prop::Opacity => egui::DragValue::new(&mut shown).speed(1.0).range(0.0..=100.0).suffix("%").fixed_decimals(0),
    };
    if ui.add(drag).changed() {
        let mut t = command::ItemTransform { board, item: id, time, record, ..Default::default() };
        match prop {
            // `pos` carries both coordinates; the other one keeps its current value.
            Prop::X => t.pos = Some(v2(shown, now.pos.y)),
            Prop::Y => t.pos = Some(v2(now.pos.x, shown)),
            Prop::Rotation => t.rotation = Some(shown.to_radians()),
            Prop::Scale => t.scale = Some(shown),
            Prop::Opacity => t.opacity = Some(shown / 100.0),
        }
        cmds.push(Command::ItemTransform(t));
    }

    let (icon, col) = match (has_key, animated) {
        (true, _) => ("◆", theme::PUMPKIN),
        (false, true) => ("◇", theme::PUMPKIN),
        (false, false) => ("◇", theme::TEXT_DIM),
    };
    let tip = if has_key { "Remove keyframe" } else { "Add keyframe at playhead" };
    if ui.add(egui::Button::new(RichText::new(icon).color(col)).frame(false)).on_hover_text(tip).clicked() {
        cmds.push(if has_key {
            Command::KeyRemove(command::KeyRemove { board, item: id, prop, time })
        } else {
            Command::KeySet(command::KeySet { board, item: id, prop, time, value, ease: None })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_changes_read_relative_and_old_ones_as_a_utc_date() {
        let now_ms = 1_795_000_000_000;
        assert_eq!(when(now_ms - 5_000, now_ms), "just now");
        assert_eq!(when(now_ms - 5 * MS_PER_MINUTE, now_ms), "5 min ago");
        assert_eq!(when(now_ms - 3 * MS_PER_HOUR, now_ms), "3 h ago");
        assert_eq!(when(now_ms - MS_PER_DAY, now_ms), "yesterday");
        assert_eq!(when(now_ms - 3 * MS_PER_DAY, now_ms), "3 days ago");
        assert_eq!(utc_date(0), "1 Jan 1970");
        assert_eq!(utc_date(1_795_305_600_000), "22 Nov 2026");
        assert_eq!(utc_date(951_782_400_000), "29 Feb 2000");
    }
}
