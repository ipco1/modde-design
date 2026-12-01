//! Animated components (spec MO16.1): a composition on a **main component** is its named animation ("Hover"), and
//! every instance plays it inside whatever composition holds the instance. Nothing is copied: when a composition
//! is evaluated, [`with_instances`] adds, for each instance inside its frame (at any depth, nested instances too),
//! its main's layers moved onto the instance's mirrors. A mirror is found by its `source` (the main's node it
//! shows), which the component sync keeps stable, and the main itself maps to the instance. So a change to the
//! main's keys or timing reaches every instance at once.
//!
//! An instance's own timing is its layer in the host composition: the layer's `offset_ms` (its bar, moved with
//! `layer_timing_update`'s `shift_ms`) starts the inherited animation that much later, and `component_duration_ms`
//! stretches it to another length. The inherited layers come before the host's own, so keys the host puts on an
//! instance's nodes are laid over them (a host fill wins; moves, scales and fades compose).
//!
//! A fill key bound to a colour variable plays the variable's colour in the instance's modes, so an instance in a
//! dark frame plays the dark hover (`Composition::instance_colors`, kept by `motion::variables`).
//!
//! The inherited animation plays once from its start and holds its last values, whatever the main's repeat says.

use super::composition::{Composition, Key, KeyValue, PropertyTrack, TimeLayer};
use crate::components::{self, ComponentRole, Tree};
use crate::model::{Document, Id, Item};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

/// An instance inside a composition that plays its main's animation, and when.
#[derive(Clone, Debug, PartialEq)]
pub struct InstancePlay {
    pub instance: Id,
    pub main: Id,
    /// Composition time where the inherited animation starts (the instance layer's offset).
    pub start_ms: f32,
    /// How long it plays here: the main's composition length, or the instance's own.
    pub duration_ms: f32,
    /// Whether the instance sets its own length (`component_duration_ms`).
    pub has_own_duration: bool,
}

/// The mains of the board that have a composition: the components that are animated.
fn animated_mains(doc: &Document) -> HashSet<Id> {
    doc.timeline
        .compositions
        .iter()
        .map(|composition| composition.frame)
        .filter(|frame| doc.item(*frame).is_some_and(components::is_main))
        .collect()
}

/// The instances inside `composition`'s frame (the frame itself included) whose main is animated, in tree order.
pub fn plays(doc: &Document, composition: &Composition) -> Vec<InstancePlay> {
    let animated = animated_mains(doc);
    if animated.is_empty() {
        return Vec::new();
    }
    let board = Board::of(doc);
    plays_in(doc, &board, &animated, composition)
}

/// The board's design tree and its items by id, built once per evaluation.
struct Board<'a> {
    tree: Tree,
    items: HashMap<Id, &'a Item>,
}

impl<'a> Board<'a> {
    fn of(doc: &'a Document) -> Self {
        Board { tree: Tree::of(doc), items: doc.items.iter().map(|item| (item.id, item)).collect() }
    }

    /// The closest instance around `node` (not `node` itself).
    fn nearest_instance(&self, node: Id) -> Option<Id> {
        let mut current = self.tree.parent.get(&node).copied();
        for _ in 0..crate::kinds::frame::MAX_DEPTH {
            let id = current?;
            if self.items.get(&id).and_then(|item| components::instance(item)).is_some() {
                return Some(id);
            }
            current = self.tree.parent.get(&id).copied();
        }
        None
    }
}

fn plays_in(doc: &Document, board: &Board, animated: &HashSet<Id>, composition: &Composition) -> Vec<InstancePlay> {
    let inside = std::iter::once(composition.frame).chain(board.tree.descendants(composition.frame));
    let mut found = Vec::new();
    for id in inside {
        let Some(instance) = board.items.get(&id).and_then(|item| components::instance(item)) else { continue };
        if !animated.contains(&instance.main) || instance.main == composition.frame {
            continue;
        }
        let Some(main_composition) = doc.timeline.composition(instance.main) else { continue };
        let own = composition.layer(id);
        let own_duration = own.and_then(|layer| layer.component_duration_ms);
        found.push(InstancePlay {
            instance: id,
            main: instance.main,
            start_ms: own.map_or(0.0, |layer| layer.offset_ms),
            duration_ms: own_duration.unwrap_or(main_composition.duration_ms),
            has_own_duration: own_duration.is_some(),
        });
    }
    found
}

