//! `motion_apply`'s composition and layer operations: create, update, duplicate and delete a composition (several
//! per frame, MO1.3); trim, shift, stagger and sequence layers.

use super::{
    CompositionCreate, CompositionDelete, CompositionDuplicate, CompositionUpdate, LayerTimingUpdate, LayersSequence,
    LayersStagger, MAX_NAME_CHARS, Result, Run, StaggerOrder, check_time,
};
use crate::design_tree::spec::{ColorChoice, ColorValue};
use crate::model::Item;
use crate::motion::blur;
use crate::motion::composition::{Composition, MAX_DURATION_MS, MAX_FPS, MIN_FPS, Repeat, SAME_INSTANT_MS};
use crate::motion::easing::{self, Easing, Interpolation};
use crate::motion::target;
use crate::model::Rgba;
use std::collections::HashMap;

impl Run<'_> {
    pub(super) fn composition_create(&mut self, create: &CompositionCreate) -> Result<()> {
        let frame = target::frame(&self.doc, &create.frame)?;
        let first_name = self.compositions.iter().find(|composition| composition.frame == frame).map(|c| &c.name);
        let name = match (&create.name, first_name) {
            (Some(name), _) => check_name(name)?,
            (None, None) => self.doc.item(frame).map(|item| item.name.clone()).unwrap_or_default(),
            (None, Some(first_name)) => {
                return Err(format!(
                    "frame {frame} already has a composition (`{first_name}`); give a new `name` to add another \
                     (composition_update changes that one)"
                ));
            }
        };
        let is_first = first_name.is_none();
        self.check_free_name(frame, &name, None)?;
        // A frame's first composition is known by the frame's id; the others get one of their own.
        let id = match (is_first, create.id) {
            (true, Some(_)) => return Err("a frame's first composition is known by its frame's id; leave out `id`".into()),
            (true, None) => None,
            (false, wanted) => Some(self.new_composition_id(wanted)?),
        };
        let mut composition = Composition::new(frame, name);
        composition.id = id;
        // A component's animation (a hover) plays once in its instances; looping it in its own tab would flicker.
        if self.doc.item(frame).is_some_and(crate::components::is_main) {
            composition.repeat = Repeat::Once;
        }
        if let Some(duration_ms) = create.duration_ms {
            composition.duration_ms = check_duration(duration_ms)?;
        }
        if let Some(fps) = create.fps {
            composition.fps = check_fps(fps)?;
        }
        if let Some(background) = &create.background {
            composition.background = Some(color(background)?);
        }
        if let Some(repeat) = create.repeat {
            composition.repeat = repeat;
        }
        // A frame's compositions stay together, in the order they were made.
        let after_frames = self.compositions.iter().rposition(|composition| composition.frame == frame);
        let at = after_frames.map_or(self.compositions.len(), |last| last + 1);
        self.compositions.insert(at, composition);
        self.current = Some(at);
        Ok(())
    }

    /// Refuses `name` when another composition of `frame` (not the one at `except`) has it.
    fn check_free_name(&self, frame: crate::Id, name: &str, except: Option<usize>) -> Result<()> {
        let is_taken = self
            .compositions
            .iter()
            .enumerate()
            .any(|(index, composition)| composition.frame == frame && composition.name == name && Some(index) != except);
        if is_taken {
            return Err(format!("frame {frame} already has a composition named `{name}`"));
        }
        Ok(())
    }

    pub(super) fn composition_update(&mut self, update: &CompositionUpdate) -> Result<()> {
        let index = self.composition(&update.composition)?;
        let fitted_ms = if update.fit_to_content { Some(self.content_end_ms(index)?) } else { None };
        if let Some(name) = &update.name {
            let name = check_name(name)?;
            self.check_free_name(self.compositions[index].frame, &name, Some(index))?;
            self.compositions[index].name = name;
        }
        let composition = &mut self.compositions[index];
        let has_length = update.duration_ms.is_some() || update.extend_ms.is_some();
        if update.fit_to_content && has_length {
            return Err("fit_to_content sets the length itself; leave out duration_ms and extend_ms".into());
        }
        if let Some(fitted_ms) = fitted_ms {
            composition.duration_ms = check_duration(fitted_ms)?;
        }
        match (update.duration_ms, update.extend_ms) {
            (Some(_), Some(_)) => return Err("give duration_ms or extend_ms, not both".into()),
            (Some(duration_ms), None) => composition.duration_ms = check_duration(duration_ms)?,
            (None, Some(extend_ms)) => {
                let extend_ms = check_time(extend_ms, "extend_ms")?;
                composition.duration_ms = check_duration(composition.duration_ms + extend_ms)?;
            }
            (None, None) => {}
        }
        if let Some(fps) = update.fps {
            composition.fps = check_fps(fps)?;
        }
        if let Some(background) = &update.background {
            composition.background = background.as_ref().map(color).transpose()?;
        }
        if let Some(repeat) = update.repeat {
            composition.repeat = repeat;
        }
        if let Some(speed) = update.speed {
            composition.speed = crate::motion::composition::check_speed(speed)?;
        }
        if let Some(poster_ms) = update.poster_ms {
            let poster_ms = check_time(poster_ms, "poster_ms")?;
            if poster_ms < 0.0 || poster_ms > composition.duration_ms {
                let duration_ms = composition.duration_ms;
                return Err(format!("poster_ms goes from 0 to the composition's {duration_ms} ms, not {poster_ms}"));
            }
            composition.poster_ms = poster_ms;
        }
        if let Some(format) = update.format {
            composition.output.format = format;
        }
        if let Some(scale) = update.scale {
            composition.output.scale = crate::motion::output::check_scale(scale)?;
        }
        if let Some(fixed_size) = update.fixed_size {
            composition.output.fixed_size = fixed_size.map(crate::motion::output::FixedSize::checked).transpose()?;
        }
        if let Some(range) = &update.range {
            composition.output.range = range.resolve(composition)?;
        }
        if let Some(has_motion_blur) = update.has_motion_blur {
            composition.motion_blur.is_on = has_motion_blur;
        }
        if let Some(angle) = update.shutter_angle {
            composition.motion_blur.shutter_angle = blur::check_shutter_angle(angle)?;
        }
        if let Some(phase) = update.shutter_phase {
            composition.motion_blur.shutter_phase = blur::check_shutter_phase(phase)?;
        }
        if let Some(samples) = update.blur_samples {
            composition.motion_blur.samples = blur::check_samples(samples)?;
        }
        if update.width.is_some() || update.height.is_some() {
            self.resize_frame(index, update.width, update.height)?;
        }
        if update.is_default {
            self.make_default(index)?;
        }
        Ok(())
    }

    /// Makes the composition at `index` its frame's default: it moves before the frame's other compositions. The
    /// old default, when it was known by the frame's id, gets an id of its own first, and what named it by the
    /// frame's id (render queue items, instances that play it) names it by that id.
    fn make_default(&mut self, index: usize) -> Result<()> {
        let frame = self.compositions[index].frame;
        let first = self.compositions.iter().position(|composition| composition.frame == frame).unwrap_or(index);
        if first == index {
            return Ok(());
        }
        if self.compositions[first].id.is_none() {
            let own_id = self.new_composition_id(None)?;
            self.compositions[first].id = Some(own_id);
            for item in self.render_queue.iter_mut().filter(|item| item.composition == frame) {
                item.composition = own_id;
            }
            let layers = self.compositions.iter_mut().flat_map(|composition| composition.layers.iter_mut());
            for layer in layers.filter(|layer| layer.main_composition == Some(frame)) {
                layer.main_composition = Some(own_id);
            }
        }
        let moved = self.compositions.remove(index);
        self.compositions.insert(first, moved);
        self.current = Some(first);
        Ok(())
    }

    pub(super) fn composition_duplicate(&mut self, duplicate: &CompositionDuplicate) -> Result<()> {
        let index = self.composition(&duplicate.composition)?;
        let frame = self.compositions[index].frame;
        let name = match &duplicate.name {
            Some(name) => check_name(name)?,
            None => check_name(&self.copy_name(frame, &self.compositions[index].name))?,
        };
        self.check_free_name(frame, &name, None)?;
        let id = self.new_composition_id(duplicate.id)?;
        let mut copy = self.compositions[index].clone();
        copy.id = Some(id);
        copy.name = name;
        self.compositions.insert(index + 1, copy);
        self.current = Some(index + 1);
        Ok(())
    }

    /// `"<name> copy"`, or `"<name> copy 2"`… when the frame has that one already.
    fn copy_name(&self, frame: crate::Id, name: &str) -> String {
        let is_free = |candidate: &str| {
            !self.compositions.iter().any(|composition| composition.frame == frame && composition.name == candidate)
        };
        let first = format!("{name} copy");
        if is_free(&first) {
            return first;
        }
        let mut number = 2;
        loop {
            let candidate = format!("{name} copy {number}");
            if is_free(&candidate) {
                return candidate;
            }
            number += 1;
        }
    }

    /// Where the content of composition `index` ends: its last key, layer out point, or the end of what an
    /// instance of an animated component plays (a nested composition's bar is its out point).
    fn content_end_ms(&self, index: usize) -> Result<f32> {
        let composition = &self.compositions[index];
        let main_duration_of = |layer: &crate::motion::composition::TimeLayer| {
            let main = self.doc.item(layer.node).and_then(crate::components::instance)?.main;
            Some(self.played(main, layer.main_composition)?.duration_ms)
        };
        let mut end_ms: Option<f32> = None;
        for layer in &composition.layers {
            let last_key = layer.key_span().map(|(_, last)| last);
            let played = main_duration_of(layer)
                .map(|main_ms| layer.offset_ms + layer.component_duration_ms.unwrap_or(main_ms));
            for candidate in [last_key, layer.out_ms, played].into_iter().flatten() {
                end_ms = Some(end_ms.map_or(candidate, |end| end.max(candidate)));
            }
        }
        end_ms.ok_or_else(|| "nothing to fit: the composition has no keys, out points or nested compositions".into())
    }

    pub(super) fn composition_delete(&mut self, delete: &CompositionDelete) -> Result<()> {
        let index = self.composition(&Some(delete.composition.clone()))?;
        let composition = self.compositions.remove(index);
        self.deleted.push(crate::trash::PlacedComposition { index, composition });
        self.current = None;
        Ok(())
    }

    pub(super) fn layer_timing_update(&mut self, update: &LayerTimingUpdate) -> Result<()> {
        let (index, nodes) = self.nodes(&update.composition, &update.nodes)?;
        let shift_ms = update.shift_ms.map(|shift| check_time(shift, "shift_ms")).transpose()?;
        let in_ms = update.in_ms.map(|point| point.map(|time| check_time(time, "in_ms")).transpose()).transpose()?;
        let out_ms = update.out_ms.map(|point| point.map(|time| check_time(time, "out_ms")).transpose()).transpose()?;
        let component_duration_ms = update
            .component_duration_ms
            .map(|duration| duration.map(check_duration).transpose())
            .transpose()?;
        if component_duration_ms.is_some()
            && let Some(node) = nodes.iter().find(|node| !self.doc.item(**node).is_some_and(is_animated_instance(self)))
        {
            return Err(format!(
                "node {node} is not an instance of an animated component; component_duration_ms is for those"
            ));
        }
        let slip_ms = update.slip_ms.map(|slip| check_time(slip, "slip_ms")).transpose()?;
        if slip_ms.is_some()
            && let Some(node) = nodes.iter().find(|node| !self.doc.item(**node).is_some_and(is_animated_instance(self)))
        {
            return Err(format!(
                "node {node} is not an instance of an animated component; slip_ms is for layers with a time of their own"
            ));
        }
        let picks = match &update.main_composition {
            Some(pick) => Some(self.main_composition_picks(&nodes, pick.as_deref())?),
            None => None,
        };
        let main_durations: Vec<f32> =
            nodes.iter().map(|node| self.main_duration_ms(index, *node).unwrap_or(0.0)).collect();
        let composition = &mut self.compositions[index];
        for (position, (node, main_duration_ms)) in nodes.into_iter().zip(main_durations).enumerate() {
            let layer = composition.layer_mut(node);
            if let Some(picks) = &picks {
                layer.main_composition = picks[position];
            }
            if let Some(component_duration_ms) = component_duration_ms {
                // A bar that ended where its animation ended (a nested composition) keeps ending there: the
                // stretch moves its out point too, as After Effects' time stretch does.
                let old_end_ms = layer.offset_ms + layer.component_duration_ms.unwrap_or(main_duration_ms);
                let was_at_end = layer.out_ms.is_some_and(|out_ms| (out_ms - old_end_ms).abs() < SAME_INSTANT_MS);
                layer.component_duration_ms = component_duration_ms;
                if was_at_end {
                    layer.out_ms = Some(layer.offset_ms + component_duration_ms.unwrap_or(main_duration_ms));
                }
            }
            if let Some(shift_ms) = shift_ms {
                layer.shift(shift_ms);
            }
            if let Some(slip_ms) = slip_ms {
                // The inherited animation starts later inside the same bar; the layer's own keys stay at their
                // instants, so the offset's change comes off their layer time.
                layer.offset_ms += slip_ms;
                for key in layer.tracks.iter_mut().flat_map(|track| track.keys.iter_mut()) {
                    key.time_ms -= slip_ms;
                }
            }
            if let Some(in_ms) = in_ms {
                layer.in_ms = in_ms;
            }
            if let Some(out_ms) = out_ms {
                layer.out_ms = out_ms;
            }
            if let (Some(in_ms), Some(out_ms)) = (layer.in_ms, layer.out_ms)
                && in_ms >= out_ms
            {
                return Err(format!("node {node} would leave at {out_ms} ms before it comes in at {in_ms} ms"));
            }
        }
        Ok(())
    }

    pub(super) fn layers_stagger(&mut self, stagger: &LayersStagger) -> Result<()> {
        let (index, mut nodes) = self.nodes(&stagger.composition, &stagger.nodes)?;
        let interval_ms = check_time(stagger.interval_ms, "interval_ms")?;
        let curve = match stagger.easing {
            Some(easing) => Some(spread_curve(easing)?),
            None => None,
        };
        self.order_nodes(&mut nodes, stagger.order.unwrap_or_default());
        let composition = &mut self.compositions[index];
        let first_start = composition.layer(nodes[0]).map_or(0.0, |layer| layer.start_ms());
        let start_ms = match stagger.start_ms {
            Some(start_ms) => check_time(start_ms, "start_ms")?,
            None => first_start,
        };
        let last_position = nodes.len().saturating_sub(1);
        for (position, node) in nodes.into_iter().enumerate() {
            let layer = composition.layer_mut(node);
            // How many intervals after the start this node begins: its place, or where the curve puts it.
            // The first and last keep their exact place: the curve's solver leaves float dust at the ends.
            let steps = match curve {
                Some((out, into)) if position > 0 && position < last_position => {
                    easing::progress(out, into, position as f32 / last_position as f32) * last_position as f32
                }
                _ => position as f32,
            };
            let wanted = start_ms + interval_ms * steps;
            let delta = wanted - layer.start_ms();
            layer.shift(delta);
        }
        Ok(())
    }

    /// Sorts `nodes` for a stagger: as listed, by the layers panel, or by where they are in the viewer.
    fn order_nodes(&self, nodes: &mut [crate::Id], order: StaggerOrder) {
        let stack: HashMap<crate::Id, usize> =
            self.doc.items.iter().enumerate().map(|(position, item)| (item.id, position)).collect();
        let place = |node: &crate::Id| stack.get(node).and_then(|position| self.doc.items.get(*position));
        let x = |node: &crate::Id| place(node).map_or(0.0, |item| item.transform.pos.x);
        let y = |node: &crate::Id| place(node).map_or(0.0, |item| item.transform.pos.y);
        let layer = |node: &crate::Id| stack.get(node).copied().unwrap_or(0);
        match order {
            StaggerOrder::Selection => {}
            // The front-most layer is the last item of the board and the first row of the panel.
            StaggerOrder::TopDown => nodes.sort_by_key(|node| std::cmp::Reverse(layer(node))),
            StaggerOrder::BottomUp => nodes.sort_by_key(layer),
            StaggerOrder::LeftToRight => nodes.sort_by(|a, b| x(a).total_cmp(&x(b))),
            StaggerOrder::RightToLeft => nodes.sort_by(|a, b| x(b).total_cmp(&x(a))),
            StaggerOrder::TopToBottom => nodes.sort_by(|a, b| y(a).total_cmp(&y(b))),
            StaggerOrder::BottomToTop => nodes.sort_by(|a, b| y(b).total_cmp(&y(a))),
        }
    }

    pub(super) fn layers_sequence(&mut self, sequence: &LayersSequence) -> Result<()> {
        let (index, nodes) = self.nodes(&sequence.composition, &sequence.nodes)?;
        let overlap_ms = check_time(sequence.overlap_ms.unwrap_or(0.0), "overlap_ms")?;
        let composition = &mut self.compositions[index];
        let duration_ms = composition.duration_ms;
        let mut cursor = match sequence.start_ms {
            Some(start_ms) => check_time(start_ms, "start_ms")?,
            None => composition.layer(nodes[0]).map_or(0.0, |layer| layer.span(duration_ms).0),
        };
        for node in nodes {
            let layer = composition.layer_mut(node);
            let (start_ms, _) = layer.span(duration_ms);
            layer.shift(cursor - start_ms);
            let (_, end_ms) = layer.span(duration_ms);
            cursor = end_ms - overlap_ms;
        }
        Ok(())
    }
}

