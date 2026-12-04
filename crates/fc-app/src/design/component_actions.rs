//! What the components UI asks the core for: one function per thing a user can do to a component, an instance or
//! a layer inside an instance. The context menu, the properties panel, the pickers and the canvas all call these, so
//! each action is one `design_apply` operation (`instance_reset`, `instance_push`, `main_restore`, `variant_add`,
//! `component_create_multiple`, `instance_set`, `copy`) and an agent can send the same one.
//!
//! The reading side is here too: what kind of component thing a selection is ([`SelectionKind`]), which instance a
//! layer belongs to, and the list of changes an instance shows ([`changes_of`]).

use super::components::apply_ops;
use super::is_design_board;
use crate::app::FrankApp;
use fc_core::components::{self, ComponentRole, Group, PropertyKind, Tree};
use fc_core::design_tree::apply::{
    ComponentCreateMultipleOp, DeleteOp, DetachOp, InstancePushOp, InstanceResetOp, InstanceSetOp, MainRestoreOp,
    VariantAddOp,
};
use fc_core::design_tree::{DesignOp, NodeRef};
use fc_core::{BoardId, Document, Id, ItemKind};
use std::collections::BTreeMap;

/// Key the variant "Add variant" makes gets, so it can be selected.
pub const ADDED_KEY: &str = "added";

/// What an instance is swapped to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwapTarget {
    /// A main of this page.
    Local(Id),
    /// A main of another page (a copy of it is linked here first).
    Page(BoardId, Id),
}

/// What the selection is, as far as components go: it decides which entries the context menu has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionKind {
    /// Plain layers (one or several): Create component, and with several, Create multiple and Combine.
    Layers { count: usize, can_combine: bool },
    /// One main component (a variant of a set, or alone).
    Main { id: Id, is_in_set: bool },
    /// One component set.
    Set { id: Id },
    /// One or several instances placed on a page (not nested ones).
    Instances { ids: Vec<Id>, has_changes: bool },
    /// One layer inside an instance (a part, or a nested instance).
    Part { id: Id, instance: Id, is_overridden: bool },
}

/// What the selection is. `None` outside design spaces and for an empty selection.
pub fn selection_kind(app: &FrankApp) -> Option<SelectionKind> {
    if !is_design_board(app) || app.sel.items.is_empty() {
        return None;
    }
    let doc = &app.doc;
    let selected: Vec<&fc_core::Item> = app.sel.items.iter().filter_map(|id| doc.item(*id)).collect();
    if let [only] = selected.as_slice() {
        match only.component.as_ref() {
            Some(ComponentRole::Main(main)) if main.linked.is_none() => {
                return Some(SelectionKind::Main {
                    id: only.id,
                    is_in_set: is_in_set(doc, only),
                });
            }
            Some(ComponentRole::Set(set)) if set.linked.is_none() => return Some(SelectionKind::Set { id: only.id }),
            Some(ComponentRole::Part(part)) => {
                let instance = root_instance_of(doc, only.id)?;
                let is_overridden = !part.overridden.is_empty();
                return Some(SelectionKind::Part {
                    id: only.id,
                    instance,
                    is_overridden,
                });
            }
            Some(ComponentRole::Instance(inner)) if inner.source.is_some() => {
                let instance = root_instance_of(doc, only.id)?;
                let is_overridden = !inner.overridden.is_empty();
                return Some(SelectionKind::Part {
                    id: only.id,
                    instance,
                    is_overridden,
                });
            }
            _ => {}
        }
    }
    let ids: Vec<Id> = selected
        .iter()
        .filter(|item| is_root_instance(item))
        .map(|item| item.id)
        .collect();
    if !ids.is_empty() && ids.len() == selected.len() {
        let has_changes = ids.iter().any(|id| components::has_changes(doc, *id));
        return Some(SelectionKind::Instances { ids, has_changes });
    }
    let can_combine = !super::components::combinable(doc, &app.sel.items).is_empty();
    Some(SelectionKind::Layers {
        count: selected.len(),
        can_combine,
    })
}

