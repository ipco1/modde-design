//! `motion_apply`'s saved style operations (MO15.3 linked or detached, MO15.4 save a style).

use super::{CopiedTrack, Result, Run, check_time};
use crate::design_tree::NodeRef;
use crate::motion::composition::SAME_INSTANT_MS;
use crate::motion::read;
use crate::motion::saved_styles::{MAX_SAVED_STYLES, MAX_STYLE_NAME_CHARS, SavedStyle, StyleLink};
use crate::motion::composition::Property;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Saves the keys of one node as a named animation style of the board (Motion: the quick animation menu's "Save
/// selection as style…"): the keys in the time range (and of the properties given), times counted from the first.
/// Values stay relative to the design, so the style works on any node. Saving under a name that exists needs
/// `replace: true`, and then every layer that was given the old style *linked* gets its keys of that style
/// rewritten with the new ones (MO15.3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SavedStyleSave {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// The node whose keys are saved (one).
    pub node: NodeRef,
    /// The style's name, unique on the board (case-insensitive).
    pub name: String,
    /// Only these properties' keys. Default: every property with keys in the range.
    #[serde(default)]
    pub properties: Option<Vec<Property>>,
    /// Only keys at or after this composition time.
    #[serde(default)]
    pub start_ms: Option<f32>,
    /// Only keys at or before this composition time.
    #[serde(default)]
    pub end_ms: Option<f32>,
    /// Overwrite a style of that name (and update the layers linked to it). Default false.
    #[serde(default)]
    pub replace: Option<bool>,
}

/// Gives nodes a saved style's keys (Motion: a saved style in the quick animation menu). With `linked: true` each
/// layer remembers the style and follows it when it is saved again with `replace`; the default is detached, plain
/// keys (MO15.3). `start_ms` is where the style's first key lands (default: the playhead's 0); each next node
/// starts `stagger_ms` later.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SavedStyleApply {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    /// The saved style's name.
    pub name: String,
    #[serde(default)]
    pub start_ms: Option<f32>,
    #[serde(default)]
    pub stagger_ms: Option<f32>,
    /// Keep the layers following the style. Default false.
    #[serde(default)]
    pub linked: Option<bool>,
}

/// Deletes a saved style (Motion: the style's menu). Layers linked to it keep their keys and are detached.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SavedStyleDelete {
    pub name: String,
}

