//! `motion_apply`'s key operations: styles, set, move, remove, paste, easing and snapping to frames.

use super::{
    AnchorName, AnimationStyleApply, CopiedTrack, KeyInput, KeyPick, KeysInterpolationSet, KeysLengthSet, KeysMove,
    KeysPaste, KeysQuantize, KeysRemove, KeysScale, KeysSet, MotionPathSet, Result, Run, ScaleAnchor, ValueInput,
    LayerPoint, check_time,
};
use crate::motion::timing::{self, DurationValue, EasingValue};
use crate::variables::VariableKind;
use crate::model::Id;
use crate::motion::legacy_scale::expand_copied_tracks;
use crate::motion::composition::{Key, KeyValue, MAX_KEYS_PER_TRACK, Property, PropertyTrack, TimeLayer};
use crate::motion::easing::{Easing, Interpolation};
use crate::motion::styles::{self, AnimationStyle, Reach};
use crate::motion::target;
use crate::motion::velocity::{self, SideEdit};
use crate::variables::Palette;

impl Run<'_> {
    pub(super) fn animation_style_apply(&mut self, apply: &AnimationStyleApply) -> Result<()> {
        let (index, nodes) = self.nodes(&apply.composition, &apply.nodes)?;
        let styles = apply.style.styles();
        if styles.is_empty() {
            return Err("give at least one style".into());
        }
        let reach_of = |style: &AnimationStyle| Reach {
            side: apply.side.unwrap_or_default(),
            distance: apply.distance.unwrap_or(styles::DEFAULT_DISTANCE),
            scale: apply.scale.unwrap_or(style.default_scale()),
            angle: apply.angle.unwrap_or(styles::DEFAULT_ANGLE),
            blur: apply.blur.unwrap_or(styles::DEFAULT_BLUR),
        };
        let chain = crate::variables::mode_chain(&self.doc, self.palette, self.compositions[index].frame);
        let duration = apply.duration_ms.clone().unwrap_or(DurationValue::Ms(styles::DEFAULT_DURATION_MS));
        let (duration_ms, length_variable) = timing::duration_of(self.palette, &chain, &duration)?;
        let duration_ms = check_time(duration_ms, "duration_ms")?;
        let length_ms = length_variable.map(|name| format!("${name}"));
        if duration_ms <= 0.0 {
            return Err("duration_ms must be more than 0".into());
        }
        let stagger_ms = check_time(apply.stagger_ms.unwrap_or(0.0), "stagger_ms")?;
        let mut tracks: Vec<CopiedTrack> = Vec::new();
        for style in styles {
            let change = style.change(reach_of(style));
            let is_same_property = |other: &&AnimationStyle| other.change(reach_of(other)).property == change.property;
            if let Some(other) = styles.iter().filter(|other| *other != style).find(is_same_property) {
                return Err(format!("{} and {} both animate {}", style.name(), other.name(), change.property.name()));
            }
            let easing = apply.easing.clone().unwrap_or(EasingValue::Easing(Easing::Preset(style.default_easing())));
            let key = |time_ms: f32, value: f32, easing: Option<EasingValue>, length_ms: Option<String>| KeyInput {
                time_ms,
                value: ValueInput::Number(value),
                easing,
                length_ms,
                path_in: None,
                path_out: None,
            };
            let first = key(0.0, change.from, Some(easing), length_ms.clone());
            let keys = vec![first, key(duration_ms, change.to, None, None)];
            tracks.push(CopiedTrack { property: change.property, keys });
        }
        let is_exit = styles.iter().all(|style| style.is_exit());
        let default_start_ms = match apply.start_ms {
            Some(start_ms) => check_time(start_ms, "start_ms")?,
            None if is_exit => {
                let last_stagger = stagger_ms * nodes.len().saturating_sub(1) as f32;
                self.compositions[index].duration_ms - duration_ms - last_stagger
            }
            None => 0.0,
        };
        // Each node's own start: after its keys when chaining, else at its in point or ending at its out point,
        // else the call's start; the stagger comes on top.
        let composition = &self.compositions[index];
        let starts: Vec<f32> = nodes
            .iter()
            .enumerate()
            .map(|(position, node)| {
                let layer = composition.layer(*node);
                let chained = if apply.chain { layer.and_then(TimeLayer::key_span) } else { None };
                let start_ms = match (chained, apply.anchor) {
                    (Some((_, last_ms)), _) => last_ms,
                    (None, Some(LayerPoint::InPoint)) => layer.and_then(|layer| layer.in_ms).unwrap_or(0.0),
                    (None, Some(LayerPoint::OutPoint)) => {
                        layer.and_then(|layer| layer.out_ms).unwrap_or(composition.duration_ms) - duration_ms
                    }
                    (None, None) => default_start_ms,
                };
                start_ms + stagger_ms * position as f32
            })
            .collect();
        for (node, start_ms) in nodes.iter().zip(starts) {
            self.write_keys(index, std::slice::from_ref(node), start_ms, 0.0, &tracks)?;
        }
        Ok(())
    }

    pub(super) fn keys_set(&mut self, set: &KeysSet) -> Result<()> {
        let (index, nodes) = self.nodes(&set.composition, &set.nodes)?;
        let stagger_ms = check_time(set.stagger_ms.unwrap_or(0.0), "stagger_ms")?;
        let track = CopiedTrack { property: set.property, keys: set.keys.clone() };
        self.write_keys(index, &nodes, 0.0, stagger_ms, std::slice::from_ref(&track))
    }

    pub(super) fn keys_paste(&mut self, paste: &KeysPaste) -> Result<()> {
        let (index, nodes) = self.nodes(&paste.composition, &paste.nodes)?;
        let at_ms = check_time(paste.at_ms, "at_ms")?;
        let stagger_ms = check_time(paste.stagger_ms.unwrap_or(0.0), "stagger_ms")?;
        let tracks = expand_copied_tracks(paste.tracks.clone());
        if paste.reversed {
            let tracks = self.reversed_tracks(index, &tracks)?;
            return self.write_keys(index, &nodes, at_ms, stagger_ms, &tracks);
        }
        self.write_keys(index, &nodes, at_ms, stagger_ms, &tracks)
    }

    /// Writes `tracks` (key times after `start_ms`) on each node, the next node `stagger_ms` later.
    pub(super) fn write_keys(
        &mut self,
        index: usize,
        nodes: &[Id],
        start_ms: f32,
        stagger_ms: f32,
        tracks: &[CopiedTrack],
    ) -> Result<()> {
        // The proportional `scale` is written as both axes: no track holds it.
        let expanded;
        let tracks = if tracks.iter().any(|track| track.property == Property::Scale) {
            expanded = expand_copied_tracks(tracks.to_vec());
            &expanded
        } else {
            tracks
        };
        let chain = crate::variables::mode_chain(&self.doc, self.palette, self.compositions[index].frame);
        let mut parsed = Vec::new();
        for track in tracks {
            if track.keys.is_empty() {
                return Err(format!("give at least one {} key", track.property.name()));
            }
            if track.keys.len() > MAX_KEYS_PER_TRACK {
                return Err(format!("a track holds at most {MAX_KEYS_PER_TRACK} keys"));
            }
            let mut keys = Vec::new();
            for input in &track.keys {
                keys.push(parse_key(track.property, input, self.palette, &chain)?);
            }
            parsed.push((track.property, keys));
        }
        let composition = &mut self.compositions[index];
        for (position, node) in nodes.iter().enumerate() {
            let layer = composition.layer_mut(*node);
            let shift = start_ms + stagger_ms * position as f32 - layer.offset_ms;
            if let Some((property, _)) = parsed.iter().find(|(property, _)| layer.is_linked(*property)) {
                return Err(format!("{} follows another property (link_remove first); a linked property takes no keys", property.name()));
            }
            for (property, keys) in &parsed {
                let track = layer.track_mut(*property);
                let mut easings = Vec::new();
                for (key, easing) in keys {
                    let time_ms = check_time(key.time_ms + shift, "a key's time")?;
                    // A key on an existing one's instant takes its value and keeps its easing (spec MO10.1).
                    match track.key_at(time_ms) {
                        Some(existing) => {
                            let existing = &mut track.keys[existing];
                            existing.value = key.value;
                            existing.variable.clone_from(&key.variable);
                            if easing.is_some() {
                                existing.easing_variable.clone_from(&key.easing_variable);
                            }
                            if key.length_variable.is_some() {
                                existing.length_variable.clone_from(&key.length_variable);
                            }
                            existing.path_in = key.path_in.or(existing.path_in);
                            existing.path_out = key.path_out.or(existing.path_out);
                        }
                        None => track.insert(Key { time_ms, ..key.clone() }),
                    }
                    if let Some(easing) = easing {
                        easings.push((time_ms, *easing));
                    }
                }
                // After every key is in, so a segment's second key exists when its easing is set.
                for (time_ms, easing) in easings {
                    set_easing_from(track, time_ms, easing)?;
                }
                if track.keys.len() > MAX_KEYS_PER_TRACK {
                    return Err(format!("a track holds at most {MAX_KEYS_PER_TRACK} keys"));
                }
            }
        }
        Ok(())
    }

    pub(super) fn keys_move(&mut self, moved: &KeysMove) -> Result<()> {
        let by_ms = check_time(moved.by_ms, "by_ms")?;
        let count = self.each_track(&moved.pick, |_, track, picked| {
            let taken: Vec<Key> = take(track, picked);
            for key in taken {
                let time_ms = check_time(key.time_ms + by_ms, "a moved key's time")?;
                track.insert(Key { time_ms, ..key });
            }
            Ok(())
        })?;
        if count == 0 {
            return Err(no_keys(&moved.pick));
        }
        Ok(())
    }

    pub(super) fn keys_remove(&mut self, remove: &KeysRemove) -> Result<()> {
        let keep_at_ms = remove.keep_value_at_ms.map(|time_ms| check_time(time_ms, "keep_value_at_ms")).transpose()?;
        // The tracks this call empties, each with the value its property keeps.
        let mut held: Vec<(Id, Property, KeyValue)> = Vec::new();
        let count = self.each_track(&remove.pick, |layer, track, picked| {
            let value_at = keep_at_ms.and_then(|time_ms| track.sample(time_ms - layer.offset_ms));
            let taken = take(track, picked);
            if track.keys.is_empty()
                && let Some(kept) = value_at.or_else(|| taken.last().map(|key| key.value))
            {
                held.push((layer.node, track.property, kept));
            }
            Ok(())
        })?;
        if count == 0 {
            return Err(no_keys(&remove.pick));
        }
        let index = self.composition(&remove.pick.composition)?;
        let composition = &mut self.compositions[index];
        for layer in &mut composition.layers {
            layer.tracks.retain(|track| !track.keys.is_empty());
        }
        composition.layers.retain(|layer| !is_plain(layer));
        self.hold_values(index, held);
        Ok(())
    }

    pub(super) fn keys_interpolation_set(&mut self, set: &KeysInterpolationSet) -> Result<()> {
        let has_velocity = set.velocity_in.is_some() || set.velocity_out.is_some() || set.handles.is_some();
        if set.easing.is_none() && set.ease_in.is_none() && set.ease_out.is_none() && !has_velocity {
            return Err("give `easing`, `ease_in`, `ease_out`, `velocity_in`, `velocity_out` or `handles`".into());
        }
        let index = self.composition(&set.pick.composition)?;
        let chain = crate::variables::mode_chain(&self.doc, self.palette, self.compositions[index].frame);
        let resolved = set.easing.as_ref().map(|easing| timing::easing_of(self.palette, &chain, easing)).transpose()?;
        let sides = resolved.as_ref().map(|(easing, _)| easing.sides()).transpose()?;
        let easing_variable = resolved.and_then(|(_, variable)| variable);
        for side in [set.ease_in, set.ease_out].into_iter().flatten() {
            check_side(side)?;
        }
        let count = self.each_track(&set.pick, |_, track, picked| {
            for index in picked {
                if let Some((out, into)) = sides {
                    track.keys[index].ease_out = out;
                    track.keys[index].easing_variable.clone_from(&easing_variable);
                    if let Some(next) = track.keys.get_mut(index + 1) {
                        next.ease_in = into;
                    }
                }
                // One side set by hand is no longer the variable's curve: the segment detaches from it.
                if let Some(ease_in) = set.ease_in {
                    track.keys[index].ease_in = ease_in;
                    if let Some(previous) = index.checked_sub(1).and_then(|previous| track.keys.get_mut(previous)) {
                        previous.easing_variable = None;
                    }
                }
                if let Some(ease_out) = set.ease_out {
                    track.keys[index].ease_out = ease_out;
                    track.keys[index].easing_variable = None;
                }
                let edit = SideEdit {
                    velocity_in: set.velocity_in,
                    velocity_out: set.velocity_out,
                    handles: set.handles,
                    set_in: set.ease_in.is_some(),
                    set_out: set.ease_out.is_some(),
                };
                velocity::apply_to_key(track, index, &edit)?;
            }
            Ok(())
        })?;
        if count == 0 {
            return Err(no_keys(&set.pick));
        }
        Ok(())
    }

    pub(super) fn keys_length_set(&mut self, set: &KeysLengthSet) -> Result<()> {
        let variable = match &set.length_ms {
            Some(reference) => Some(timing::timing_variable(self.palette, reference, VariableKind::Duration)?),
            None => None,
        };
        let count = self.each_track(&set.pick, |_, track, picked| {
            for index in picked {
                track.keys[index].length_variable.clone_from(&variable);
            }
            Ok(())
        })?;
        if count == 0 {
            return Err(no_keys(&set.pick));
        }
        Ok(())
    }

    pub(super) fn motion_path_set(&mut self, path: &MotionPathSet) -> Result<()> {
        if path.points.is_empty() {
            return Err("give at least one point in `points`".into());
        }
        let mut points = Vec::new();
        for point in &path.points {
            let time_ms = check_time(point.time_ms, "a point's time_ms")?;
            for handle in [point.path_in, point.path_out].into_iter().flatten().flatten() {
                check_handle(handle[0])?;
                check_handle(handle[1])?;
            }
            points.push((time_ms, point));
        }
        let (index, nodes) = self.nodes(&path.composition, &path.nodes)?;
        let composition = &mut self.compositions[index];
        for node in nodes {
            let Some(layer) = composition.layers.iter_mut().find(|layer| layer.node == node) else {
                return Err(format!("node {node} has no position keys; set x and y keys first (keys_set)"));
            };
            let offset_ms = layer.offset_ms;
            for (time_ms, point) in &points {
                for (axis, property) in [(0, Property::X), (1, Property::Y)] {
                    let missing = || {
                        format!(
                            "node {node} has no {} key at {time_ms} ms; a motion path bends at instants where both \
                             x and y have a key (keys_set)",
                            property.name()
                        )
                    };
                    let track = layer.tracks.iter_mut().find(|track| track.property == property).ok_or_else(missing)?;
                    let key_index = track.key_at(time_ms - offset_ms).ok_or_else(missing)?;
                    let key = &mut track.keys[key_index];
                    if let Some(path_in) = point.path_in {
                        key.path_in = path_in.map(|handle| handle[axis]);
                    }
                    if let Some(path_out) = point.path_out {
                        key.path_out = path_out.map(|handle| handle[axis]);
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn keys_quantize(&mut self, quantize: &KeysQuantize) -> Result<()> {
        let index = self.composition(&quantize.composition)?;
        let nodes = match &quantize.nodes {
            Some(references) => target::nodes(&self.doc, self.compositions[index].frame, references)?,
            None => self.compositions[index].layers.iter().map(|layer| layer.node).collect(),
        };
        let composition = &mut self.compositions[index];
        let snap = |time_ms: f32| (time_ms * composition.fps / 1_000.0).round() * 1_000.0 / composition.fps;
        let mut layers = std::mem::take(&mut composition.layers);
        for layer in layers.iter_mut().filter(|layer| nodes.contains(&layer.node)) {
            let offset_ms = layer.offset_ms;
            let is_picked = |track: &&mut PropertyTrack| quantize.property.is_none_or(|wanted| wanted.covers(track.property));
            for track in layer.tracks.iter_mut().filter(is_picked) {
                let keys = std::mem::take(&mut track.keys);
                for key in keys {
                    track.insert(Key { time_ms: snap(key.time_ms + offset_ms) - offset_ms, ..key });
                }
            }
        }
        composition.layers = layers;
        Ok(())
    }

    pub(super) fn keys_scale(&mut self, scale: &KeysScale) -> Result<()> {
        let stretch = match (scale.factor, scale.duration_ms) {
            (Some(factor), None) => Stretch::Factor(check_factor(factor)?),
            (None, Some(duration_ms)) => Stretch::Span(check_time(duration_ms, "duration_ms")?),
            (Some(_), Some(_)) => return Err("give factor or duration_ms, not both".into()),
            (None, None) => return Err("give factor (1.5 is 1.5× slower) or duration_ms".into()),
        };
        // First pass: where each node's picked keys start and end, in composition time.
        let mut spans: Vec<(Id, f32, f32)> = Vec::new();
        let count = self.each_track(&scale.pick, |layer, track, picked| {
            for index in picked {
                let time_ms = track.keys[index].time_ms + layer.offset_ms;
                match spans.iter_mut().find(|(node, _, _)| *node == layer.node) {
                    Some((_, first, last)) => {
                        *first = first.min(time_ms);
                        *last = last.max(time_ms);
                    }
                    None => spans.push((layer.node, time_ms, time_ms)),
                }
            }
            Ok(())
        })?;
        if count == 0 {
            return Err(no_keys(&scale.pick));
        }
        let overall_first = spans.iter().map(|(_, first, _)| *first).fold(f32::INFINITY, f32::min);
        let overall_last = spans.iter().map(|(_, _, last)| *last).fold(f32::NEG_INFINITY, f32::max);
        let anchors: Vec<(Id, f32, f32)> = match scale.anchor {
            Some(ScaleAnchor::Named(AnchorName::EachLayer)) => spans
                .iter()
                .map(|(node, first, last)| Ok((*node, *first, stretch.factor(last - first)?)))
                .collect::<Result<_>>()?,
            Some(ScaleAnchor::At(anchor_ms)) => {
                let anchor_ms = check_time(anchor_ms, "anchor")?;
                let factor = stretch.factor(overall_last - overall_first)?;
                spans.iter().map(|(node, _, _)| (*node, anchor_ms, factor)).collect()
            }
            Some(ScaleAnchor::Named(AnchorName::FirstKey)) | None => {
                let factor = stretch.factor(overall_last - overall_first)?;
                spans.iter().map(|(node, _, _)| (*node, overall_first, factor)).collect()
            }
        };
        // Second pass: move every picked key away from its anchor.
        self.each_track(&scale.pick, |layer, track, picked| {
            let Some(&(_, anchor_ms, factor)) = anchors.iter().find(|(node, _, _)| *node == layer.node) else {
                return Ok(());
            };
            for key in take(track, picked) {
                let time_ms = key.time_ms + layer.offset_ms;
                let scaled_ms = anchor_ms + (time_ms - anchor_ms) * factor;
                let layer_time_ms = check_time(scaled_ms - layer.offset_ms, "a scaled key's time")?;
                track.insert(Key { time_ms: layer_time_ms, ..key });
            }
            Ok(())
        })?;
        Ok(())
    }

    /// Runs `edit` on every track `pick` names, with its layer's node and offset and the indexes of its picked keys
    /// (ascending); returns how many keys were picked.
    pub(super) fn each_track(
        &mut self,
        pick: &KeyPick,
        mut edit: impl FnMut(PickedLayer, &mut PropertyTrack, Vec<usize>) -> Result<()>,
    ) -> Result<usize> {
        let (index, nodes) = self.nodes(&pick.composition, &pick.nodes)?;
        let start_ms = pick.start_ms.map(|time| check_time(time, "start_ms")).transpose()?;
        let end_ms = pick.end_ms.map(|time| check_time(time, "end_ms")).transpose()?;
        let mut count = 0;
        let composition = &mut self.compositions[index];
        for layer in composition.layers.iter_mut().filter(|layer| nodes.contains(&layer.node)) {
            let offset_ms = layer.offset_ms;
            let picked_layer = PickedLayer { node: layer.node, offset_ms };
            let is_in_range = |key: &Key| {
                let time_ms = key.time_ms + offset_ms;
                start_ms.is_none_or(|start| time_ms >= start) && end_ms.is_none_or(|end| time_ms <= end)
            };
            let is_picked = |track: &&mut PropertyTrack| pick.property.is_none_or(|wanted| wanted.covers(track.property));
            for track in layer.tracks.iter_mut().filter(is_picked) {
                let picked: Vec<usize> =
                    (0..track.keys.len()).filter(|index| is_in_range(&track.keys[*index])).collect();
                if picked.is_empty() {
                    continue;
                }
                count += picked.len();
                edit(picked_layer, track, picked)?;
            }
        }
        Ok(count)
    }
}

/// The layer a picked track belongs to.
#[derive(Clone, Copy)]
pub(super) struct PickedLayer {
    pub(super) node: Id,
    pub(super) offset_ms: f32,
}

/// Most `keys_scale` stretches keys either way (a hundred times longer or shorter).
pub const MAX_SCALE_FACTOR: f32 = 100.0;

/// How `keys_scale` was asked to stretch: by a factor, or to a new span.
#[derive(Clone, Copy)]
enum Stretch {
    Factor(f32),
    Span(f32),
}

impl Stretch {
    /// The factor that stretches keys spanning `span_ms`.
    fn factor(self, span_ms: f32) -> Result<f32> {
        match self {
            Stretch::Factor(factor) => Ok(factor),
            Stretch::Span(_) if span_ms <= 0.0 => {
                Err("the picked keys sit at one instant, so they have no span to stretch; give factor".into())
            }
            Stretch::Span(duration_ms) => check_factor(duration_ms / span_ms),
        }
    }
}

fn check_factor(factor: f32) -> Result<f32> {
    if !factor.is_finite() || factor <= 0.0 || factor > MAX_SCALE_FACTOR || factor < 1.0 / MAX_SCALE_FACTOR {
        return Err(format!("keys stretch from 1/{MAX_SCALE_FACTOR} to {MAX_SCALE_FACTOR} times, not {factor}"));
    }
    Ok(factor)
}

/// A key as stored (layer time still to add) and the easing it starts, from what an agent wrote. A colour
/// variable resolves in the modes `chain`.
fn parse_key(
    property: Property,
    input: &KeyInput,
    palette: &Palette,
    chain: &[String],
) -> Result<(Key, Option<Easing>)> {
    let time_ms = check_time(input.time_ms, "a key's time_ms")?;
    let (value, variable) = match &input.value {
        ValueInput::Number(number) => (KeyValue::Number(*number), None),
        ValueInput::Color(value) => {
            let (color, variable) = crate::motion::variables::key_color(palette, chain, value)?;
            (KeyValue::Color(color), variable)
        }
    };
    property.check(&value)?;
    let (easing, easing_variable) = match &input.easing {
        Some(value) => {
            let (easing, variable) = timing::easing_of(palette, chain, value)?;
            (Some(easing), variable)
        }
        None => (None, None),
    };
    let length_variable = match &input.length_ms {
        Some(reference) => Some(timing::timing_variable(palette, reference, VariableKind::Duration)?),
        None => None,
    };
    let path_given = input.path_in.is_some() || input.path_out.is_some();
    if path_given && !matches!(property, Property::X | Property::Y) {
        return Err(format!("only x and y keys bend a motion path, not {} keys", property.name()));
    }
    for handle in [input.path_in, input.path_out].into_iter().flatten() {
        check_handle(handle)?;
    }
    let key = Key {
        variable,
        path_in: input.path_in,
        path_out: input.path_out,
        easing_variable,
        length_variable,
        ..Key::new(time_ms, value)
    };
    Ok((key, easing))
}

/// A motion path handle's part on one axis, if it is usable (pixels within the offset cap).
fn check_handle(handle: f32) -> Result<()> {
    let max = crate::motion::composition::MAX_OFFSET;
    if !handle.is_finite() || handle.abs() > max {
        return Err(format!("a motion path handle is a number of pixels within ±{max}"));
    }
    Ok(())
}

/// One side of a segment as `keys_interpolation_set` takes it: a spring's bounce and a handle's range are checked.
fn check_side(side: Interpolation) -> Result<()> {
    side.check().map(|_| ())
}

/// Shapes the segment from the key at `time_ms` to the next one.
fn set_easing_from(track: &mut PropertyTrack, time_ms: f32, easing: Easing) -> Result<()> {
    let (out, into) = easing.sides()?;
    let Some(index) = track.key_at(time_ms) else { return Ok(()) };
    track.keys[index].ease_out = out;
    if let Some(next) = track.keys.get_mut(index + 1) {
        next.ease_in = into;
    }
    Ok(())
}

/// Removes the keys at `picked` (ascending) from `track` and returns them.
pub(super) fn take(track: &mut PropertyTrack, picked: Vec<usize>) -> Vec<Key> {
    let mut taken = Vec::new();
    for index in picked.into_iter().rev() {
        taken.push(track.keys.remove(index));
    }
    taken.reverse();
    taken
}

/// A layer with nothing of its own: no keys and the default timing.
fn is_plain(layer: &TimeLayer) -> bool {
    layer.tracks.is_empty()
        && layer.shape_keys.is_empty()
        && layer.stop_keys.is_empty()
        && layer.links.is_empty()
        && layer.style_links.is_empty()
        && layer.offset_ms == 0.0
        && layer.in_ms.is_none()
        && layer.out_ms.is_none()
        && layer.component_duration_ms.is_none()
}

pub(super) fn no_keys(pick: &KeyPick) -> String {
    let property = pick.property.map_or("any property", Property::name);
    format!("no keys of {property} on those nodes in that time range; timeline_read shows them")
}
