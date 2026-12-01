//! `motion_apply`'s composition and layer operations: create, update and delete a composition; trim, shift,
//! stagger and sequence layers.

use super::{
    CompositionCreate, CompositionDelete, CompositionUpdate, LayerTimingUpdate, LayersSequence, LayersStagger,
    MAX_NAME_CHARS, Result, Run, check_time,
};
use crate::design_tree::spec::{ColorChoice, ColorValue};
use crate::model::Item;
use crate::motion::composition::{Composition, MAX_DURATION_MS, MAX_FPS, MIN_FPS, Repeat, SAME_INSTANT_MS};
use crate::motion::target;
use crate::model::Rgba;

impl Run<'_> {
    pub(super) fn composition_create(&mut self, create: &CompositionCreate) -> Result<()> {
        let frame = target::frame(&self.doc, &create.frame)?;
        if self.compositions.iter().any(|composition| composition.frame == frame) {
            return Err(format!("frame {frame} already has a composition; composition_update changes it"));
        }
        let frame_name = self.doc.item(frame).map(|item| item.name.clone()).unwrap_or_default();
        let name = match &create.name {
            Some(name) => check_name(name)?,
            None => frame_name,
        };
        let mut composition = Composition::new(frame, name);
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
        self.compositions.push(composition);
        self.current = Some(self.compositions.len() - 1);
        Ok(())
    }

    pub(super) fn composition_update(&mut self, update: &CompositionUpdate) -> Result<()> {
        let index = self.composition(&update.composition)?;
        let fitted_ms = if update.fit_to_content { Some(self.content_end_ms(index)?) } else { None };
        let composition = &mut self.compositions[index];
        if let Some(name) = &update.name {
            composition.name = check_name(name)?;
        }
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
        if let Some(format) = update.format {
            composition.output.format = format;
        }
        if let Some(scale) = update.scale {
            composition.output.scale = crate::motion::output::check_scale(scale)?;
        }
        Ok(())
    }

    /// Where the content of composition `index` ends: its last key, layer out point, or the end of what an
    /// instance of an animated component plays (a nested composition's bar is its out point).
    fn content_end_ms(&self, index: usize) -> Result<f32> {
        let composition = &self.compositions[index];
        let main_duration_of = |node| {
            let main = self.doc.item(node).and_then(crate::components::instance)?.main;
            let main_composition = self.compositions.iter().find(|composition| composition.frame == main)?;
            Some(main_composition.duration_ms)
        };
        let mut end_ms: Option<f32> = None;
        for layer in &composition.layers {
            let last_key = layer.key_span().map(|(_, last)| last);
            let played = main_duration_of(layer.node)
                .map(|main_ms| layer.offset_ms + layer.component_duration_ms.unwrap_or(main_ms));
            for candidate in [last_key, layer.out_ms, played].into_iter().flatten() {
                end_ms = Some(end_ms.map_or(candidate, |end| end.max(candidate)));
            }
        }
        end_ms.ok_or_else(|| "nothing to fit: the composition has no keys, out points or nested compositions".into())
    }

    pub(super) fn composition_delete(&mut self, delete: &CompositionDelete) -> Result<()> {
        let index = self.composition(&Some(delete.composition.clone()))?;
        self.compositions.remove(index);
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
        let main_durations: Vec<f32> = nodes.iter().map(|node| self.main_duration_ms(*node).unwrap_or(0.0)).collect();
        let composition = &mut self.compositions[index];
        for (node, main_duration_ms) in nodes.into_iter().zip(main_durations) {
            let layer = composition.layer_mut(node);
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
        let (index, nodes) = self.nodes(&stagger.composition, &stagger.nodes)?;
        let interval_ms = check_time(stagger.interval_ms, "interval_ms")?;
        let composition = &mut self.compositions[index];
        let first_start = composition.layer(nodes[0]).map_or(0.0, |layer| layer.start_ms());
        let start_ms = match stagger.start_ms {
            Some(start_ms) => check_time(start_ms, "start_ms")?,
            None => first_start,
        };
        for (position, node) in nodes.into_iter().enumerate() {
            let layer = composition.layer_mut(node);
            let wanted = start_ms + interval_ms * position as f32;
            let delta = wanted - layer.start_ms();
            layer.shift(delta);
        }
        Ok(())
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
    /// The length of the animation `node` plays as an instance of an animated component, if it is one.
    fn main_duration_ms(&self, node: crate::Id) -> Option<f32> {
        let main = self.doc.item(node).and_then(crate::components::instance)?.main;
        let main_composition = self.compositions.iter().find(|composition| composition.frame == main)?;
        Some(main_composition.duration_ms)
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
