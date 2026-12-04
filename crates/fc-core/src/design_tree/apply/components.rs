//! The component operations of `design_apply`: create a component, combine variants, change an instance, detach,
//! reset, and keep an edit inside an instance as an override. The rebuild of instances from their mains is
//! `sync.rs`; the model is `crate::components`.

use super::{Anchor, Holder, Result, Run};
use crate::auto_layout::{AutoLayout, Direction, FrameSizing, Padding};
use crate::components::{
    self, ComponentProperty, ComponentRole, ComponentSet, Instance, MainComponent, Override, PropertyKind,
    PropertyValue, Tree,
};
use crate::design_tree::spec::{NodeProps, NodeRef, NodeSpec};
use crate::model::{Document, Id, ItemKind};
use std::collections::{BTreeMap, HashSet};

/// Gap and padding of a new component set's frame (world units), Figma's.
const SET_GAP: f32 = 16.0;
const SET_PADDING: f32 = 16.0;

impl Run<'_> {
    // ------------------------------------------------------------- operations

    pub(super) fn component_create(&mut self, op: &ComponentCreateOp) -> Result<()> {
        let id = self.resolve(&op.node)?;
        self.make_main(id, &op.variant, &op.property_definitions)
    }

    /// Gives a frame the main role, after checking it can have it.
    pub(super) fn make_main(
        &mut self,
        id: Id,
        variant: &BTreeMap<String, String>,
        definitions: &[ComponentProperty],
    ) -> Result<()> {
        let tree = Tree::of(self.doc);
        let item = self.doc.item(id).expect("resolved");
        if !matches!(item.kind, ItemKind::Frame(_)) {
            return Err("only a frame can become a component; put the nodes in a frame first".into());
        }
        match &item.component {
            None => {}
            Some(ComponentRole::Main(_)) => return Err(format!("node {id} is a component already")),
            Some(ComponentRole::Set(_)) => return Err(format!("node {id} is a component set")),
            Some(ComponentRole::Instance(_)) => return Err(format!("node {id} is an instance; detach it first")),
            Some(ComponentRole::Part(_)) => return Err("a node inside an instance can't become a component".into()),
        }
        let holds_a_main = tree.descendants(id).into_iter().any(|inside| self.is_main_or_set(inside));
        if holds_a_main {
            return Err("a component can't hold another main component or set; use an instance of it".into());
        }
        if self.ancestor_main(&tree, id).is_some() {
            return Err("a component can't be inside another component".into());
        }
        let definitions = self.swap_ids(definitions)?;
        check_definitions(self.doc, &tree, &[id], &definitions)?;
        let item = self.doc.item_mut(id).expect("resolved");
        let main = MainComponent { variant: variant.clone(), properties: definitions, ..MainComponent::default() };
        if !variant.is_empty() {
            item.name = variant_name(variant);
        }
        item.component = Some(ComponentRole::Main(main));
        Ok(())
    }

    pub(super) fn component_combine(&mut self, op: &ComponentCombineOp) -> Result<()> {
        // Frames and mains without variant values get `Property 1=Default`, `Property 1=Variant2`…
        self.default_variants(&op.nodes)?;
        let mut mains = Vec::new();
        for node in &op.nodes {
            let id = self.resolve(node)?;
            let Some(ComponentRole::Main(main)) = self.doc.item(id).and_then(components::role) else {
                return Err(format!("node {id} is not a main component"));
            };
            if main.variant.is_empty() {
                return Err(format!("component {id} needs `variant` values (component_create) to be a variant"));
            }
            mains.push(id);
        }
        let Some(first) = mains.first().copied() else { return Err("`nodes` is empty".into()) };
        let holder = self.holder_of(first);
        if matches!(holder, Holder::Frame(frame) if self.is_main_or_set(frame)) {
            return Err(format!("component {first} is in a set already"));
        }
        let (corner, _) = crate::design_tree::relative_box(self.doc, self.doc.item(first).expect("resolved"));
        let first_name = self.doc.item(first).map(|item| item.name.clone()).unwrap_or_default();
        let name = op.name.clone().unwrap_or(first_name);
        let props = NodeProps { name: Some(name), x: Some(corner.x), y: Some(corner.y), ..NodeProps::default() };
        let spec = NodeSpec {
            node_type: crate::design_tree::NodeType::Frame,
            key: op.key.clone(),
            props,
            children: Vec::new(),
            component: ComponentSpec::default(),
        };
        let index = self.index_in_holder(first);
        let set = self.insert(holder, index, &spec)?;
        let definitions = self.make_set(set, &op.property_definitions)?;
        for main in mains {
            self.move_node(main, Holder::Frame(set), Anchor::Index(None))?;
        }
        let tree = Tree::of(self.doc);
        let variants = tree.children_of(set).to_vec();
        check_definitions(self.doc, &tree, &variants, &definitions)
    }

    /// Gives a new frame the set role and the set's auto layout; returns the definitions as stored.
    pub(super) fn make_set(&mut self, id: Id, definitions: &[ComponentProperty]) -> Result<Vec<ComponentProperty>> {
        let definitions = self.swap_ids(definitions)?;
        let item = self.doc.item_mut(id).expect("resolved");
        let ItemKind::Frame(data) = &mut item.kind else { return Err("a component set is a frame".into()) };
        data.layout.get_or_insert_with(|| AutoLayout {
            direction: Direction::Wrap,
            gap: SET_GAP,
            line_gap: SET_GAP,
            padding: Padding::uniform(SET_PADDING),
            width: FrameSizing::Hug,
            height: FrameSizing::Hug,
            ..AutoLayout::default()
        });
        data.clips_content = false;
        item.style.fill = crate::model::Rgba::TRANSPARENT;
        let set = ComponentSet { properties: definitions.clone(), ..ComponentSet::default() };
        item.component = Some(ComponentRole::Set(set));
        Ok(definitions)
    }

    /// Definitions whose instance-swap defaults name a main by `"@key"` get its id.
    fn swap_ids(&self, definitions: &[ComponentProperty]) -> Result<Vec<ComponentProperty>> {
        let mut stored = definitions.to_vec();
        for definition in stored.iter_mut().filter(|definition| definition.kind == PropertyKind::InstanceSwap) {
            definition.default = self.swap_value(&definition.default)?;
        }
        Ok(stored)
    }

    /// A property value that names a main by `"@key"` as its id; other values as they are.
    fn swap_value(&self, value: &PropertyValue) -> Result<PropertyValue> {
        match value {
            PropertyValue::Text(text) if text.starts_with('@') => {
                Ok(PropertyValue::Component(self.resolve(&NodeRef::Key(text.clone()))?))
            }
            other => Ok(other.clone()),
        }
    }

    fn swap_values(&self, values: &BTreeMap<String, PropertyValue>) -> Result<BTreeMap<String, PropertyValue>> {
        values.iter().map(|(name, value)| Ok((name.clone(), self.swap_value(value)?))).collect()
    }

    /// Sets up a new `instance` node: what it follows and changes, then its content.
    pub(super) fn make_instance(&mut self, id: Id, spec: &NodeSpec) -> Result<()> {
        let extra = &spec.component;
        let Some(component) = &extra.component else {
            return Err("an instance node needs `component` (the main's id or \"@key\")".into());
        };
        let tree = Tree::of(self.doc);
        let mut main = self.main_of(&tree, component)?;
        if !extra.variant.is_empty() {
            main = self.variant_of(&tree, main, &extra.variant)?;
        }
        if tree.parent.get(&id).is_some_and(|parent| *parent == main || self.is_under(*parent, main)) {
            return Err(format!("an instance of component {main} can't go inside it"));
        }
        let own = recordable(&spec.props, Recorded::Root);
        let mut instance = Instance { main, own, ..Instance::default() };
        self.set_properties(&tree, &mut instance, &extra.properties)?;
        for (path, edit) in &extra.overrides {
            self.add_override(&mut instance, path, edit)?;
        }
        let name = self.doc.item(main).map(|main| main.name.clone()).unwrap_or_default();
        let item = self.doc.item_mut(id).expect("inserted");
        if spec.props.name.is_none() {
            item.name = name;
        }
        item.component = Some(ComponentRole::Instance(Box::new(instance)));
        self.sync_instance(id, 0);
        Ok(())
    }

    pub(super) fn instance_set(&mut self, op: &InstanceSetOp) -> Result<()> {
        let id = self.resolve(&op.node)?;
        let tree = Tree::of(self.doc);
        let Some(instance) = self.doc.item(id).and_then(components::instance).cloned() else {
            return Err(format!("node {id} is not an instance"));
        };
        let mut main = instance.main;
        if let Some(component) = &op.component {
            main = self.main_of(&tree, component)?;
        }
        if !op.variant.is_empty() {
            main = self.variant_of(&tree, main, &op.variant)?;
        }
        let outer = tree.outer_instance(self.doc, id).unwrap_or(id);
        if outer != id {
            // A nested instance is rebuilt from its outer instance, so what it changes is kept there.
            let path = tree.path(self.doc, outer, id).ok_or("can't find the nested instance's path")?;
            let mut edit = Override {
                component: (main != instance.main).then_some(NodeRef::Id(main)),
                properties: self.swap_values(&op.properties)?,
                ..Override::default()
            };
            self.check_property_values(&tree, main, &op.properties)?;
            let mut outer_instance = self.doc.item(outer).and_then(components::instance).cloned().expect("outer");
            self.add_override(&mut outer_instance, &path, &edit)?;
            for (inner, nested) in &op.overrides {
                edit = nested.clone();
                self.add_override(&mut outer_instance, &format!("{path}/{inner}"), &edit)?;
            }
            let role = ComponentRole::Instance(Box::new(outer_instance));
            self.doc.item_mut(outer).expect("outer").component = Some(role);
            self.sync_instance(outer, 0);
            return Ok(());
        }
        let mut changed = instance;
        changed.main = main;
        self.set_properties(&tree, &mut changed, &op.properties)?;
        for (path, edit) in &op.overrides {
            self.add_override(&mut changed, path, edit)?;
        }
        self.doc.item_mut(id).expect("resolved").component = Some(ComponentRole::Instance(Box::new(changed)));
        self.sync_instance(id, 0);
        Ok(())
    }

    pub(super) fn detach(&mut self, op: &DetachOp) -> Result<()> {
        let id = self.resolve(&op.node)?;
        let tree = Tree::of(self.doc);
        let Some(instance) = self.doc.item(id).and_then(components::instance) else {
            return Err(format!("node {id} is not an instance"));
        };
        if instance.source.is_some() {
            return Err("a nested instance detaches with its outer instance; detach that one first".into());
        }
        let direct: HashSet<Id> = tree
            .descendants(id)
            .into_iter()
            .filter(|inside| tree.nearest_instance(self.doc, *inside) == Some(id))
            .collect();
        for item in self.doc.items.iter_mut().filter(|item| direct.contains(&item.id)) {
            if matches!(item.component, Some(ComponentRole::Part(_))) {
                components::make_plain(item);
            } else if let Some(ComponentRole::Instance(nested)) = &mut item.component {
                // A nested instance stands on its own, with its parts.
                nested.source = None;
            }
        }
        self.doc.item_mut(id).expect("resolved").component = None;
        clear_stray_parts(self.doc);
        Ok(())
    }

    pub(super) fn reset_overrides(&mut self, op: &ResetOverridesOp) -> Result<()> {
        let id = self.resolve(&op.node)?;
        let tree = Tree::of(self.doc);
        if self.doc.item(id).and_then(components::instance).is_none() {
            return Err(format!("node {id} is not an instance"));
        }
        let outer = tree.outer_instance(self.doc, id).unwrap_or(id);
        let prefix = if outer == id { None } else { tree.path(self.doc, outer, id) };
        let mut instance = self.doc.item(outer).and_then(components::instance).cloned().expect("an instance");
        match (&op.keys, &prefix) {
            (None, None) => {
                instance.overrides.clear();
                instance.properties.clear();
                instance.own = NodeProps::default();
            }
            (None, Some(prefix)) => {
                let nested = format!("{prefix}/");
                instance.overrides.retain(|path, _| path != prefix && !path.starts_with(&nested));
            }
            (Some(keys), prefix) => {
                for key in keys {
                    let path = prefix.as_ref().map_or_else(|| key.clone(), |prefix| format!("{prefix}/{key}"));
                    instance.overrides.remove(&path);
                    if prefix.is_none() {
                        instance.properties.remove(key);
                    }
                }
            }
        }
        self.doc.item_mut(outer).expect("outer").component = Some(ComponentRole::Instance(Box::new(instance)));
        self.sync_instance(outer, 0);
        Ok(())
    }

    /// Keeps an edit of a part or an instance (from `update`) as an override of its outermost instance, so the next
    /// sync doesn't undo it. Nothing for other nodes.
    pub(super) fn record_edit(&mut self, id: Id, props: &NodeProps) {
        let tree = Tree::of(self.doc);
        let Some(outer) = tree.outer_instance(self.doc, id) else { return };
        let kind = if outer == id { Recorded::Root } else { Recorded::Part };
        let edit = Override { props: recordable(props, kind), ..Override::default() };
        if edit.props == NodeProps::default() {
            return;
        }
        keep_edit(self.doc, &tree, outer, id, &edit);
    }

    // ------------------------------------------------------------- checks and lookups

    /// The main a node names: a main, or a component set's first variant.
    fn main_of(&self, tree: &Tree, component: &NodeRef) -> Result<Id> {
        let id = self.resolve(component)?;
        if self.doc.item(id).is_some_and(components::is_main) {
            return Ok(id);
        }
        if self.is_set(id)
            && let Some(first) =
                tree.children_of(id).iter().find(|child| self.doc.item(**child).is_some_and(components::is_main))
        {
            return Ok(*first);
        }
        Err(format!("node {id} is not a main component or a component set (component_create makes one)"))
    }

    fn is_main_or_set(&self, id: Id) -> bool {
        matches!(self.doc.item(id).and_then(components::role), Some(ComponentRole::Main(_) | ComponentRole::Set(_)))
    }

    /// Whether the node is a part or an instance's part tree, where nodes can't be added, moved or deleted.
    pub(super) fn is_inside_instance(&self, id: Id) -> bool {
        matches!(self.doc.item(id).and_then(components::role), Some(ComponentRole::Part(_)))
            || self.doc.item(id).and_then(components::instance).is_some_and(|instance| instance.source.is_some())
    }

    /// Whether nodes can be put into `id`: not into an instance or a node inside one, except an instance's copy of
    /// a slot (its content is the instance's own), and never into a main's slot (it stays empty there).
    pub(super) fn can_hold(&self, id: Id) -> Result<()> {
        let item = self.doc.item(id);
        if item.is_some_and(components::is_slot_part) {
            return Ok(());
        }
        if item.is_some_and(components::is_slot) && self.ancestor_main(&Tree::of(self.doc), id).is_some() {
            return Err(format!(
                "node {id} is a slot: it stays empty in the component and each instance fills its own; add the \
                 content in an instance (`slot` with `children`), or unmark the slot (`slot: false`)"
            ));
        }
        let is_instance = self.doc.item(id).and_then(components::instance).is_some();
        if is_instance || self.is_inside_instance(id) {
            return Err(format!(
                "node {id} is an instance or inside one; change its main component, or detach the instance first"
            ));
        }
        Ok(())
    }

    fn ancestor_main(&self, tree: &Tree, id: Id) -> Option<Id> {
        let mut current = tree.parent.get(&id).copied();
        for _ in 0..crate::kinds::frame::MAX_DEPTH {
            let parent = current?;
            if self.doc.item(parent).is_some_and(components::is_main) {
                return Some(parent);
            }
            current = tree.parent.get(&parent).copied();
        }
        None
    }

    /// The main of `main`'s set whose variant is `main`'s with `wanted` laid over it.
    fn variant_of(&self, tree: &Tree, main: Id, wanted: &BTreeMap<String, String>) -> Result<Id> {
        let Some(ComponentRole::Main(current)) = self.doc.item(main).and_then(components::role) else {
            return Err(format!("node {main} is not a main component"));
        };
        let Some(set) = tree.parent.get(&main).copied().filter(|set| self.is_set(*set)) else {
            return Err(format!("component {main} is not in a component set, so it has no variants"));
        };
        let mut target = current.variant.clone();
        target.extend(wanted.iter().map(|(name, value)| (name.clone(), value.clone())));
        let mut options = Vec::new();
        for variant in tree.children_of(set) {
            let Some(ComponentRole::Main(other)) = self.doc.item(*variant).and_then(components::role) else { continue };
            if other.variant == target {
                return Ok(*variant);
            }
            options.push(variant_name(&other.variant));
        }
        Err(format!("no variant `{}` in set {set}; it has: {}", variant_name(&target), options.join(" · ")))
    }

    fn is_set(&self, id: Id) -> bool {
        matches!(self.doc.item(id).and_then(components::role), Some(ComponentRole::Set(_)))
    }

    fn check_property_values(&self, tree: &Tree, main: Id, values: &BTreeMap<String, PropertyValue>) -> Result<()> {
        let values = &self.swap_values(values)?;
        let definitions = definitions(self.doc, tree, main);
        for (name, value) in values {
            let Some(definition) = definitions.iter().find(|definition| definition.name == *name) else {
                let names: Vec<&str> = definitions.iter().map(|definition| definition.name.as_str()).collect();
                return Err(format!("component {main} has no property `{name}`; it has: {}", names.join(", ")));
            };
            if !definition.accepts(value) {
                return Err(format!("property `{name}` takes a {:?} value", definition.kind).to_lowercase());
            }
        }
        Ok(())
    }

    fn set_properties(
        &self,
        tree: &Tree,
        instance: &mut Instance,
        values: &BTreeMap<String, PropertyValue>,
    ) -> Result<()> {
        let values = self.swap_values(values)?;
        self.check_property_values(tree, instance.main, &values)?;
        instance.properties.extend(values);
        Ok(())
    }

    /// Adds an override to an instance, with its `component` as an id.
    fn add_override(&self, instance: &mut Instance, path: &str, edit: &Override) -> Result<()> {
        let path = path.trim().trim_matches('/');
        if path.is_empty() || path.chars().count() > components::MAX_PATH_CHARS {
            return Err(format!("an override path has 1–{} characters", components::MAX_PATH_CHARS));
        }
        self.check_slot_override(instance.main, path, &edit.props)?;
        let mut edit = edit.clone();
        if let Some(component) = &edit.component {
            let main = self.resolve(component)?;
            if !self.doc.item(main).is_some_and(components::is_main) {
                return Err(format!("override `{path}`: node {main} is not a main component"));
            }
            edit.component = Some(NodeRef::Id(main));
        }
        edit.properties = self.swap_values(&edit.properties)?;
        let entry = instance.overrides.entry(path.to_owned()).or_default();
        components::merge_override(entry, &edit);
        if instance.overrides.len() > components::MAX_OVERRIDES {
            return Err(format!("an instance keeps at most {} overrides", components::MAX_OVERRIDES));
        }
        Ok(())
    }

}