/// `composition` with the animations of the instances inside it, as layers on their nodes before its own; the
/// composition itself when none of them is animated (most boards).
pub fn with_instances<'a>(doc: &Document, composition: &'a Composition) -> Cow<'a, Composition> {
    let animated = animated_mains(doc);
    if animated.is_empty() {
        return Cow::Borrowed(composition);
    }
    let board = Board::of(doc);
    let plays = plays_in(doc, &board, &animated, composition);
    if plays.is_empty() {
        return Cow::Borrowed(composition);
    }
    let mut inherited = Vec::new();
    for play in &plays {
        let Some(main_composition) = doc.timeline.composition(play.main) else { continue };
        let mirrors = mirrors_of(&board, play.instance);
        // A main's duration is always more than 0 (`composition_update` refuses 0).
        let factor = play.duration_ms / main_composition.duration_ms.max(f32::EPSILON);
        for layer in &main_composition.layers {
            let target = if layer.node == play.main { Some(play.instance) } else { mirrors.get(&layer.node).copied() };
            if let Some(target) = target {
                let moved = Moved { target, instance: play.instance, start_ms: play.start_ms, factor };
                inherited.push(moved_layer(layer, &moved, main_composition));
            }
        }
    }
    let mut expanded = composition.clone();
    inherited.append(&mut expanded.layers);
    expanded.layers = inherited;
    Cow::Owned(expanded)
}

/// The nodes of `instance` (not inside a nested instance of it) by the main's node each one mirrors.
fn mirrors_of(board: &Board, instance: Id) -> HashMap<Id, Id> {
    let mut mirrors = HashMap::new();
    for id in board.tree.descendants(instance) {
        if board.nearest_instance(id) != Some(instance) {
            continue;
        }
        let source = match board.items.get(&id).and_then(|item| components::role(item)) {
            Some(ComponentRole::Part(part)) => Some(part.source),
            Some(ComponentRole::Instance(nested)) => nested.source,
            _ => None,
        };
        if let Some(source) = source {
            mirrors.insert(source, id);
        }
    }
    mirrors
}

/// Where a main's layer goes: onto `target` (a node of `instance`), starting `start_ms` later and `factor` times as
/// long.
struct Moved {
    target: Id,
    instance: Id,
    start_ms: f32,
    factor: f32,
}

/// A main's layer moved as `moved` says. A fill key bound to a variable takes the colour the variable has in the
/// instance's modes (`main`'s `instance_colors`).
fn moved_layer(layer: &TimeLayer, moved: &Moved, main: &Composition) -> TimeLayer {
    let move_key = |key: &Key| {
        let instance_color = key.variable.as_deref().and_then(|name| main.instance_color(moved.instance, name));
        let value = instance_color.map_or(key.value, KeyValue::Color);
        Key { time_ms: key.time_ms * moved.factor, value, ..key.clone() }
    };
    let tracks = layer
        .tracks
        .iter()
        .map(|track| PropertyTrack { property: track.property, keys: track.keys.iter().map(move_key).collect() })
        .collect();
    let start_ms = moved.start_ms;
    let factor = moved.factor;
    TimeLayer {
        node: moved.target,
        offset_ms: start_ms + layer.offset_ms * factor,
        in_ms: layer.in_ms.map(|time_ms| start_ms + time_ms * factor),
        out_ms: layer.out_ms.map(|time_ms| start_ms + time_ms * factor),
        component_duration_ms: None,
        tracks,
    }
}

/// How many instances on the board play the animation of main `main`.
pub fn instance_count(doc: &Document, main: Id) -> usize {
    doc.items.iter().filter(|item| components::instance(item).is_some_and(|instance| instance.main == main)).count()
}

#[cfg(test)]
mod tests;
