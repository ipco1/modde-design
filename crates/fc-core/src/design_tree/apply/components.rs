//! The component operations of `design_apply` (create a component, combine variants, change an instance, detach,
//! reset) and the sync that rebuilds every instance from its main after each board command. The model is in
//! `crate::components`.

use super::{Anchor, Holder, Result, Run};
use crate::auto_layout::{AutoLayout, Direction, FrameSizing, Padding};
use crate::components::{
    self, ComponentProperty, ComponentRole, ComponentSet, Instance, MainComponent, Override, Part, PropertyKind,
    PropertyValue, Tree,
};
use crate::design_tree::spec::{NodeProps, NodeRef, NodeSpec};
use crate::model::{Document, Id, Item, ItemKind};
use crate::variables::Palette;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Gap and padding of a new component set's frame (world units), Figma's.
const SET_GAP: f32 = 16.0;
const SET_PADDING: f32 = 16.0;

/// Makes a frame a main component (Design: Create component, Ctrl+Alt+K). Its instances follow every later change to
/// it. `variant` names it inside a component set; `property_definitions` are the properties instances can set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ComponentCreateOp {
    pub node: NodeRef,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variant: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub property_definitions: Vec<ComponentProperty>,
}

/// Puts main components into a new component set, side by side (Design: Combine as variants). Each main needs its
/// `variant` values; the set takes the place of the first one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ComponentCombineOp {
    pub nodes: Vec<NodeRef>,
    /// A local name for the set.
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    /// Properties every variant shares.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub property_definitions: Vec<ComponentProperty>,
}

/// Changes what an instance shows (Design: the instance section of the properties panel): another main (swap),
/// another variant of its set (`{"state": "hover"}`), property values, more overrides by key path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InstanceSetOp {
    pub node: NodeRef,
    #[serde(default)]
    pub component: Option<NodeRef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variant: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, PropertyValue>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<String, Override>,
}

/// Turns an instance into plain frames that look the same and no longer follow the main (Design: Detach instance,
/// Ctrl+Alt+B). Instances nested in it stay instances.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DetachOp {
    pub node: NodeRef,
}

/// Drops an instance's overrides and property values so it looks like its main again (Design: Reset all changes),
/// or only the override paths and property names in `keys`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ResetOverridesOp {
    pub node: NodeRef,
    #[serde(default)]
    pub keys: Option<Vec<String>>,
}