/// Which properties of an `update` become an override: never the place; for the instance itself not its size or
/// name either (they are its own already).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Recorded {
    Root,
    Part,
}

fn recordable(props: &NodeProps, kind: Recorded) -> NodeProps {
    let mut kept = props.clone();
    kept.x = None;
    kept.y = None;
    kept.absolute = None;
    if kind == Recorded::Root {
        kept.name = None;
        kept.width = None;
        kept.height = None;
        kept.min_width = None;
        kept.max_width = None;
    }
    kept
}

/// Merges `edit` of node `id` into instance `outer`: its own changes when `id` is the instance, else the override at
/// `id`'s path.
fn keep_edit(doc: &mut Document, tree: &Tree, outer: Id, id: Id, edit: &Override) {
    let path = if outer == id { None } else { tree.path(doc, outer, id) };
    let Some(item) = doc.item_mut(outer) else { return };
    let Some(ComponentRole::Instance(instance)) = &mut item.component else { return };
    match path {
        None => components::merge_props(&mut instance.own, &edit.props),
        Some(path) => components::merge_override(instance.overrides.entry(path).or_default(), edit),
    }
}

/// `"state=hover, type=primary"`, Figma's variant layer names.
pub fn variant_name(variant: &BTreeMap<String, String>) -> String {
    variant.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join(", ")
}

