//! Layer management from the timeline's rows (MO8.11): delete, rename, lock, stacking order, and copying layers
//! with their keys. Each is the command of the same job in Design (`items_delete`, `item_update`, `items_lock`,
//! `layer_move`) or Motion's `layers_duplicate`, so an agent does the same with those tools.

use super::{active, node, selected_nodes};
use crate::app::FrankApp;
use fc_core::Id;
use fc_core::command::{Command, ItemsDelete};
use fc_core::items::{ItemsCommand, ItemsLock};
use fc_core::layers::{LayerCommand, LayerMove, LayerSlot};
use fc_core::motion::MotionOp;
use fc_core::motion::apply::{LayerTimingUpdate, LayersDuplicate, LayersSplit};

/// Where a stacking-order key sends layers (Ctrl+Alt+Up and Down, with Shift all the way).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stack {
    /// One step towards the front: up the layer list.
    Forward,
    /// One step towards the back.
    Backward,
    Front,
    Back,
}

/// Delete on layers: the nodes go to the trash with their keys (`items_delete`, restored by `trash_restore`).
pub fn delete_layers(app: &mut FrankApp, nodes: &[Id]) -> bool {
    if nodes.is_empty() {
        return false;
    }
    let delete = ItemsDelete { board: app.current, items: nodes.to_vec() };
    if app.dispatch(Command::ItemsDelete(delete)).is_err() {
        return false;
    }
    app.sel.clear();
    app.motion_ui.timeline.selected_keys.clear();
    true
}

/// Locks or unlocks layers (Ctrl+L, the lock switch; `items_lock`).
pub fn set_locked(app: &mut FrankApp, nodes: &[Id], is_locked: bool) {
    if nodes.is_empty() {
        return;
    }
    let lock = ItemsLock { board: app.current, items: nodes.to_vec(), is_locked };
    app.dispatch(Command::Items(ItemsCommand::Lock(lock))).ok();
}

/// Ctrl+L: locks the selected layers, or unlocks them when they are all locked already.
pub fn toggle_lock_selected(app: &mut FrankApp) {
    let nodes = selected_nodes(app);
    let is_all_locked = !nodes.is_empty() && nodes.iter().all(|id| app.doc.item(*id).is_some_and(|item| item.is_locked));
    set_locked(app, &nodes, !is_all_locked);
}

/// Ctrl+Shift+L: unlocks every layer of the open composition's frame.
pub fn unlock_all(app: &mut FrankApp) {
    let Some(frame) = super::super::active_frame(app) else { return };
    let locked: Vec<Id> = app
        .doc
        .items
        .iter()
        .filter(|item| item.is_locked && item.id != frame && super::super::top_frame_of(app, item.id) == Some(frame))
        .map(|item| item.id)
        .collect();
    set_locked(app, &locked, false);
}

/// The slot that puts `nodes` where `stack` says among their siblings (the nodes the same frame or group holds);
/// `None` when they are there already or sit in different places.
fn slot_for(app: &FrankApp, nodes: &[Id], stack: Stack) -> Option<LayerSlot> {
    let parent = fc_core::design_tree::tree_parent(app.doc.item(*nodes.first()?)?);
    let is_sibling = |id: &Id| app.doc.item(*id).is_some_and(|item| fc_core::design_tree::tree_parent(item) == parent);
    if !nodes.iter().all(is_sibling) {
        return None;
    }
    // Back to front, as the board stores them.
    let siblings: Vec<Id> = app
        .doc
        .items
        .iter()
        .filter(|item| fc_core::design_tree::tree_parent(item) == parent)
        .map(|item| item.id)
        .collect();
    let others: Vec<Id> = siblings.iter().copied().filter(|id| !nodes.contains(id)).collect();
    let position_of = |id: &Id| siblings.iter().position(|sibling| sibling == id);
    let front_most = nodes.iter().filter_map(position_of).max()?;
    let back_most = nodes.iter().filter_map(position_of).min()?;
    match stack {
        Stack::Front => {
            let front = others.last().copied()?;
            (position_of(&front)? > front_most).then_some(LayerSlot::InFrontOf(front))
        }
        Stack::Back => {
            let back = others.first().copied()?;
            (position_of(&back)? < back_most).then_some(LayerSlot::Behind(back))
        }
        Stack::Forward => {
            siblings.get(front_most + 1..)?.iter().find(|id| !nodes.contains(id)).copied().map(LayerSlot::InFrontOf)
        }
        Stack::Backward => {
            siblings.get(..back_most)?.iter().rev().find(|id| !nodes.contains(id)).copied().map(LayerSlot::Behind)
        }
    }
}