/// The selected instances when every selected layer is one placed on a page or in a frame; empty otherwise.
pub fn selected_instances(app: &FrankApp) -> Vec<Id> {
    if !is_design_board(app) {
        return Vec::new();
    }
    let items: Vec<&fc_core::Item> = app.sel.items.iter().filter_map(|id| app.doc.item(*id)).collect();
    if items.is_empty() || !items.iter().all(|item| is_root_instance(item)) {
        return Vec::new();
    }
    items.iter().map(|item| item.id).collect()
}

/// An instance placed on a page or in a frame (not one nested inside another).
pub fn is_root_instance(item: &fc_core::Item) -> bool {
    components::instance(item).is_some_and(|instance| instance.source.is_none())
}

fn is_in_set(doc: &Document, item: &fc_core::Item) -> bool {
    item.frame
        .and_then(|frame| doc.item(frame))
        .is_some_and(|holder| matches!(holder.component, Some(ComponentRole::Set(_))))
}

/// Whether a layer of an instance (a part, or a nested instance) differs from its main in some group: the layers
/// panel's dot. Roots are not marked: their own button resets them.
pub fn is_overridden(item: &fc_core::Item) -> bool {
    match item.component.as_ref() {
        Some(ComponentRole::Part(part)) => !part.overridden.is_empty(),
        Some(ComponentRole::Instance(inner)) => inner.source.is_some() && !inner.overridden.is_empty(),
        _ => false,
    }
}

/// The instance placed on a page that `node` is inside of: climbs through parts and nested instances. `None` for a
/// layer that is in no instance.
pub fn root_instance_of(doc: &Document, node: Id) -> Option<Id> {
    let mut current = Some(node);
    for _ in 0..=fc_core::kinds::frame::MAX_DEPTH {
        let item = doc.item(current?)?;
        match item.component.as_ref()? {
            ComponentRole::Instance(inner) if inner.source.is_none() => return Some(item.id),
            ComponentRole::Instance(_) | ComponentRole::Part(_) => current = fc_core::design_tree::tree_parent(item),
            ComponentRole::Main(_) | ComponentRole::Set(_) => return None,
        }
    }
    None
}

// ------------------------------------------------------------------ the actions

/// Reset all changes (every group and property value), or only `groups` and `properties` of `node`: an instance,
/// a part or a nested instance.
pub fn reset(app: &mut FrankApp, node: Id, groups: Option<Vec<Group>>, properties: Option<Vec<String>>) {
    let op = InstanceResetOp {
        node: NodeRef::Id(node),
        groups,
        properties,
    };
    apply_ops(app, vec![DesignOp::InstanceReset(op)], None);
}

/// Reset all changes of every instance in `nodes`, in one undo step.
pub fn reset_all(app: &mut FrankApp, nodes: &[Id]) {
    let ops = nodes
        .iter()
        .map(|id| {
            DesignOp::InstanceReset(InstanceResetOp {
                node: NodeRef::Id(*id),
                groups: None,
                properties: None,
            })
        })
        .collect();
    apply_ops(app, ops, None);
}

/// Push changes to main: what the instance (or the part) changed goes into its main, then clears on the instance.
pub fn push_to_main(app: &mut FrankApp, node: Id) {
    let push = InstancePushOp {
        node: NodeRef::Id(node),
    };
    apply_ops(app, vec![DesignOp::InstancePush(push)], None);
}

/// Restore main component: rebuilds the deleted main from the instance and re-links the others.
pub fn restore_main(app: &mut FrankApp, instance: Id) {
    let restore = MainRestoreOp {
        node: NodeRef::Id(instance),
    };
    apply_ops(app, vec![DesignOp::MainRestore(restore)], None);
}

/// Detach every instance in `nodes`.
pub fn detach(app: &mut FrankApp, nodes: &[Id]) {
    let ops = nodes
        .iter()
        .map(|id| DesignOp::Detach(DetachOp { node: NodeRef::Id(*id) }))
        .collect();
    apply_ops(app, ops, None);
}