/// Detaches layers from the saved styles they follow (Motion: the Layer section's "Detach style"): the keys stay,
/// later changes of the style don't reach them. `name`: only that style; default: every style.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SavedStyleDetach {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    #[serde(default)]
    pub name: Option<String>,
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl Run<'_> {
    fn saved_style_index(&self, name: &str) -> Result<usize> {
        self.saved_styles
            .iter()
            .position(|style| same_name(&style.name, name))
            .ok_or_else(|| format!("no saved style named \"{name}\"; timeline_read lists them"))
    }

    pub(super) fn saved_style_save(&mut self, save: &SavedStyleSave) -> Result<()> {
        let name = save.name.trim().to_owned();
        if name.is_empty() || name.chars().count() > MAX_STYLE_NAME_CHARS {
            return Err(format!("a style's name has 1 to {MAX_STYLE_NAME_CHARS} characters"));
        }
        let existing = self.saved_styles.iter().position(|style| same_name(&style.name, &name));
        if existing.is_some() && save.replace != Some(true) {
            return Err(format!("a style named \"{name}\" exists; pass replace: true to overwrite it"));
        }
        if existing.is_none() && self.saved_styles.len() >= MAX_SAVED_STYLES {
            return Err(format!("a board keeps at most {MAX_SAVED_STYLES} saved styles"));
        }
        let index = self.composition(&save.composition)?;
        let frame = self.compositions[index].frame;
        let node = self.one_node(frame, &save.node, "node")?;
        let start = save.start_ms.map(|time| check_time(time, "start_ms")).transpose()?;
        let end = save.end_ms.map(|time| check_time(time, "end_ms")).transpose()?;
        let Some(layer) = self.compositions[index].layer(node) else { return Err("that node has no keys".into()) };
        let is_in_range = |time_ms: f32| start.is_none_or(|start| time_ms >= start) && end.is_none_or(|end| time_ms <= end);
        let mut tracks: Vec<CopiedTrack> = Vec::new();
        for track in &layer.tracks {
            let is_listed = |wanted: &Vec<Property>| wanted.iter().any(|property| property.covers(track.property));
            let wanted = save.properties.as_ref().is_none_or(is_listed);
            let keys: Vec<_> =
                track.keys.iter().filter(|key| is_in_range(key.time_ms + layer.offset_ms)).cloned().collect();
            if wanted && !keys.is_empty() {
                tracks.push(CopiedTrack { property: track.property, keys: read::key_views(&keys, layer.offset_ms) });
            }
        }
        let first = tracks.iter().flat_map(|track| track.keys.iter().map(|key| key.time_ms)).fold(f32::INFINITY, f32::min);
        if tracks.is_empty() {
            return Err("no keys of that node in that range to save as a style".into());
        }
        for key in tracks.iter_mut().flat_map(|track| track.keys.iter_mut()) {
            key.time_ms = (key.time_ms - first).max(0.0);
        }
        let style = SavedStyle { name, tracks };
        match existing {
            None => self.saved_styles.push(style),
            Some(position) => {
                let old = std::mem::replace(&mut self.saved_styles[position], style.clone());
                self.rewrite_linked(&old, &style)?;
            }
        }
        Ok(())
    }

    /// Replaces the keys `old` wrote on every layer linked to it with `new`'s, where each was written.
    fn rewrite_linked(&mut self, old: &SavedStyle, new: &SavedStyle) -> Result<()> {
        let mut jobs = Vec::new();
        for (index, composition) in self.compositions.iter().enumerate() {
            for layer in &composition.layers {
                for link in layer.style_links.iter().filter(|link| same_name(&link.style, &old.name)) {
                    jobs.push((index, layer.node, link.start_ms));
                }
            }
        }
        for (index, node, start_ms) in jobs {
            let layer = self.compositions[index].layer_mut(node);
            let offset_ms = layer.offset_ms;
            for old_track in &old.tracks {
                let track = layer.track_mut(old_track.property);
                for key in &old_track.keys {
                    let at = start_ms + key.time_ms - offset_ms;
                    track.keys.retain(|existing| (existing.time_ms - at).abs() >= SAME_INSTANT_MS);
                }
            }
            layer.tracks.retain(|track| !track.keys.is_empty());
            self.write_keys(index, &[node], start_ms, 0.0, &new.tracks)?;
        }
        Ok(())
    }

    pub(super) fn saved_style_apply(&mut self, apply: &SavedStyleApply) -> Result<()> {
        let style = self.saved_styles[self.saved_style_index(&apply.name)?].clone();
        let (index, nodes) = self.nodes(&apply.composition, &apply.nodes)?;
        let start_ms = check_time(apply.start_ms.unwrap_or(0.0), "start_ms")?;
        let stagger_ms = check_time(apply.stagger_ms.unwrap_or(0.0), "stagger_ms")?;
        self.write_keys(index, &nodes, start_ms, stagger_ms, &style.tracks)?;
        if apply.linked == Some(true) {
            for (position, node) in nodes.iter().enumerate() {
                let at = start_ms + stagger_ms * position as f32;
                let layer = self.compositions[index].layer_mut(*node);
                let is_known = layer
                    .style_links
                    .iter()
                    .any(|link| same_name(&link.style, &style.name) && (link.start_ms - at).abs() < SAME_INSTANT_MS);
                if !is_known {
                    layer.style_links.push(StyleLink { style: style.name.clone(), start_ms: at });
                }
            }
        }
        Ok(())
    }

    pub(super) fn saved_style_delete(&mut self, delete: &SavedStyleDelete) -> Result<()> {
        let index = self.saved_style_index(&delete.name)?;
        let removed = self.saved_styles.remove(index);
        for composition in &mut self.compositions {
            for layer in &mut composition.layers {
                layer.style_links.retain(|link| !same_name(&link.style, &removed.name));
            }
        }
        Ok(())
    }

    pub(super) fn saved_style_detach(&mut self, detach: &SavedStyleDetach) -> Result<()> {
        let (index, nodes) = self.nodes(&detach.composition, &detach.nodes)?;
        for node in nodes {
            let Some(layer) = self.compositions[index].layers.iter_mut().find(|layer| layer.node == node) else {
                continue;
            };
            layer.style_links.retain(|link| detach.name.as_deref().is_some_and(|name| !same_name(&link.style, name)));
        }
        Ok(())
    }
}
