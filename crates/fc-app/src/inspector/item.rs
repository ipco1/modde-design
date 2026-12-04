//! The panel for one selected item (`RightPanel/Draft/note`, D-03), top to bottom: the header (kind, name, a
//! "…" menu), the card's Content (each card's `inspector` hook: a note's colour and text, a to-do's tasks...),
//! Labels and Reactions (`organise.rs`), Organise (lock, layer order, duplicate, synced copy, move to a board),
//! then the sections the kit folds away: Style (fill, stroke, text colour), Position and size (with the keyframe
//! toggles), Choices for a story scene, Details (name, caption, synced copy) and who made it.
//!
//! The sections push their commands into one list that is dispatched before the Organise buttons run, so an
//! action acts on the item as it was just edited. Organise's buttons go through the same `clipboard` helpers as the
//! shortcuts and the context menu (`ItemsDuplicate`, `ItemsLock`, `ItemsReorder`, `ItemsDelete`...).

use super::{collapsible_section, color_field, hex, hint, inset, organise, popover, section};
use crate::design::color::{Picked, PickerContext};
use crate::app::FrankApp;
use crate::canvas::{self, cards, menu};
use crate::clipboard;
use crate::i18n::tr;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, IconButtonSize, TooltipExt};
use eframe::egui::{self, RichText};
use fc_core::command::{self, Order};
use fc_core::items::{ItemsCommand, ItemsLock, ItemsUnsync};
use fc_core::{BoardId, Command, Id, Item, ItemKind, Prop, Rgba};

/// Width of a number field in a property row.
const NUMBER_FIELD_WIDTH: f32 = 96.0;
/// Smallest and largest width or height typed in the size fields (world units).
const MIN_SIZE: f32 = 4.0;
const MAX_SIZE: f32 = 10_000.0;
/// Thickest stroke the stroke-width field offers (world units).
const MAX_STROKE_WIDTH: f32 = 40.0;
/// Gap between icon buttons in the Organise row (4 px grid).
const ICON_GAP: f32 = 4.0;
/// Width of the choice text field in the Choices section.
const CHOICE_FIELD_WIDTH: f32 = 120.0;

pub(super) fn panel(app: &mut FrankApp, ui: &mut egui::Ui, id: Id) {
    // A copy of the item as it is now: widgets edit locals and emit commands, never the model.
    let Some(item) = app.doc.item(id).cloned() else { return };
    let board = app.current;
    let mut commands: Vec<Command> = Vec::new();

    header_section(app, ui, &item);
    content_section(app, ui, &item, &mut commands);
    organise::labels_section(app, ui, &item);
    organise::reactions_section(app, ui, &item);
    let wants = organise_section(app, ui, &item, &mut commands);
    collapsible_section(ui, "Style", false, |ui| style_rows(ui, &item, board, &mut commands));
    collapsible_section(ui, "Position and size", false, |ui| transform_rows(app, ui, &item, &mut commands));
    if let ItemKind::Scene { .. } = item.kind {
        section(ui, "Choices", |ui| choice_rows(app, ui, &item, board, &mut commands));
    }
    collapsible_section(ui, "Details", true, |ui| detail_rows(ui, &item, board, &mut commands));
    authorship(app, ui, &item);

    // Apply this frame's edits before the actions so they act on the edited item.
    for command in commands {
        canvas::emit(app, command);
    }
    run_actions(app, wants);
}

/// The kind as the title, the item's name under it, a comment button (DR10.5.1) and the "…" menu.
fn header_section(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item) {
    let subtitle = item.name.trim();
    let mut wants_comment = false;
    let actions = |ui: &mut egui::Ui| {
        let can_comment = !matches!(item.kind, ItemKind::Comment(_));
        let why = "This is a comment thread already. Reply in it.";
        wants_comment = super::icon_button_if(ui, Icon::ChatCircle, "Comment", can_comment, why).clicked();
    };
    let subtitle = header_subtitle(item, subtitle);
    super::header_with_actions(ui, item.kind.label(), subtitle, actions, |ui| item_menu(app, ui, item));
    if wants_comment {
        cards::comment_start(app, item.id);
    }
}