/// Select all instances of the component `node` belongs to (a main, a set, or an instance). The selection is view
/// state; the list is the one `component_instances` gives agents.
pub fn select_all_instances(app: &mut FrankApp, node: Id) {
    let Some(item) = app.doc.item(node) else { return };
    let component = match components::instance(item) {
        Some(instance) => instance.main,
        None => node,
    };
    let instances = components::instances_of(&app.doc, component);
    if instances.is_empty() {
        return;
    }
    app.sel.items = instances;
    app.sel.link = None;
}

/// Go to main component: from an instance, selects the main (or opens the page a copy of it came from); from a layer
/// inside an instance, the layer it mirrors in the main.
pub fn go_to_main(app: &mut FrankApp, node: Id) {
    let Some(instance) = root_instance_of(&app.doc, node).or(Some(node)) else {
        return;
    };
    let main = app
        .doc
        .item(instance)
        .and_then(components::instance)
        .map(|inner| inner.main);
    let Some(main) = main else { return };
    let mirrored = match app.doc.item(node).and_then(|item| item.component.as_ref()) {
        Some(ComponentRole::Part(part)) => Some(part.source),
        Some(ComponentRole::Instance(inner)) => inner.source,
        _ => None,
    };
    match app.doc.item(main).and_then(components::linked) {
        Some(link) => {
            let page = link.page;
            // The copy's own node → the node it mirrors on the other page.
            let target = match mirrored {
                Some(here) => link
                    .ids
                    .iter()
                    .find(|(_, copy)| **copy == here)
                    .map(|(there, _)| *there),
                None => Some(link.source),
            };
            super::open_design_space(app, page);
            if let Some(target) = target {
                app.sel.set(target);
            }
        }
        None => app.sel.set(mirrored.unwrap_or(main)),
    }
}

/// Select instance: from a layer inside one, select the instance.
pub fn select_instance(app: &mut FrankApp, node: Id) {
    if let Some(instance) = root_instance_of(&app.doc, node) {
        app.sel.set(instance);
    }
}

/// Add variant: copies the variant (or the set's last one) beside it with a new value, selects the copy and asks the
/// panel to put its value field in edit mode.
pub fn add_variant(app: &mut FrankApp, node: Id) {
    let add = VariantAddOp {
        node: NodeRef::Id(node),
        variant: BTreeMap::new(),
        key: Some(ADDED_KEY.into()),
        property: None,
        beside: None,
    };
    if let Some(added) = apply_ops(app, vec![DesignOp::VariantAdd(add)], Some(ADDED_KEY)) {
        app.design_ui.component_sets.focus_value_of = Some(added);
    }
}

/// Create multiple components: every selected frame becomes its own component.
pub fn create_multiple(app: &mut FrankApp) {
    if !is_design_board(app) {
        return;
    }
    let nodes: Vec<NodeRef> = app
        .sel
        .items
        .iter()
        .filter_map(|id| app.doc.item(*id))
        .filter(|item| matches!(item.kind, ItemKind::Frame(_)) && item.component.is_none())
        .map(|item| NodeRef::Id(item.id))
        .collect();
    if nodes.is_empty() {
        return;
    }
    let create = ComponentCreateMultipleOp { nodes };
    apply_ops(app, vec![DesignOp::ComponentCreateMultiple(create)], None);
}

/// Space between a main and the instance "Copy as instance" puts beside it (world units).
const COPY_GAP: f32 = 40.0;

/// Copy as instance: an instance of the main, to the right of it, selected. (`copy` would add a variant to the set
/// when the main is one of its variants.)
pub fn copy_as_instance(app: &mut FrankApp, main: Id) {
    let Some(item) = app.doc.item(main) else { return };
    let bounds = item.transform.aabb();
    let corner = fc_core::v2(bounds.max.x + COPY_GAP, bounds.min.y);
    super::components::place_instance(app, main, corner);
}

/// Pasting what was copied from mains (copy, paste, "Paste here"): an instance of each, beside the main or with its
/// centre at `at`. The last one is selected.
// ponytail: one undo step per main; the core's paste doesn't turn a main into an instance, so the app places them.
pub fn paste_as_instances(app: &mut FrankApp, mains: &[Id], at: Option<fc_core::V2>) {
    for main in mains {
        let Some(item) = app.doc.item(*main) else { continue };
        match at {
            Some(center) => {
                let corner = center - item.transform.size * 0.5;
                super::components::place_instance(app, *main, corner);
            }
            None => copy_as_instance(app, *main),
        }
    }
}

