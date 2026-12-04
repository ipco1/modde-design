//! Components (Design: main components, instances, variants, component properties and slots).
//!
//! - A **main component** is a frame whose subtree is the source of its instances (`ComponentRole::Main`). A
//!   **component set** is a frame that holds the variants of one component: mains that differ by their `variant`
//!   values (`{"state": "hover"}`).
//! - An **instance** is a frame that follows a main (`ComponentRole::Instance`). Its children are real items, so the
//!   app, the SVG export, `design_render` and `design_check` draw and read them like any other node. Each one is a
//!   [`Part`] that mirrors one node of the main (`source`). A nested instance (an instance inside a main) becomes an
//!   instance again inside every instance of that main, following its own main.
//! - **Overrides** live on the part itself. A part keeps its own values in its own fields; its `overridden` set
//!   names the [`Group`]s it changed, and every other group follows `source`. An edit by any command is compared
//!   with the part's state before the command (`watch.rs`): a group that changed and now differs from its source is
//!   overridden, one that is back at the source's value is not. Component **properties** (boolean, text, instance
//!   swap) are named values the main defines; they drive the `visible`, `text` and `swap` groups of their target.
//!
//! **Synced after the command.** Only the instances of mains whose subtree the command changed are touched
//! (`design_tree/apply/components/sync.rs`). A part is matched to its source by id, else (after a swap or a variant
//! switch) by the main's name path; matched parts keep their ids, selection and Motion tracks. "Reset" clears
//! groups, "Detach" turns the instance into plain frames.
//!
//! **Slots.** A frame inside a main can be a slot (`Frame::slot`, set by `DesignOp::Slot`): it stays empty in the
//! main, and each instance fills its copy of it (a `Part` with the flag) with its own content. That content is
//! plain nodes inside the part (not mirrors of anything) and the part's `slot` group is set while it has any.
//! [`slot_of`], [`slots`] and [`slot_content`] are how exporters ask for them (a slot is `children`).

use crate::design_tree::spec::{NodeProps, NodeRef};
use crate::math::V2;
use crate::model::{Document, Id, Item, ItemKind};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub(crate) mod groups;
pub(crate) mod legacy;
pub(crate) mod watch;

pub use groups::{ALL_GROUPS, Group, NEVER_OVERRIDDEN, group_fields};

/// Deepest nesting of instances inside instances a sync follows; deeper ones stay as they were.
pub const MAX_NESTING: usize = 8;
/// Most properties a component defines, and most overrides an instance keeps.
pub const MAX_PROPERTIES: usize = 64;
pub const MAX_OVERRIDES: usize = 500;
/// Longest key path of an override (characters).
pub const MAX_PATH_CHARS: usize = 256;
/// Longest description of a main or set (characters).
pub const MAX_DESCRIPTION_CHARS: usize = 2_000;

/// An item's part in a component.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum ComponentRole {
    /// A main component: its subtree is what every instance shows.
    Main(MainComponent),
    /// A component set: a frame whose child mains are the variants of one component.
    Set(ComponentSet),
    /// An instance of a main, with its overrides (boxed: it is the big one).
    Instance(Box<Instance>),
    /// A node inside an instance, mirroring one node of the main.
    Part(Part),
}

/// A main component's variant values (inside a set) and the properties it defines.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MainComponent {
    /// The variant this main is in its set: `{"type": "primary", "state": "hover"}`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variant: BTreeMap<String, String>,
    /// Properties instances can set. Inside a set, the set's are used when the main has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<ComponentProperty>,
    /// Set on a copy of a main that lives on another page (see [`Linked`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked: Option<Linked>,
    /// For each slot of this main (by its node), the components a slot picker shows first.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", deserialize_with = "crate::int_keys::btree")]
    pub slot_preferred: BTreeMap<Id, Vec<Id>>,
    /// What the component is for and how to use it: context for agents (`design_read` gives it) and a doc comment in
    /// the code export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A component set: the properties its variants share.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ComponentSet {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<ComponentProperty>,
    /// Set on a copy of a set that lives on another page (see [`Linked`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked: Option<Linked>,
    /// What the whole component is for, as [`MainComponent::description`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A main or set that mirrors one of another page of the same Design space (insert a component from another page).
