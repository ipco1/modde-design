//! Project timing (spec MO11.6, MO16.3): **duration** and **easing** variables, kinds of the project's variables
//! (`variables.rs`) with modes like the colours (a `Standard` and a `Reduced` mode), and the keys that follow them.
//!
//! - A key's **easing** may name an easing variable (`"easing": "$smooth"`, `Key::easing_variable`): the segment
//!   from the key to the next one takes the variable's curve. A saved easing (MO11.6, the easing menu's "Save as
//!   easing…") is an easing variable.
//! - A key's **length** may name a duration variable (`"length_ms": "$fast"`, `Key::length_variable`): the segment
//!   from the key to the next one lasts the variable's milliseconds. When the length changes, the segment's end key
//!   moves; on that layer every key after it moves by the same amount and the keys inside it (on other tracks)
//!   stretch with it, so the layer's motion keeps its shape. A composition that ended with its last key keeps
//!   ending with it (MOA4's 150 ms hover becomes a 200 ms composition); a longer one keeps its length.
//! - `animate` and `variant_transition` take `"$fast"` as `duration_ms` and `"$smooth"` as `easing`: they write
//!   keys bound to them.
//!
//! Like bound colours, [`resolve`] writes the variables' current values into the keys after every board command,
//! every Motion command and every change of variables or modes, in the mode of the composition's frame, so
//! evaluation needs no palette. It changes nothing when the keys already agree (it runs often). A variable that was
//! removed leaves the keys as they were.
//!
//! Values: a duration is a number of milliseconds; an easing is a text: a preset name (`ease_out`), a CSS curve
//! (`cubic-bezier(0.2, 0, 0, 1)`) or a spring (`spring(0.4)`), parsed by [`parse_easing`].

use super::composition::{Composition, Key, MAX_TIME_MS, PropertyTrack, SAME_INSTANT_MS, TimeLayer};
use super::easing::{Easing, EasingPreset, Spring, SpringEasing, Steps, StepsEasing};
use crate::model::Document;
use crate::variables::{self, Palette, VariableKind, VariableValue};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The longest a duration variable may be (one hour, a composition's cap).
pub const MAX_DURATION_VALUE_MS: f32 = super::composition::MAX_DURATION_MS;

/// An easing, or an easing variable whose curve the keys follow (`"$smooth"`).
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum EasingValue {
    Easing(Easing),
    /// `"$smooth"`: a project easing variable.
    Variable(String),
}

impl<'de> Deserialize<'de> for EasingValue {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        if let Some(text) = value.as_str()
            && text.trim_start().starts_with('$')
        {
            return Ok(EasingValue::Variable(text.trim().to_owned()));
        }
        let error = match Easing::deserialize(&value) {
            Ok(easing) => return Ok(EasingValue::Easing(easing)),
            Err(error) => error,
        };
        // An easing variable's spelling (`cubic-bezier(0.2, 0, 0, 1)`, `spring(0.3)`, `ease-out`) works here too, so
        // a curve copied from a variable or from CSS needs no rewriting.
        if let Some(text) = value.as_str()
            && let Ok(easing) = parse_easing(text)
        {
            return Ok(EasingValue::Easing(easing));
        }
        Err(serde::de::Error::custom(format!(
            "{error}, the same as text (\"cubic-bezier(0.2, 0, 0, 1)\", \"spring(0.3)\"), or an easing variable such \
             as \"$smooth\""
        )))
    }
}

impl From<Easing> for EasingValue {
    fn from(easing: Easing) -> Self {
        EasingValue::Easing(easing)
    }
}

/// A length in milliseconds, or a duration variable it follows (`"$fast"`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum DurationValue {
    Ms(f32),
    /// `"$fast"`: a project duration variable.
    Variable(String),
}

impl From<f32> for DurationValue {
    fn from(duration_ms: f32) -> Self {
        DurationValue::Ms(duration_ms)
    }
}

/// The variable a `"$name"` names, without the `$`, if it is a variable of `kind`.
pub fn timing_variable(palette: &Palette, reference: &str, kind: VariableKind) -> Result<String, String> {
    let variable = palette.get(reference).map_err(|error| error.0)?;
    if variable.kind != kind {
        let wanted = kind_name(kind);
        let found = kind_name(variable.kind);
        return Err(format!("`${}` is a {found} variable, not a {wanted} one", variable.name));
    }
    Ok(variable.name.clone())
}

fn kind_name(kind: VariableKind) -> &'static str {
    match kind {
        VariableKind::Duration => "duration",
        VariableKind::Easing => "easing",
        VariableKind::Color => "colour",
        VariableKind::Number => "number",
        VariableKind::String => "string",
        VariableKind::Boolean => "boolean",
    }
}

