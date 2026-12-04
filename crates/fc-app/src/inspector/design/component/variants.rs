//! The variant fields of a main component's panel (rename a variant property, set a variant's values, add a
//! variant or a property), the "+ Add variant" button of a set, and the instance's list of components to swap to.
//!
//! Every edit is one `design_apply` operation: `variant_set`, `variant_rename`, `variant_add`, `instance_set`
//! (see `design_tree/apply/components/variants.rs`).

use super::super::{hint, wide_button};
use super::{Action, FIELD_WIDTH, op};
use crate::design::components::LibraryPage;
use crate::widgets::{self, SelectOption};
use eframe::egui;
use fc_core::components::{self, ComponentRole, MainComponent};
use fc_core::design_tree::NodeRef;
use fc_core::design_tree::apply::{InstanceSetOp, VariantAddOp, VariantRenameOp, VariantSetOp};
use fc_core::{BoardId, Document, Id, Item};
use std::collections::BTreeMap;

/// Space between the name and the value field of a variant row (screen points).
const FIELD_GAP: f32 = 8.0;
/// Key the variant a click adds gets, so it can be selected.
pub(super) const ADDED_KEY: &str = "added";
/// Name of a variant property made by "Add variant property", and its value (Figma's).
const NEW_PROPERTY: &str = "Property";
const NEW_VALUE: &str = "Default";

/// A text field that sends its text when the user leaves it (Enter, or a click elsewhere), not on every key: a
/// rename that fails half-typed (an empty or repeated name) would undo the typing.
pub(super) fn commit_field(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    current: &str,
    width: f32,
) -> Option<String> {
    let id = ui.make_persistent_id(id_salt);
    let mut buffer: String = ui.data(|data| data.get_temp(id)).unwrap_or_else(|| current.to_owned());
    let response = ui.add(egui::TextEdit::singleline(&mut buffer).desired_width(width));
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(id, buffer));
        return None;
    }
    ui.data_mut(|data| data.remove_temp::<String>(id));
    let text = buffer.trim();
    (response.lost_focus() && text != current).then(|| text.to_owned())
}

/// A main's variant values as two fields per property (name, value), "Add variant property", and for a main in a
/// set "+ Add variant".
pub(super) fn main_rows(
    ui: &mut egui::Ui,
    doc: &Document,
    item: &Item,
    main: &MainComponent,
    actions: &mut Vec<Action>,
) {
    let node = NodeRef::Id(item.id);
    for (name, value) in &main.variant {
        ui.horizontal(|ui| {
            let width = ((ui.available_width() - FIELD_GAP) / 2.0).max(FIELD_WIDTH / 2.0);
            if let Some(new_name) = commit_field(ui, ("fc-variant-name", item.id, name), name, width) {
                actions.push(op(fc_core::design_tree::DesignOp::VariantRename(VariantRenameOp {
                    node: node.clone(),
                    property: name.clone(),
                    to: Some(new_name),
                    values: BTreeMap::new(),
                })));
            }
            if let Some(new_value) = commit_field(ui, ("fc-variant-value", item.id, name), value, width) {
                let values = BTreeMap::from([(name.clone(), new_value)]);
                actions.push(op(fc_core::design_tree::DesignOp::VariantSet(VariantSetOp {
                    node: node.clone(),
                    values,
                    remove: Vec::new(),
                    make_default: false,
                })));
            }
        });
    }
    let is_in_set = is_in_set(doc, item);
    if is_in_set && !main.variant.is_empty() {
        hint(ui, "A property's name is the same in every variant.");
    }
    if wide_button(ui, "Add variant property", true) {
        let name = free_property_name(main);
        let values = BTreeMap::from([(name, NEW_VALUE.to_owned())]);
        let set = VariantSetOp { node: node.clone(), values, remove: Vec::new(), make_default: false };
        actions.push(op(fc_core::design_tree::DesignOp::VariantSet(set)));
    }
    if is_in_set && wide_button(ui, "Add variant", true) {
        let add = VariantAddOp { node, variant: BTreeMap::new(), key: Some(ADDED_KEY.into()), property: None, beside: None };
        actions.push(Action::OpSelect(Box::new(fc_core::design_tree::DesignOp::VariantAdd(add)), ADDED_KEY));
    } else if !is_in_set {
        hint(ui, "Combine components as variants with Ctrl+Alt+Shift+V.");
    }
}

