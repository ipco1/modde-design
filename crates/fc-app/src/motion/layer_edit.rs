//! Layer management in the timeline rows (MO8.11): the row menu (rename, duplicate, lock, stacking order, delete,
//! remove animation), renaming a layer in its row, and what Enter, Ctrl+L, Ctrl+Shift+L, Ctrl+Alt+Up and Down and
//! Ctrl+Alt+V run. The commands are in `edit/layers.rs` and `edit/keys.rs`.

use super::edit::keys;
use super::edit::layers::{self, Stack};
use crate::app::FrankApp;
use crate::theme;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{self, Rect, Ui};
use fc_core::Id;
use fc_core::motion::composition::Property;

/// Layer management view state.
#[derive(Default)]
pub struct LayerUi {
    /// Layers Ctrl+C copied, for Ctrl+Alt+V.
    pub clipboard: Vec<Id>,
    /// The layer being renamed in its row, with the text typed so far.
    pub renaming: Option<(Id, String)>,
}

/// What a row's menu or its name field asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum RowAction {
    BeginRename(Id),
    /// The rename field's text changed.
    Typed(String),
    CommitRename,
    CancelRename,
    Duplicate(Id),
    ToggleLock(Id),
    Stack(Id, Stack),
    Delete(Id),
    /// "Remove animation" on a layer (`None`) or on one of its properties.
    RemoveAnimation { node: Id, property: Option<Property> },
    ReverseKeys { node: Id, property: Property },
}

/// The layers a row action works on: the selection when the row is part of it, else the row alone (After Effects).
fn targets(app: &FrankApp, node: Id) -> Vec<Id> {
    let selected = super::edit::selected_nodes(app);
    if selected.contains(&node) { selected } else { vec![node] }
}

/// Runs a row action.
pub fn run(app: &mut FrankApp, action: RowAction) {
    match action {
        RowAction::BeginRename(node) => begin_rename(app, node),
        RowAction::Typed(text) => {
            if let Some((_, typed)) = &mut app.motion_ui.layer_ui.renaming {
                *typed = text;
            }
        }
        RowAction::CommitRename => commit_rename(app),
        RowAction::CancelRename => app.motion_ui.layer_ui.renaming = None,
        RowAction::Duplicate(node) => {
            let nodes = targets(app, node);
            layers::duplicate_layers(app, &nodes, None);
        }
        RowAction::ToggleLock(node) => {
            let nodes = targets(app, node);
            let is_locked = app.doc.item(node).is_some_and(|item| !item.is_locked);
            layers::set_locked(app, &nodes, is_locked);
        }
        RowAction::Stack(node, stack) => {
            let nodes = targets(app, node);
            layers::restack(app, &nodes, stack);
        }
        RowAction::Delete(node) => {
            let nodes = targets(app, node);
            layers::delete_layers(app, &nodes);
        }
        RowAction::RemoveAnimation { node, property } => {
            let nodes = if property.is_some() { vec![node] } else { targets(app, node) };
            keys::remove_animation(app, &nodes, property);
        }
        RowAction::ReverseKeys { node, property } => {
            let selected = app.motion_ui.timeline.selected_keys.clone();
            let is_picked = |key: &&super::edit::KeyRef| key.node == node && key.property == property;
            let picked: Vec<_> = selected.iter().filter(is_picked).copied().collect();
            let track = if picked.is_empty() { all_keys(app, node, property) } else { picked };
            let reversed = keys::reverse_keys(app, &track);
            app.motion_ui.timeline.selected_keys = reversed;
        }
    }
}

/// Every key of one property of a layer, in composition time.
fn all_keys(app: &FrankApp, node: Id, property: Property) -> Vec<super::edit::KeyRef> {
    let Some(layer) = super::composition(app).and_then(|composition| composition.layer(node)) else { return Vec::new() };
    let Some(track) = layer.track(property) else { return Vec::new() };
    track.keys.iter().map(|key| super::edit::KeyRef { node, property, time_ms: key.time_ms + layer.offset_ms }).collect()
}