/// Under the kind: a note's title (its first line, without the heading marks), else the item's name.
fn header_subtitle<'a>(item: &'a Item, name: &'a str) -> &'a str {
    let ItemKind::Note { text } = &item.kind else { return name };
    let first_line = text.lines().map(str::trim).find(|line| !line.is_empty());
    let title = first_line.map(|line| line.trim_start_matches('#').trim());
    title.filter(|title| !title.is_empty()).unwrap_or(name)
}

/// The header's "…" menu: the item's actions with their shortcuts.
fn item_menu(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item) {
    if menu::entry(ui, "Duplicate", "Ctrl+D") {
        clipboard::duplicate_selection(app);
        ui.close();
    }
    let can_sync = fc_core::items::sync::can_sync(&item.kind);
    if menu::entry_if(ui, can_sync, "Synced copy", "", "This kind of item can't have synced copies") {
        clipboard::synced_copy_selection(app);
        ui.close();
    }
    let lock_label = if item.is_locked { "Unlock" } else { "Lock" };
    if menu::entry(ui, lock_label, "Ctrl+Shift+L") {
        clipboard::toggle_lock(app);
        ui.close();
    }
    menu::divider(ui);
    if menu::danger_entry(ui, !item.is_locked, "Delete", "Del", menu::DELETE_LOCKED_HINT) {
        clipboard::delete_selection(app);
        ui.close();
    }
}

/// What the item's card shows in its Content section.
fn content_section(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item, commands: &mut Vec<Command>) {
    let card = cards::card(&item.kind);
    section(ui, "Content", |ui| card.inspector_with_app(ui, item, app, commands));
}

/// The Organise buttons pressed this frame, run after the edits are dispatched.
#[derive(Default)]
struct Wants {
    reorder: Option<Order>,
    duplicate: bool,
    synced_copy: bool,
    move_to: Option<BoardId>,
}

/// Lock position, then layer order, duplicate, synced copy and move to another board.
fn organise_section(app: &FrankApp, ui: &mut egui::Ui, item: &Item, commands: &mut Vec<Command>) -> Wants {
    let mut wants = Wants::default();
    section(ui, "Organise", |ui| {
        let mut is_locked = item.is_locked;
        let lock_hint = "A locked item can't be moved, resized or deleted. Its content stays editable.";
        if widgets::switch(ui, &mut is_locked, "Lock position").tooltip(lock_hint).changed() {
            let lock = ItemsLock { board: app.current, items: vec![item.id], is_locked };
            commands.push(Command::Items(ItemsCommand::Lock(lock)));
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = ICON_GAP;
            let small = IconButtonSize::Small;
            if widgets::icon_button(ui, Icon::SelectionForeground, small, false, "Bring forward (Ctrl+Shift+↑)")
                .clicked()
            {
                wants.reorder = Some(Order::Forward);
            }
            if widgets::icon_button(ui, Icon::SelectionBackground, small, false, "Send backward (Ctrl+Shift+↓)")
                .clicked()
            {
                wants.reorder = Some(Order::Backward);
            }
            wants.duplicate = widgets::icon_button(ui, Icon::Copy, small, false, "Duplicate (Ctrl+D)").clicked();
            let can_sync = fc_core::items::sync::can_sync(&item.kind);
            let synced_label = "Synced copy: edits show in both";
            let why = "This kind of item can't have synced copies";
            let synced = super::icon_button_if(ui, Icon::Repeat, synced_label, can_sync, why);
            wants.synced_copy = synced.clicked();
            let move_label = "Move to another board";
            let why = "Unlock it to move it";
            let move_button = super::icon_button_if(ui, Icon::ArrowElbowDownRight, move_label, !item.is_locked, why);
            wants.move_to = popover(&move_button, |ui| menu::board_picker(app, ui)).flatten();
        });
    });
    wants
}

