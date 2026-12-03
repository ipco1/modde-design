//! `motion_apply`'s `variant_transition` (spec MO16.2): a component's animation from one variant to the next ones,
//! with keys computed from the variants' own values, so nobody types a value and the last frame of each step is
//! that variant.
//!
//! **Where it lives.** On the composition of the main the transition starts from (MOA4's model: a main's
//! composition is its animation, and every instance plays it). One operation can name every variant with some
//! values (`{"state": "default"}`), and each one gets its own keys towards its own targets (`type=primary` goes to
//! the primary hover, `type=secondary` to the secondary one).
//!
//! **The keys.** The start main and each target variant are paired node by node: the root with the root, every
//! other node by its key path (`components::Tree::path`, a node's key else its layer name). For each step a node's
//! value is the target's minus the start's, in Motion's relative terms (`composition.rs`):
//! - `x`, `y`: where the node sits from its root's top-left corner, minus where it sat; a parent's move carries
//!   its children, so a node keys only what its parent didn't move. The root keeps its top-left corner (it grows
//!   right and down, as an instance that switches variant in Figma), so its own move is half its size change.
//! - `width`, `height`, `radius`: the difference; `opacity`: the ratio (0 for a layer the target hides).
//! - `fill`: the target's colour, or the variable it is bound to (`"$ink-hover"`), so modes keep working.
//!
//! Differences are exact (no rounding): a size that differs by float noise between two variants is keyed too, so
//! the posed node lands on the target's own numbers.
//!
//! What differs but no Motion property animates (a text colour, a stroke, the words, a rotation, a layer only
//! one variant has or shows) is not keyed: it stays as in the start variant, and the call says so in `notes`.

use super::{CompositionCreate, CopiedTrack, KeyInput, Result, Run, TransitionStep, ValueInput, VariantTransition};
use super::check_time;
use crate::components::{self, ComponentRole, Tree};
use crate::design_tree::{self, NodeRef, find, spec::ColorValue};
use crate::math::V2;
use crate::model::{Document, Id, Item, ItemKind};
use crate::motion::composition::{Composition, MAX_DURATION_MS, Property};
use crate::motion::easing::{Easing, EasingPreset};
use crate::motion::timing::{self, DurationValue, EasingValue};
use std::collections::BTreeMap;

/// Most steps one transition takes.
pub const MAX_STEPS: usize = 16;
/// A step's length without one: Figma's default for a smart animate transition.
pub const DEFAULT_STEP_MS: f32 = 300.0;
/// What joins the stages of a transition's default name.
const NAME_ARROW: &str = " → ";

/// A step placed in composition time.
struct TimedStep {
    to: BTreeMap<String, String>,
    begin_ms: f32,
    end_ms: f32,
    /// As given (a variable stays a variable, so the keys follow it).
    easing: EasingValue,
    /// The duration variable the step's length follows, `"$fast"`.
    length_ms: Option<String>,
    /// Whether the step waits on the variant before (its keys hold first).
    has_delay: bool,
}

/// One node's values at the end of each step, per animated property.
struct NodeTracks {
    node: Id,
    /// Per property: the value at the start, then one per step.
    tracks: Vec<(Property, Vec<ValueInput>)>,
}

