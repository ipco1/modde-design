//! Component properties after the component exists: add, rename, change the default of and delete the boolean,
//! text and instance-swap properties of a main or set (Design: the Properties section of a main component's panel).
//! The model is `crate::components`; instances' values follow a rename and are dropped with a delete.

use super::super::{Result, Run};
use super::{check_definitions, own_definitions};
use crate::components::{self, ComponentProperty, ComponentRole, PropertyValue, Tree};
use crate::design_tree::spec::NodeRef;
use crate::model::Id;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Changes the properties instances can set on a main component or a component set (Design: the Properties section
/// of the main's panel). On a variant of a set the set's properties change, which every variant shares, unless that
/// variant has its own. Applied in order: `delete`, `update`, `add`. Instances keep their values under a renamed
/// property and lose them with a deleted one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ComponentPropertiesOp {
    /// The main component or component set.
    pub node: NodeRef,
    /// New properties: `{"name": "label", "kind": "text", "target": "label", "default": "Button"}`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add: Vec<ComponentProperty>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub update: Vec<PropertyUpdate>,
    /// Names of the properties to delete.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub delete: Vec<String>,
    /// The component's description (G10.3): what it is for and how to use it, as context for agents. Set on the
    /// node itself (a variant has its own; a set describes the whole component). `""` removes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A change to one property definition; what is left out stays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PropertyUpdate {
    /// The property to change.
    pub name: String,
    /// Its new name.
    #[serde(default)]
    pub rename: Option<String>,
    /// The value instances have until they set one.
    #[serde(default)]
    pub default: Option<PropertyValue>,
    /// Key path of the node it drives, in the main.
    #[serde(default)]
    pub target: Option<String>,
    /// Instance swap: the mains the picker shows first, in this order (`[]` clears them).
    #[serde(default)]
    pub preferred: Option<Vec<NodeRef>>,
}