/// The copy is hidden and read-only: it is rebuilt from its source after every command on the source's page, and the
/// instances on this page follow the copy like any main. Its source's nested instances are copied the same way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Linked {
    /// The page the component lives on.
    pub page: BoardId,
    /// The main or set it mirrors, on that page.
    pub source: Id,
    /// Which node here mirrors which node on the page (node there → node here), so a rebuild keeps ids and the
    /// instances' parts keep their selection.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", deserialize_with = "crate::int_keys::btree")]
    pub ids: BTreeMap<Id, Id>,
}

/// What an instance follows and what it changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Instance {
    /// The main component it shows.
    pub main: Id,
    /// For an instance nested in another instance: the node of the outer main it mirrors. `None` for an
    /// instance placed on its own (on the board, in a frame, or in a main).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Id>,
    /// Values of the main's properties, by property name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, PropertyValue>,
    /// The groups this instance changed on itself (its fill, its radius…). For a nested instance, also `swap`,
    /// `variant` and `props` when they differ from what the outer main's nested instance has. The root of an
    /// instance never overrides its place, size, name, visibility or lock.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub overridden: BTreeSet<Group>,
    /// For an instance placed in a main: its properties show on every instance of that main, under its name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exposed: bool,
    /// The main's size at the last sync. While the instance has that size it follows the main's; once resized it
    /// keeps its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_size: Option<V2>,
    /// Read from files written before overrides lived on the parts; `migrate.rs` turns it into `overridden` once.
    #[serde(default, rename = "own", skip_serializing)]
    #[schemars(skip)]
    pub(crate) legacy_own: NodeProps,
    /// As `legacy_own`: the path map of those files.
    #[serde(default, rename = "overrides", skip_serializing)]
    #[schemars(skip)]
    pub(crate) legacy_overrides: BTreeMap<String, Override>,
    /// Set by a sync, read and cleared by `place_parts` once auto layout ran. Never saved.
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) needs_placing: bool,
}

/// A node inside an instance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Part {
    /// The node of the instance's main it mirrors.
    pub source: Id,
    /// The override groups this part sets itself; every other group follows `source`.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub overridden: BTreeSet<Group>,
}

/// An edit an operation asks for on one descendant of an instance (`overrides` of `insert`, `instance_set` and
/// `copy`, found by name path): any node property, and for a nested instance its main (a swap), variant and
/// property values. It is applied to the part; the part then records which groups differ from its main.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Override {
    #[serde(flatten)]
    pub props: NodeProps,
    /// A nested instance shows this main instead (instance swap): an id, or `"@key"` of a node made in the call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<NodeRef>,
    /// A nested instance picks this variant of its set: `{"tone": "red"}`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variant: BTreeMap<String, String>,
    /// A nested instance's property values.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, PropertyValue>,
}

/// A property a main component defines (Figma's component properties).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ComponentProperty {
    /// `label`, `has_icon`, `icon`.
    pub name: String,
    pub kind: PropertyKind,
    /// Key path of the node it drives, in the main: a text (`text`), any node (`boolean`: shown or hidden) or a
    /// nested instance (`instance_swap`: which main it shows).
    pub target: String,
    /// The value instances have until they set one: `true`, `"Button"`, or a main's id.
    pub default: PropertyValue,
    /// Instance swap: the mains the swap picker shows first, in this order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preferred: Vec<Id>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PropertyKind {
    /// Shows or hides the target.
    Boolean,
    /// The target text's words.
    Text,
    /// The main component the target nested instance shows.
    InstanceSwap,
}

/// A component property's value: a yes/no, a text, or a main component's id (instance swap).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum PropertyValue {
    Bool(bool),
    Component(Id),
    Text(String),
}