impl Run<'_> {
    /// The length of the animation `node` plays in composition `index` as an instance of an animated component,
    /// if it is one.
    fn main_duration_ms(&self, index: usize, node: crate::Id) -> Option<f32> {
        let main = self.doc.item(node).and_then(crate::components::instance)?.main;
        let chosen = self.compositions[index].layer(node).and_then(|layer| layer.main_composition);
        Some(self.played(main, chosen)?.duration_ms)
    }

    /// The composition of `main` an instance plays when its layer picks `chosen` (`Timeline::played_by`, on this
    /// call's compositions).
    pub(super) fn played(&self, main: crate::Id, chosen: Option<crate::Id>) -> Option<&Composition> {
        let picked = chosen.and_then(|id| {
            self.compositions.iter().find(|composition| composition.frame == main && composition.id() == id)
        });
        picked.or_else(|| self.compositions.iter().find(|composition| composition.frame == main))
    }

    /// For each instance in `nodes`, the id of its main's composition named `name` (`None` for `null`: the
    /// default).
    fn main_composition_picks(&self, nodes: &[crate::Id], name: Option<&str>) -> Result<Vec<Option<crate::Id>>> {
        let mut picks = Vec::with_capacity(nodes.len());
        for node in nodes {
            let Some(main) = self.doc.item(*node).and_then(crate::components::instance).map(|instance| instance.main)
            else {
                return Err(format!("node {node} is not an instance of a component; main_composition is for those"));
            };
            let Some(name) = name else {
                picks.push(None);
                continue;
            };
            let found = self.compositions.iter().find(|composition| composition.frame == main && composition.name == name);
            let Some(found) = found else {
                return Err(format!("main component {main} has no composition named `{name}`"));
            };
            picks.push(Some(found.id()));
        }
        Ok(picks)
    }
}