/// Ctrl+D, Alt+drag and "Duplicate" on main components that are not variants of a set: an instance of each, beside
/// it (`in_place`: right over it, for an Alt+drag that is about to move it). False, and nothing done, unless the
/// selection is only such mains.
pub fn duplicate_mains_as_instances(app: &mut FrankApp, items: &[Id], in_place: bool) -> bool {
    if !is_design_board(app) || items.is_empty() {
        return false;
    }
    let doc = &app.doc;
    let is_lone_main = |id: &Id| {
        doc.item(*id).is_some_and(|item| {
            components::is_main(item) && components::linked(item).is_none() && !is_in_set(doc, item)
        })
    };
    if !items.iter().all(is_lone_main) {
        return false;
    }
    let centers: Vec<fc_core::V2> = items
        .iter()
        .filter_map(|id| doc.item(*id))
        .map(|item| item.transform.pos)
        .collect();
    for (main, center) in items.iter().zip(centers) {
        if in_place {
            paste_as_instances(app, &[*main], Some(center));
        } else {
            copy_as_instance(app, *main);
        }
    }
    true
}

/// A delete of layers inside instances: hides them with one `delete` operation, which is how the core records the
/// change as the instance's own. Returns the ids that are not such layers, for the caller to delete as usual.
pub fn hide_layers_of_instances(app: &mut FrankApp, ids: Vec<Id>) -> Vec<Id> {
    let is_layer = |id: &Id| {
        app.doc.item(*id).is_some_and(|item| match item.component.as_ref() {
            Some(ComponentRole::Part(_)) => true,
            Some(ComponentRole::Instance(inner)) => inner.source.is_some(),
            _ => false,
        })
    };
    let (layers, rest): (Vec<Id>, Vec<Id>) = ids.into_iter().partition(is_layer);
    if !layers.is_empty() {
        let ops = layers
            .into_iter()
            .map(|id| DesignOp::Delete(DeleteOp { node: NodeRef::Id(id) }))
            .collect();
        apply_ops(app, ops, None);
    }
    rest
}

/// Swap instances to another main (this page's, or a copy of another page's linked first). The instances of this
/// page swap in one undo step.
pub fn swap(app: &mut FrankApp, instances: &[Id], target: SwapTarget) {
    match target {
        SwapTarget::Local(main) => {
            let ops = instances
                .iter()
                .map(|id| {
                    DesignOp::InstanceSet(InstanceSetOp {
                        node: NodeRef::Id(*id),
                        component: Some(NodeRef::Id(main)),
                        variant: BTreeMap::new(),
                        properties: BTreeMap::new(),
                        overrides: BTreeMap::new(),
                        exposed: None,
                    })
                })
                .collect();
            apply_ops(app, ops, None);
        }
        SwapTarget::Page(page, main) => {
            // ponytail: linking a copy of another page's component is one step per instance; one batch needs the
            // core to link once and swap many.
            for instance in instances {
                super::components::swap_to_page(app, *instance, page, main);
            }
        }
    }
}

/// Sets one component property's value on every instance in `nodes`: one `instance_set` each, one undo step.
pub fn set_property(app: &mut FrankApp, nodes: &[Id], name: &str, value: components::PropertyValue) {
    let ops = nodes
        .iter()
        .map(|id| {
            let properties = BTreeMap::from([(name.to_owned(), value.clone())]);
            DesignOp::InstanceSet(InstanceSetOp {
                node: NodeRef::Id(*id),
                component: None,
                variant: BTreeMap::new(),
                properties,
                overrides: BTreeMap::new(),
                exposed: None,
            })
        })
        .collect();
    apply_ops(app, ops, None);
}