impl Run<'_> {
    pub(super) fn variant_transition(&mut self, transition: &VariantTransition) -> Result<()> {
        if transition.steps.is_empty() {
            return Err("give at least one step in `steps` (`{\"to\": {\"state\": \"hover\"}}`)".into());
        }
        if transition.steps.len() > MAX_STEPS {
            return Err(format!("a transition takes at most {MAX_STEPS} steps"));
        }
        let start_ms = check_time(transition.start_ms.unwrap_or(0.0), "start_ms")?;
        let tree = Tree::of(&self.doc);
        let mains = self.transition_mains(&tree, transition)?;
        for (main, chosen) in mains {
            // Timing variables take the values of the main's own mode.
            let chain = crate::variables::mode_chain(&self.doc, self.palette, main);
            let steps = timed_steps(&transition.steps, start_ms, self.palette, &chain)?;
            let targets = variant_chain(&self.doc, &tree, main, &steps)?;
            let mut notes = Vec::new();
            let planned = plan(&self.doc, &tree, main, &targets, &mut notes);
            self.notes.append(&mut notes);
            let index = self.transition_composition(main, chosen, transition, &steps)?;
            for node in planned {
                let tracks: Vec<CopiedTrack> = node
                    .tracks
                    .into_iter()
                    .map(|(property, values)| CopiedTrack { property, keys: keys_of(&steps, values) })
                    .collect();
                self.write_keys(index, &[node.node], 0.0, 0.0, &tracks)?;
            }
        }
        Ok(())
    }

    /// The mains the transition starts from: `component` + `from`, else `composition`'s frame; each with the
    /// composition the call named for it (`composition`, or the one the previous operation used), if any.
    fn transition_mains(&mut self, tree: &Tree, transition: &VariantTransition) -> Result<Vec<(Id, Option<usize>)>> {
        let Some(reference) = &transition.component else {
            if !transition.from.is_empty() {
                return Err("`from` picks variants of `component`; name the component set too".into());
            }
            let (frame, chosen) = match &transition.composition {
                Some(reference) => self.named_composition(reference)?,
                None => {
                    let index = self.composition(&None).map_err(|_| {
                        "name the component set and its variant (`component`: \"Button\", `from`: {\"state\": \
                         \"default\"}), or a main's `composition`"
                            .to_owned()
                    })?;
                    (self.compositions[index].frame, Some(index))
                }
            };
            if set_of(&self.doc, tree, frame).is_none() {
                return Err(format!("frame {frame} is not a variant of a component set; only variants transition"));
            }
            return Ok(vec![(frame, chosen)]);
        };
        let named = component_candidates(&self.doc, reference);
        let roles: Vec<(Id, &ComponentRole)> = named
            .iter()
            .filter_map(|id| Some((*id, self.doc.item(*id).and_then(components::role)?)))
            .filter(|(_, role)| matches!(role, ComponentRole::Set(_) | ComponentRole::Main(_)))
            .collect();
        let (component, role) = match roles.as_slice() {
            [one] => *one,
            [] => return Err(format!("`{}` names no component set or main component", describe(reference))),
            many => return Err(format!("`{}` names {} components; use an id", describe(reference), many.len())),
        };
        let candidates = match role {
            ComponentRole::Set(_) => variants_of(&self.doc, tree, component),
            _ => vec![component],
        };
        let picked: Vec<Id> = candidates
            .iter()
            .copied()
            .filter(|main| variant_of(&self.doc, *main).is_some_and(|values| has_values(values, &transition.from)))
            .collect();
        if picked.is_empty() {
            return Err(format!(
                "no variant of `{}` has {}; its variants are: {}",
                describe(reference),
                values_text(&transition.from),
                variant_list(&self.doc, &candidates)
            ));
        }
        for main in &picked {
            if set_of(&self.doc, tree, *main).is_none() {
                return Err(format!("main {main} is not in a component set; only variants transition"));
            }
        }
        Ok(picked.into_iter().map(|main| (main, None)).collect())
    }

    /// The main and composition `reference` names (`"Hover"`, `"Primary/Press"`, a main's name for its default), or
    /// a main without a composition (it gets one, like with `component`).
    fn named_composition(&self, reference: &NodeRef) -> Result<(Id, Option<usize>)> {
        let error = match super::target::composition(&self.doc, &self.compositions, reference) {
            Ok(index) => return Ok((self.compositions[index].frame, Some(index))),
            Err(error) => error,
        };
        match super::target::frame(&self.doc, reference) {
            Ok(frame) if !self.compositions.iter().any(|composition| composition.frame == frame) => Ok((frame, None)),
            _ => Err(error),
        }
    }

    /// The index of the composition of `main` the transition goes in, grown to the transition's end when shorter:
    /// `chosen` (named by the call), else `main`'s composition called `transition.name`, else `main`'s default when
    /// no name is given, else a new one (played as long as the transition) with that name or the variant values'.
    fn transition_composition(
        &mut self,
        main: Id,
        chosen: Option<usize>,
        transition: &VariantTransition,
        steps: &[TimedStep],
    ) -> Result<usize> {
        let end_ms = steps.last().map_or(0.0, |step| step.end_ms);
        if end_ms <= 0.0 || end_ms > MAX_DURATION_MS {
            return Err(format!("the transition must end after 0 and by {MAX_DURATION_MS} ms, not at {end_ms}"));
        }
        let is_wanted = |composition: &Composition| match &transition.name {
            Some(name) => composition.name == *name,
            None => true,
        };
        let existing = chosen.or_else(|| {
            self.compositions.iter().position(|composition| composition.frame == main && is_wanted(composition))
        });
        let index = match existing {
            Some(index) => index,
            None => {
                let name = match &transition.name {
                    Some(name) => name.clone(),
                    None => default_name(&self.doc, main, steps),
                };
                let create = CompositionCreate {
                    frame: NodeRef::Id(main),
                    name: Some(name),
                    duration_ms: Some(end_ms),
                    fps: None,
                    background: None,
                    repeat: None,
                    id: None,
                };
                self.composition_create(&create)?;
                self.compositions.len() - 1
            }
        };
        let composition = &mut self.compositions[index];
        composition.duration_ms = composition.duration_ms.max(end_ms);
        self.current = Some(index);
        Ok(index)
    }
}

