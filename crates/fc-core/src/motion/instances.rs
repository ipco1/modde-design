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
//! An instance inside another instance (a Button in a nested scene, `composition_nest`) plays at the outer one's
//! time: its start is where the outer main's composition starts it, moved and stretched like the outer instance.
//!
//! A main with several compositions (MO1.3) plays its default in an instance, unless the instance's layer picks
//! another (`TimeLayer::main_composition`; a precomposed frame's instance plays its host's namesake). Inside a
//! nested instance, the pick comes from the layer the outer main's composition gives the node it mirrors.
//!
//! The inherited animation plays once from its start and holds its last values, whatever the main's repeat says.

use super::composition::{Composition, Key, KeyValue, Matte, PropertyTrack, TimeLayer};
use crate::components::{self, ComponentRole, Tree};
use crate::model::{Document, Id, Item};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

/// An instance inside a composition that plays its main's animation, and when.
#[derive(Clone, Debug, PartialEq)]
pub struct InstancePlay {
    pub instance: Id,
    pub main: Id,
    /// The main's composition it plays (`Composition::id`).
    pub composition: Id,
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

/// The time an instance's content runs at in the composition being evaluated: its content's 0 is at `start_ms`,
/// and it runs `factor` times as long. Instances nested in it start from it.
#[derive(Clone, Copy, Debug)]
struct Clock {
    /// The main's composition the instance plays (`Composition::id`), whose layers place the instances inside it.
    composition: Id,
    start_ms: f32,
    factor: f32,
}

fn plays_in(doc: &Document, board: &Board, animated: &HashSet<Id>, composition: &Composition) -> Vec<InstancePlay> {
    let inside = std::iter::once(composition.frame).chain(board.tree.descendants(composition.frame));
    let mut found = Vec::new();
    // Tree order visits an instance before the instances inside it, so an outer clock is always there first.
    let mut clocks: HashMap<Id, Clock> = HashMap::new();
    for id in inside {
        let Some(instance) = board.items.get(&id).and_then(|item| components::instance(item)) else { continue };
        let outer = board.nearest_instance(id).and_then(|outer| clocks.get(&outer).copied());
        let placed = placement(doc, outer, instance.source);
        let own = composition.layer(id);
        let start_ms = placed.start_ms + own.map_or(0.0, |layer| layer.offset_ms);
        let own_duration = own.and_then(|layer| layer.component_duration_ms);
        let chosen = own.and_then(|layer| layer.main_composition).or(placed.main_composition);
        let main_composition =
            doc.timeline.played_by(instance.main, chosen).filter(|_| animated.contains(&instance.main));
        let Some(main_composition) = main_composition.filter(|_| instance.main != composition.frame) else {
            // Not animated itself, but what is inside it may be: it keeps the time of what holds it.
            clocks.insert(id, Clock { composition: instance.main, start_ms, factor: placed.factor });
            continue;
        };
        let main_duration_ms = main_composition.duration_ms.max(f32::EPSILON);
        let duration_ms = own_duration.or(placed.duration_ms).unwrap_or(main_duration_ms * placed.factor);
        let factor = duration_ms / main_duration_ms;
        clocks.insert(id, Clock { composition: main_composition.id(), start_ms, factor });
        found.push(InstancePlay {
            instance: id,
            main: instance.main,
            composition: main_composition.id(),
            start_ms,
            duration_ms,
            has_own_duration: own_duration.is_some(),
        });
    }
    found
}

/// Where an instance plays, before its own layer in the composition: at 0 and at its main's pace on its own; inside
/// an outer instance (a nested composition), where the outer main's composition puts the node it mirrors, at the
/// outer instance's time.
struct Placement {
    start_ms: f32,
    factor: f32,
    /// The length the outer main's composition gives it, in this composition's time.
    duration_ms: Option<f32>,
    /// The composition of its main the outer main's composition picks for it.
    main_composition: Option<Id>,
}

fn placement(doc: &Document, outer: Option<Clock>, source: Option<Id>) -> Placement {
    let Some(outer) = outer else {
        return Placement { start_ms: 0.0, factor: 1.0, duration_ms: None, main_composition: None };
    };
    let source_layer = source
        .and_then(|source| Some((doc.timeline.composition_by_id(outer.composition)?, source)))
        .and_then(|(outer_composition, source)| outer_composition.layer(source));
    Placement {
        start_ms: outer.start_ms + source_layer.map_or(0.0, |layer| layer.offset_ms) * outer.factor,
        factor: outer.factor,
        duration_ms: source_layer.and_then(|layer| layer.component_duration_ms).map(|length| length * outer.factor),
        main_composition: source_layer.and_then(|layer| layer.main_composition),
    }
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
        let Some(main_composition) = doc.timeline.composition_by_id(play.composition) else { continue };
        let mirrors = mirrors_of(&board, play.instance);
        // A main's duration is always more than 0 (`composition_update` refuses 0).
        let factor = play.duration_ms / main_composition.duration_ms.max(f32::EPSILON);
        let map_node = |node: Id| if node == play.main { Some(play.instance) } else { mirrors.get(&node).copied() };
        for layer in &main_composition.layers {
            if let Some(target) = map_node(layer.node) {
                let moved = Moved { target, instance: play.instance, start_ms: play.start_ms, factor };
                inherited.push(moved_layer(layer, &moved, main_composition, &map_node));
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
fn moved_layer(
    layer: &TimeLayer,
    moved: &Moved,
    main: &Composition,
    map_node: &dyn Fn(Id) -> Option<Id>,
) -> TimeLayer {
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
        main_composition: layer.main_composition,
        tracks,
        orient_along_path: layer.orient_along_path,
        // A matte or parent names nodes of the main: the instance's mirrors of them, else nothing.
        matte: layer.matte.and_then(|matte| Some(Matte { source: map_node(matte.source)?, ..matte })),
        parent: layer.parent.and_then(map_node),
        has_motion_blur: layer.has_motion_blur,
        preserve_transparency: layer.preserve_transparency,
        anchor_x: layer.anchor_x,
        anchor_y: layer.anchor_y,
        shape_keys: layer
            .shape_keys
            .iter()
            .map(|key| crate::motion::looks::ShapeKey { time_ms: key.time_ms * moved.factor, ..key.clone() })
            .collect(),
        stop_keys: layer
            .stop_keys
            .iter()
            .map(|key| crate::motion::looks::StopsKey { time_ms: key.time_ms * moved.factor, ..key.clone() })
            .collect(),
        // A link names nodes of the main: the instance's mirrors of them, else it is left out.
        links: layer
            .links
            .iter()
            .filter_map(|link| Some(crate::motion::links::PropertyLink { source: map_node(link.source)?, ..link.clone() }))
            .collect(),
        style_links: Vec::new(),
        separated: layer.separated.clone(),
    }
}

/// How many instances on the board play the animation of main `main`.
pub fn instance_count(doc: &Document, main: Id) -> usize {
    doc.items.iter().filter(|item| components::instance(item).is_some_and(|instance| instance.main == main)).count()
}

#[cfg(test)]
mod tests;