impl ComponentProperty {
    /// A property without preferred values.
    pub fn new(name: String, kind: PropertyKind, target: String, default: PropertyValue) -> ComponentProperty {
        ComponentProperty { name, kind, target, default, preferred: Vec::new() }
    }

    /// Whether `value` fits this property's kind.
    pub fn accepts(&self, value: &PropertyValue) -> bool {
        matches!(
            (self.kind, value),
            (PropertyKind::Boolean, PropertyValue::Bool(_))
                | (PropertyKind::Text, PropertyValue::Text(_))
                | (PropertyKind::InstanceSwap, PropertyValue::Component(_))
        )
    }

    /// The group of the target node this property drives.
    pub fn group(&self) -> Group {
        match self.kind {
            PropertyKind::Boolean => Group::Visible,
            PropertyKind::Text => Group::Text,
            PropertyKind::InstanceSwap => Group::Swap,
        }
    }
}

/// The properties of a main: its own, else its set's.
pub fn definitions(doc: &Document, main: Id) -> Vec<ComponentProperty> {
    let Some(item) = doc.item(main) else { return Vec::new() };
    if let Some(ComponentRole::Main(data)) = &item.component
        && !data.properties.is_empty()
    {
        return data.properties.clone();
    }
    match item.frame.and_then(|set| doc.item(set)).and_then(role) {
        Some(ComponentRole::Set(set)) => set.properties.clone(),
        _ => Vec::new(),
    }
}

/// Whether an instance (or anything inside it) differs from its main: the reset button's enabled state.
pub fn has_changes(doc: &Document, instance_id: Id) -> bool {
    let Some(root) = doc.item(instance_id).and_then(self::instance) else { return false };
    if !root.overridden.is_empty() || !root.properties.is_empty() {
        return true;
    }
    // The parts that changed are few: climb from each to see whether it is inside this instance.
    doc.items
        .iter()
        .filter(|item| !watch::overridden_of(item).is_empty() && item.id != instance_id)
        .any(|item| {
            let mut current = crate::design_tree::tree_parent(item);
            for _ in 0..crate::kinds::frame::MAX_DEPTH {
                let Some(id) = current else { return false };
                if id == instance_id {
                    return true;
                }
                current = doc.item(id).and_then(crate::design_tree::tree_parent);
            }
            false
        })
}

/// Every instance of `main`, wherever it is (Select all instances): placed on a page, inside a frame or another
/// main, or nested in an instance. For a variant's set, the instances of any of its variants.
pub fn instances_of(doc: &Document, main: Id) -> Vec<Id> {
    let mains: Vec<Id> = match doc.item(main).map(|item| &item.component) {
        Some(Some(ComponentRole::Set(_))) => {
            doc.items.iter().filter(|item| item.frame == Some(main) && is_main(item)).map(|item| item.id).collect()
        }
        _ => vec![main],
    };
    doc.items
        .iter()
        .filter(|item| self::instance(item).is_some_and(|inner| mains.contains(&inner.main)))
        .map(|item| item.id)
        .collect()
}

/// The role of an item, if it has one.
pub fn role(item: &Item) -> Option<&ComponentRole> {
    item.component.as_ref()
}

pub fn is_main(item: &Item) -> bool {
    matches!(item.component, Some(ComponentRole::Main(_)))
}

/// Where a main or set copied from another page comes from.
pub fn linked(item: &Item) -> Option<&Linked> {
    match item.component.as_ref()? {
        ComponentRole::Main(main) => main.linked.as_ref(),
        ComponentRole::Set(set) => set.linked.as_ref(),
        ComponentRole::Instance(_) | ComponentRole::Part(_) => None,
    }
}

pub fn instance(item: &Item) -> Option<&Instance> {
    match &item.component {
        Some(ComponentRole::Instance(instance)) => Some(instance),
        _ => None,
    }
}

/// The name an override path uses for a node: its key, else its layer name.
pub fn key_of(item: &Item) -> &str {
    item.key.as_deref().unwrap_or(&item.name)
}

/// Whether the item is a frame marked as a slot: in a main, the frame instances fill; in an instance, its copy.
pub fn is_slot(item: &Item) -> bool {
    matches!(&item.kind, ItemKind::Frame(frame) if frame.slot)
}

