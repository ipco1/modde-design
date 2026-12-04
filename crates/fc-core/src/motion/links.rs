//! Linked properties (spec MO19.1, After Effects' pick whip): a property takes its value from another layer's
//! property (or another property of the same layer) instead of having keys: `value = source × multiplier +
//! offset`. Values are the relative ones keys hold (see `composition.rs`), so "opacity follows scale" reads the
//! scale factor.
//!
//! - **No loops.** `A ← B` is refused when `B` follows `A`, however far along the chain.
//! - **No keys while linked.** `keys_set` and the styles refuse a linked property; `link_remove` unlinks and leaves
//!   the value it had at the playhead as a key (the criterion MO19.1 leaves open).
//! - Only numbers link; `fill` takes colours.

use super::composition::{Composition, KeyValue, Property, TimeLayer};
use crate::model::Id;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How far a chain of links is followed (a corrupt file's loop stops here).
pub const MAX_LINK_DEPTH: usize = 16;
/// The largest multiplier and offset a link takes.
pub const MAX_LINK_FACTOR: f32 = 100_000.0;

/// `property` of the layer follows `source_property` of `source`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PropertyLink {
    pub property: Property,
    /// The node whose layer is followed (it may be the node itself).
    pub source: Id,
    pub source_property: Property,
    /// Default 1.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub multiplier: f32,
    /// Added after the multiplier. Default 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offset: f32,
}

fn one() -> f32 {
    1.0
}

fn is_one(value: &f32) -> bool {
    *value == 1.0
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

/// The value `property` of `layer` takes at composition time `time_ms` through its link; `None` when it has none.
pub fn linked_value(layers: &[TimeLayer], layer: &TimeLayer, property: Property, time_ms: f32, depth: usize) -> Option<f32> {
    let link = layer.links.iter().find(|link| link.property == property)?;
    // A source with no layer has no keys: it is as designed.
    let value = match layers.iter().find(|candidate| candidate.node == link.source) {
        Some(source) => value_of(layers, source, link.source_property, time_ms, depth + 1),
        None => link.source_property.identity().unwrap_or(0.0),
    };
    Some(value * link.multiplier + link.offset)
}

/// What `property` of `layer` is at composition time `time_ms`: its link, else its keys, else the identity.
pub fn value_of(layers: &[TimeLayer], layer: &TimeLayer, property: Property, time_ms: f32, depth: usize) -> f32 {
    let identity = property.identity().unwrap_or(0.0);
    if depth > MAX_LINK_DEPTH {
        return identity;
    }
    if let Some(value) = linked_value(layers, layer, property, time_ms, depth) {
        return value;
    }
    match layer.track(property).and_then(|track| track.sample(time_ms - layer.offset_ms)) {
        Some(KeyValue::Number(number)) => number,
        _ => identity,
    }
}

/// The value of `property` of `node` in `composition` at `time_ms`, following links (a linked property's shown
/// value, and what `link_remove` keeps).
pub fn value_at(composition: &Composition, node: Id, property: Property, time_ms: f32) -> f32 {
    let Some(layer) = composition.layer(node) else { return property.identity().unwrap_or(0.0) };
    value_of(&composition.layers, layer, property, time_ms, 0)
}

/// Whether linking `node`'s `property` to `source`'s `source_property` would close a loop.
pub fn would_loop(layers: &[TimeLayer], node: Id, property: Property, source: Id, source_property: Property) -> bool {
    let (mut at, mut at_property) = (source, source_property);
    for _ in 0..=MAX_LINK_DEPTH {
        if at == node && at_property == property {
            return true;
        }
        let next = layers
            .iter()
            .find(|layer| layer.node == at)
            .and_then(|layer| layer.links.iter().find(|link| link.property == at_property));
        match next {
            Some(link) => (at, at_property) = (link.source, link.source_property),
            None => return false,
        }
    }
    true
}

/// Why `property` can't be linked or followed, if so.
pub fn check_linkable(property: Property) -> Result<(), String> {
    if property == Property::Scale {
        return Err("scale is two properties: link scale_x and scale_y".into());
    }
    if property.takes_color() {
        return Err(format!("{} takes colours; only number properties link", property.name()));
    }
    Ok(())
}