/// The steps in composition time from `start_ms`, checked, their timing variables read in the modes `chain`.
fn timed_steps(
    steps: &[TransitionStep],
    start_ms: f32,
    palette: &crate::variables::Palette,
    chain: &[String],
) -> Result<Vec<TimedStep>> {
    let mut timed = Vec::new();
    let mut time_ms = start_ms;
    for (position, step) in steps.iter().enumerate() {
        let number = position + 1;
        if step.to.is_empty() {
            return Err(format!("step {number} has no `to` (`{{\"state\": \"hover\"}}`)"));
        }
        let delay_ms = check_time(step.delay_ms.unwrap_or(0.0), "delay_ms")?;
        if delay_ms < 0.0 {
            return Err(format!("step {number}'s delay_ms can't be negative"));
        }
        let duration = step.duration_ms.clone().unwrap_or(DurationValue::Ms(DEFAULT_STEP_MS));
        let (duration_ms, length_variable) = timing::duration_of(palette, chain, &duration)?;
        let duration_ms = check_time(duration_ms, "duration_ms")?;
        if duration_ms <= 0.0 {
            return Err(format!("step {number}'s duration_ms must be more than 0"));
        }
        let easing = step.easing.clone().unwrap_or(EasingValue::Easing(Easing::Preset(EasingPreset::EaseOut)));
        timing::easing_of(palette, chain, &easing)?;
        let begin_ms = time_ms + delay_ms;
        let end_ms = check_time(begin_ms + duration_ms, "a step's end")?;
        let length_ms = length_variable.map(|name| format!("${name}"));
        timed.push(TimedStep { to: step.to.clone(), begin_ms, end_ms, easing, length_ms, has_delay: delay_ms > 0.0 });
        time_ms = end_ms;
    }
    Ok(timed)
}

/// The variant each step ends on, from `main`: the one before's values with the step's `to` laid over.
fn variant_chain(doc: &Document, tree: &Tree, main: Id, steps: &[TimedStep]) -> Result<Vec<Id>> {
    let Some(set) = set_of(doc, tree, main) else {
        return Err(format!("main {main} is not in a component set"));
    };
    let variants = variants_of(doc, tree, set);
    let mut current = variant_of(doc, main).cloned().unwrap_or_default();
    let mut chain = Vec::new();
    for (position, step) in steps.iter().enumerate() {
        let mut next = current.clone();
        next.extend(step.to.iter().map(|(name, value)| (name.clone(), value.clone())));
        if next == current {
            return Err(format!("step {} goes to {}, the variant it is already in", position + 1, values_text(&next)));
        }
        let found = variants.iter().copied().find(|variant| variant_of(doc, *variant) == Some(&next));
        let Some(target) = found else {
            let set_name = doc.item(set).map(|item| item.name.as_str()).unwrap_or_default();
            return Err(format!(
                "`{set_name}` has no variant {}; its variants are: {}",
                values_text(&next),
                variant_list(doc, &variants)
            ));
        };
        chain.push(target);
        current = next;
    }
    Ok(chain)
}