/// An instance's copy of a main's slot: where that instance's own content goes.
pub fn is_slot_part(item: &Item) -> bool {
    is_slot(item) && matches!(item.component, Some(ComponentRole::Part(_)))
}

/// Takes a part out of its instance (a detach, a copy taken out): a plain node, and a slot's copy is a plain frame.
pub(crate) fn make_plain(item: &mut Item) {
    item.component = None;
    if let ItemKind::Frame(frame) = &mut item.kind {
        frame.slot = false;
    }
}

/// The slot `node` is, or sits inside (the closest one): the frame of a main, or of an instance, that holds the
/// content. `None` for a node outside every slot. A code export reads it to know which nodes are a component's
/// `children` and which belong to its own markup.
pub fn slot_of(doc: &Document, tree: &Tree, node: Id) -> Option<Id> {
    let mut current = Some(node);
    for _ in 0..=crate::kinds::frame::MAX_DEPTH {
        let id = current?;
        if doc.item(id).is_some_and(is_slot) {
            return Some(id);
        }
        current = tree.parent.get(&id).copied();
    }
    None
}

/// The slots of a main, or of an instance (its copies of them), in tree order. Slots of nested instances stay with
/// those instances.
pub fn slots(doc: &Document, tree: &Tree, root: Id) -> Vec<Id> {
    let mut found = Vec::new();
    let mut stack: Vec<Id> = tree.children_of(root).iter().rev().copied().collect();
    while let Some(id) = stack.pop() {
        let Some(item) = doc.item(id) else { continue };
        if is_slot(item) {
            found.push(id);
            continue;
        }
        if instance(item).is_none() {
            stack.extend(tree.children_of(id).iter().rev());
        }
    }
    found
}

/// What an instance holds in its copy of a slot: the nodes right inside it, in order (empty in a main).
pub fn slot_content(tree: &Tree, slot: Id) -> &[Id] {
    tree.children_of(slot)
}

// ------------------------------------------------------------------ the tree

/// Design nodes by parent, in stacking order (tree order once `frame::settle` ran), built once per sync.
pub struct Tree {
    pub children: HashMap<Option<Id>, Vec<Id>>,
    pub parent: HashMap<Id, Id>,
}

impl Tree {
    pub fn of(doc: &Document) -> Tree {
        let mut children: HashMap<Option<Id>, Vec<Id>> = HashMap::new();
        let mut parent = HashMap::new();
        for item in doc.items.iter().filter(|item| item.parent.is_none()) {
            let holder = crate::design_tree::tree_parent(item);
            children.entry(holder).or_default().push(item.id);
            if let Some(holder) = holder {
                parent.insert(item.id, holder);
            }
        }
        Tree { children, parent }
    }

    pub fn children_of(&self, id: Id) -> &[Id] {
        self.children.get(&Some(id)).map_or(&[], Vec::as_slice)
    }

    /// Every node below `root` (not itself), depth first in tree order.
    pub fn descendants(&self, root: Id) -> Vec<Id> {
        let mut found = Vec::new();
        let mut stack: Vec<(Id, usize)> = self.children_of(root).iter().rev().map(|child| (*child, 1)).collect();
        while let Some((id, depth)) = stack.pop() {
            found.push(id);
            if depth < crate::kinds::frame::MAX_DEPTH {
                stack.extend(self.children_of(id).iter().rev().map(|child| (*child, depth + 1)));
            }
        }
        found
    }

    /// The node at `path` under `root`: each `/` step is the first node in tree order below the previous one whose
    /// key (or layer name) matches.
    pub fn find(&self, doc: &Document, root: Id, path: &str) -> Option<Id> {
        let mut current = root;
        for step in path.split('/').map(str::trim).filter(|step| !step.is_empty()) {
            let matches = |id: &Id| doc.item(*id).is_some_and(|item| key_of(item) == step);
            current = self.descendants(current).into_iter().find(matches)?;
        }
        (current != root).then_some(current)
    }