fn run_actions(app: &mut FrankApp, wants: Wants) {
    if let Some(order) = wants.reorder {
        clipboard::reorder(app, order);
    }
    if wants.duplicate {
        clipboard::duplicate_selection(app);
    }
    if wants.synced_copy {
        clipboard::synced_copy_selection(app);
    }
    if let Some(to) = wants.move_to {
        menu::move_selection_to(app, to);
    }
}

fn style(board: BoardId, item: Id) -> command::ItemStyle {
    command::ItemStyle { board, item, ..Default::default() }
}

/// Fill, stroke and its width, and, for cards with text, the text colour.
fn style_rows(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let id = item.id;
    if let Some(fill) = color_row(ui, "Fill", item.style.fill) {
        commands.push(Command::ItemStyle(command::ItemStyle { fill: Some(fill), ..style(board, id) }));
    }
    if let Some(stroke) = color_row(ui, "Stroke", item.style.stroke) {
        commands.push(Command::ItemStyle(command::ItemStyle { stroke: Some(stroke), ..style(board, id) }));
    }
    let mut width = item.style.stroke_width;
    widgets::property_row(ui, "Stroke width", |ui| {
        let field = egui::DragValue::new(&mut width).speed(0.2).range(0.0..=MAX_STROKE_WIDTH).suffix(" px");
        if number_field(ui, field).changed() {
            commands.push(Command::ItemStyle(command::ItemStyle { stroke_width: Some(width), ..style(board, id) }));
        }
    });
    if !cards::card(&item.kind).has_text_color() {
        return;
    }
    if let Some(text) = color_row(ui, "Text", item.style.text_color) {
        commands.push(Command::ItemStyle(command::ItemStyle { text_color: Some(text), ..style(board, id) }));
    }
}

/// A property row with a colour field; a click opens a colour picker. Returns the new colour when it changed.
pub(super) fn color_row(ui: &mut egui::Ui, label: &str, color: Rgba) -> Option<Rgba> {
    widgets::property_row(ui, label, |ui| {
        let [red, green, blue, alpha] = color.0;
        let chip = egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha);
        let percent = u8::try_from(u32::from(alpha) * 100 / 255).unwrap_or(100);
        let field = color_field(ui, chip, &hex(color), Some(percent), ui.available_width());
        // The Design picker (kit G-07). It edits unmultiplied HSVA, so a colour with low opacity keeps its RGB from
        // edit to edit; page colours show only while the Design panel is the one drawing.
        let page_colors = crate::design::color::current_page_colors(ui.ctx());
        let picker = PickerContext {
            id: field.id.with("picker"),
            page_colors: &page_colors,
            variables: None,
            text_contrast: None,
        };
        let picked = popover(&field, |ui| crate::design::color::show(ui, &picker, color)).flatten();
        match picked {
            Some(Picked::Color(picked)) => Some(picked),
            Some(Picked::Variable(_) | Picked::CreateVariable) | None => None,
        }
    })
}

/// A number field sized for a property row.
fn number_field(ui: &mut egui::Ui, field: egui::DragValue<'_>) -> egui::Response {
    let width = NUMBER_FIELD_WIDTH.min(ui.available_width());
    widgets::drag_value(ui, field, width)
}

/// Width and height (when the card allows it), then each animatable property with its keyframe toggle.
fn transform_rows(app: &FrankApp, ui: &mut egui::Ui, item: &Item, commands: &mut Vec<Command>) {
    let board = app.current;
    if cards::card(&item.kind).is_size_editable() {
        let mut size = item.transform.size;
        let mut is_changed = false;
        widgets::property_row(ui, "W", |ui| {
            let field = egui::DragValue::new(&mut size.x).speed(1.0).range(MIN_SIZE..=MAX_SIZE).fixed_decimals(0);
            is_changed |= number_field(ui, field).changed();
        });
        widgets::property_row(ui, "H", |ui| {
            let field = egui::DragValue::new(&mut size.y).speed(1.0).range(MIN_SIZE..=MAX_SIZE).fixed_decimals(0);
            is_changed |= number_field(ui, field).changed();
        });
        if is_changed {
            let transform = command::ItemTransform { board, item: item.id, size: Some(size), ..Default::default() };
            commands.push(Command::ItemTransform(transform));
        }
    }
    for prop in Prop::ALL {
        prop_row(app, ui, item.id, prop, commands);
    }
}

