//! The component group of the Design layer menu (kit `ContextMenu/Design/{Selection, Main component, Instance, Layer
//! in instance}`, C8.1): what the entries are depends on what is selected. The rest of the layer menu stays as it is.
//!
//! - plain layers: Create component; with several, Create multiple components and Combine as variants;
//! - a main or a set: Add variant, Select all instances, Copy as instance;
//! - instances: Go to main component, Swap instance, Reset all changes, Push changes to main, Select all instances,
//!   Detach instance;
//! - a layer inside an instance: Select instance, Go to main component, Reset changes on this layer, Detach
//!   instance. Delete hides it (the menu's Delete row says so).
//!
//! Each entry calls one function of `design/component_actions.rs`, which sends a `design_apply` operation.

use super::menu::{divider, entry, entry_if};
use crate::app::FrankApp;
use crate::design::component_actions::{self as actions, SelectionKind};
use crate::design::component_picker::{self, Kind};
use crate::shortcuts::hint;
use eframe::egui;

/// Gap between a menu row and the picker a row opens (screen points).
const PICKER_GAP: f32 = 4.0;
/// What a greyed-out reset or push says.
const NOTHING_CHANGED: &str = "Nothing in this instance differs from its main component.";

/// The component entries for the selection. Draws nothing outside design spaces or for an empty selection.
pub(crate) fn section(app: &mut FrankApp, ui: &mut egui::Ui) {
    let Some(kind) = actions::selection_kind(app) else {
        return;
    };
    match kind {
        SelectionKind::Layers { count, can_combine } => layers(app, ui, count, can_combine),
        SelectionKind::Main { id, is_in_set } => main(app, ui, id, is_in_set),
        SelectionKind::Set { id } => set(app, ui, id),
        SelectionKind::Instances { ids, has_changes } => instances(app, ui, &ids, has_changes),
        SelectionKind::Part {
            id,
            instance,
            is_overridden,
        } => part(app, ui, id, instance, is_overridden),
    }
}

fn layers(app: &mut FrankApp, ui: &mut egui::Ui, count: usize, can_combine: bool) {
    if entry(ui, "Create component", &hint("design.create_component")) {
        ui.close();
        crate::design::components::create_component(app);
    }
    if count < 2 {
        return;
    }
    if entry(ui, "Create multiple components", "") {
        ui.close();
        actions::create_multiple(app);
    }
    let why = "Select frames that are not components yet.";
    if entry_if(
        ui,
        can_combine,
        "Combine as variants",
        &hint("design.combine_variants"),
        why,
    ) {
        ui.close();
        crate::design::components::combine_selection(app);
    }
}

fn main(app: &mut FrankApp, ui: &mut egui::Ui, id: fc_core::Id, is_in_set: bool) {
    let why = "Combine the component with others first: Combine as variants.";
    if entry_if(ui, is_in_set, "Add variant", "", why) {
        ui.close();
        actions::add_variant(app, id);
    }
    if entry(ui, "Select all instances", "") {
        ui.close();
        actions::select_all_instances(app, id);
    }
    if entry_if(
        ui,
        false,
        "Combine as variants",
        &hint("design.combine_variants"),
        "It is a component already.",
    ) {
        ui.close();
    }
    divider(ui);
    if entry(ui, "Copy as instance", "") {
        ui.close();
        actions::copy_as_instance(app, id);
    }
}

fn set(app: &mut FrankApp, ui: &mut egui::Ui, id: fc_core::Id) {
    if entry(ui, "Add variant", "") {
        ui.close();
        actions::add_variant(app, id);
    }
    if entry(ui, "Select all instances", "") {
        ui.close();
        actions::select_all_instances(app, id);
    }
}

fn instances(app: &mut FrankApp, ui: &mut egui::Ui, ids: &[fc_core::Id], has_changes: bool) {
    let first = ids[0];
    if ids.len() == 1 && entry(ui, "Go to main component", "") {
        ui.close();
        actions::go_to_main(app, first);
    }
    let swap = crate::widgets::menu_row(ui, crate::widgets::MenuRowKind::Submenu, None, "Swap instance", "");
    if swap.clicked() {
        let at = egui::pos2(swap.rect.right() + PICKER_GAP, swap.rect.top());
        ui.close();
        component_picker::open(
            app,
            Kind::Swap {
                instances: ids.to_vec(),
            },
            at,
        );
    }
    if entry_if(ui, has_changes, "Reset all changes", "", NOTHING_CHANGED) {
        ui.close();
        actions::reset_all(app, ids);
    }
    if entry_if(ui, has_changes, "Push changes to main", "", NOTHING_CHANGED) {
        ui.close();
        ids.iter().for_each(|id| actions::push_to_main(app, *id));
    }
    if entry(ui, "Select all instances", "") {
        ui.close();
        actions::select_all_instances(app, first);
    }
    divider(ui);
    if entry(ui, "Detach instance", &hint("design.detach")) {
        ui.close();
        actions::detach(app, ids);
    }
}

fn part(app: &mut FrankApp, ui: &mut egui::Ui, id: fc_core::Id, instance: fc_core::Id, can_reset: bool) {
    if entry(ui, "Select instance", "") {
        ui.close();
        actions::select_instance(app, id);
    }
    if entry(ui, "Go to main component", "") {
        ui.close();
        actions::go_to_main(app, id);
    }
    if entry_if(ui, can_reset, "Reset changes on this layer", "", NOTHING_CHANGED) {
        ui.close();
        actions::reset(app, id, None, None);
    }
    divider(ui);
    if entry(ui, "Detach instance", &hint("design.detach")) {
        ui.close();
        actions::detach(app, &[instance]);
    }
}
