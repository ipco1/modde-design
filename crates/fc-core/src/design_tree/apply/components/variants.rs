//! Authoring variants: set a variant's values, add a variant to a set, rename a variant property or value, and the
//! default values `component_combine` gives frames that have none (Design: Combine as variants, "+ Add variant", the
//! variant fields of the main component's panel). The model is `crate::components`.

use super::super::{Anchor, Holder, Result, Run};
use super::{ComponentCombineOp, SET_GAP, variant_name};
use crate::components::{self, ComponentRole, Tree};
use crate::design_tree::spec::NodeRef;
use crate::model::{Id, ItemKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Longest variant property name or value (characters).
const MAX_VARIANT_CHARS: usize = 64;
/// Property name `component_combine` gives frames that have no variant values (Figma's).
const DEFAULT_PROPERTY: &str = "Property 1";
/// Value of the first variant that has none, then `Variant2`, `Variant3`…
const DEFAULT_VALUE: &str = "Default";

/// Sets the variant values of a main component (Design: the Variant section of a main's panel). Properties not named
/// stay. Two variants of a set can't have the same values. `make_default` moves the variant to the first place of
/// its set (the top-left), which makes it the variant a new instance shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VariantSetOp {
    /// The main component.
    pub node: NodeRef,
    /// Variant property → value to set (`{"state": "hover"}`); a new property name adds the property to this variant.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, String>,
    /// Variant properties to take off this variant.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove: Vec<String>,
    /// Makes this variant the set's default: moves it to the top-left.
    #[serde(default)]
    pub make_default: bool,
}

/// Adds a variant to a component set by copying one (Design: the "+" under a selected variant, "+ Add variant").
/// A main that is in no set becomes a set of two, as Figma's. The copy goes right after the variant it came from
/// (or after `beside`), beside it on the canvas, with `variant` laid over its values;
/// without values it gets a new value of `property` (the first one): `Default` becomes `Default 2`, then
/// `Default 3`…, so the set never repeats a combination. Its key, if given, names the new main.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VariantAddOp {
    /// The variant to copy, the set (its last variant is copied) or a main in no set.
    pub node: NodeRef,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variant: BTreeMap<String, String>,
    /// A local name for the new variant.
    #[serde(default)]
    pub key: Option<String>,
    /// The variant property that gets the new value. Default: the first one.
    #[serde(default)]
    pub property: Option<String>,
    /// Put the copy right after this variant of the set. Default: after the one copied.
    #[serde(default)]
    pub beside: Option<NodeRef>,
}

/// Renames a variant property, and/or some of its values, in every variant of the set (Design: rename in the set's
/// Variant section). Instances keep their variant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VariantRenameOp {
    /// The component set, or one of its variants.
    pub node: NodeRef,
    /// The property to rename or whose values change.
    pub property: String,
    /// The property's new name.
    #[serde(default)]
    pub to: Option<String>,
    /// Old value → new value, for this property.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, String>,
}