/// Whether an item is an instance whose main has a composition in this call.
fn is_animated_instance<'a>(run: &'a Run<'_>) -> impl Fn(&Item) -> bool + 'a {
    move |item| {
        crate::components::instance(item)
            .is_some_and(|instance| run.compositions.iter().any(|composition| composition.frame == instance.main))
    }
}

fn check_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a composition's name can't be empty".into());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(format!("a composition's name has at most {MAX_NAME_CHARS} characters"));
    }
    Ok(name.to_owned())
}

fn check_duration(duration_ms: f32) -> Result<f32> {
    if !duration_ms.is_finite() || duration_ms <= 0.0 || duration_ms > MAX_DURATION_MS {
        return Err(format!("duration_ms goes from more than 0 to {MAX_DURATION_MS}, not {duration_ms}"));
    }
    Ok(duration_ms)
}

fn check_fps(fps: f32) -> Result<f32> {
    if !fps.is_finite() || !(MIN_FPS..=MAX_FPS).contains(&fps) {
        return Err(format!("fps goes from {MIN_FPS} to {MAX_FPS}, not {fps}"));
    }
    Ok(fps)
}

/// A plain colour (variables aren't taken here yet).
pub(super) fn color(value: &ColorValue) -> Result<Rgba> {
    match value.choice()? {
        ColorChoice::Plain(color) => Ok(color),
        // ponytail: Motion colours are plain; a `$variable` (and its modes) needs the palette at evaluation time.
        ColorChoice::Variable(name) => Err(format!("`${name}`: Motion takes #hex colours, not variables, for now")),
    }
}

/// The two sides of the curve a stagger spreads starts along; a hold or a spring doesn't spread anything.
fn spread_curve(easing: Easing) -> Result<(Interpolation, Interpolation)> {
    let (out, into) = easing.sides()?;
    let is_stepped = |side: Interpolation| matches!(side, Interpolation::Hold | Interpolation::Spring(_) | Interpolation::Steps(_));
    if is_stepped(out) || is_stepped(into) {
        return Err("a stagger's easing is a curve: use linear, ease_in, ease_out, ease_in_out or [x1, y1, x2, y2]".into());
    }
    Ok((out, into))
}