/// A set's "Add variant": copies its last variant.
pub(super) fn set_rows(ui: &mut egui::Ui, item: &Item, actions: &mut Vec<Action>) {
    if wide_button(ui, "Add variant", true) {
        let add = VariantAddOp {
            node: NodeRef::Id(item.id),
            variant: BTreeMap::new(),
            key: Some(ADDED_KEY.into()),
            property: None,
            beside: None,
        };
        actions.push(Action::OpSelect(Box::new(fc_core::design_tree::DesignOp::VariantAdd(add)), ADDED_KEY));
    }
}

fn is_in_set(doc: &Document, item: &Item) -> bool {
    item.frame
        .and_then(|frame| doc.item(frame))
        .is_some_and(|holder| matches!(holder.component, Some(ComponentRole::Set(_))))
}

/// `Property`, `Property 2`… the first name the main's variant doesn't have.
fn free_property_name(main: &MainComponent) -> String {
    let numbered = (2..).map(|number| format!("{NEW_PROPERTY} {number}"));
    std::iter::once(NEW_PROPERTY.to_owned())
        .chain(numbered)
        .find(|name| !main.variant.contains_key(name))
        .expect("the candidates never run out")
}

/// What an instance can be swapped to.
#[derive(Clone, Copy, PartialEq)]
enum SwapTarget {
    /// A main of this page.
    Local(Id),
    /// A main of another page (a copy of it is linked here first).
    Page(BoardId, Id),
}

/// The instance's own main as a select over every component of this page and of the others (Figma's "Swap
/// instance"). Nothing for an instance nested in another: its swap belongs to the outer instance's overrides.
pub(super) fn swap_row(
    ui: &mut egui::Ui,
    doc: &Document,
    instance: Id,
    main: Id,
    library: &[LibraryPage],
    actions: &mut Vec<Action>,
) {
    let mut choices: Vec<(SwapTarget, String)> = Vec::new();
    for item in doc.items.iter().filter(|item| components::is_main(item) && components::linked(item).is_none()) {
        choices.push((SwapTarget::Local(item.id), main_label(doc, item)));
    }
    for page in library {
        for entry in &page.entries {
            choices.push((SwapTarget::Page(page.board, entry.main), format!("{} · {}", entry.label, page.name)));
        }
    }
    let current = match doc.item(main).and_then(components::linked) {
        Some(link) => SwapTarget::Page(link.page, link.source),
        None => SwapTarget::Local(main),
    };
    if !choices.iter().any(|(target, _)| *target == current) {
        return;
    }
    let mut picked = current;
    let options: Vec<SelectOption<'_, SwapTarget>> =
        choices.iter().map(|(target, label)| SelectOption { value: *target, label }).collect();
    let changed = widgets::property_row(ui, "Component", |ui| {
        widgets::select(ui, ("fc-swap-main", instance), &mut picked, &options, FIELD_WIDTH).changed()
    });
    if !changed {
        return;
    }
    match picked {
        SwapTarget::Local(target) => {
            let swap = InstanceSetOp {
                node: NodeRef::Id(instance),
                component: Some(NodeRef::Id(target)),
                variant: BTreeMap::new(),
                properties: BTreeMap::new(),
                overrides: BTreeMap::new(),
                exposed: None,
            };
            actions.push(op(fc_core::design_tree::DesignOp::InstanceSet(swap)));
        }
        SwapTarget::Page(page, target) => actions.push(Action::SwapToPage { instance, page, main: target }),
    }
}

/// "Button / type=primary" for a variant, the main's name otherwise.
fn main_label(doc: &Document, main: &Item) -> String {
    let set = main
        .frame
        .and_then(|frame| doc.item(frame))
        .filter(|holder| matches!(holder.component, Some(ComponentRole::Set(_))));
    match set {
        Some(set) => format!("{} / {}", set.name, main.name),
        None => main.name.clone(),
    }
}