/// The properties of a main: its own, else its set's.
pub(crate) fn definitions(doc: &Document, tree: &Tree, main: Id) -> Vec<ComponentProperty> {
    if let Some(ComponentRole::Main(data)) = doc.item(main).and_then(components::role)
        && !data.properties.is_empty()
    {
        return data.properties.clone();
    }
    let set = tree.parent.get(&main).and_then(|set| doc.item(*set));
    match set.and_then(components::role) {
        Some(ComponentRole::Set(set)) => set.properties.clone(),
        _ => Vec::new(),
    }
}

/// Checks property definitions against every main they belong to: unique names, a target of the right kind,
/// a default that fits.
pub(super) fn check_definitions(
    doc: &Document,
    tree: &Tree,
    mains: &[Id],
    definitions: &[ComponentProperty],
) -> Result<()> {
    if definitions.len() > components::MAX_PROPERTIES {
        return Err(format!("a component defines at most {} properties", components::MAX_PROPERTIES));
    }
    let mut names = HashSet::new();
    for definition in definitions {
        if definition.name.trim().is_empty() || !names.insert(definition.name.as_str()) {
            return Err(format!("property names must be unique and not empty (`{}`)", definition.name));
        }
        if !definition.accepts(&definition.default) {
            let (name, kind) = (&definition.name, definition.kind);
            return Err(format!("property `{name}`: the default doesn't fit a {kind:?} property"));
        }
        for main in mains {
            let Some(target) = tree.find(doc, *main, &definition.target) else {
                let (name, target) = (&definition.name, &definition.target);
                return Err(format!("property `{name}`: no node `{target}` in component {main}"));
            };
            let target = doc.item(target).expect("found");
            let fits = match definition.kind {
                PropertyKind::Boolean => true,
                PropertyKind::Text => matches!(target.kind, ItemKind::Text { .. }),
                PropertyKind::InstanceSwap => components::instance(target).is_some(),
            };
            if !fits {
                return Err(format!(
                    "property `{}`: node `{}` can't be driven by a {:?} property",
                    definition.name, definition.target, definition.kind
                )
                .to_lowercase());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod authoring_tests;
#[cfg(test)]
mod slot_tests;
mod linked;
mod properties;
mod slots;
mod spec;
mod sync;
#[cfg(test)]
mod tests;
mod variants;

pub(crate) use linked::{prepare_links, propagate_links};
pub use linked::ComponentLinkOp;
pub use properties::{ComponentPropertiesOp, PropertyUpdate};
pub use slots::SlotOp;
pub(crate) use sync::{clear_stray_parts, place_parts, sync};
pub use spec::{ComponentCombineOp, ComponentCreateOp, ComponentSpec, DetachOp, InstanceSetOp, ResetOverridesOp};
pub use variants::{VariantAddOp, VariantRenameOp, VariantSetOp};