/// What each node of `main` keys to look like each of `targets`, with notes on what can't animate.
fn plan(doc: &Document, tree: &Tree, main: Id, targets: &[Id], notes: &mut Vec<String>) -> Vec<NodeTracks> {
    let Some(root) = doc.item(main) else { return Vec::new() };
    let nodes: Vec<Id> = std::iter::once(main).chain(tree.descendants(main)).collect();
    // Per target: each node's counterpart and its total move from the start (what its parents carry included).
    let mut pairs: Vec<BTreeMap<Id, Option<Id>>> = Vec::new();
    let mut moves: Vec<BTreeMap<Id, V2>> = Vec::new();
    for target in targets {
        let mut paired = BTreeMap::new();
        let mut moved = BTreeMap::new();
        let target_root = doc.item(*target);
        for node in &nodes {
            let counterpart = if *node == main {
                Some(*target)
            } else {
                tree.path(doc, main, *node).and_then(|path| tree.find(doc, *target, &path))
            };
            paired.insert(*node, counterpart);
            let total = match (doc.item(*node), counterpart.and_then(|id| doc.item(id)), target_root) {
                (Some(_), _, _) if *node == main => {
                    target_root.map_or(V2::ZERO, |target| (target.transform.size - root.transform.size) * 0.5)
                }
                (Some(item), Some(other), Some(target)) => {
                    from_corner(other, target) - from_corner(item, root)
                }
                // A node the target lacks moves with its parent.
                _ => parent_move(tree, &moved, *node),
            };
            moved.insert(*node, total);
        }
        pairs.push(paired);
        moves.push(moved);
    }
    let mut planned = Vec::new();
    for node in &nodes {
        let Some(item) = doc.item(*node) else { continue };
        let mut per_property: BTreeMap<Property, Vec<ValueInput>> = BTreeMap::new();
        let start_fill = fill_value(item);
        for (step, target) in targets.iter().enumerate() {
            let counterpart = pairs[step].get(node).copied().flatten().and_then(|id| doc.item(id));
            let Some(other) = counterpart else {
                notes.push(note(doc, main, *target, item, "is not in it, so it stays as it is"));
                for property in identity_properties() {
                    per_property.entry(property).or_default().push(identity(property));
                }
                per_property.entry(Property::Fill).or_default().push(start_fill.clone());
                continue;
            };
            let own_move = moves[step][node] - parent_move(tree, &moves[step], *node);
            let values = [
                (Property::X, ValueInput::Number(own_move.x)),
                (Property::Y, ValueInput::Number(own_move.y)),
                (Property::Width, ValueInput::Number(other.transform.size.x - item.transform.size.x)),
                (Property::Height, ValueInput::Number(other.transform.size.y - item.transform.size.y)),
                (Property::Radius, ValueInput::Number(radius_of(other) - radius_of(item))),
                (Property::Opacity, ValueInput::Number(opacity_ratio(item, other))),
                (Property::Fill, fill_value(other)),
            ];
            for (property, value) in values {
                per_property.entry(property).or_default().push(value);
            }
            for difference in unanimated(item, other) {
                notes.push(note(doc, main, *target, item, &difference));
            }
        }
        let tracks: Vec<(Property, Vec<ValueInput>)> = per_property
            .into_iter()
            .filter_map(|(property, values)| {
                let start = if property == Property::Fill { start_fill.clone() } else { identity(property) };
                let changes = values.iter().any(|value| *value != start);
                changes.then(|| (property, std::iter::once(start).chain(values).collect()))
            })
            .collect();
        if !tracks.is_empty() {
            planned.push(NodeTracks { node: *node, tracks });
        }
    }
    planned
}

