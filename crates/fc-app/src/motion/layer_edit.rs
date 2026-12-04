//! Layer management in the timeline rows (MO8.11): the row menu (rename, duplicate, lock, stacking order, delete,
//! remove animation), and what Ctrl+L, Ctrl+Shift+L, Ctrl+Alt+Up and Down and Ctrl+Alt+V run. The commands are in
//! `edit/layers.rs` and `edit/keys.rs`. Renaming a layer (Enter, the menu's Rename) is `layer_columns.rs`: the Name
//! column's field.

use super::edit::keys;
use super::edit::layers::{self, Stack};
use crate::app::FrankApp;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::Ui;
use fc_core::Id;
use fc_core::motion::composition::{DimensionPair, Property};

/// Layer management view state.
#[derive(Default)]
pub struct LayerUi {
    /// Layers Ctrl+C copied, for Ctrl+Alt+V.
    pub clipboard: Vec<Id>,
}

/// What a row's menu or its name field asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum RowAction {
    BeginRename(Id),
    Duplicate(Id),
    /// Cut the layer at the playhead (MO8.4.6).
    Split(Id),
    ToggleLock(Id),
    Stack(Id, Stack),
    Delete(Id),
    /// "Remove animation" on a layer (`None`) or on one of its properties.
    RemoveAnimation { node: Id, property: Option<Property> },
    /// "Remove animation" on a unified row: the keys of both its properties.
    RemoveAnimations { node: Id, properties: Vec<Property> },
    ReverseKeys { node: Id, properties: Vec<Property> },
    /// "Separate dimensions" on a Position or Scale row: split it into X and Y rows, or (`is_separated`
    /// false) join them again (MO9.4).
    SeparateDimensions { node: Id, pair: DimensionPair, is_separated: bool },
}

/// The layers a row action works on: the selection when the row is part of it, else the row alone (After Effects).
fn targets(app: &FrankApp, node: Id) -> Vec<Id> {
    let selected = super::edit::selected_nodes(app);
    if selected.contains(&node) { selected } else { vec![node] }
}

/// Runs a row action.
pub fn run(app: &mut FrankApp, action: RowAction) {
    match action {
        RowAction::BeginRename(node) => super::layer_columns::begin_rename(app, node),
        RowAction::Duplicate(node) => {
            let nodes = targets(app, node);
            layers::duplicate_layers(app, &nodes, None);
        }
        RowAction::Split(node) => {
            let nodes = targets(app, node);
            layers::split_layers(app, &nodes);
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
        RowAction::RemoveAnimations { node, properties } => {
            keys::remove_animations(app, node, &properties);
        }
        RowAction::ReverseKeys { node, properties } => {
            let selected = app.motion_ui.timeline.selected_keys.clone();
            let is_picked = |key: &&super::edit::KeyRef| key.node == node && properties.contains(&key.property);
            let picked: Vec<_> = selected.iter().filter(is_picked).copied().collect();
            let track = if picked.is_empty() { all_keys(app, node, &properties) } else { picked };
            let reversed = keys::reverse_keys(app, &track);
            app.motion_ui.timeline.selected_keys = reversed;
        }
        RowAction::SeparateDimensions { node, pair, is_separated } => {
            let mut pairs = super::composition(app)
                .and_then(|composition| composition.layer(node))
                .map(|layer| layer.separated.clone())
                .unwrap_or_default();
            pairs.retain(|other| *other != pair);
            if is_separated {
                pairs.push(pair);
            }
            super::edit::update_layers(app, &[node], super::edit::LayerSwitch::SeparatedDimensions(pairs));
        }
    }
}

/// Every key of `properties` of a layer, in composition time.
fn all_keys(app: &FrankApp, node: Id, properties: &[Property]) -> Vec<super::edit::KeyRef> {
    let Some(layer) = super::composition(app).and_then(|composition| composition.layer(node)) else { return Vec::new() };
    layer
        .tracks
        .iter()
        .filter(|track| properties.contains(&track.property))
        .flat_map(|track| {
            let property = track.property;
            track.keys.iter().map(move |key| super::edit::KeyRef { node, property, time_ms: key.time_ms + layer.offset_ms })
        })
        .collect()
}

// ponytail: the pen's layer row menu (X-series) has no rename, lock, stacking or delete rows; they follow After
// Effects' Layer menu and the kit's menu rows. Design them in the pen when the owner reviews.
/// The layer menu's rows added to a row's context menu.
pub fn menu_rows(ui: &mut Ui, node: Id, is_locked: bool, actions: &mut Vec<RowAction>) {
    // The keys come from the set in use (`shortcut` is the id of the shortcut that does the same).
    let mut row = |ui: &mut Ui, kind: MenuRowKind, label: &str, shortcut: &str, action: RowAction| {
        let keys = crate::shortcuts::hint(shortcut);
        if widgets::menu_row(ui, kind, None, label, &keys).clicked() {
            actions.push(action);
            ui.close();
        }
    };
    row(ui, MenuRowKind::Default, "Rename", "motion.rename_layer", RowAction::BeginRename(node));
    row(ui, MenuRowKind::Default, "Duplicate", "motion.duplicate_layers", RowAction::Duplicate(node));
    row(ui, MenuRowKind::Default, "Split layer", "motion.split_layers", RowAction::Split(node));
    let lock_label = if is_locked { "Unlock" } else { "Lock" };
    row(ui, MenuRowKind::Default, lock_label, "motion.lock_layers", RowAction::ToggleLock(node));
    widgets::menu_separator(ui);
    row(ui, MenuRowKind::Default, "Bring to front", "motion.layers_to_front", RowAction::Stack(node, Stack::Front));
    row(ui, MenuRowKind::Default, "Bring forward", "motion.layers_forward", RowAction::Stack(node, Stack::Forward));
    row(ui, MenuRowKind::Default, "Send backward", "motion.layers_backward", RowAction::Stack(node, Stack::Backward));
    row(ui, MenuRowKind::Default, "Send to back", "motion.layers_to_back", RowAction::Stack(node, Stack::Back));
    widgets::menu_separator(ui);
    row(ui, MenuRowKind::Danger, "Delete layer", "motion.delete_keys", RowAction::Delete(node));
}

/// The menu of a property row, or of a unified row (`properties` holds both its properties): reverse its keys, remove
/// its animation, and for a Position or Scale row the "Separate dimensions" check (MO9.4). `separation` is
/// the row's pair and whether it is separated now; the anchor point never separates, so it gets no check.
pub fn property_menu_rows(
    ui: &mut Ui,
    node: Id,
    properties: &[Property],
    separation: Option<(DimensionPair, bool)>,
    actions: &mut Vec<RowAction>,
) {
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Reverse keys", "").clicked() {
        actions.push(RowAction::ReverseKeys { node, properties: properties.to_vec() });
        ui.close();
    }
    if let Some((pair, is_separated)) = separation.filter(|(pair, _)| pair.can_separate()) {
        let kind = if is_separated { MenuRowKind::Checked } else { MenuRowKind::Unchecked };
        if widgets::menu_row(ui, kind, None, "Separate dimensions", "").clicked() {
            actions.push(RowAction::SeparateDimensions { node, pair, is_separated: !is_separated });
            ui.close();
        }
    }
    if widgets::menu_row(ui, MenuRowKind::Danger, None, "Remove animation", "").clicked() {
        actions.push(match properties {
            [property] => RowAction::RemoveAnimation { node, property: Some(*property) },
            _ => RowAction::RemoveAnimations { node, properties: properties.to_vec() },
        });
        ui.close();
    }
}
