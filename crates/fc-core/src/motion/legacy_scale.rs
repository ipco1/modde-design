//! Settles Motion data written before the timeline had one Scale row.
//!
//! Scale is `scale_x` and `scale_y` (one unified row, one key per instant for both axes). Older files may also hold
//! keys, links and saved styles on the proportional `scale`, and may have separated the anchor point, which never
//! separates. [`Timeline::settle_legacy`] rewrites them when a file loads, so every row of the timeline shows them
//! and they look the same:
//!
//! - `scale` keys with no `scale_x`/`scale_y` keys are copied to both axes, easing included. This is exact.
//! - With keys on an axis too, the layer scaled by `scale × scale_x`. Each axis gets a key at every instant either
//!   track had, holding that product, with linear easing between them. The curve between two keys can differ a
//!   little from the old one when the easings differed.
//! - A link on `scale` becomes a link on both axes, and a link that follows `scale` follows `scale_x`.

use super::composition::{
    Composition, Key, KeyValue, MAX_SCALE, Property, PropertyTrack, SAME_INSTANT_MS, TimeLayer,
};
use super::links::PropertyLink;
use super::{Timeline, apply::CopiedTrack};
use crate::trash::{Trashed, TrashEntry};

/// The two axes the proportional scale stands for.
const SCALE_AXES: [Property; 2] = [Property::ScaleX, Property::ScaleY];

impl Timeline {
    /// Rewrites legacy Scale tracks, links and separated anchors in every composition and saved style.
    pub fn settle_legacy(&mut self) {
        for composition in &mut self.compositions {
            composition.settle_legacy();
        }
        for style in &mut self.saved_styles {
            style.tracks = expand_copied_tracks(std::mem::take(&mut style.tracks));
        }
    }
}

impl Composition {
    /// Rewrites legacy Scale tracks, links and separated anchors on every layer.
    pub fn settle_legacy(&mut self) {
        for layer in &mut self.layers {
            layer.settle_legacy();
        }
    }
}

impl TimeLayer {
    /// Rewrites this layer's legacy Scale track and links, and joins a separated anchor.
    pub fn settle_legacy(&mut self) {
        if let Some(position) = self.tracks.iter().position(|track| track.property == Property::Scale) {
            let proportional = self.tracks.remove(position);
            for axis in SCALE_AXES {
                fold_into_axis(self, &proportional, axis);
            }
        }
        self.tracks.retain(|track| !track.keys.is_empty());
        self.links = fold_links(std::mem::take(&mut self.links));
        self.separated.retain(|pair| pair.can_separate());
    }
}

/// Settles the Motion data of the entries in the trash, so a restored composition shows its Scale like the rest.
pub fn settle_trash(entries: &mut [TrashEntry]) {
    for entry in entries {
        match &mut entry.content {
            Trashed::Items(items) => {
                for placed in &mut items.compositions {
                    placed.composition.settle_legacy();
                }
                for trashed in &mut items.layers {
                    trashed.layers.iter_mut().for_each(TimeLayer::settle_legacy);
                }
            }
            Trashed::Composition(trashed) => trashed.composition.settle_legacy(),
            Trashed::Project(project) => {
                for board in &mut project.boards {
                    board.doc.timeline.settle_legacy();
                }
            }
        }
    }
}

/// Expands a track on the proportional `scale` into the same keys on both axes.
pub fn expand_copied_tracks(tracks: Vec<CopiedTrack>) -> Vec<CopiedTrack> {
    let mut expanded = Vec::with_capacity(tracks.len());
    for track in tracks {
        for property in track.property.axes() {
            expanded.push(CopiedTrack { property: *property, keys: track.keys.clone() });
        }
    }
    expanded
}

/// Puts the proportional track's keys on `axis` (see the module doc for the two cases).
fn fold_into_axis(layer: &mut TimeLayer, proportional: &PropertyTrack, axis: Property) {
    let has_axis_keys = layer.track(axis).is_some_and(|track| !track.keys.is_empty());
    if !has_axis_keys {
        let keys = proportional.keys.clone();
        layer.track_mut(axis).keys = keys;
        return;
    }
    let axis_track = layer.track(axis).cloned().unwrap_or(PropertyTrack { property: axis, keys: Vec::new() });
    let mut times: Vec<f32> = proportional.keys.iter().chain(&axis_track.keys).map(|key| key.time_ms).collect();
    times.sort_by(f32::total_cmp);
    times.dedup_by(|later, earlier| (*later - *earlier).abs() < SAME_INSTANT_MS);
    let product = |time_ms: f32| match (proportional.sample(time_ms), axis_track.sample(time_ms)) {
        (Some(KeyValue::Number(both)), Some(KeyValue::Number(one))) => (both * one).clamp(0.0, MAX_SCALE),
        _ => 1.0,
    };
    let folded = layer.track_mut(axis);
    folded.keys = times.iter().map(|time_ms| Key::new(*time_ms, KeyValue::Number(product(*time_ms)))).collect();
}

/// The links with the proportional `scale` replaced by the axes.
fn fold_links(links: Vec<PropertyLink>) -> Vec<PropertyLink> {
    let mut folded: Vec<PropertyLink> = Vec::with_capacity(links.len());
    for link in links {
        let source_property = match link.source_property {
            Property::Scale => Property::ScaleX,
            other => other,
        };
        for property in link.property.axes() {
            let is_taken = folded.iter().any(|existing| existing.property == *property);
            if !is_taken {
                folded.push(PropertyLink { property: *property, source_property, ..link.clone() });
            }
        }
    }
    folded
}