/// The keys of one track: the start value where the first step begins, then each step's value where it ends; a
/// step after a delay holds the value before until it begins.
fn keys_of(steps: &[TimedStep], values: Vec<ValueInput>) -> Vec<KeyInput> {
    let key = |time_ms: f32, value: &ValueInput, starts: Option<&TimedStep>| KeyInput {
        time_ms,
        value: value.clone(),
        easing: starts.map(|step| step.easing.clone()),
        length_ms: starts.and_then(|step| step.length_ms.clone()),
        path_in: None,
        path_out: None,
    };
    let mut keys = Vec::new();
    let Some(first) = steps.first() else { return keys };
    keys.push(key(first.begin_ms, &values[0], Some(first)));
    for (position, step) in steps.iter().enumerate() {
        let value = &values[position + 1];
        match steps.get(position + 1) {
            Some(next) if next.has_delay => {
                keys.push(key(step.end_ms, value, None));
                keys.push(key(next.begin_ms, value, Some(next)));
            }
            Some(next) => keys.push(key(step.end_ms, value, Some(next))),
            None => keys.push(key(step.end_ms, value, None)),
        }
    }
    keys
}

/// Where `item`'s centre sits from `root`'s top-left corner.
fn from_corner(item: &Item, root: &Item) -> V2 {
    let corner = root.transform.pos - root.transform.size * 0.5;
    item.transform.pos - corner
}

/// How far `node`'s parent moved in this step (zero for the root and what is outside the plan).
fn parent_move(tree: &Tree, moves: &BTreeMap<Id, V2>, node: Id) -> V2 {
    tree.parent.get(&node).and_then(|parent| moves.get(parent)).copied().unwrap_or(V2::ZERO)
}

fn identity_properties() -> [Property; 6] {
    [Property::X, Property::Y, Property::Width, Property::Height, Property::Radius, Property::Opacity]
}

/// A number property's "as designed" value.
fn identity(property: Property) -> ValueInput {
    ValueInput::Number(property.identity().unwrap_or(0.0))
}

fn radius_of(item: &Item) -> f32 {
    if let Some(corners) = item.corners {
        return corners.largest();
    }
    match &item.kind {
        ItemKind::Rect { radius } => *radius,
        ItemKind::Frame(data) => data.radius,
        _ => 0.0,
    }
}

/// The target's opacity × the start's: 0 for a layer the target hides, 1 when the start is see-through (a
/// hidden start can't fade in; `unanimated` says so).
fn opacity_ratio(item: &Item, other: &Item) -> f32 {
    if other.is_hidden && !item.is_hidden {
        return 0.0;
    }
    if item.transform.opacity <= 0.0 {
        return 1.0;
    }
    (other.transform.opacity / item.transform.opacity).clamp(0.0, 1.0)
}

/// A node's fill as a key value: the colour variable it is bound to, else its colour. An icon's colour is its fill.
fn fill_value(item: &Item) -> ValueInput {
    let tokens = item.tokens.as_ref();
    let binding = match item.kind {
        ItemKind::Icon(_) => tokens.and_then(|tokens| tokens.color.as_ref().or(tokens.fill.as_ref())),
        _ => tokens.and_then(|tokens| tokens.fill.as_ref()),
    };
    let text = match binding {
        Some(name) => format!("${name}"),
        None => design_tree::hex(item.style.fill),
    };
    ValueInput::Color(ColorValue::Text(text))
}

/// What differs between `item` and `other` that no Motion property animates.
fn unanimated(item: &Item, other: &Item) -> Vec<String> {
    let mut found = Vec::new();
    let binding = |item: &Item, pick: fn(&crate::variables::TokenBindings) -> Option<&String>| {
        item.tokens.as_ref().and_then(pick).cloned()
    };
    if let (ItemKind::Text { text, font_size }, ItemKind::Text { text: other_text, font_size: other_size }) =
        (&item.kind, &other.kind)
    {
        let has_color_change = item.style.text_color != other.style.text_color
            || binding(item, |tokens| tokens.color.as_ref()) != binding(other, |tokens| tokens.color.as_ref());
        if has_color_change {
            found.push("text colour differs".to_owned());
        }
        if text != other_text {
            found.push("text differs".to_owned());
        }
        if font_size != other_size || item.typeface != other.typeface {
            found.push("font differs".to_owned());
        }
    }
    let has_stroke_change = item.style.stroke != other.style.stroke
        || item.style.stroke_width != other.style.stroke_width
        || binding(item, |tokens| tokens.stroke.as_ref()) != binding(other, |tokens| tokens.stroke.as_ref());
    if has_stroke_change {
        found.push("stroke differs".to_owned());
    }
    if item.transform.rotation != other.transform.rotation {
        found.push("rotation differs".to_owned());
    }
    if item.is_hidden && !other.is_hidden {
        found.push("is shown only there (a hidden layer can't fade in)".to_owned());
    }
    if let (ItemKind::Icon(icon), ItemKind::Icon(other_icon)) = (&item.kind, &other.kind)
        && icon.name != other_icon.name
    {
        found.push("icon differs".to_owned());
    }
    found
}

