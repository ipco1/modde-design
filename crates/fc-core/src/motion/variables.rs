//! Colour variables in fill keys: a key may name a variable (`"$ink-hover"`, a component's hover token) instead of
//! a colour. The key keeps the name and holds the variable's colour in its composition frame's mode, so evaluating
//! a frame needs no palette; [`resolve_keys`] writes the colours again after every board command and every change
//! of variables or modes (it runs inside `variables::resolve`).

use super::composition::KeyValue;
use crate::design_tree::spec::{ColorChoice, ColorValue};
use crate::model::{Document, Rgba};
use crate::variables::{self, Palette};

/// The colour a key's `value` stands for, with the variable it names (if any), in the modes `chain` (nearest
/// first).
pub fn key_color(palette: &Palette, chain: &[String], value: &ColorValue) -> Result<(Rgba, Option<String>), String> {
    match value.choice()? {
        ColorChoice::Plain(color) => Ok((color, None)),
        ColorChoice::Variable(name) => {
            let variable = palette.get(&name).map_err(|error| error.0)?;
            let modes: Vec<&str> = chain.iter().map(String::as_str).collect();
            let color = palette.value(&variable.name, &modes).and_then(variables::color_of);
            match color {
                Some(color) => Ok((color, Some(variable.name.clone()))),
                None => Err(format!("`${name}` is not a colour variable")),
            }
        }
    }
}

/// Writes every variable-bound key's colour for the current variables and modes. Nothing when no key names one.
// ponytail: a key resolves in its composition frame's mode; an instance in another mode (a dark frame) plays its
// main's light colours. Resolve per target node when components are used across modes.
pub fn resolve_keys(doc: &mut Document, palette: &Palette) {
    let has_bound_keys = doc.timeline.compositions.iter().any(|composition| {
        composition.layers.iter().flat_map(|layer| &layer.tracks).flat_map(|track| &track.keys).any(|key| {
            key.variable.is_some()
        })
    });
    if !has_bound_keys {
        return;
    }
    let chains: Vec<Vec<String>> =
        doc.timeline.compositions.iter().map(|composition| variables::mode_chain(doc, palette, composition.frame)).collect();
    for (composition, chain) in doc.timeline.compositions.iter_mut().zip(chains) {
        let modes: Vec<&str> = chain.iter().map(String::as_str).collect();
        let keys = composition.layers.iter_mut().flat_map(|layer| &mut layer.tracks).flat_map(|track| &mut track.keys);
        for key in keys {
            let Some(name) = &key.variable else { continue };
            // A variable removed since keeps the last colour it gave.
            if let Some(color) = palette.value(name, &modes).and_then(variables::color_of) {
                key.value = KeyValue::Color(color);
            }
        }
    }
}
