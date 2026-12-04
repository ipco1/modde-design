//! Components (Design: main components, instances, variants and component properties), after Figma's model and
//! Pencil's way of writing overrides.
//!
//! - A **main component** is a frame whose subtree is the source of its instances (`ComponentRole::Main`). A
//!   **component set** is a frame that holds the variants of one component: mains that differ by their `variant`
//!   values (`{"state": "hover"}`).
//! - An **instance** is a frame that follows a main (`ComponentRole::Instance`). Its children are real items, so the
//!   app, the SVG export, `design_render` and `design_check` draw and read them like any other node. Each one is a
//!   `Part` that mirrors one node of the main (`source`). A nested instance (an instance inside a main) becomes an
//!   instance again inside every instance of that main, following its own main.
//! - **Overrides** are what an instance changes: properties of its descendants by **key path** (`"label"`,
//!   `"pill/label"`: each step is a node's `key`, else its layer name, searched in tree order), and of the instance
//!   itself (`own`). Component **properties** (boolean, text, instance swap) are named overrides the main defines.
//!
//! **Synced on apply.** After every board command, `design_tree::apply` rebuilds every instance from its main:
//! the main's current subtree, then the properties, then the overrides. Mirrors keep their ids. Edits made to a part
//! or an instance by any command (the properties panel, a text edit, an older tool) are noted first by [`Before`]
//! and kept as overrides, so a sync never undoes them. "Reset" drops overrides; "Detach" turns the instance into
//! plain frames.
//!
//! **Slots** (G9). A frame inside a main can be a slot (`Frame::slot`, set by `DesignOp::Slot`): it stays empty in
//! the main, and each instance fills its copy of it (a `Part` with the flag) with its own content. That content is
//! plain nodes inside the part (not mirrors of anything): a sync rebuilds the part from the main, so the slot's own
//! layout and style follow the main, and keeps the nodes inside it. [`slot_of`], [`slots`] and [`slot_content`] are
//! how exporters and the React export ask for them (a slot is `children`).

use crate::design_tree::spec::{BoolValue, ColorValue, NodeProps, NodeRef, NumberValue};
use crate::math::V2;
use crate::model::{Document, Id, Item, ItemKind, Rgba};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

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
    /// Properties of the instance itself that differ from the main (a fill, a radius…).
    #[serde(default, skip_serializing_if = "is_default")]
    pub own: NodeProps,
    /// Overrides of its descendants, by key path.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<String, Override>,
    /// The main's size at the last sync. While the instance has that size it follows the main's; once resized it
    /// keeps its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_size: Option<V2>,
}

/// A node inside an instance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Part {
    /// The node of the instance's main it mirrors.
    pub source: Id,
}

/// What an instance changes in one descendant: any node property, and for a nested instance its main (a swap),
/// variant and property values.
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

fn is_default(props: &NodeProps) -> bool {
    *props == NodeProps::default()
}