    /// The shortest path from `root` that finds `node`: its own key when that is enough, else every step down.
    pub fn path(&self, doc: &Document, root: Id, node: Id) -> Option<String> {
        let item = doc.item(node)?;
        if self.find(doc, root, key_of(item)) == Some(node) {
            return Some(key_of(item).to_owned());
        }
        let mut steps = vec![key_of(item).to_owned()];
        let mut current = node;
        while let Some(parent) = self.parent.get(&current).copied() {
            if parent == root {
                steps.reverse();
                return Some(steps.join("/"));
            }
            steps.push(key_of(doc.item(parent)?).to_owned());
            current = parent;
        }
        None
    }

    /// The closest instance around `node` (not `node` itself).
    pub fn nearest_instance(&self, doc: &Document, node: Id) -> Option<Id> {
        let mut current = self.parent.get(&node).copied();
        for _ in 0..crate::kinds::frame::MAX_DEPTH {
            let id = current?;
            if doc.item(id).and_then(instance).is_some() {
                return Some(id);
            }
            current = self.parent.get(&id).copied();
        }
        None
    }

    /// The outermost instance `node` is in (or is), climbing through parts and nested instances. An instance put in
    /// another's slot is its own outermost one: the slot's content belongs to the instance, not to what holds it.
    pub fn outer_instance(&self, doc: &Document, node: Id) -> Option<Id> {
        let mut outer = None;
        let mut current = Some(node);
        for _ in 0..=crate::kinds::frame::MAX_DEPTH {
            let Some(id) = current else { break };
            let item = doc.item(id);
            match item.and_then(role) {
                Some(ComponentRole::Instance(_)) => outer = Some(id),
                Some(ComponentRole::Part(_)) => {
                    if id != node && item.is_some_and(is_slot_part) {
                        break;
                    }
                }
                _ => break,
            }
            current = self.parent.get(&id).copied();
        }
        outer
    }
}

/// Where each item sits in `Document::items`, so a sync reads many items without a scan each. Valid until the
/// document's items are added, removed or reordered.
pub struct ItemIndex {
    position: HashMap<Id, usize>,
}

impl ItemIndex {
    pub fn of(doc: &Document) -> ItemIndex {
        ItemIndex { position: doc.items.iter().enumerate().map(|(index, item)| (item.id, index)).collect() }
    }

    pub fn position(&self, id: Id) -> Option<usize> {
        self.position.get(&id).copied()
    }

    pub fn get<'a>(&self, doc: &'a Document, id: Id) -> Option<&'a Item> {
        doc.items.get(self.position(id)?)
    }
}

/// A node's layer names from a main's first level down, each with its place among the siblings that share the
/// name. It finds the same node in another variant or main, whatever ids they have; the main's own names, never an
/// instance's, are what it holds.
pub type NamePath = Vec<(String, usize)>;

impl Tree {
    /// The main or set `node` is inside (or is), climbing through frames and groups. `None` outside one.
    pub fn enclosing_main(&self, index: &ItemIndex, doc: &Document, node: Id) -> Option<Id> {
        let mut current = Some(node);
        for _ in 0..=crate::kinds::frame::MAX_DEPTH {
            let id = current?;
            if index.get(doc, id).is_some_and(is_main) {
                return Some(id);
            }
            current = self.parent.get(&id).copied();
        }
        None
    }

    /// `node`'s [`NamePath`] below `root`. `None` when `node` is not below `root`.
    pub fn name_path(&self, index: &ItemIndex, doc: &Document, root: Id, node: Id) -> Option<NamePath> {
        let mut path = Vec::new();
        let mut current = node;
        while current != root {
            let parent = *self.parent.get(&current)?;
            let name = &index.get(doc, current)?.name;
            let order = self
                .children_of(parent)
                .iter()
                .take_while(|sibling| **sibling != current)
                .filter(|sibling| index.get(doc, **sibling).is_some_and(|item| item.name == *name))
                .count();
            path.push((name.clone(), order));
            current = parent;
        }
        path.reverse();
        Some(path)
    }
}

