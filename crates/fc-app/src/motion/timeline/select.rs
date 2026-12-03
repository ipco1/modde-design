//! What a click, a name or a marquee selects in the timeline (MO10.3, MO9.3, MO8.6): the keys of a property, group
//! or layer, the keys at one instant, and ranges and steps of layers. Pure functions of the rows and the
//! composition; the rows and the shortcuts apply the result.

use super::super::edit::KeyRef;
use super::rows::Row;
use fc_core::Id;
use fc_core::motion::composition::{Composition, Property, SAME_INSTANT_MS};
use std::collections::HashSet;

/// Every key of `properties` on `node`'s layer, in composition time.
pub fn keys_of(composition: &Composition, node: Id, properties: &[Property]) -> Vec<KeyRef> {
    let Some(layer) = composition.layer(node) else { return Vec::new() };
    let tracks = layer.tracks.iter().filter(|track| properties.contains(&track.property));
    tracks
        .flat_map(|track| {
            let property = track.property;
            track.keys.iter().map(move |key| KeyRef { node, property, time_ms: key.time_ms + layer.offset_ms })
        })
        .collect()
}

/// The keys of `properties` on `node`'s layer at composition time `time_ms` (a summary row's diamond stands for them
/// all).
pub fn keys_at(composition: &Composition, node: Id, properties: &[Property], time_ms: f32) -> Vec<KeyRef> {
    let mut keys = keys_of(composition, node, properties);
    keys.retain(|key| (key.time_ms - time_ms).abs() < SAME_INSTANT_MS);
    keys
}

/// A key as a set member: its layer, property and time to the millisecond.
fn identity(key: &KeyRef) -> (Id, Property, i64) {
    (key.node, key.property, key.time_ms.round() as i64)
}

/// `base` and `added`, each key once, in that order.
pub fn union(base: &[KeyRef], added: &[KeyRef]) -> Vec<KeyRef> {
    let mut seen: HashSet<(Id, Property, i64)> = HashSet::with_capacity(base.len() + added.len());
    base.iter().chain(added).filter(|key| seen.insert(identity(key))).copied().collect()
}

/// Shift or Ctrl+click on `keys`: all of them leave the selection when all are in it, else they join it.
pub fn toggle(selected: &[KeyRef], keys: &[KeyRef]) -> Vec<KeyRef> {
    let present: HashSet<(Id, Property, i64)> = selected.iter().map(identity).collect();
    if keys.iter().all(|key| present.contains(&identity(key))) {
        let leaving: HashSet<(Id, Property, i64)> = keys.iter().map(identity).collect();
        return selected.iter().filter(|key| !leaving.contains(&identity(key))).copied().collect();
    }
    union(selected, keys)
}

/// The layers from `anchor` to `node` in the rows' order, both included (Shift+click, MO8.6); just `node` when the
/// anchor isn't a shown layer.
pub fn layer_range(rows: &[Row], anchor: Id, node: Id) -> Vec<Id> {
    let layers: Vec<Id> = layer_rows(rows).collect();
    let (Some(from), Some(to)) = (layers.iter().position(|id| *id == anchor), layers.iter().position(|id| *id == node))
    else {
        return vec![node];
    };
    layers[from.min(to)..=from.max(to)].to_vec()
}

fn layer_rows(rows: &[Row]) -> impl Iterator<Item = Id> + '_ {
    rows.iter().filter_map(|row| match row {
        Row::Layer { node, .. } => Some(*node),
        Row::Property { .. } | Row::Group { .. } => None,
    })
}

/// The layer `step` rows below (positive) or above (negative) the last selected layer in the rows, for Ctrl+Down and
/// Ctrl+Up; the first layer when nothing is selected, and `None` past the ends.
pub fn layer_step(rows: &[Row], selected: &[Id], step: isize) -> Option<Id> {
    let layers: Vec<Id> = layer_rows(rows).collect();
    let current = layers.iter().rposition(|id| selected.contains(id));
    let next = match current {
        Some(current) => current.checked_add_signed(step)?,
        None => 0,
    };
    layers.get(next).copied()
}