/// The easing `value` stands for in the modes `chain`, with the variable it names (if any).
pub fn easing_of(palette: &Palette, chain: &[String], value: &EasingValue) -> Result<(Easing, Option<String>), String> {
    match value {
        EasingValue::Easing(easing) => {
            easing.sides()?;
            Ok((*easing, None))
        }
        EasingValue::Variable(reference) => {
            let name = timing_variable(palette, reference, VariableKind::Easing)?;
            let easing = variable_easing(palette, chain, &name)
                .ok_or_else(|| format!("`${name}` has no easing in this frame's mode"))?;
            Ok((easing, Some(name)))
        }
    }
}

/// The milliseconds `value` stands for in the modes `chain`, with the variable it names (if any).
pub fn duration_of(
    palette: &Palette,
    chain: &[String],
    value: &DurationValue,
) -> Result<(f32, Option<String>), String> {
    match value {
        DurationValue::Ms(duration_ms) => Ok((*duration_ms, None)),
        DurationValue::Variable(reference) => {
            let name = timing_variable(palette, reference, VariableKind::Duration)?;
            let duration_ms = variable_duration(palette, chain, &name)
                .ok_or_else(|| format!("`${name}` has no duration in this frame's mode"))?;
            Ok((duration_ms, Some(name)))
        }
    }
}

fn modes(chain: &[String]) -> Vec<&str> {
    chain.iter().map(String::as_str).collect()
}

fn variable_easing(palette: &Palette, chain: &[String], name: &str) -> Option<Easing> {
    match palette.value(name, &modes(chain))? {
        VariableValue::Text(text) => parse_easing(text).ok(),
        VariableValue::Number(_) | VariableValue::Bool(_) => None,
    }
}

fn variable_duration(palette: &Palette, chain: &[String], name: &str) -> Option<f32> {
    let duration_ms = variables::number_of(palette.value(name, &modes(chain))?)?;
    duration_ms.is_finite().then(|| duration_ms.clamp(SAME_INSTANT_MS, MAX_DURATION_VALUE_MS))
}

/// An easing variable's text: a preset name (`ease_out`, `ease-out`), `cubic-bezier(x1, y1, x2, y2)` or
/// `spring(bounce)`.
pub fn parse_easing(text: &str) -> Result<Easing, String> {
    let text = text.trim();
    let forms = "an easing is a preset name (ease_out), cubic-bezier(x1, y1, x2, y2), spring(0.3) or steps(4, end)";
    let numbers = |inner: &str| -> Option<Vec<f32>> {
        inner.split(',').map(|part| part.trim().parse::<f32>().ok().filter(|number| number.is_finite())).collect()
    };
    let easing = if let Some(inner) = text.strip_prefix("cubic-bezier(").and_then(|rest| rest.strip_suffix(')')) {
        match numbers(inner).as_deref() {
            Some([x1, y1, x2, y2]) => Easing::Curve([*x1, *y1, *x2, *y2]),
            _ => return Err(forms.into()),
        }
    } else if let Some(inner) = text.strip_prefix("spring(").and_then(|rest| rest.strip_suffix(')')) {
        match numbers(inner).as_deref() {
            Some([bounce]) => Easing::Spring(SpringEasing { spring: Spring { bounce: *bounce } }),
            _ => return Err(forms.into()),
        }
    } else if let Some(inner) = text.strip_prefix("steps(").and_then(|rest| rest.strip_suffix(')')) {
        // CSS: `steps(4)` and `steps(4, end)` jump at the end of each step, `steps(4, start)` at its start.
        let (count, edge) = inner.split_once(',').map_or((inner, "end"), |(count, edge)| (count, edge.trim()));
        let count = count.trim().parse::<u32>().map_err(|_| forms.to_owned())?;
        match edge {
            "start" | "end" => Easing::Steps(StepsEasing { steps: Steps { count, start: edge == "start" } }),
            _ => return Err(forms.into()),
        }
    } else {
        let name = text.replace('-', "_");
        let preset: EasingPreset =
            serde_json::from_value(serde_json::Value::String(name)).map_err(|_| forms.to_owned())?;
        Easing::Preset(preset)
    };
    easing.sides()?;
    Ok(easing)
}

/// The text an easing variable stores for `easing` (the inverse of [`parse_easing`]).
pub fn easing_text(easing: Easing) -> String {
    match easing {
        Easing::Preset(preset) => serde_json::to_value(preset)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_default(),
        Easing::Curve([x1, y1, x2, y2]) => format!("cubic-bezier({x1}, {y1}, {x2}, {y2})"),
        Easing::Spring(SpringEasing { spring }) => format!("spring({})", spring.bounce),
        Easing::Steps(StepsEasing { steps }) => steps.css(),
    }
}

