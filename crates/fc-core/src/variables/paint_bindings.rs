//! Variables in paint: a gradient stop or a shadow that follows a colour variable (`GradientStop::variable`,
//! `Shadow::variable`). [`resolve`] writes each one's colour for the modes its item sees, as the item's own
//! bindings are (`variables::resolve`); a binding to a variable that was removed or isn't a colour keeps the last
//! colour it had.

use super::{Palette, color_of, mode_chain_in};
use crate::kinds::frame;
use crate::model::{Document, Id};
use crate::paint::Paint;

/// Writes the colour of every bound stop and shadow. One pass over the items that have bindings.
pub(super) fn resolve(doc: &mut Document, palette: &Palette) {
    if palette.variables.is_empty() {
        return;
    }
    let bound: Vec<Id> = doc
        .items
        .iter()
        .filter(|item| item.paint.as_ref().is_some_and(|paint| paint.variables().next().is_some()))
        .map(|item| item.id)
        .collect();
    if bound.is_empty() {
        return;
    }
    let parents = frame::parents(doc);
    for id in bound {
        let chain = mode_chain_in(doc, &parents, palette, id);
        let chain: Vec<&str> = chain.iter().map(String::as_str).collect();
        let Some(paint) = doc.item_mut(id).and_then(|item| item.paint.as_mut()) else { continue };
        resolve_paint(paint, palette, &chain);
    }
}

fn resolve_paint(paint: &mut Paint, palette: &Palette, chain: &[&str]) {
    use crate::paint::EffectKind;
    let color_of_variable = |name: &str| palette.value(name, chain).and_then(color_of);
    for fill in &mut paint.fills {
        let Some(stops) = fill.kind.stops_mut() else { continue };
        for stop in stops {
            if let Some(color) = stop.variable.as_deref().and_then(color_of_variable) {
                stop.color = color;
            }
        }
    }
    for effect in &mut paint.effects {
        if let EffectKind::DropShadow(shadow) | EffectKind::InnerShadow(shadow) = &mut effect.kind
            && let Some(color) = shadow.variable.as_deref().and_then(color_of_variable)
        {
            shadow.color = color;
        }
    }
}

/// Points the paint's bindings at the variables' new names.
pub(super) fn rename(paint: &mut Paint, renames: &[(String, String)]) {
    for binding in paint.variables_mut() {
        if let Some((_, to)) = renames.iter().find(|(from, _)| binding.as_deref() == Some(from.as_str())) {
            *binding = Some(to.clone());
        }
    }
}