// ------------------------------------------------------------------ reading

/// A node's component facts as `design_read` gives them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodeComponent {
    /// `main`, `set`, `instance` or `part`.
    pub role: String,
    /// An instance's main component (Go to main component).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main: Option<Id>,
    /// A part's node in the main.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Id>,
    /// A main's variant values; an instance's main's.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variant: BTreeMap<String, String>,
    /// A set's variant properties and their values.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variants: BTreeMap<String, Vec<String>>,
    /// A main's or set's property definitions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub definitions: Vec<ComponentProperty>,
    /// An instance's property values (set ones only).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, PropertyValue>,
    /// The groups a part or an instance changed on itself (`fill`, `text`…); every other group follows the main.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overridden: Vec<Group>,
    /// An instance whose main was deleted: it keeps its content and offers to restore the main.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_main_missing: bool,
    /// A set whose variants repeat a combination of values (a warning; the set still works).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_duplicate_variants: bool,
    /// A hidden copy of a component from another page: the page and the main or set it mirrors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked: Option<NodeLink>,
    /// A main's or set's description (G10.3); an instance gives its main's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Where a main or set copied from another page comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NodeLink {
    pub page: BoardId,
    pub source: Id,
}

/// The node type of a main, set or instance; `None` for other items (their kind says).
pub fn node_type_of(item: &Item) -> Option<crate::design_tree::NodeType> {
    use crate::design_tree::NodeType;
    match item.component.as_ref()? {
        ComponentRole::Main(_) => Some(NodeType::Component),
        ComponentRole::Set(_) => Some(NodeType::ComponentSet),
        ComponentRole::Instance(_) => Some(NodeType::Instance),
        ComponentRole::Part(_) => None,
    }
}

/// What `design_read` says about an item's component role.
pub fn summary(doc: &Document, item: &Item) -> Option<NodeComponent> {
    let mut summary = NodeComponent {
        role: String::new(),
        main: None,
        source: None,
        variant: BTreeMap::new(),
        variants: BTreeMap::new(),
        definitions: Vec::new(),
        properties: BTreeMap::new(),
        overridden: Vec::new(),
        is_main_missing: false,
        has_duplicate_variants: false,
        linked: linked(item).map(|link| NodeLink { page: link.page, source: link.source }),
        description: None,
    };
    match item.component.as_ref()? {
        ComponentRole::Main(main) => {
            summary.role = "main".into();
            summary.variant = main.variant.clone();
            summary.definitions = main.properties.clone();
            summary.description = main.description.clone();
        }
        ComponentRole::Set(set) => {
            summary.role = "set".into();
            summary.definitions = set.properties.clone();
            summary.description = set.description.clone();
            let mut seen: Vec<&BTreeMap<String, String>> = Vec::new();
            for variant in doc.items.iter().filter(|other| other.frame == Some(item.id) && other.group.is_none()) {
                let Some(ComponentRole::Main(main)) = &variant.component else { continue };
                if seen.contains(&&main.variant) {
                    summary.has_duplicate_variants = true;
                }
                seen.push(&main.variant);
                for (name, value) in &main.variant {
                    let values = summary.variants.entry(name.clone()).or_default();
                    if !values.contains(value) {
                        values.push(value.clone());
                    }
                }
            }
        }
        ComponentRole::Instance(instance) => {
            summary.role = "instance".into();
            summary.main = Some(instance.main);
            summary.is_main_missing = instance.source.is_none() && doc.item(instance.main).is_none();
            if let Some(ComponentRole::Main(main)) = doc.item(instance.main).and_then(role) {
                summary.variant = main.variant.clone();
                summary.description = main.description.clone();
            }
            summary.properties = instance.properties.clone();
            summary.overridden = instance.overridden.iter().copied().collect();
        }
        ComponentRole::Part(part) => {
            summary.role = "part".into();
            summary.source = Some(part.source);
            summary.overridden = part.overridden.iter().copied().collect();
        }
    }
    Some(summary)
}
