//! What the component operations of `design_apply` take: `component_create`, `component_create_multiple`,
//! `component_combine`, `instance_set`, `instance_reset`, `instance_push`, `detach`, `main_restore` and
//! `property_bind`, and what a `component`, `component_set` or `instance` node adds to an `insert`.

use crate::components::{ComponentProperty, Group, Override, PropertyValue};
use crate::design_tree::spec::NodeRef;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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

/// Makes a component of each frame at once (Design: "Create multiple components"). Each keeps its own name and
/// has no variant values; combine them afterwards with `component_combine`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ComponentCreateMultipleOp {
    pub nodes: Vec<NodeRef>,
}

/// Changes what an instance shows (Design: the instance section of the properties panel): another main (swap),
/// another variant of its set (`{"state": "hover"}`), property values, edits to its parts by path.
/// - A swap keeps the property values the new main also defines and the overrides of parts the new main has by
///   name path; a variant switch keeps an override only where the two variants agree (text always).
/// - A property named `"Nested/property"` is a property of the exposed nested instance named `Nested`.
/// - `exposed` is for an instance placed inside a main: it marks the nested instance so its properties show on
///   every instance of that main.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InstanceSetOp {
    pub node: NodeRef,
    #[serde(default)]
    pub component: Option<NodeRef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variant: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, PropertyValue>,
    /// Edits to descendants by path, kept as their overrides: `{"label": {"text": "Save"}}`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<String, Override>,
    /// Marks (or unmarks) a nested instance of a main as exposed. Give only this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposed: Option<bool>,
}

/// Turns an instance into plain frames that look the same and no longer follow the main (Design: Detach instance,
/// Ctrl+Alt+B). Instances nested in it stay instances.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DetachOp {
    pub node: NodeRef,
}

/// Clears what an instance (or a part, or a nested instance, and what is inside it) changed so it looks like its
/// main again (Design: Reset all changes, and the reset of one override in the panel's list). `groups` limits it
/// to those groups (`fill`, `text`, `slot`…; `slot` empties the slot); `properties` to those property values.
/// With neither, every group and every property value is cleared; the instance's size stays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InstanceResetOp {
    pub node: NodeRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub groups: Option<Vec<Group>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub properties: Option<Vec<String>>,
}

/// Writes what an instance changed into its main (Design: Push changes to main), then clears it on the instance.
/// Its size, swaps, property values and slot content are not pushed. `node` is the instance, or one of its parts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InstancePushOp {
    pub node: NodeRef,
}

/// Rebuilds the main of an instance whose main was deleted (Design: "Restore main component"): a new main with the
/// old id and the parts' source ids, from what the instance shows now, so the other instances follow it again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MainRestoreOp {
    /// An instance of the deleted main.
    pub node: NodeRef,
}

/// What a property drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BindField {
    /// A text node's words.
    Text,
    /// A node's visibility.
    Visible,
    /// A nested instance's main.
    Swap,
}

/// Binds a layer inside a main to a component property (Design: the layer's "Component property" section): creates
/// a property from the layer's field, or binds the field to an existing property, or unbinds it. The property's
/// default is the layer's current value. For a slot, use `slot`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PropertyBindOp {
    /// The layer inside the main component.
    pub node: NodeRef,
    pub field: BindField,
    /// The property's name: an existing one to bind to, or the name of the one to create.
    pub property: String,
    /// Take the layer's field off whatever property it drives.
    #[serde(default)]
    pub unbind: bool,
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
    /// `component` or `component_set`: what it is for and how to use it, context for agents (`design_read` gives it
    /// back) and a doc comment in the code export. Change it later with `component_properties`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}