/// One animatable property: its value at the playhead, and a diamond that adds or removes a keyframe there.
fn prop_row(app: &FrankApp, ui: &mut egui::Ui, id: Id, prop: Prop, commands: &mut Vec<Command>) {
    let board = app.current;
    let time = app.time;
    let Some(item) = app.doc.item(id) else { return };
    let now = app.doc.transform_at(item, time);
    let value = now.get(prop);
    let track = app.doc.timeline.track(id, prop);
    let is_animated = track.is_some();
    let has_key = track.and_then(|track| track.key_at(time)).is_some();
    let mut shown = match prop {
        Prop::Rotation => value.to_degrees(),
        Prop::Opacity => value * 100.0,
        Prop::X | Prop::Y | Prop::Scale => value,
    };
    widgets::property_row(ui, prop.label(), |ui| {
        let field = match prop {
            Prop::X | Prop::Y => egui::DragValue::new(&mut shown).speed(1.0).fixed_decimals(0),
            Prop::Rotation => egui::DragValue::new(&mut shown).speed(1.0).suffix("°").fixed_decimals(1),
            Prop::Scale => egui::DragValue::new(&mut shown).speed(0.01).range(0.01..=50.0).fixed_decimals(2),
            Prop::Opacity => {
                egui::DragValue::new(&mut shown).speed(1.0).range(0.0..=100.0).suffix("%").fixed_decimals(0)
            }
        };
        if number_field(ui, field).changed() {
            commands.push(Command::ItemTransform(prop_change(app, id, prop, shown)));
        }
        let tip = keyframe_tip(has_key, is_animated);
        if widgets::icon_button(ui, Icon::Diamond, IconButtonSize::Small, has_key, tip).clicked() {
            let command = if has_key {
                Command::KeyRemove(command::KeyRemove { board, item: id, prop, time })
            } else {
                Command::KeySet(command::KeySet { board, item: id, prop, time, value, ease: None })
            };
            commands.push(command);
        }
    });
}

/// The transform that sets `prop` to `shown` (degrees for rotation, percent for opacity) at the playhead.
fn prop_change(app: &FrankApp, id: Id, prop: Prop, shown: f32) -> command::ItemTransform {
    let mut transform = command::ItemTransform {
        board: app.current,
        item: id,
        time: app.time,
        record: app.record,
        ..Default::default()
    };
    match prop {
        // One coordinate at a time: the other one gets no key while the item is animated.
        Prop::X => transform.x = Some(shown),
        Prop::Y => transform.y = Some(shown),
        Prop::Rotation => transform.rotation = Some(shown.to_radians()),
        Prop::Scale => transform.scale = Some(shown),
        Prop::Opacity => transform.opacity = Some(shown / 100.0),
    }
    transform
}

fn keyframe_tip(has_key: bool, is_animated: bool) -> &'static str {
    match (has_key, is_animated) {
        (true, _) => "Remove the keyframe at the playhead",
        (false, true) => "Animated. Add a keyframe at the playhead",
        (false, false) => "Add a keyframe at the playhead",
    }
}

/// A scene's outgoing links as story choices: the choice text, where it goes, and a remove button.
fn choice_rows(app: &FrankApp, ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let choices: Vec<(Id, String, String)> = app
        .doc
        .outgoing(item.id)
        .map(|link| {
            let target = link.to.item_id().and_then(|to| app.doc.item(to));
            (link.id, link.label.clone(), target.map(|target| target.name.clone()).unwrap_or_default())
        })
        .collect();
    if choices.is_empty() {
        hint(ui, "Use Connect (C) or the + handle to add choices.");
    }
    for (link, mut label, target) in choices {
        ui.horizontal(|ui| {
            let field = egui::TextEdit::singleline(&mut label).hint_text(tr("Choice text"));
            let field = field.desired_width(CHOICE_FIELD_WIDTH);
            if ui.add(field).changed() {
                commands.push(Command::LinkUpdate(command::LinkUpdate { board, link, label }));
            }
            ui.add(egui::Label::new(RichText::new(format!("to {target}")).color(theme::text_secondary())).truncate());
            if widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Remove this choice").clicked() {
                commands.push(Command::LinkDelete(command::LinkDelete { board, link }));
            }
        });
    }
}