/// Whether a key follows a timing variable.
fn is_bound(key: &Key) -> bool {
    key.easing_variable.is_some() || key.length_variable.is_some()
}

/// Writes every bound key's easing and length for the current variables and modes (see the module doc).
pub fn resolve(doc: &mut Document, palette: &Palette) {
    let is_any_bound = doc.timeline.compositions.iter().any(|composition| {
        let keys = composition.layers.iter().flat_map(|layer| &layer.tracks).flat_map(|track| &track.keys);
        keys.into_iter().any(is_bound)
    });
    if !is_any_bound {
        return;
    }
    let parents = crate::kinds::frame::parents(doc);
    let chains: Vec<Vec<String>> = doc
        .timeline
        .compositions
        .iter()
        .map(|composition| variables::mode_chain_in(doc, &parents, palette, composition.frame))
        .collect();
    for (composition, chain) in doc.timeline.compositions.iter_mut().zip(chains) {
        resolve_composition(composition, palette, &chain);
    }
}

fn resolve_composition(composition: &mut Composition, palette: &Palette, chain: &[String]) {
    let content_end_before = content_end(composition);
    for layer in &mut composition.layers {
        for track in &mut layer.tracks {
            resolve_easings(track, palette, chain);
        }
        resolve_lengths(layer, palette, chain);
    }
    // A composition that ended with its last key (a component's hover) keeps ending with it; one with a hold or
    // more content after keeps its length.
    let (Some(before), Some(after)) = (content_end_before, content_end(composition)) else { return };
    let delta_ms = after - before;
    if delta_ms != 0.0 && (composition.duration_ms - before).abs() < SAME_INSTANT_MS {
        composition.duration_ms = (composition.duration_ms + delta_ms).clamp(SAME_INSTANT_MS, MAX_DURATION_VALUE_MS);
    }
}

/// The last key of the composition, in composition time.
fn content_end(composition: &Composition) -> Option<f32> {
    composition.layers.iter().filter_map(|layer| layer.key_span().map(|(_, last)| last)).reduce(f32::max)
}

fn resolve_easings(track: &mut PropertyTrack, palette: &Palette, chain: &[String]) {
    for index in 0..track.keys.len() {
        let Some(name) = track.keys[index].easing_variable.clone() else { continue };
        let Some(easing) = variable_easing(palette, chain, &name) else { continue };
        let Ok((out, into)) = easing.sides() else { continue };
        track.keys[index].ease_out = out;
        if let Some(next) = track.keys.get_mut(index + 1) {
            next.ease_in = into;
        }
    }
}

/// Moves a layer's keys so each length-bound segment lasts its variable (in time order, so earlier segments are
/// done when later ones are measured).
fn resolve_lengths(layer: &mut TimeLayer, palette: &Palette, chain: &[String]) {
    let mut segments: Vec<(f32, usize, usize, String)> = Vec::new();
    for (track_index, track) in layer.tracks.iter().enumerate() {
        for (key_index, key) in track.keys.iter().enumerate() {
            if let Some(name) = &key.length_variable
                && key_index + 1 < track.keys.len()
            {
                segments.push((key.time_ms, track_index, key_index, name.clone()));
            }
        }
    }
    segments.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for (_, track_index, key_index, name) in segments {
        let Some(length_ms) = variable_duration(palette, chain, &name) else { continue };
        let keys = &layer.tracks[track_index].keys;
        let start_ms = keys[key_index].time_ms;
        let end_ms = keys[key_index + 1].time_ms;
        let new_end_ms = (start_ms + length_ms).min(MAX_TIME_MS);
        if new_end_ms == end_ms || end_ms <= start_ms {
            continue;
        }
        stretch_from(layer, start_ms, end_ms, new_end_ms);
    }
}

/// On every track of `layer`: keys inside `start..end` stretch to `start..new_end`, keys from `end` on move by
/// `new_end - end`; the layer's in and out points after `end` move too.
fn stretch_from(layer: &mut TimeLayer, start_ms: f32, end_ms: f32, new_end_ms: f32) {
    let delta_ms = new_end_ms - end_ms;
    let factor = (new_end_ms - start_ms) / (end_ms - start_ms);
    let is_after = |time_ms: f32| time_ms >= end_ms - SAME_INSTANT_MS * 0.5;
    for track in &mut layer.tracks {
        for key in &mut track.keys {
            if is_after(key.time_ms) {
                key.time_ms += delta_ms;
            } else if key.time_ms > start_ms {
                key.time_ms = start_ms + (key.time_ms - start_ms) * factor;
            }
        }
    }
    let offset_ms = layer.offset_ms;
    for point in [&mut layer.in_ms, &mut layer.out_ms].into_iter().flatten() {
        if is_after(*point - offset_ms) {
            *point += delta_ms;
        }
    }
}

#[cfg(test)]
mod tests;