/// Picks one value of a variant property on every instance in `nodes`.
pub fn set_variant(app: &mut FrankApp, nodes: &[Id], property: &str, value: &str) {
    let ops = nodes
        .iter()
        .map(|id| {
            let variant = BTreeMap::from([(property.to_owned(), value.to_owned())]);
            DesignOp::InstanceSet(InstanceSetOp {
                node: NodeRef::Id(*id),
                component: None,
                variant,
                properties: BTreeMap::new(),
                overrides: BTreeMap::new(),
                exposed: None,
            })
        })
        .collect();
    apply_ops(app, ops, None);
}

// ------------------------------------------------------------------ the changes list

/// What one row of an instance's Changes list is: a group of a layer, or a property value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Group(Group),
    Property { name: String, kind: PropertyKind },
}

/// One row of the Changes list: the layer (or the instance itself) and what it changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The layer the change is on; the row's reset targets it.
    pub node: Id,
    /// The layer's name as the row shows it.
    pub name: String,
    pub kind: ChangeKind,
}

impl Change {
    /// The words after the layer's name: "Fill", "Text", "Swap".
    pub fn label(&self) -> String {
        match &self.kind {
            ChangeKind::Group(group) => capitalized(group.label()),
            ChangeKind::Property { kind, .. } => match kind {
                PropertyKind::Boolean => "Boolean".to_owned(),
                PropertyKind::Text => "Text".to_owned(),
                PropertyKind::InstanceSwap => "Swap".to_owned(),
            },
        }
    }

    /// The names to hand `instance_reset` for this row: its group, or its property.
    pub fn reset_arguments(&self) -> (Option<Vec<Group>>, Option<Vec<String>>) {
        match &self.kind {
            ChangeKind::Group(group) => (Some(vec![*group]), None),
            ChangeKind::Property { name, .. } => (None, Some(vec![name.clone()])),
        }
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The most rows the Changes list shows; the rest are counted in its title and cleared by Reset all.
const MAX_CHANGE_ROWS: usize = 24;

/// Every change of the instance `root`: its own overridden groups and set property values, then each layer's
/// overridden groups, in layer order. One walk of the instance's subtree, so callers cache it per document
/// revision.
pub fn changes_of(doc: &Document, root: Id) -> (Vec<Change>, usize) {
    let Some(item) = doc.item(root) else {
        return (Vec::new(), 0);
    };
    let Some(instance) = components::instance(item) else {
        return (Vec::new(), 0);
    };
    let mut changes = Vec::new();
    let definitions = components::definitions(doc, instance.main);
    for name in instance.properties.keys() {
        let Some(definition) = definitions.iter().find(|definition| definition.name == *name) else {
            continue;
        };
        let kind = ChangeKind::Property {
            name: name.clone(),
            kind: definition.kind,
        };
        changes.push(Change {
            node: root,
            name: name.clone(),
            kind,
        });
    }
    for group in &instance.overridden {
        changes.push(Change {
            node: root,
            name: item.name.clone(),
            kind: ChangeKind::Group(*group),
        });
    }
    let tree = Tree::of(doc);
    for id in tree.descendants(root) {
        if let Some(part) = doc.item(id) {
            changes.extend(own_changes(part));
        }
    }
    let total = changes.len();
    changes.truncate(MAX_CHANGE_ROWS);
    (changes, total)
}

/// The groups a part (or a nested instance) changed on itself, one row each.
pub fn own_changes(part: &fc_core::Item) -> Vec<Change> {
    let groups: Vec<Group> = match part.component.as_ref() {
        Some(ComponentRole::Part(inner)) => inner.overridden.iter().copied().collect(),
        Some(ComponentRole::Instance(inner)) => inner.overridden.iter().copied().collect(),
        _ => Vec::new(),
    };
    groups
        .into_iter()
        .map(|group| Change {
            node: part.id,
            name: part.name.clone(),
            kind: ChangeKind::Group(group),
        })
        .collect()
}

/// A main's name as pickers list it: with the set it belongs to ("Button / primary").
pub fn main_label(doc: &Document, main: &fc_core::Item) -> String {
    let set = main
        .frame
        .and_then(|frame| doc.item(frame))
        .filter(|holder| matches!(holder.component, Some(ComponentRole::Set(_))));
    match set {
        Some(set) => format!("{} / {}", set.name, main.name),
        None => main.name.clone(),
    }
}