impl Run<'_> {
    pub(in super::super) fn variant_set(&mut self, op: &VariantSetOp) -> Result<()> {
        let id = self.resolve(&op.node)?;
        let mut variant = self.editable_variant(id)?;
        for name in &op.remove {
            variant.remove(name.trim());
        }
        for (name, value) in &op.values {
            variant.insert(check_word(name, "property name")?, check_word(value, "value")?);
        }
        let tree = Tree::of(self.doc);
        self.check_variant_is_free(&tree, id, &variant)?;
        self.write_variant(id, variant);
        if op.make_default {
            let Some(set) = tree.parent.get(&id).copied().filter(|set| self.is_set(*set)) else {
                return Err(format!("component {id} is not in a component set, so it has no default variant"));
            };
            self.move_node(id, Holder::Frame(set), Anchor::Index(Some(0)))?;
        }
        Ok(())
    }

    pub(in super::super) fn variant_add(&mut self, op: &VariantAddOp) -> Result<Id> {
        let id = self.resolve(&op.node)?;
        let tree = Tree::of(self.doc);
        let (set, source) = match self.doc.item(id).and_then(components::role) {
            Some(ComponentRole::Set(_)) => {
                let last = tree.children_of(id).iter().rev().find(|child| self.is_variant(**child));
                (id, *last.ok_or_else(|| format!("component set {id} has no variant to copy"))?)
            }
            Some(ComponentRole::Main(_)) => match self.set_of(&tree, id) {
                Some(set) => (set, id),
                None => {
                    // A main on its own: wrap it in a set first (Figma's "Add variant" on a single component).
                    let combine = ComponentCombineOp {
                        nodes: vec![NodeRef::Id(id)],
                        key: None,
                        name: None,
                        property_definitions: Vec::new(),
                    };
                    self.component_combine(&combine)?;
                    let set = self.set_of(&Tree::of(self.doc), id);
                    (set.ok_or_else(|| format!("component {id} could not be put in a set"))?, id)
                }
            },
            _ => return Err(format!("node {id} is not a variant or a component set")),
        };
        let tree = Tree::of(self.doc);
        let mut variant = self.editable_variant(source)?;
        if op.variant.is_empty() {
            variant = self.next_variant(&tree, set, variant, op.property.as_deref())?;
        }
        for (name, value) in &op.variant {
            variant.insert(check_word(name, "property name")?, check_word(value, "value")?);
        }
        self.check_variant_is_free(&tree, source, &variant)?;
        let after = match &op.beside {
            Some(beside) => {
                let beside = self.resolve(beside)?;
                if tree.parent.get(&beside) != Some(&set) {
                    return Err(format!("node {beside} is not a variant of set {set}"));
                }
                beside
            }
            None => source,
        };
        let index = self.index_in_holder(after).map(|index| index + 1);
        let copy = self.copy(source, Holder::Frame(set), index)?;
        self.place_beside(set, after, copy);
        self.write_variant(copy, variant);
        if let Some(key) = &op.key {
            self.register(key, copy)?;
        }
        Ok(copy)
    }

    /// The set `main` is a variant of, if it is in one.
    fn set_of(&self, tree: &Tree, main: Id) -> Option<Id> {
        tree.parent.get(&main).copied().filter(|set| self.is_set(*set))
    }

    /// In a set without auto layout (its layout was taken off), a copy would land on the variant it came from: move
    /// it, and what is inside it, right of `after`. A set with auto layout places it itself.
    fn place_beside(&mut self, set: Id, after: Id, copy: Id) {
        let has_layout =
            self.doc.item(set).is_some_and(|item| matches!(&item.kind, ItemKind::Frame(data) if data.layout.is_some()));
        let Some(after_box) = self.doc.item(after).map(|item| item.transform.aabb()) else { return };
        let Some(copy_box) = self.doc.item(copy).map(|item| item.transform.aabb()) else { return };
        if has_layout {
            return;
        }
        let delta = crate::math::v2(after_box.max.x + SET_GAP - copy_box.min.x, after_box.min.y - copy_box.min.y);
        for id in self.subtree(copy) {
            if let Some(item) = self.doc.item_mut(id) {
                item.transform.pos = item.transform.pos + delta;
            }
        }
    }

    pub(in super::super) fn variant_rename(&mut self, op: &VariantRenameOp) -> Result<()> {
        let id = self.resolve(&op.node)?;
        let tree = Tree::of(self.doc);
        let property = op.property.trim();
        let new_name = match &op.to {
            Some(to) => check_word(to, "property name")?,
            None => property.to_owned(),
        };
        if new_name == property && op.values.is_empty() {
            return Err("nothing to rename: give `to` or `values`".into());
        }
        let scope = self.variants_around(&tree, id)?;
        let mut renamed: Vec<(Id, BTreeMap<String, String>)> = Vec::new();
        for main in &scope {
            let mut variant = self.editable_variant(*main)?;
            if new_name != property && variant.contains_key(&new_name) {
                return Err(format!("variant {main} has a property `{new_name}` already"));
            }
            if let Some(value) = variant.remove(property) {
                let value = match op.values.get(&value) {
                    Some(new_value) => check_word(new_value, "value")?,
                    None => value,
                };
                variant.insert(new_name.clone(), value);
            }
            renamed.push((*main, variant));
        }
        if !renamed.iter().any(|(main, variant)| self.is_changed(*main, variant)) {
            return Err(format!("no variant has a property `{property}`"));
        }
        let mut seen: Vec<&BTreeMap<String, String>> = Vec::new();
        for (_, variant) in &renamed {
            if seen.contains(&variant) {
                return Err(format!("two variants would both be `{}`", variant_name(variant)));
            }
            seen.push(variant);
        }
        for (main, variant) in renamed {
            self.write_variant(main, variant);
        }
        Ok(())
    }

    /// Gives frames combined without variant values some: they become mains, and mains without values get
    /// `Property 1=Default`, `Property 1=Variant2`… (the properties the other variants have, if they have any).
    pub(in super::super) fn default_variants(&mut self, nodes: &[NodeRef]) -> Result<()> {
        let ids = nodes.iter().map(|node| self.resolve(node)).collect::<Result<Vec<Id>>>()?;
        for id in &ids {
            let is_plain_frame = self
                .doc
                .item(*id)
                .is_some_and(|item| item.component.is_none() && matches!(item.kind, ItemKind::Frame(_)));
            if is_plain_frame {
                self.make_main(*id, &BTreeMap::new(), &[])?;
            }
        }
        let mut taken: Vec<BTreeMap<String, String>> = Vec::new();
        let mut names: BTreeSet<String> = BTreeSet::new();
        let mut lacking: Vec<Id> = Vec::new();
        for id in &ids {
            let Some(ComponentRole::Main(main)) = self.doc.item(*id).and_then(components::role) else { continue };
            if main.variant.is_empty() {
                lacking.push(*id);
            } else {
                names.extend(main.variant.keys().cloned());
                taken.push(main.variant.clone());
            }
        }
        if names.is_empty() {
            names.insert(DEFAULT_PROPERTY.to_owned());
        }
        for id in lacking {
            let candidates =
                std::iter::once(DEFAULT_VALUE.to_owned()).chain((2..).map(|number| format!("Variant{number}")));
            let fresh = candidates
                .map(|value| names.iter().map(|name| (name.clone(), value.clone())).collect::<BTreeMap<_, _>>())
                .find(|variant| !taken.contains(variant))
                .expect("the candidates never run out");
            taken.push(fresh.clone());
            self.write_variant(id, fresh);
        }
        Ok(())
    }

    // ------------------------------------------------------------- lookups

    /// The variant values of a main this call may change: not a copy of a component of another page.
    fn editable_variant(&self, id: Id) -> Result<BTreeMap<String, String>> {
        let Some(item) = self.doc.item(id) else { return Err(format!("node {id} does not exist")) };
        if let Some(link) = components::linked(item) {
            return Err(format!("node {id} is a copy of a component of page {}: change it there", link.page));
        }
        match &item.component {
            Some(ComponentRole::Main(main)) => Ok(main.variant.clone()),
            _ => Err(format!("node {id} is not a main component")),
        }
    }

    fn is_variant(&self, id: Id) -> bool {
        self.doc.item(id).is_some_and(components::is_main)
    }

    /// The variants of the set `id` is (or is in); a main outside a set is alone.
    fn variants_around(&self, tree: &Tree, id: Id) -> Result<Vec<Id>> {
        let set = match self.doc.item(id).and_then(components::role) {
            Some(ComponentRole::Set(_)) => Some(id),
            Some(ComponentRole::Main(_)) => tree.parent.get(&id).copied().filter(|set| self.is_set(*set)),
            _ => return Err(format!("node {id} is not a main component or a component set")),
        };
        Ok(match set {
            Some(set) => tree.children_of(set).iter().copied().filter(|child| self.is_variant(*child)).collect(),
            None => vec![id],
        })
    }

    fn is_changed(&self, main: Id, variant: &BTreeMap<String, String>) -> bool {
        match self.doc.item(main).and_then(components::role) {
            Some(ComponentRole::Main(current)) => current.variant != *variant,
            _ => false,
        }
    }

    /// Refuses values another variant of the main's set has, or none at all inside a set.
    fn check_variant_is_free(&self, tree: &Tree, id: Id, variant: &BTreeMap<String, String>) -> Result<()> {
        let Some(set) = tree.parent.get(&id).copied().filter(|set| self.is_set(*set)) else { return Ok(()) };
        if variant.is_empty() {
            return Err("a variant in a set needs at least one value".into());
        }
        for other in tree.children_of(set).iter().filter(|other| **other != id) {
            if let Some(ComponentRole::Main(main)) = self.doc.item(*other).and_then(components::role)
                && main.variant == *variant
            {
                return Err(format!("variant `{}` exists already in set {set}", variant_name(variant)));
            }
        }
        Ok(())
    }

    /// `variant` with the value of `property` (the first one) changed to the first free `Default 2`, `Default 3`…
    /// of the set, built from the value it has.
    fn next_variant(
        &self,
        tree: &Tree,
        set: Id,
        variant: BTreeMap<String, String>,
        property: Option<&str>,
    ) -> Result<BTreeMap<String, String>> {
        let name = match property {
            Some(name) => name.trim().to_owned(),
            None => variant.keys().next().cloned().ok_or("the variant has no values to copy; give `variant`")?,
        };
        let Some(current) = variant.get(&name) else {
            return Err(format!("the variant has no property `{name}`"));
        };
        // `Default` becomes `Default 2`; a value that already ends in digits keeps its style (`Variant2` → `Variant3`).
        let stem = current.trim_end_matches(|ch: char| ch.is_ascii_digit());
        let has_digits = stem.len() < current.len();
        let separator = if has_digits && !stem.ends_with(' ') && !stem.is_empty() { "" } else { " " };
        let base = stem.trim_end().to_owned();
        let base = if base.is_empty() { current.clone() } else { base };
        let taken: Vec<BTreeMap<String, String>> = tree
            .children_of(set)
            .iter()
            .filter_map(|child| match self.doc.item(*child).and_then(components::role) {
                Some(ComponentRole::Main(main)) => Some(main.variant.clone()),
                _ => None,
            })
            .collect();
        let fresh = (2..).map(|number| {
            let mut next = variant.clone();
            next.insert(name.clone(), format!("{base}{separator}{number}"));
            next
        });
        Ok(fresh.into_iter().find(|next| !taken.contains(next)).expect("the candidates never run out"))
    }

    /// Stores a main's variant values and names its layer after them (`state=hover, type=primary`).
    fn write_variant(&mut self, id: Id, variant: BTreeMap<String, String>) {
        let Some(item) = self.doc.item_mut(id) else { return };
        if !variant.is_empty() {
            item.name = variant_name(&variant);
        }
        if let Some(ComponentRole::Main(main)) = &mut item.component {
            main.variant = variant;
        }
    }
}

/// A variant property name or value as stored: trimmed, 1–64 characters, without `=` or `,` (the layer name
/// `state=hover, type=primary` is built from them).
fn check_word(word: &str, what: &str) -> Result<String> {
    let word = word.trim();
    if word.is_empty() || word.chars().count() > MAX_VARIANT_CHARS || word.contains(['=', ',']) {
        return Err(format!("a variant {what} has 1–{MAX_VARIANT_CHARS} characters and no `=` or `,` (`{word}`)"));
    }
    Ok(word.to_owned())
}
