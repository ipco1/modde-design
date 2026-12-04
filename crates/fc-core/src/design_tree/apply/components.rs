//! The component operations of `design_apply`: create components, combine variants, change an instance (swap,
//! variant, properties, edits to its parts), reset, detach, push to the main and restore a deleted main. How
//! instances follow their mains is `sync.rs`; how an edit becomes an override is `crate::components::watch`; the
//! model is `crate::components`.

use super::{Anchor, Holder, Result, Run};
use crate::auto_layout::{AutoLayout, Direction, FrameSizing, Padding};
use crate::components::watch;
use crate::components::{
    self, ComponentProperty, ComponentRole, ComponentSet, Instance, MainComponent, Override, PropertyKind,
    PropertyValue, Tree,
};
use crate::design_tree::spec::{NodeProps, NodeRef, NodeSpec};
use crate::model::{Document, Id, ItemKind};
use std::collections::{BTreeMap, HashSet};

/// Gap and padding of a new component set's frame (world units), Figma's.
pub(super) const SET_GAP: f32 = 16.0;
const SET_PADDING: f32 = 16.0;

impl Run<'_> {
    // ------------------------------------------------------------- operations

    pub(super) fn component_create(&mut self, op: &ComponentCreateOp) -> Result<()> {
        let id = self.resolve(&op.node)?;
        self.make_main(id, &op.variant, &op.property_definitions)
    }

    /// Makes a component of each frame, as the "Create multiple components" menu item does.
    pub(super) fn component_create_multiple(&mut self, op: &ComponentCreateMultipleOp) -> Result<()> {
        if op.nodes.is_empty() {
            return Err("`nodes` is empty".into());
        }
        let ids = op.nodes.iter().map(|node| self.resolve(node)).collect::<Result<Vec<Id>>>()?;
        for id in ids {
            self.make_main(id, &BTreeMap::new(), &[])?;
        }
        Ok(())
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
        self.has_components = true;
        self.write_defaults(&[id]);
        self.refuse_cycle_through(id)
    }

    /// Puts each property's default on the node it drives, in `mains` (the default is what the main shows).
    pub(super) fn write_defaults(&mut self, mains: &[Id]) {
        let tree = Tree::of(self.doc);
        for main in mains {
            for definition in components::definitions(self.doc, *main) {
                self.write_default_to_nodes(&tree, &[*main], &definition);
            }
        }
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
        check_definitions(self.doc, &tree, &variants, &definitions)?;
        self.write_defaults(&variants);
        Ok(())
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
    pub(super) fn swap_ids(&self, definitions: &[ComponentProperty]) -> Result<Vec<ComponentProperty>> {
        let mut stored = definitions.to_vec();
        for definition in stored.iter_mut().filter(|definition| definition.kind == PropertyKind::InstanceSwap) {
            definition.default = self.swap_value(&definition.default)?;
        }
        Ok(stored)
    }

    /// A property value that names a main by `"@key"` as its id; other values as they are.
    pub(super) fn swap_value(&self, value: &PropertyValue) -> Result<PropertyValue> {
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

    /// Sets up a new `instance` node: what it follows, then its content, then its own changes.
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
        if let Some(holder) = self.ancestor_main(&tree, id) {
            self.refuse_cycle(holder, main)?;
        }
        let mut instance = Instance { main, ..Instance::default() };
        self.set_properties(&tree, &mut instance, &extra.properties)?;
        let name = self.doc.item(main).map(|main| main.name.clone()).unwrap_or_default();
        let item = self.doc.item_mut(id).expect("inserted");
        if spec.props.name.is_none() {
            item.name = name;
        }
        item.component = Some(ComponentRole::Instance(Box::new(instance)));
        self.has_components = true;
        sync::rebuild_instance(self.doc, id, sync::Retention::All);
        Ok(())
    }

    /// The part of an `instance` insert that comes after the node's own properties are set: its `overrides` by path.
    pub(super) fn finish_instance(&mut self, id: Id, spec: &NodeSpec) -> Result<()> {
        self.apply_overrides(id, &spec.component.overrides)
    }

    /// Applies edits to the parts of an instance, found by path, and rebuilds the instance if a nested one changed.
    pub(super) fn apply_overrides(&mut self, root: Id, edits: &BTreeMap<String, Override>) -> Result<()> {
        if edits.is_empty() {
            return Ok(());
        }
        let mut rebuild = false;
        for (path, edit) in edits {
            let path = path.trim().trim_matches('/');
            if path.is_empty() || path.chars().count() > components::MAX_PATH_CHARS {
                return Err(format!("an override path has 1–{} characters", components::MAX_PATH_CHARS));
            }
            let tree = Tree::of(self.doc);
            let Some(target) = tree.find(self.doc, root, path) else {
                return Err(format!("the instance has no node `{path}`"));
            };
            rebuild |= self.apply_override(target, edit)?;
        }
        if rebuild {
            sync::rebuild_instance(self.doc, root, sync::Retention::All);
        }
        Ok(())
    }

    /// One edit of one part. Returns whether the instance must be rebuilt (a nested instance changed its main).
    fn apply_override(&mut self, target: Id, edit: &Override) -> Result<bool> {
        let snapshots = watch::snap(self.doc, &[target]);
        self.check_slot_props(target, &edit.props)?;
        self.refuse_part_props(target, &edit.props)?;
        let mut is_rebuild = false;
        if edit.component.is_some() || !edit.variant.is_empty() || !edit.properties.is_empty() {
            let tree = Tree::of(self.doc);
            let properties = self.swap_values(&edit.properties)?;
            self.change_nested(&tree, target, edit.component.as_ref(), &edit.variant, &properties)?;
            is_rebuild = true;
        }
        if edit.props != NodeProps::default() {
            self.set_props(target, &edit.props, false)?;
        }
        watch::record(self.doc, &snapshots)?;
        Ok(is_rebuild)
    }

    /// Gives a nested instance a main, a variant and property values.
    fn change_nested(
        &mut self,
        tree: &Tree,
        nested: Id,
        component: Option<&NodeRef>,
        variant: &BTreeMap<String, String>,
        properties: &BTreeMap<String, PropertyValue>,
    ) -> Result<()> {
        let Some(mut inner) = self.doc.item(nested).and_then(components::instance).cloned() else {
            return Err(format!("node {nested} is not an instance; only a nested instance can swap or take properties"));
        };
        if let Some(component) = component {
            inner.main = self.main_of(tree, component)?;
        }
        if !variant.is_empty() {
            inner.main = self.variant_of(tree, inner.main, variant)?;
        }
        self.check_property_values(tree, inner.main, properties)?;
        inner.properties.extend(properties.iter().map(|(name, value)| (name.clone(), value.clone())));
        self.doc.item_mut(nested).expect("found").component = Some(ComponentRole::Instance(Box::new(inner)));
        Ok(())
    }

    pub(super) fn instance_set(&mut self, op: &InstanceSetOp) -> Result<()> {
        let id = self.resolve(&op.node)?;
        let tree = Tree::of(self.doc);
        let Some(instance) = self.doc.item(id).and_then(components::instance).cloned() else {
            return Err(format!("node {id} is not an instance"));
        };
        if let Some(is_exposed) = op.exposed {
            return self.set_exposed(&tree, id, &instance, is_exposed);
        }
        let mut main = instance.main;
        if let Some(component) = &op.component {
            main = self.main_of(&tree, component)?;
        }
        let is_swap = op.component.is_some() && op.variant.is_empty();
        if !op.variant.is_empty() {
            main = self.variant_of(&tree, main, &op.variant)?;
        }
        let holder = self.ancestor_main(&tree, id);
        if main != instance.main
            && let Some(holder) = holder
        {
            self.refuse_cycle(holder, main)?;
        }
        let snapshots = watch::snap(self.doc, &[id]);
        let properties = self.swap_values(&op.properties)?;
        let (own, exposed) = split_exposed(&properties);
        let mut changed = instance.clone();
        changed.main = main;
        if main != instance.main {
            carry_properties(self.doc, &mut changed, &instance, is_swap);
            if !is_swap && changed.source.is_none() {
                prune_root_overrides(self.doc, &mut changed, instance.main, main);
            }
        }
        self.set_properties(&tree, &mut changed, &own)?;
        self.doc.item_mut(id).expect("resolved").component = Some(ComponentRole::Instance(Box::new(changed)));
        let retention = if is_swap { sync::Retention::All } else { sync::Retention::WhereVariantsAgree };
        self.route_exposed(&tree, id, &exposed)?;
        sync::rebuild_instance(self.doc, id, retention);
        watch::record(self.doc, &snapshots)?;
        self.apply_overrides(id, &op.overrides)
    }

    /// Marks a nested instance of a main as exposed: its properties show on every instance of the outer main.
    fn set_exposed(&mut self, tree: &Tree, id: Id, instance: &Instance, is_exposed: bool) -> Result<()> {
        if instance.source.is_some() || self.ancestor_main(tree, id).is_none() {
            return Err(format!("node {id} is not an instance placed in a main component, so it can't be exposed"));
        }
        let mut changed = instance.clone();
        changed.exposed = is_exposed;
        self.doc.item_mut(id).expect("resolved").component = Some(ComponentRole::Instance(Box::new(changed)));
        if let Some(main) = self.ancestor_main(tree, id) {
            // The instances of the main copy the flag.
            self.forced.mains.insert(main);
        }
        Ok(())
    }

    /// Property values `"Name/property"` go to the exposed nested instance named `Name` inside `id`.
    fn route_exposed(&mut self, tree: &Tree, id: Id, values: &[(String, String, PropertyValue)]) -> Result<()> {
        for (name, property, value) in values {
            let found = tree.descendants(id).into_iter().find(|inside| {
                self.doc.item(*inside).is_some_and(|item| {
                    item.name == *name && components::instance(item).is_some_and(|nested| nested.exposed)
                })
            });
            let Some(nested) = found else {
                return Err(format!("instance {id} has no exposed nested instance `{name}` (mark it with `exposed`)"));
            };
            let snapshots = watch::snap(self.doc, &[nested]);
            let values = BTreeMap::from([(property.clone(), value.clone())]);
            self.change_nested(tree, nested, None, &BTreeMap::new(), &values)?;
            watch::record(self.doc, &snapshots)?;
        }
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
                nested.overridden.clear();
            }
        }
        self.doc.item_mut(id).expect("resolved").component = None;
        sync::clear_stray_parts(self.doc);
        Ok(())
    }

    // ------------------------------------------------------------- guards

    /// Refused on a part: its place and rotation, constraints, absolute choice and the direction of its layout.
    pub(super) fn refuse_part_props(&self, id: Id, props: &NodeProps) -> Result<()> {
        if !self.is_inside_instance(id) {
            return Ok(());
        }
        let refused: Vec<&str> = [
            ("x", props.x.is_some()),
            ("y", props.y.is_some()),
            ("absolute", props.absolute.is_some()),
            ("constraints", props.constraints.is_some()),
            ("layout", props.layout.is_some()),
            ("columns", props.columns.is_some()),
            ("rows", props.rows.is_some()),
        ]
        .into_iter()
        .filter(|(_, is_set)| *is_set)
        .map(|(name, _)| name)
        .collect();
        if refused.is_empty() {
            return Ok(());
        }
        Err(format!(
            "can't change {} of node {id}: it is inside an instance; {}",
            refused.join(", "),
            watch::LOCKED_STRUCTURE
        ))
    }

    // ------------------------------------------------------------- checks and lookups

    /// The main a node names: a main, or a component set's first variant.
    pub(super) fn main_of(&self, tree: &Tree, component: &NodeRef) -> Result<Id> {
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

    pub(super) fn is_main_or_set(&self, id: Id) -> bool {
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
                "node {id} is an instance or inside one; {}",
                watch::LOCKED_STRUCTURE
            ));
        }
        Ok(())
    }

    pub(super) fn ancestor_main(&self, tree: &Tree, id: Id) -> Option<Id> {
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
    pub(super) fn variant_of(&self, tree: &Tree, main: Id, wanted: &BTreeMap<String, String>) -> Result<Id> {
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

    pub(super) fn is_set(&self, id: Id) -> bool {
        matches!(self.doc.item(id).and_then(components::role), Some(ComponentRole::Set(_)))
    }

    fn check_property_values(&self, tree: &Tree, main: Id, values: &BTreeMap<String, PropertyValue>) -> Result<()> {
        let _ = tree;
        let definitions = components::definitions(self.doc, main);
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

    // ------------------------------------------------------------- cycles

    /// Refuses a main that would hold, directly or through nested instances or an instance-swap value, an instance of
    /// itself (`C3.6`).
    pub(super) fn refuse_cycle(&self, holder: Id, instance_of: Id) -> Result<()> {
        match cycles::cycle_between(self.doc, holder, instance_of) {
            Some(names) => Err(format!("that would make a loop: {}", names.join(" → "))),
            None => Ok(()),
        }
    }

    /// After a frame became a main: it must not already hold a loop (an instance swap default pointing back).
    fn refuse_cycle_through(&self, main: Id) -> Result<()> {
        let tree = Tree::of(self.doc);
        for inside in tree.descendants(main) {
            if let Some(nested) = self.doc.item(inside).and_then(components::instance) {
                self.refuse_cycle(main, nested.main)?;
            }
        }
        Ok(())
    }
}

/// A value for a property of an exposed nested instance: its name, the property's name and the value.
type ExposedValue = (String, String, PropertyValue);

/// Values named `"Nested/property"` are for an exposed nested instance; the rest are this instance's own.
fn split_exposed(values: &BTreeMap<String, PropertyValue>) -> (BTreeMap<String, PropertyValue>, Vec<ExposedValue>) {
    let mut own = BTreeMap::new();
    let mut exposed = Vec::new();
    for (name, value) in values {
        match name.split_once('/') {
            Some((nested, property)) => exposed.push((nested.to_owned(), property.to_owned(), value.clone())),
            None => {
                own.insert(name.clone(), value.clone());
            }
        }
    }
    (own, exposed)
}

/// An instance that follows another main keeps the property values the new main also defines, by name and kind.
/// A variant switch inside one set shares its definitions, so everything stays.
fn carry_properties(doc: &Document, changed: &mut Instance, was: &Instance, is_swap: bool) {
    if !is_swap {
        return;
    }
    let definitions = components::definitions(doc, changed.main);
    let previous = components::definitions(doc, was.main);
    changed.properties.retain(|name, value| {
        let fits_new = definitions.iter().any(|definition| definition.name == *name && definition.accepts(value));
        let existed = previous.iter().any(|definition| definition.name == *name);
        fits_new && existed
    });
}

/// A variant switch keeps an instance's own overrides only where the two variants agree.
fn prune_root_overrides(doc: &Document, changed: &mut Instance, from: Id, to: Id) {
    let (Some(was), Some(now)) = (doc.item(from), doc.item(to)) else { return };
    changed.overridden.retain(|group| components::groups::is_equal(was, now, *group));
}

/// `"state=hover, type=primary"`, Figma's variant layer names.
pub fn variant_name(variant: &BTreeMap<String, String>) -> String {
    variant.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join(", ")
}

pub(crate) fn own_definitions(item: &crate::model::Item) -> Vec<ComponentProperty> {
    match &item.component {
        Some(ComponentRole::Main(main)) => main.properties.clone(),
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
        if definition.name.trim().is_empty() || definition.name.contains('/') || !names.insert(definition.name.as_str()) {
            return Err(format!("property names must be unique, not empty and without `/` (`{}`)", definition.name));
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
            if let PropertyValue::Component(default) = &definition.default
                && let Some(cycle) = cycles::cycle_between(doc, *main, *default)
            {
                return Err(format!("that would make a loop: {}", cycle.join(" → ")));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod authoring_tests;
#[cfg(test)]
mod bench;
mod cycles;
mod instance_ops;
#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod limits_tests;
mod linked;
mod properties;
mod slots;
#[cfg(test)]
mod slot_tests;
mod spec;
pub(crate) mod sync;
#[cfg(test)]
mod tests;
mod variants;

pub(crate) use cycles::repair_cycles;
pub use linked::ComponentLinkOp;
pub(crate) use linked::{prepare_links, propagate_links};
pub use properties::{ComponentPropertiesOp, PropertyUpdate};
pub use slots::SlotOp;
pub(crate) use sync::{clear_stray_parts, place_parts, sync};
pub use spec::{
    BindField, ComponentCombineOp, ComponentCreateMultipleOp, ComponentCreateOp, ComponentSpec, DetachOp,
    InstancePushOp, InstanceResetOp, InstanceSetOp, MainRestoreOp, PropertyBindOp,
};
pub use variants::{VariantAddOp, VariantRenameOp, VariantSetOp};