/// The fields every item has: its name, its caption and, for a synced copy, breaking the sync (DR4.6).
fn detail_rows(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    widgets::property_row(ui, "Name", |ui| {
        let is_board = matches!(item.kind, ItemKind::BoardRef { .. });
        if let Some(name) = name_field(ui, item.id, &item.name, is_board) {
            let update = command::ItemUpdate { name: Some(name), ..cards::update(board, item.id) };
            commands.push(Command::ItemUpdate(update));
        }
    });
    widgets::property_row(ui, "Caption", |ui| {
        let mut caption = item.caption.clone();
        let field = egui::TextEdit::singleline(&mut caption).hint_text(tr("Under the card"));
        if ui.add(field.desired_width(f32::INFINITY)).changed() {
            let update = command::ItemUpdate { caption: Some(caption), ..cards::update(board, item.id) };
            commands.push(Command::ItemUpdate(update));
        }
    });
    if item.synced.is_none() {
        return;
    }
    ui.horizontal(|ui| {
        hint(ui, "Synced copy: edits show in every copy");
        if ui.small_button(tr("Break sync")).clicked() {
            let unsync = ItemsUnsync { board, items: vec![item.id] };
            commands.push(Command::Items(ItemsCommand::Unsync(unsync)));
        }
    });
}

/// The item's name field. Returns the new name when it should be dispatched.
///
/// A board card's name is the board's name, and `apply` trims it (empty → "Untitled"). Echoing that back while the
/// user types would eat trailing spaces, so for board cards the field keeps its own text while focused and only
/// sends non-empty names.
fn name_field(ui: &mut egui::Ui, item: Id, current: &str, is_board: bool) -> Option<String> {
    if !is_board {
        let mut name = current.to_owned();
        let field = egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY);
        return if ui.add(field).changed() { Some(name) } else { None };
    }
    let edit_id = ui.make_persistent_id(("inspector-board-name", item));
    let buffer_id = edit_id.with("buffer");
    let is_focused = ui.memory(|memory| memory.has_focus(edit_id));
    let buffered = if is_focused { ui.data(|data| data.get_temp::<String>(buffer_id)) } else { None };
    let mut name = buffered.unwrap_or_else(|| current.to_owned());
    let response = ui.add(egui::TextEdit::singleline(&mut name).id(edit_id).desired_width(f32::INFINITY));
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(buffer_id, name.clone()));
    } else {
        ui.data_mut(|data| data.remove::<String>(buffer_id));
    }
    let is_new_name = response.changed() && !name.trim().is_empty() && name.trim() != current;
    if is_new_name { Some(name) } else { None }
}

/// "Created by Me · 5 min ago", "Edited by Me via kiro · 22 Nov 2026", under the sections.
fn authorship(app: &FrankApp, ui: &mut egui::Ui, item: &Item) {
    let lines = super::authorship_lines(app, item);
    if lines.is_empty() {
        return;
    }
    inset(ui, |ui| {
        for line in lines {
            ui.label(RichText::new(line).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_x_or_y_in_the_inspector_sends_that_coordinate_alone() {
        let dir = std::env::temp_dir().join(format!("fc-inspector-xy-{}", std::process::id()));
        let app = FrankApp::new(Some(dir.clone()));
        let x = prop_change(&app, 1, Prop::X, 42.0);
        assert_eq!((x.x, x.y, x.pos), (Some(42.0), None, None), "an animated y gets no key from an edit of x");
        let y = prop_change(&app, 1, Prop::Y, -7.0);
        assert_eq!((y.x, y.y, y.pos), (None, Some(-7.0), None));
        let opacity = prop_change(&app, 1, Prop::Opacity, 50.0);
        assert_eq!((opacity.opacity, opacity.x, opacity.y), (Some(0.5), None, None), "percent becomes a fraction");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
