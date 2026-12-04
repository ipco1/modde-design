//! What the component operations of `design_apply` take: the `component_create`, `component_combine`,
//! `instance_set`, `detach` and `reset_overrides` operations, and what a `component`, `component_set` or `instance`
//! node adds to an `insert`.

use crate::components::{ComponentProperty, Override, PropertyValue};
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
    /// `component` or `component_set`: what it is for and how to use it, context for agents (`design_read` gives it
    /// back) and a doc comment in the code export. Change it later with `component_properties`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}
