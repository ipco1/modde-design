//! `motion_apply`'s marker, work area and render range operations (MO13.1, MO13.2, MO23.2): add, change and
//! delete markers, set or clear the work area, change what a render queue item renders.

use super::{MAX_NAME_CHARS, Result, Run, check_time};
use crate::design_tree::NodeRef;
use crate::motion::composition::{MAX_DURATION_MS, SAME_INSTANT_MS};
use crate::motion::markers::{
    MAX_MARKERS, MAX_NOTE_CHARS, MIN_SPAN_MS, Marker, MarkerColor, MarkerRef, RangeInput, TimeSpan,
};
use crate::motion::output::{self, ExportFormat};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Adds a marker (Motion: `*` at the playhead, the ruler menu's Add marker, or the marker button; a layer
/// marker from the layer bar's menu). A composition marker sits on the time ruler; with `layer` it sits on that
/// node's bar and moves with it. Name it to use it later by name (`work_area_set`, a render range). Returns its
/// id in `parts`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MarkerAdd {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// Composition time it marks (the app: the playhead).
    pub time_ms: f32,
    /// Its name, such as `"Intro end"`. Default: none (a beat).
    #[serde(default)]
    pub name: Option<String>,
    /// How long it lasts (a span such as the loop). Default 0, an instant.
    #[serde(default)]
    pub duration_ms: Option<f32>,
    /// `gray` (default), `blue`, `purple`, `green`, `yellow` or `pink`.
    #[serde(default)]
    pub color: Option<MarkerColor>,
    #[serde(default)]
    pub note: Option<String>,
    /// The node whose layer bar it goes on (one node). Default: the composition's ruler.
    #[serde(default)]
    pub layer: Option<NodeRef>,
    /// The new marker's id, if the caller picks it (unique in the composition). Default: the next free one.
    #[serde(default)]
    pub id: Option<u64>,
}

/// Changes a marker (Motion: drag it on the ruler or the bar, or edit it in its popover). Fields left out stay;
/// `time_ms` is composition time, also for a layer marker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MarkerUpdate {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// The marker: its name (when one marker has it) or its id.
    pub marker: MarkerRef,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub time_ms: Option<f32>,
    /// 0 makes it an instant again.
    #[serde(default)]
    pub duration_ms: Option<f32>,
    #[serde(default)]
    pub color: Option<MarkerColor>,
    #[serde(default)]
    pub note: Option<String>,
}

/// Deletes markers (Motion: Delete marker in its popover or menu). A render queue item that renders between
/// one of them and another then reports the deleted marker instead of rendering.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MarkerDelete {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub markers: Vec<MarkerRef>,
}

/// Sets the work area: the stretch playback and its loop stay inside, and that a render can use (Motion: `B` and
/// `N` set its start and end at the playhead, or drag its handles on the ruler; the marker menu's "Work area to
/// this span"). Give times (`start_ms`, `end_ms`), markers (`from_marker`, `to_marker`, by name or id), a marker
/// with a duration (`marker`: its span), or `clear: true`. An end left out stays (or is the composition's end);
/// a start left out stays (or is 0). A start past the end moves the end to the composition's end, an end before
/// the start moves the start to 0, as After Effects' B and N do.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WorkAreaSet {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    #[serde(default)]
    pub start_ms: Option<f32>,
    #[serde(default)]
    pub end_ms: Option<f32>,
    /// The start at this marker's time.
    #[serde(default)]
    pub from_marker: Option<MarkerRef>,
    /// The end at this marker's time.
    #[serde(default)]
    pub to_marker: Option<MarkerRef>,
    /// The work area becomes this marker's span (a marker with a duration).
    #[serde(default)]
    pub marker: Option<MarkerRef>,
    /// `true` removes the work area: playback and renders use the whole composition.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clear: bool,
}

/// Changes a render queue item (Motion: its row's Render settings range menu, its format and resolution): what it
/// renders (`range`: `"whole"`, `"work_area"`, `{"from_marker": "Intro end", "to_marker": "Loop end"}` or
/// `{"start_ms": 600, "end_ms": 1800}`), its format, its scale.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderQueueUpdate {
    /// The item's id (`render_queue_add` gave it).
    pub id: u64,
    #[serde(default)]
    pub range: Option<RangeInput>,
    #[serde(default)]
    pub format: Option<ExportFormat>,
    #[serde(default)]
    pub scale: Option<f32>,
    /// Motion blur for this item only (MO23.2): `true` or `false` replaces the composition's switch for this
    /// render; `null` goes back to following it. Layers still need their own switch on.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub has_motion_blur: Option<Option<bool>>,
}