/// Ctrl+Alt+Up and Down (Shift: all the way): moves the selected layers in the stacking order (`layer_move`).
pub fn restack(app: &mut FrankApp, nodes: &[Id], stack: Stack) -> bool {
    let Some(slot) = slot_for(app, nodes, stack) else { return false };
    let moved = LayerMove { board: app.current, items: nodes.to_vec(), slot };
    app.dispatch(Command::Layer(LayerCommand::Move(moved))).is_ok()
}

/// Ctrl+D (`at_ms` empty) and Ctrl+Alt+V (`at_ms` the playhead): copies layers with their keys, timing and what is
/// inside them (`layers_duplicate`), and selects the copies. Returns them.
pub fn duplicate_layers(app: &mut FrankApp, nodes: &[Id], at_ms: Option<f32>) -> Vec<Id> {
    if nodes.is_empty() {
        return Vec::new();
    }
    let duplicate = LayersDuplicate {
        composition: active(app),
        nodes: nodes.iter().copied().map(node).collect(),
        at_ms,
    };
    let command = Command::Motion(fc_core::motion::MotionCommand::Apply(fc_core::motion::MotionApply {
        board: app.current,
        ops: vec![MotionOp::LayersDuplicate(duplicate)],
    }));
    let Ok(outcome) = app.dispatch(command) else { return Vec::new() };
    if !outcome.items.is_empty() {
        app.sel.items.clone_from(&outcome.items);
    }
    outcome.items
}

/// Ctrl+C on layers (when no keys are selected): remembers the selected layers for Ctrl+Alt+V.
pub fn copy_layers(app: &mut FrankApp) {
    let nodes = selected_nodes(app);
    if nodes.is_empty() {
        return;
    }
    app.status = format!("Copied {} layers", nodes.len());
    app.motion_ui.layer_ui.clipboard = nodes;
}

/// Ctrl+Alt+V: the copied layers again, each starting at the playhead.
pub fn paste_layers_at_playhead(app: &mut FrankApp) {
    let nodes = app.motion_ui.layer_ui.clipboard.clone();
    if nodes.is_empty() {
        app.status = "Copy layers first (Ctrl+C with a layer selected)".into();
        return;
    }
    let at_ms = app.motion_ui.playhead_ms;
    duplicate_layers(app, &nodes, Some(at_ms));
}

/// Ctrl+Shift+D (and the row menu's "Split layer"): cuts `nodes` at the playhead (`layers_split`): each shows until
/// the playhead and its copy from there on. Selects the copies, which are returned. A playhead outside a layer's bar
/// is refused with the core's message in the status line.
pub fn split_layers(app: &mut FrankApp, nodes: &[Id]) -> Vec<Id> {
    if nodes.is_empty() {
        return Vec::new();
    }
    let split = LayersSplit {
        composition: active(app),
        nodes: nodes.iter().copied().map(node).collect(),
        at_ms: app.motion_ui.playhead_ms,
    };
    let command = Command::Motion(fc_core::motion::MotionCommand::Apply(fc_core::motion::MotionApply {
        board: app.current,
        ops: vec![MotionOp::LayersSplit(split)],
    }));
    let Ok(outcome) = app.dispatch(command) else { return Vec::new() };
    if !outcome.items.is_empty() {
        app.sel.items.clone_from(&outcome.items);
    }
    outcome.items
}

/// Ctrl+Shift+D: splits the selected layers at the playhead.
pub fn split_selected(app: &mut FrankApp) {
    let nodes = selected_nodes(app);
    if nodes.is_empty() {
        app.status = "Select a layer to split at the playhead".into();
        return;
    }
    split_layers(app, &nodes);
}

/// Alt+drag on the bar of a layer with a time of its own (a nested composition): slips its content `by_ms` later
/// inside the bar, which stays where it is (`layer_timing_update` `slip_ms`, MO8.4.4).
pub fn slip_layers(app: &mut FrankApp, nodes: &[Id], by_ms: f32) -> bool {
    if nodes.is_empty() || by_ms == 0.0 {
        return false;
    }
    let update = LayerTimingUpdate {
        composition: active(app),
        nodes: nodes.iter().copied().map(node).collect(),
        slip_ms: Some(by_ms),
        ..Default::default()
    };
    super::run(app, vec![MotionOp::LayerTimingUpdate(update)])
}