/// Enter: renames the first selected layer in its row.
pub fn begin_rename_selected(app: &mut FrankApp) {
    if let Some(node) = super::edit::selected_nodes(app).first().copied() {
        begin_rename(app, node);
    }
}

fn begin_rename(app: &mut FrankApp, node: Id) {
    let Some(item) = app.doc.item(node) else { return };
    app.motion_ui.layer_ui.renaming = Some((node, item.name.clone()));
}

fn commit_rename(app: &mut FrankApp) {
    let Some((node, name)) = app.motion_ui.layer_ui.renaming.take() else { return };
    layers::rename_layer(app, node, &name);
}

// ponytail: the pen's layer row menu (X-series) has no rename, lock, stacking or delete rows; they follow After
// Effects' Layer menu and the kit's menu rows. Design them in the pen when the owner reviews.
/// The layer menu's rows added to a row's context menu.
pub fn menu_rows(ui: &mut Ui, node: Id, is_locked: bool, actions: &mut Vec<RowAction>) {
    let mut row = |ui: &mut Ui, kind: MenuRowKind, label: &str, shortcut: &str, action: RowAction| {
        if widgets::menu_row(ui, kind, None, label, shortcut).clicked() {
            actions.push(action);
            ui.close();
        }
    };
    row(ui, MenuRowKind::Default, "Rename", "Enter", RowAction::BeginRename(node));
    row(ui, MenuRowKind::Default, "Duplicate", "Ctrl+D", RowAction::Duplicate(node));
    let lock_label = if is_locked { "Unlock" } else { "Lock" };
    row(ui, MenuRowKind::Default, lock_label, "Ctrl+L", RowAction::ToggleLock(node));
    widgets::menu_separator(ui);
    row(ui, MenuRowKind::Default, "Bring to front", "Ctrl+Alt+Shift+Up", RowAction::Stack(node, Stack::Front));
    row(ui, MenuRowKind::Default, "Bring forward", "Ctrl+Alt+Up", RowAction::Stack(node, Stack::Forward));
    row(ui, MenuRowKind::Default, "Send backward", "Ctrl+Alt+Down", RowAction::Stack(node, Stack::Backward));
    row(ui, MenuRowKind::Default, "Send to back", "Ctrl+Alt+Shift+Down", RowAction::Stack(node, Stack::Back));
    widgets::menu_separator(ui);
    row(ui, MenuRowKind::Danger, "Delete layer", "Delete", RowAction::Delete(node));
}

/// The menu of a property row: remove its animation, reverse its keys.
pub fn property_menu_rows(ui: &mut Ui, node: Id, property: Property, actions: &mut Vec<RowAction>) {
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Reverse keys", "").clicked() {
        actions.push(RowAction::ReverseKeys { node, property });
        ui.close();
    }
    if widgets::menu_row(ui, MenuRowKind::Danger, None, "Remove animation", "").clicked() {
        actions.push(RowAction::RemoveAnimation { node, property: Some(property) });
        ui.close();
    }
}

/// Whether `node`'s name is being edited.
pub fn is_renaming(app: &FrankApp, node: Id) -> bool {
    app.motion_ui.layer_ui.renaming.as_ref().is_some_and(|(renamed, _)| *renamed == node)
}

/// The text field that replaces a layer's name while it is renamed: Enter commits, Esc cancels, and leaving the
/// field commits (as Design's layer rename).
pub fn rename_field(app: &FrankApp, ui: &mut Ui, rect: Rect, actions: &mut Vec<RowAction>) {
    let Some((_, typed)) = &app.motion_ui.layer_ui.renaming else { return };
    let mut text = typed.clone();
    let field = egui::TextEdit::singleline(&mut text)
        .font(theme::regular(theme::UI_SM))
        .desired_width(rect.width())
        .margin(egui::vec2(2.0, 0.0));
    let response = ui.put(rect, field);
    if !response.has_focus() && !response.lost_focus() {
        response.request_focus();
    }
    if text != *typed {
        actions.push(RowAction::Typed(text));
    }
    if response.lost_focus() {
        let is_escape = ui.input(|input| input.key_pressed(egui::Key::Escape));
        actions.push(if is_escape { RowAction::CancelRename } else { RowAction::CommitRename });
    }
}