impl Run<'_> {
    pub(super) fn marker_add(&mut self, add: &MarkerAdd) -> Result<()> {
        let index = self.composition(&add.composition)?;
        let layer = match &add.layer {
            Some(reference) => Some(self.one_node(self.compositions[index].frame, reference, "layer marker's layer")?),
            None => None,
        };
        let time_ms = check_time(add.time_ms, "time_ms")?;
        let composition = &mut self.compositions[index];
        if composition.markers.len() >= MAX_MARKERS {
            return Err(format!("a composition holds at most {MAX_MARKERS} markers"));
        }
        let next_free = composition.markers.iter().map(|marker| marker.id).max().map_or(1, |id| id.saturating_add(1));
        let id = add.id.unwrap_or(next_free);
        if composition.markers.iter().any(|marker| marker.id == id) {
            return Err(format!("marker {id} already exists"));
        }
        let offset_ms = layer.and_then(|node| composition.layer(node)).map_or(0.0, |layer| layer.offset_ms);
        let marker = Marker {
            id,
            time_ms: time_ms - offset_ms,
            duration_ms: add.duration_ms.map(check_duration).transpose()?.unwrap_or(0.0),
            name: add.name.as_deref().map(check_name).transpose()?.unwrap_or_default(),
            color: add.color.unwrap_or_default(),
            note: add.note.as_deref().map(check_note).transpose()?.unwrap_or_default(),
            layer,
        };
        composition.markers.push(marker);
        self.parts.push(id);
        Ok(())
    }

    pub(super) fn marker_update(&mut self, update: &MarkerUpdate) -> Result<()> {
        let index = self.composition(&update.composition)?;
        let composition = &mut self.compositions[index];
        let id = composition.marker(&update.marker)?.id;
        let time_ms = update.time_ms.map(|time| check_time(time, "time_ms")).transpose()?;
        let duration_ms = update.duration_ms.map(check_duration).transpose()?;
        let name = update.name.as_deref().map(check_name).transpose()?;
        let note = update.note.as_deref().map(check_note).transpose()?;
        let Some(position) = composition.markers.iter().position(|marker| marker.id == id) else {
            return Err(format!("marker {id} does not exist"));
        };
        let layer = composition.markers[position].layer.and_then(|node| composition.layer(node));
        let offset_ms = layer.map_or(0.0, |layer| layer.offset_ms);
        let marker = &mut composition.markers[position];
        if let Some(time_ms) = time_ms {
            marker.time_ms = time_ms - offset_ms;
        }
        if let Some(duration_ms) = duration_ms {
            marker.duration_ms = duration_ms;
        }
        if let Some(name) = name {
            marker.name = name;
        }
        if let Some(color) = update.color {
            marker.color = color;
        }
        if let Some(note) = note {
            marker.note = note;
        }
        Ok(())
    }

    pub(super) fn marker_delete(&mut self, delete: &MarkerDelete) -> Result<()> {
        let index = self.composition(&delete.composition)?;
        let composition = &mut self.compositions[index];
        if delete.markers.is_empty() {
            return Err("name at least one marker in `markers`".into());
        }
        let ids: Vec<u64> = delete
            .markers
            .iter()
            .map(|reference| composition.marker(reference).map(|marker| marker.id))
            .collect::<Result<_>>()?;
        composition.markers.retain(|marker| !ids.contains(&marker.id));
        Ok(())
    }

    pub(super) fn work_area_set(&mut self, set: &WorkAreaSet) -> Result<()> {
        let index = self.composition(&set.composition)?;
        let composition = &mut self.compositions[index];
        let has_start = set.start_ms.is_some() || set.from_marker.is_some();
        let has_ends = has_start || set.end_ms.is_some() || set.to_marker.is_some();
        let has_bounds = has_ends || set.marker.is_some();
        if set.clear {
            if has_bounds {
                return Err("clear removes the work area; leave out its start and end".into());
            }
            composition.work_area = None;
            return Ok(());
        }
        if !has_bounds {
            return Err("give start_ms, end_ms, from_marker, to_marker, marker or clear".into());
        }
        if set.start_ms.is_some() && set.from_marker.is_some() {
            return Err("give start_ms or from_marker, not both".into());
        }
        if set.end_ms.is_some() && set.to_marker.is_some() {
            return Err("give end_ms or to_marker, not both".into());
        }
        let span_marker = match &set.marker {
            Some(reference) => {
                if has_ends {
                    return Err("marker sets both ends; leave out the other fields".into());
                }
                let marker = composition.marker(reference)?;
                if marker.duration_ms < MIN_SPAN_MS {
                    return Err(format!("marker `{}` has no duration; give from_marker and to_marker", marker.name));
                }
                let start_ms = composition.marker_time_ms(marker);
                Some(TimeSpan { start_ms, end_ms: start_ms + marker.duration_ms })
            }
            None => None,
        };
        let marker_time = |reference: &Option<MarkerRef>| -> Result<Option<f32>> {
            match reference {
                Some(reference) => Ok(Some(composition.marker_time_ms(composition.marker(reference)?))),
                None => Ok(None),
            }
        };
        let start_ms = set.start_ms.map(|time| check_time(time, "start_ms")).transpose()?;
        let end_ms = set.end_ms.map(|time| check_time(time, "end_ms")).transpose()?;
        let new_start = start_ms.or(marker_time(&set.from_marker)?);
        let new_end = end_ms.or(marker_time(&set.to_marker)?);
        let current = composition.work_area.unwrap_or(TimeSpan { start_ms: 0.0, end_ms: composition.duration_ms });
        let mut span = span_marker.unwrap_or(TimeSpan {
            start_ms: new_start.unwrap_or(current.start_ms),
            end_ms: new_end.unwrap_or(current.end_ms),
        });
        if span.end_ms - span.start_ms < MIN_SPAN_MS {
            match (new_start.is_some(), new_end.is_some()) {
                // B past the end: the end goes to the composition's end.
                (true, false) => span.end_ms = composition.duration_ms,
                // N before the start: the start goes to 0.
                (false, true) => span.start_ms = 0.0,
                _ => {}
            }
        }
        if span.end_ms - span.start_ms < MIN_SPAN_MS {
            return Err(format!(
                "the work area needs its end after its start ({:.0} to {:.0} ms)",
                span.start_ms, span.end_ms
            ));
        }
        composition.work_area = Some(span);
        Ok(())
    }

    pub(super) fn render_queue_update(&mut self, update: &RenderQueueUpdate) -> Result<()> {
        let Some(position) = self.render_queue.iter().position(|item| item.id == update.id) else {
            return Err(format!("render queue item {} does not exist", update.id));
        };
        // The item names its composition by `Composition::id`, so a frame's second composition is found too.
        let composition_id = self.render_queue[position].composition;
        if let Some(range) = &update.range {
            let composition = self
                .compositions
                .iter()
                .find(|composition| composition.id() == composition_id)
                .ok_or("the item's composition is missing")?;
            self.render_queue[position].range = range.resolve(composition)?;
        }
        if let Some(scale) = update.scale {
            self.render_queue[position].scale = output::check_scale(scale)?;
        }
        if let Some(format) = update.format {
            self.render_queue[position].format = format;
        }
        if let Some(has_motion_blur) = update.has_motion_blur {
            self.render_queue[position].has_motion_blur = has_motion_blur;
        }
        Ok(())
    }

}

fn check_name(name: &str) -> Result<String> {
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(format!("a marker name has at most {MAX_NAME_CHARS} characters"));
    }
    Ok(name.trim().to_owned())
}

fn check_note(note: &str) -> Result<String> {
    if note.chars().count() > MAX_NOTE_CHARS {
        return Err(format!("a marker note has at most {MAX_NOTE_CHARS} characters"));
    }
    Ok(note.to_owned())
}

fn check_duration(duration_ms: f32) -> Result<f32> {
    if !duration_ms.is_finite() || !(0.0..=MAX_DURATION_MS).contains(&duration_ms) {
        return Err(format!("a marker's duration_ms goes from 0 to {MAX_DURATION_MS}"));
    }
    // A duration shorter than an instant is an instant.
    Ok(if duration_ms < SAME_INSTANT_MS { 0.0 } else { duration_ms })
}
