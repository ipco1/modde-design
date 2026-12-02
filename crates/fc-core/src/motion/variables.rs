//! Colour variables in fill keys: a key may name a variable (`"$ink-hover"`, a component's hover token) instead of
//! a colour. The key keeps the name and holds the variable's colour in its composition frame's mode, and a main
//! component's composition keeps the colours its instances in other modes play, so evaluating a frame needs no
//! palette; [`resolve_keys`] writes the colours again after every board command, every Motion command and every
//! change of variables or modes (it runs inside `variables::resolve`).

use super::composition::{Composition, InstanceColor, KeyValue};
use crate::components;
use crate::design_tree::spec::{ColorChoice, ColorValue};
use crate::kinds::frame;
use crate::model::{Document, Id, Item, Rgba};
use crate::variables::{self, Palette};
use std::collections::{BTreeSet, HashMap};

/// The colour a key's `value` stands for, with the variable it names (if any), in the modes `chain` (nearest
/// first).
pub fn key_color(palette: &Palette, chain: &[String], value: &ColorValue) -> Result<(Rgba, Option<String>), String> {
    match value.choice()? {
        ColorChoice::Plain(color) => Ok((color, None)),
        ColorChoice::Variable(name) => {
            let variable = palette.get(name).map_err(|error| error.0)?;
            let modes: Vec<&str> = chain.iter().map(String::as_str).collect();
            let color = palette.value(&variable.name, &modes).and_then(variables::color_of);
            match color {
                Some(color) => Ok((color, Some(variable.name.clone()))),
                None => Err(format!("`${name}` is not a colour variable")),
            }
        }
    }
}

/// Writes every variable-bound key's colour for the current variables and modes, and on a main component's
/// composition the colours its instances in other modes play (`Composition::instance_colors`). Nothing when no key
/// names a variable.
pub fn resolve_keys(doc: &mut Document, palette: &Palette) {
    super::timing::resolve(doc, palette);
    let has_bound_keys = doc.timeline.compositions.iter().any(|composition| !bound_variables(composition).is_empty());
    if !has_bound_keys {
        return;
    }
    let parents = frame::parents(doc);
    let chains: Vec<Vec<String>> = doc
        .timeline
        .compositions
        .iter()
        .map(|composition| variables::mode_chain_in(doc, &parents, palette, composition.frame))
        .collect();
    let instance_colors: Vec<Vec<InstanceColor>> = doc
        .timeline
        .compositions
        .iter()
        .zip(&chains)
        .map(|(composition, chain)| instance_colors(doc, &parents, palette, composition, chain))
        .collect();
    let compositions = doc.timeline.compositions.iter_mut().zip(chains).zip(instance_colors);
    for ((composition, chain), colors) in compositions {
        let modes: Vec<&str> = chain.iter().map(String::as_str).collect();
        let keys = composition.layers.iter_mut().flat_map(|layer| &mut layer.tracks).flat_map(|track| &mut track.keys);
        for key in keys {
            let Some(name) = &key.variable else { continue };
            // A variable removed since keeps the last colour it gave.
            if let Some(color) = palette.value(name, &modes).and_then(variables::color_of) {
                key.value = KeyValue::Color(color);
            }
        }
        composition.instance_colors = colors;
    }
}

/// The variables `composition`'s fill keys name, sorted (so the cache comes out the same on every machine).
fn bound_variables(composition: &Composition) -> BTreeSet<&str> {
    let keys = composition.layers.iter().flat_map(|layer| &layer.tracks).flat_map(|track| &track.keys);
    keys.filter_map(|key| key.variable.as_deref()).collect()
}

/// The colours `composition`'s bound variables take in the instances of its frame that see other modes than the
/// frame (`main_chain`), in board order; empty unless the frame is a main component.
fn instance_colors(
    doc: &Document,
    parents: &HashMap<Id, Id>,
    palette: &Palette,
    composition: &Composition,
    main_chain: &[String],
) -> Vec<InstanceColor> {
    if !doc.item(composition.frame).is_some_and(components::is_main) {
        return Vec::new();
    }
    let names = bound_variables(composition);
    let main_modes: Vec<&str> = main_chain.iter().map(String::as_str).collect();
    let is_instance =
        |item: &&Item| components::instance(item).is_some_and(|instance| instance.main == composition.frame);
    let mut colors = Vec::new();
    for instance in doc.items.iter().filter(is_instance) {
        let chain = variables::mode_chain_in(doc, parents, palette, instance.id);
        if chain == main_chain {
            continue;
        }
        let modes: Vec<&str> = chain.iter().map(String::as_str).collect();
        for name in &names {
            let color = palette.value(name, &modes).and_then(variables::color_of);
            let main_color = palette.value(name, &main_modes).and_then(variables::color_of);
            if let Some(color) = color
                && Some(color) != main_color
            {
                colors.push(InstanceColor { instance: instance.id, variable: (*name).to_owned(), color });
            }
        }
    }
    colors
}