impl Run<'_> {
    pub(in super::super) fn component_properties(&mut self, op: &ComponentPropertiesOp) -> Result<()> {
        let id = self.resolve(&op.node)?;
        let tree = Tree::of(self.doc);
        let (holder, mains) = self.property_home(&tree, id)?;
        let mut definitions = self.doc.item(holder).map(own_definitions).unwrap_or_default();
        let mut renames: Vec<(String, String)> = Vec::new();
        let mut dropped: Vec<String> = Vec::new();
        let mut changed_defaults: Vec<String> = Vec::new();
        for name in &op.delete {
            let Some(index) = definitions.iter().position(|definition| definition.name == *name) else {
                return Err(no_property(name, &definitions));
            };
            definitions.remove(index);
            dropped.push(name.clone());
        }
        for update in &op.update {
            let Some(index) = definitions.iter().position(|definition| definition.name == update.name) else {
                return Err(no_property(&update.name, &definitions));
            };
            let default = match &update.default {
                Some(value) => Some(self.swap_value(value)?),
                None => None,
            };
            let preferred = match &update.preferred {
                Some(refs) => Some(refs.iter().map(|node| self.main_of(&tree, node)).collect::<Result<Vec<Id>>>()?),
                None => None,
            };
            let definition = &mut definitions[index];
            if let Some(preferred) = preferred {
                definition.preferred = preferred;
            }
            if let Some(new_name) = &update.rename {
                let new_name = new_name.trim().to_owned();
                renames.push((definition.name.clone(), new_name.clone()));
                definition.name = new_name;
            }
            if let Some(default) = default {
                if !definition.accepts(&default) {
                    return Err(format!("property `{}`: the default doesn't fit its kind", definition.name));
                }
                definition.default = default;
                changed_defaults.push(definition.name.clone());
            }
            if let Some(target) = &update.target {
                definition.target = target.trim().to_owned();
            }
        }
        definitions.extend(self.swap_ids(&op.add)?);
        check_definitions(self.doc, &tree, &mains, &definitions)?;
        if let Some(text) = &op.description {
            self.store_description(id, text)?;
        }
        let added: Vec<String> = op.add.iter().map(|definition| definition.name.clone()).collect();
        let to_write: Vec<ComponentProperty> = definitions
            .iter()
            .filter(|definition| changed_defaults.contains(&definition.name) || added.contains(&definition.name))
            .cloned()
            .collect();
        self.store_definitions(holder, definitions);
        self.move_values(&mains, &renames, &dropped);
        for definition in to_write {
            self.write_default_to_nodes(&tree, &mains, &definition);
        }
        Ok(())
    }

    /// A property's default is what its target node shows in the main (`C5.7`): setting the default sets the node.
    pub(in super::super) fn write_default_to_nodes(&mut self, tree: &Tree, mains: &[Id], definition: &ComponentProperty) {
        for main in mains {
            let Some(node) = tree.find(self.doc, *main, &definition.target) else { continue };
            let Some(item) = self.doc.item_mut(node) else { continue };
            match (&definition.default, &mut item.kind) {
                (PropertyValue::Bool(is_visible), _) => item.is_hidden = !*is_visible,
                (PropertyValue::Text(words), crate::model::ItemKind::Text { text, .. }) => {
                    *text = crate::richtext::escape_plain(words);
                }
                (PropertyValue::Component(main), _) => {
                    if let Some(ComponentRole::Instance(nested)) = &mut item.component {
                        nested.main = *main;
                    }
                }
                _ => {}
            }
        }
    }

    /// Sets (or, when blank, removes) the description of a main or set.
    pub(in super::super) fn store_description(&mut self, id: Id, text: &str) -> Result<()> {
        let text = text.trim();
        if text.chars().count() > components::MAX_DESCRIPTION_CHARS {
            return Err(format!("a description has at most {} characters", components::MAX_DESCRIPTION_CHARS));
        }
        let description = (!text.is_empty()).then(|| text.to_owned());
        let Some(item) = self.doc.item_mut(id) else { return Ok(()) };
        match &mut item.component {
            Some(ComponentRole::Main(main)) => main.description = description,
            Some(ComponentRole::Set(set)) => set.description = description,
            _ => {}
        }
        Ok(())
    }

    /// Where a main's or set's properties are stored, and the mains they apply to: a set's, for the set and its
    /// variants; a main's own, for a main outside a set or with properties of its own.
    pub(in super::super) fn property_home(&self, tree: &Tree, id: Id) -> Result<(Id, Vec<Id>)> {
        let Some(item) = self.doc.item(id) else { return Err(format!("node {id} does not exist")) };
        if let Some(link) = components::linked(item) {
            return Err(format!("node {id} is a copy of a component of page {}: change it there", link.page));
        }
        let variants_of = |set: Id| -> Vec<Id> {
            let is_main = |child: &&Id| self.doc.item(**child).is_some_and(components::is_main);
            tree.children_of(set).iter().filter(is_main).copied().collect()
        };
        match &item.component {
            Some(ComponentRole::Set(_)) => Ok((id, variants_of(id))),
            Some(ComponentRole::Main(main)) => {
                let set = tree.parent.get(&id).copied().filter(|set| self.is_set(*set));
                match set {
                    Some(set) if main.properties.is_empty() => Ok((set, variants_of(set))),
                    _ => Ok((id, vec![id])),
                }
            }
            _ => Err(format!("node {id} is not a main component or a component set")),
        }
    }

    pub(in super::super) fn store_definitions(&mut self, holder: Id, definitions: Vec<ComponentProperty>) {
        let Some(item) = self.doc.item_mut(holder) else { return };
        match &mut item.component {
            Some(ComponentRole::Main(main)) => main.properties = definitions,
            Some(ComponentRole::Set(set)) => set.properties = definitions,
            _ => {}
        }
    }

    /// Instances of `mains` keep their value under a renamed property and lose the value of a deleted one.
    // ponytail: values a nested instance's overrides keep (`overrides.*.properties`) are not renamed.
    fn move_values(&mut self, mains: &[Id], renames: &[(String, String)], dropped: &[String]) {
        if renames.is_empty() && dropped.is_empty() {
            return;
        }
        for item in self.doc.items.iter_mut() {
            let Some(ComponentRole::Instance(instance)) = &mut item.component else { continue };
            if !mains.contains(&instance.main) {
                continue;
            }
            for name in dropped {
                instance.properties.remove(name);
            }
            for (from, to) in renames {
                if let Some(value) = instance.properties.remove(from) {
                    instance.properties.insert(to.clone(), value);
                }
            }
        }
    }
}

fn no_property(name: &str, definitions: &[ComponentProperty]) -> String {
    let names: Vec<&str> = definitions.iter().map(|definition| definition.name.as_str()).collect();
    format!("no property `{name}`; it has: {}", names.join(", "))
}