/// A note on `item` of `main` for the step to `target`: "`label` in state=hover, type=primary: text colour
/// differs; it stays as in state=default, type=primary".
fn note(doc: &Document, main: Id, target: Id, item: &Item, difference: &str) -> String {
    let start = doc.item(main).map(|main| main.name.as_str()).unwrap_or_default();
    let end = doc.item(target).map(|target| target.name.as_str()).unwrap_or_default();
    let name = components::key_of(item);
    format!("`{name}` from {start} to {end}: {difference}; Motion can't animate that, so it stays as in {start}")
}

/// The set `main` is a variant of.
fn set_of(doc: &Document, tree: &Tree, main: Id) -> Option<Id> {
    let parent = tree.parent.get(&main).copied()?;
    let is_set = matches!(doc.item(parent).and_then(components::role), Some(ComponentRole::Set(_)));
    is_set.then_some(parent)
}

/// The variant mains of `set`, in layer order.
fn variants_of(doc: &Document, tree: &Tree, set: Id) -> Vec<Id> {
    let is_main = |id: &&Id| doc.item(**id).is_some_and(components::is_main);
    tree.children_of(set).iter().filter(is_main).copied().collect()
}

fn variant_of(doc: &Document, main: Id) -> Option<&BTreeMap<String, String>> {
    match doc.item(main).and_then(components::role)? {
        ComponentRole::Main(component) => Some(&component.variant),
        _ => None,
    }
}

/// Whether `values` has every value of `wanted`.
fn has_values(values: &BTreeMap<String, String>, wanted: &BTreeMap<String, String>) -> bool {
    wanted.iter().all(|(name, value)| values.get(name) == Some(value))
}

fn values_text(values: &BTreeMap<String, String>) -> String {
    let parts: Vec<String> = values.iter().map(|(name, value)| format!("{name}={value}")).collect();
    parts.join(", ")
}

fn variant_list(doc: &Document, variants: &[Id]) -> String {
    let names: Vec<String> = variants.iter().filter_map(|id| variant_of(doc, *id)).map(values_text).collect();
    names.join("; ")
}

/// The composition name for a transition from `main`: the values the steps change, stage by stage.
fn default_name(doc: &Document, main: Id, steps: &[TimedStep]) -> String {
    let changed: Vec<&String> = {
        let mut names: Vec<&String> = steps.iter().flat_map(|step| step.to.keys()).collect();
        names.sort();
        names.dedup();
        names
    };
    let mut current = variant_of(doc, main).cloned().unwrap_or_default();
    let stage = |values: &BTreeMap<String, String>| {
        let parts: Vec<&str> = changed.iter().filter_map(|name| values.get(*name)).map(String::as_str).collect();
        parts.join(", ")
    };
    let mut stages = vec![stage(&current)];
    for step in steps {
        current.extend(step.to.iter().map(|(name, value)| (name.clone(), value.clone())));
        stages.push(stage(&current));
    }
    let name = stages.join(NAME_ARROW);
    name.chars().take(super::MAX_NAME_CHARS).collect()
}

/// The items `reference` names, before filtering by role.
fn component_candidates(doc: &Document, reference: &NodeRef) -> Vec<Id> {
    match reference {
        NodeRef::Id(id) => vec![*id],
        NodeRef::Key(text) => match text.strip_prefix('@') {
            Some(key) => doc.items.iter().filter(|item| item.key.as_deref() == Some(key)).map(|item| item.id).collect(),
            None => find::by_path(doc, text, None),
        },
    }
}

fn describe(reference: &NodeRef) -> String {
    match reference {
        NodeRef::Id(id) => id.to_string(),
        NodeRef::Key(text) => text.clone(),
    }
}

#[cfg(test)]
mod tests;
