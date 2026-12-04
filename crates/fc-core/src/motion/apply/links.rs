//! `motion_apply`'s property link operations (MO19.1, the pick whip on a property).

use super::{Result, Run, check_time};
use crate::design_tree::NodeRef;
use crate::motion::composition::{Key, KeyValue, Property};
use crate::motion::links::{self, MAX_LINK_FACTOR, PropertyLink};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Makes a property follow another layer's property (Motion: drag the pick whip from a property row onto another
/// layer's property): `value = source × multiplier + offset`, in the relative values keys hold (scale 1 = as
/// designed, opacity 1 = as designed, x/y/rotation 0 = as designed). The shadow's opacity following its object's
/// scale is `{"node": "Shadow", "property": "opacity", "source": "Card", "source_property": "scale"}`. The
/// property loses its keys while linked (they are removed here), and a loop (A follows B, B follows A) is
/// refused. Linking the same property again replaces the link. Only number properties link.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LinkSet {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// The node whose property follows.
    pub node: NodeRef,
    pub property: Property,
    /// The node whose layer is followed (it may be `node` itself).
    pub source: NodeRef,
    pub source_property: Property,
    /// Default 1.
    #[serde(default)]
    pub multiplier: Option<f32>,
    /// Added after the multiplier. Default 0.
    #[serde(default)]
    pub offset: Option<f32>,
}

/// Breaks a property's link (Motion: the link's unlink button). The value it had at `time_ms` stays as a key at
/// that time (MO19.1: the current value), unless `keep` is false, which leaves the property as designed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LinkRemove {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub node: NodeRef,
    pub property: Property,
    /// Composition time whose value is kept (the app: the playhead). Default 0.
    #[serde(default)]
    pub time_ms: Option<f32>,
    /// `false`: keep no key. Default `true`.
    #[serde(default)]
    pub keep: Option<bool>,
}

impl Run<'_> {
    pub(super) fn link_set(&mut self, set: &LinkSet) -> Result<()> {
        let index = self.composition(&set.composition)?;
        let frame = self.compositions[index].frame;
        let node = self.one_node(frame, &set.node, "node")?;
        let source = self.one_node(frame, &set.source, "source node")?;
        links::check_linkable(set.property)?;
        links::check_linkable(set.source_property)?;
        let multiplier = set.multiplier.unwrap_or(1.0);
        let offset = set.offset.unwrap_or(0.0);
        if ![multiplier, offset].iter().all(|number| number.is_finite() && number.abs() <= MAX_LINK_FACTOR) {
            return Err(format!("multiplier and offset are numbers within ±{MAX_LINK_FACTOR}"));
        }
        let composition = &mut self.compositions[index];
        if links::would_loop(&composition.layers, node, set.property, source, set.source_property) {
            return Err(format!(
                "{} can't follow {}: that one already follows it, so they would chase each other",
                set.property.name(),
                set.source_property.name()
            ));
        }
        let layer = composition.layer_mut(node);
        layer.tracks.retain(|track| track.property != set.property);
        layer.links.retain(|link| link.property != set.property);
        layer.links.push(PropertyLink {
            property: set.property,
            source,
            source_property: set.source_property,
            multiplier,
            offset,
        });
        Ok(())
    }

    pub(super) fn link_remove(&mut self, remove: &LinkRemove) -> Result<()> {
        let index = self.composition(&remove.composition)?;
        let frame = self.compositions[index].frame;
        let node = self.one_node(frame, &remove.node, "node")?;
        let time_ms = check_time(remove.time_ms.unwrap_or(0.0), "time_ms")?;
        let composition = &mut self.compositions[index];
        if !composition.layer(node).is_some_and(|layer| layer.is_linked(remove.property)) {
            return Err(format!("{} follows nothing on that node", remove.property.name()));
        }
        let value = links::value_at(composition, node, remove.property, time_ms);
        let layer = composition.layer_mut(node);
        layer.links.retain(|link| link.property != remove.property);
        if remove.keep.unwrap_or(true) {
            let layer_ms = time_ms - layer.offset_ms;
            layer.track_mut(remove.property).insert(Key::new(layer_ms, KeyValue::Number(value)));
        }
        Ok(())
    }
}