impl ComponentProperty {
    /// The override this property's `value` stands for.
    pub fn as_override(&self, value: &PropertyValue) -> Option<Override> {
        let mut result = Override::default();
        match (self.kind, value) {
            (PropertyKind::Boolean, PropertyValue::Bool(is_visible)) => {
                result.props.visible = Some(BoolValue::Bool(*is_visible));
            }
            (PropertyKind::Text, PropertyValue::Text(text)) => result.props.text = Some(text.clone()),
            (PropertyKind::InstanceSwap, PropertyValue::Component(main)) => result.component = Some(NodeRef::Id(*main)),
            _ => return None,
        }
        Some(result)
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
}

/// Lays `from` over `into`: every property `from` sets wins, the others stay.
pub fn merge_override(into: &mut Override, from: &Override) {
    merge_props(&mut into.props, &from.props);
    if from.component.is_some() {
        into.component = from.component.clone();
    }
    into.variant.extend(from.variant.iter().map(|(name, value)| (name.clone(), value.clone())));
    into.properties.extend(from.properties.iter().map(|(name, value)| (name.clone(), value.clone())));
}

/// Lays `from` over `into` field by field (through JSON, so a property added to `NodeProps` merges too).
pub fn merge_props(into: &mut NodeProps, from: &NodeProps) {
    let serde_json::Value::Object(mut base) = serde_json::to_value(&*into).expect("props are always serializable")
    else {
        return;
    };
    if let serde_json::Value::Object(top) = serde_json::to_value(from).expect("props are always serializable") {
        base.extend(top);
    }
    if let Ok(merged) = serde_json::from_value(serde_json::Value::Object(base)) {
        *into = merged;
    }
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

// ------------------------------------------------------------------ edits kept as overrides

/// The properties of a part or an instance that the user or an agent can override, as they were authored (a
/// variable's name where one is bound, so a mode switch is not an edit).
#[derive(Clone, Debug, PartialEq)]
struct Authored {
    text: Option<String>,
    fill: ColorValue,
    stroke: ColorValue,
    color: ColorValue,
    is_visible: bool,
    font_size: Option<NumberValue>,
    font_family: Option<String>,
    font_weight: Option<u16>,
    icon: Option<String>,
    radius: Option<NumberValue>,
    /// The four corner radii when they differ (or an image's).
    corners: Option<crate::corners::CornerRadii>,
    /// The stroke width of each side; `None` while the width follows a variable.
    stroke_widths: Option<crate::paint::SideWidths>,
    asset: Option<String>,
}

fn authored_color(binding: Option<&String>, color: Rgba) -> ColorValue {
    match binding {
        Some(name) => ColorValue::Text(format!("${name}")),
        None => ColorValue::Text(crate::design_tree::hex(color)),
    }
}

fn authored_number(binding: Option<&String>, value: f32) -> NumberValue {
    match binding {
        Some(name) => NumberValue::Variable(format!("${name}")),
        None => NumberValue::Number(value),
    }
}

fn authored(item: &Item) -> Authored {
    let tokens = item.tokens.clone().unwrap_or_default();
    let (text, font_size) = match &item.kind {
        ItemKind::Text { text, font_size } => {
            (Some(crate::richtext::plain_text(text)), Some(authored_number(tokens.font_size.as_ref(), *font_size)))
        }
        _ => (None, None),
    };
    let radius = match &item.kind {
        ItemKind::Rect { radius } => Some(authored_number(tokens.radius.as_ref(), *radius)),
        ItemKind::Frame(data) => Some(authored_number(tokens.radius.as_ref(), data.radius)),
        _ => None,
    };
    let typeface = item.typeface.as_ref();
    Authored {
        text,
        fill: authored_color(tokens.fill.as_ref(), item.style.fill),
        stroke: authored_color(tokens.stroke.as_ref(), item.style.stroke),
        color: match item.kind {
            ItemKind::Text { .. } | ItemKind::Icon(_) => authored_color(tokens.color.as_ref(), item.style.text_color),
            _ => ColorValue::Text(String::new()),
        },
        is_visible: !item.is_hidden,
        font_size,
        font_family: typeface.and_then(|typeface| typeface.family.clone()),
        font_weight: typeface.map(|typeface| typeface.weight),
        icon: match &item.kind {
            ItemKind::Icon(icon) => Some(icon.name.clone()),
            _ => None,
        },
        radius,
        corners: item.corners,
        stroke_widths: if tokens.stroke_width.is_some() {
            None
        } else {
            let sides = item.paint.as_ref().and_then(|paint| paint.stroke.sides);
            Some(sides.unwrap_or(crate::paint::SideWidths::uniform(item.style.stroke_width)))
        },
        asset: match &item.kind {
            ItemKind::Media { asset, .. } => Some(asset.clone()),
            _ => None,
        },
    }
}

/// The parts and instances of a board as they were before a command, so the edits the command made to them can be
/// kept as overrides (see the module doc).
pub struct Before {
    authored: HashMap<Id, Authored>,
}

impl Before {
    /// `None` on a board without instances, which is most of them.
    pub fn note(doc: &Document) -> Option<Before> {
        let authored: HashMap<Id, Authored> = doc
            .items
            .iter()
            .filter(|item| matches!(item.component, Some(ComponentRole::Instance(_) | ComponentRole::Part(_))))
            .map(|item| (item.id, authored(item)))
            .collect();
        if authored.is_empty() { None } else { Some(Before { authored }) }
    }

    /// The parts and instances the command changed, each with what it changed as an override.
    pub fn edits(&self, doc: &Document) -> Vec<(Id, Override)> {
        let mut edits = Vec::new();
        for item in &doc.items {
            let Some(before) = self.authored.get(&item.id) else { continue };
            let now = authored(item);
            if now == *before {
                continue;
            }
            edits.push((item.id, edit_between(before, &now)));
        }
        edits
    }
}

/// The override that turns `before` into `now`.
fn edit_between(before: &Authored, now: &Authored) -> Override {
    let mut edit = Override::default();
    let props = &mut edit.props;
    if now.text != before.text {
        props.text = now.text.clone();
    }
    if now.fill != before.fill {
        props.fill = Some(now.fill.clone());
    }
    if now.stroke != before.stroke {
        props.stroke = Some(now.stroke.clone());
    }
    if now.color != before.color {
        props.color = Some(now.color.clone());
    }
    if now.is_visible != before.is_visible {
        props.visible = Some(BoolValue::Bool(now.is_visible));
    }
    if now.font_size != before.font_size {
        props.font_size = now.font_size.clone();
    }
    if now.font_family != before.font_family {
        props.font_family = now.font_family.clone();
    }
    if now.font_weight != before.font_weight {
        props.font_weight = now.font_weight;
    }
    if now.icon != before.icon {
        props.icon = now.icon.clone();
    }
    if now.radius != before.radius {
        props.radius = now.radius.clone();
    }
    if now.corners != before.corners {
        match now.corners {
            Some(corners) => {
                props.radius = None;
                props.corner_radii = Some(crate::corners::CornerRadiiUpdate {
                    top_left: Some(corners.top_left),
                    top_right: Some(corners.top_right),
                    bottom_right: Some(corners.bottom_right),
                    bottom_left: Some(corners.bottom_left),
                });
            }
            None => props.radius = now.radius.clone().or(Some(NumberValue::Number(0.0))),
        }
    }
    if now.stroke_widths != before.stroke_widths
        && let Some(widths) = now.stroke_widths
    {
        props.stroke_widths = Some(crate::paint::SideWidthsUpdate {
            top: Some(widths.top),
            right: Some(widths.right),
            bottom: Some(widths.bottom),
            left: Some(widths.left),
        });
    }
    if now.asset != before.asset {
        props.asset = now.asset.clone();
    }
    edit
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
    /// An instance's override paths.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<String>,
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
        overrides: Vec::new(),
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
            for variant in doc.items.iter().filter(|other| other.frame == Some(item.id) && other.group.is_none()) {
                let Some(ComponentRole::Main(main)) = &variant.component else { continue };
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
            if let Some(ComponentRole::Main(main)) = doc.item(instance.main).and_then(role) {
                summary.variant = main.variant.clone();
                summary.description = main.description.clone();
            }
            summary.properties = instance.properties.clone();
            summary.overrides = instance.overrides.keys().cloned().collect();
        }
        ComponentRole::Part(part) => {
            summary.role = "part".into();
            summary.source = Some(part.source);
        }
    }
    Some(summary)
}