/// What a `component`, `component_set` or `instance` node adds to a node of `design_apply`'s `insert`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ComponentSpec {
    /// `instance`: the main component it shows, an id or `"@key"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<NodeRef>,
    /// `component`: its variant values inside its set. `instance`: the variant of the main's set to show.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variant: BTreeMap<String, String>,
    /// `instance`: values of the main's properties, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, PropertyValue>,
    /// `instance`: overrides of its descendants by key path: `{"label": {"text": "Save"}, "pill/label": {…}}`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<String, Override>,
    /// `component` or `component_set`: the properties instances can set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub property_definitions: Vec<ComponentProperty>,
}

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
        let main = MainComponent { variant: variant.clone(), properties: definitions };
        if !variant.is_empty() {
            item.name = variant_name(variant);
        }
        item.component = Some(ComponentRole::Main(main));
        Ok(())
    }

    pub(super) fn component_combine(&mut self, op: &ComponentCombineOp) -> Result<()> {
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
        item.component = Some(ComponentRole::Set(ComponentSet { properties: definitions.clone() }));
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
            match &mut item.component {
                // A nested instance stands on its own, with its parts.
                Some(ComponentRole::Instance(nested)) => nested.source = None,
                Some(ComponentRole::Part(_)) => item.component = None,
                _ => {}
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

    /// Whether nodes can be put into `id`: not into an instance or a node inside one.
    pub(super) fn can_hold(&self, id: Id) -> Result<()> {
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

    // ------------------------------------------------------------- sync

    /// Rebuilds one instance from its main: its own look, its parts (same ids as before), its nested instances,
    /// then its property values and overrides. Nothing when the main is gone.
    pub(super) fn sync_instance(&mut self, id: Id, depth: usize) {
        if depth > components::MAX_NESTING {
            return;
        }
        let Some(mut instance) = self.doc.item(id).and_then(components::instance).cloned() else { return };
        let Some(main) = self.doc.item(instance.main).filter(|main| components::is_main(main)).cloned() else { return };
        let tree = Tree::of(self.doc);
        if id == main.id || self.is_under(id, main.id) {
            return;
        }
        let sources = sources(self.doc, &tree, main.id);
        let old_block: Vec<Id> = tree.descendants(id);
        let mut old_items: HashMap<Id, Item> = HashMap::new();
        let mut mirror_of: HashMap<Id, Id> = HashMap::new();
        for old in &old_block {
            let Some(item) = self.doc.item(*old) else { continue };
            let source = match &item.component {
                Some(ComponentRole::Part(part)) => Some(part.source),
                Some(ComponentRole::Instance(nested)) => nested.source,
                _ => None,
            };
            let is_direct = tree.nearest_instance(self.doc, *old) == Some(id);
            if let Some(source) = source.filter(|_| is_direct) {
                mirror_of.entry(source).or_insert(*old);
            }
            old_items.insert(*old, item.clone());
        }
        for source in &sources {
            if !mirror_of.contains_key(source) {
                let new_id = self.doc.alloc_id();
                mirror_of.insert(*source, new_id);
            }
        }
        let remap = |parent: Option<Id>| -> Option<Id> {
            let parent = parent?;
            if parent == main.id { Some(id) } else { mirror_of.get(&parent).copied().or(Some(parent)) }
        };
        // The instance itself: the main's look, its own place, name and mode.
        let root = self.doc.item(id).cloned().expect("an instance");
        let root_corner = root.transform.pos - root.transform.size * 0.5;
        let follows_main = instance.main_size.is_none_or(|size| size == root.transform.size);
        let size = if follows_main { main.transform.size } else { root.transform.size };
        let main_corner = main.transform.pos - main.transform.size * 0.5;
        let mut block: Vec<Item> = Vec::with_capacity(sources.len());
        let mut nested: Vec<Id> = Vec::new();
        for source_id in &sources {
            let Some(source) = self.doc.item(*source_id) else { continue };
            let mirror_id = mirror_of[source_id];
            let old = old_items.get(&mirror_id);
            let mut item = source.clone();
            item.id = mirror_id;
            item.created = old.and_then(|old| old.created.clone());
            item.edited = old.and_then(|old| old.edited.clone());
            item.synced = None;
            item.frame = remap(source.frame);
            item.group = remap(source.group);
            remap_children(&mut item.kind, &mirror_of, main.id, id);
            item.component = Some(match &source.component {
                Some(ComponentRole::Instance(inner)) => {
                    nested.push(mirror_id);
                    ComponentRole::Instance(Box::new(Instance { source: Some(*source_id), ..(**inner).clone() }))
                }
                _ => ComponentRole::Part(Part { source: *source_id }),
            });
            let source_corner = source.transform.pos - source.transform.size * 0.5;
            let target = root_corner + (source_corner - main_corner) + source.transform.size * 0.5;
            item.transform.pos = match old {
                Some(old) if is_laid_out(self.doc, &tree, source) => old.transform.pos,
                _ => target,
            };
            block.push(item);
            if let Some(old) = old.filter(|_| nested.last() == Some(&mirror_id)) {
                // A nested instance brings its own parts along; its sync below brings them up to date.
                let inner_ids = tree.descendants(old.id);
                block.extend(inner_ids.iter().filter_map(|inner| old_items.get(inner).cloned()));
            }
        }
        instance.main_size = Some(main.transform.size);
        let gone: HashSet<Id> = old_block.iter().copied().collect();
        self.doc.items.retain(|item| !gone.contains(&item.id));
        let root_index = self.doc.items.iter().position(|item| item.id == id).expect("the instance stays");
        let tail = self.doc.items.split_off(root_index + 1);
        self.doc.items.extend(block);
        self.doc.items.extend(tail);
        {
            let root = self.doc.item_mut(id).expect("the instance stays");
            let mode = match &root.kind {
                ItemKind::Frame(data) => data.variable_mode.clone(),
                _ => None,
            };
            root.kind = main.kind.clone();
            remap_children(&mut root.kind, &mirror_of, main.id, id);
            if let ItemKind::Frame(data) = &mut root.kind {
                data.variable_mode = mode;
            }
            root.style = main.style.clone();
            root.tokens = main.tokens.clone();
            root.paint = main.paint.clone();
            root.typeface = main.typeface.clone();
            root.transform.size = size;
            root.transform.pos = root_corner + size * 0.5;
            root.component = Some(ComponentRole::Instance(Box::new(instance.clone())));
        }
        self.apply_changes(id, &instance, &nested, depth);
    }

    /// Lays an instance's property values, own changes and overrides over its rebuilt content, nested instances'
    /// swaps and variants first (they change what is rebuilt).
    fn apply_changes(&mut self, id: Id, instance: &Instance, nested: &[Id], depth: usize) {
        let tree = Tree::of(self.doc);
        let mut layers: Vec<(Option<String>, Override)> = Vec::new();
        for definition in definitions(self.doc, &tree, instance.main) {
            let value = instance.properties.get(&definition.name).unwrap_or(&definition.default);
            if let Some(edit) = definition.as_override(value) {
                layers.push((Some(definition.target.clone()), edit));
            }
        }
        layers.push((None, Override { props: instance.own.clone(), ..Override::default() }));
        layers.extend(instance.overrides.iter().map(|(path, edit)| (Some(path.clone()), edit.clone())));
        for (path, edit) in &layers {
            let Some(path) = path else { continue };
            let Some(target) = tree.find(self.doc, id, path) else { continue };
            if nested.contains(&target) {
                self.change_nested(&tree, target, edit);
            }
        }
        for inner in nested {
            self.sync_instance(*inner, depth + 1);
        }
        let tree = Tree::of(self.doc);
        for (path, edit) in &layers {
            if edit.props == NodeProps::default() {
                continue;
            }
            let target = match path {
                None => Some(id),
                Some(path) => tree.find(self.doc, id, path),
            };
            if let Some(target) = target {
                // ponytail: an override that no longer fits its node (the main's node changed type) is skipped
                // silently; design_check could list them when someone needs it.
                if self.set_props(target, &edit.props, false).is_err() {
                    continue;
                }
            }
        }
    }

    /// Gives a nested instance the swap, variant and property values an outer override asks for.
    fn change_nested(&mut self, tree: &Tree, nested: Id, edit: &Override) {
        let Some(mut inner) = self.doc.item(nested).and_then(components::instance).cloned() else { return };
        if let Some(NodeRef::Id(main)) = edit.component
            && self.doc.item(main).is_some_and(components::is_main)
        {
            inner.main = main;
        }
        if !edit.variant.is_empty()
            && let Ok(main) = self.variant_of(tree, inner.main, &edit.variant)
        {
            inner.main = main;
        }
        inner.properties.extend(edit.properties.iter().map(|(name, value)| (name.clone(), value.clone())));
        if let Some(item) = self.doc.item_mut(nested) {
            item.component = Some(ComponentRole::Instance(Box::new(inner)));
        }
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

/// The nodes of a main an instance mirrors, in tree order: everything below it, but not below a nested instance
/// (that one is rebuilt from its own main).
fn sources(doc: &Document, tree: &Tree, main: Id) -> Vec<Id> {
    let mut found = Vec::new();
    let mut stack: Vec<Id> = tree.children_of(main).iter().rev().copied().collect();
    while let Some(id) = stack.pop() {
        found.push(id);
        let is_nested_instance = doc.item(id).and_then(components::instance).is_some();
        if !is_nested_instance && found.len() < crate::design_tree::apply::MAX_NEW_NODES {
            stack.extend(tree.children_of(id).iter().rev());
        }
    }
    found
}

/// Whether a node's place comes from its parent's auto layout (so a sync leaves the place to the layout).
fn is_laid_out(doc: &Document, tree: &Tree, item: &Item) -> bool {
    if item.group.is_some() {
        return false;
    }
    let Some(parent) = tree.parent.get(&item.id).and_then(|parent| doc.item(*parent)) else { return false };
    match &parent.kind {
        ItemKind::Frame(data) if data.layout.is_some() => {
            !data.children.get(&item.id).is_some_and(|child| child.is_absolute)
        }
        _ => false,
    }
}

/// A frame's per-child layout settings, keyed by the mirrors' ids instead of the main's.
fn remap_children(kind: &mut ItemKind, mirror_of: &HashMap<Id, Id>, main: Id, instance: Id) {
    let ItemKind::Frame(data) = kind else { return };
    data.children = std::mem::take(&mut data.children)
        .into_iter()
        .map(|(child, layout)| {
            let child = if child == main { instance } else { mirror_of.get(&child).copied().unwrap_or(child) };
            (child, layout)
        })
        .collect();
}

/// Parts outside any instance (a part copied out, an instance deleted around it) become plain nodes, and nested
/// instances whose outer instance is gone stand on their own.
pub(crate) fn clear_stray_parts(doc: &mut Document) {
    let has_parts = doc.items.iter().any(|item| {
        matches!(&item.component, Some(ComponentRole::Part(_)))
            || components::instance(item).is_some_and(|instance| instance.source.is_some())
    });
    if !has_parts {
        return;
    }
    let tree = Tree::of(doc);
    let mut strays: Vec<Id> = Vec::new();
    let mut loose: Vec<Id> = Vec::new();
    for item in &doc.items {
        let parent_outer = tree.parent.get(&item.id).and_then(|parent| tree.outer_instance(doc, *parent));
        match &item.component {
            Some(ComponentRole::Part(_)) if parent_outer.is_none() => strays.push(item.id),
            Some(ComponentRole::Instance(instance)) if instance.source.is_some() && parent_outer.is_none() => {
                loose.push(item.id);
            }
            _ => {}
        }
    }
    for item in doc.items.iter_mut() {
        if strays.contains(&item.id) {
            item.component = None;
        } else if loose.contains(&item.id)
            && let Some(ComponentRole::Instance(instance)) = &mut item.component
        {
            instance.source = None;
        }
    }
}

/// Puts every part that its parent doesn't lay out where its source sits in the main, measured from its parent's
/// corner, and moves what is inside a moved part with it. Run after auto layout, which places the laid-out parts
/// but leaves the content of a frame it moved for the first time where it was.
pub(crate) fn place_parts(doc: &mut Document) {
    if !doc.items.iter().any(|item| components::instance(item).is_some()) {
        return;
    }
    let tree = Tree::of(doc);
    let roots: Vec<Id> = doc
        .items
        .iter()
        .filter(|item| components::instance(item).is_some())
        .filter(|item| tree.parent.get(&item.id).is_none_or(|parent| tree.outer_instance(doc, *parent).is_none()))
        .map(|item| item.id)
        .collect();
    for root in roots {
        let mut deltas: HashMap<Id, crate::math::V2> = HashMap::new();
        for id in tree.descendants(root) {
            let Some(parent) = tree.parent.get(&id).copied() else { continue };
            let inherited = deltas.get(&parent).copied().unwrap_or(crate::math::V2::ZERO);
            let source = match doc.item(id).and_then(components::role) {
                Some(ComponentRole::Part(part)) => Some(part.source),
                Some(ComponentRole::Instance(nested)) => nested.source,
                _ => None,
            };
            let desired = source.and_then(|source| {
                let source_item = doc.item(source)?;
                if is_laid_out(doc, &tree, source_item) {
                    return None;
                }
                let source_parent = doc.item(*tree.parent.get(&source)?)?;
                let parent_item = doc.item(parent)?;
                let offset = corner(source_item) - corner(source_parent);
                Some(corner(parent_item) + offset)
            });
            let Some(item) = doc.item_mut(id) else { continue };
            item.transform.pos = item.transform.pos + inherited;
            let mut total = inherited;
            if let Some(desired) = desired {
                let shift = desired - (item.transform.pos - item.transform.size * 0.5);
                item.transform.pos = item.transform.pos + shift;
                total = total + shift;
            }
            if total != crate::math::V2::ZERO {
                deltas.insert(id, total);
            }
        }
    }
}

fn corner(item: &Item) -> crate::math::V2 {
    item.transform.pos - item.transform.size * 0.5
}

/// Rebuilds every instance of the board from its main (see `crate::components`), after keeping the edits the
/// command made to parts and instances (`before`) as overrides. Run by `command::apply` after every board command,
/// before auto layout.
// ponytail: every instance is rebuilt on every board command (one `Tree` per instance); fine for hundreds of
// nodes, worth a dirty check by main when boards hold thousands of instances.
pub(crate) fn sync(doc: &mut Document, palette: &Palette, before: Option<components::Before>) {
    if !doc.items.iter().any(|item| components::instance(item).is_some()) {
        clear_stray_parts(doc);
        return;
    }
    let mut run = Run { doc, palette, keys: BTreeMap::new(), created: Vec::new(), scope: Vec::new() };
    if let Some(before) = before {
        let edits = before.edits(run.doc);
        let tree = Tree::of(run.doc);
        for (id, edit) in edits {
            if let Some(outer) = tree.outer_instance(run.doc, id) {
                keep_edit(run.doc, &tree, outer, id, &edit);
            }
        }
    }
    let tree = Tree::of(run.doc);
    let roots: Vec<Id> = run
        .doc
        .items
        .iter()
        .filter(|item| components::instance(item).is_some_and(|instance| instance.source.is_none()))
        .filter(|item| tree.parent.get(&item.id).is_none_or(|parent| tree.outer_instance(run.doc, *parent).is_none()))
        .map(|item| item.id)
        .collect();
    for root in roots {
        run.sync_instance(root, 0);
    }
    clear_stray_parts(run.doc);
}

#[cfg(test)]
mod tests;
