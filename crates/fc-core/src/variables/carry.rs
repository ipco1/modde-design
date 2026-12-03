//! Pasting Design layers into another project (Figma's and Paper's copy between files): the variables and text
//! styles the layers are bound to come along, by name. A name the destination already has keeps the destination's
//! value, so there is no conflict to settle. A pasted layer's bound values are resolved against the destination, so
//! its colours stay bound instead of turning into plain values.

use super::{MAX_VARIABLES, Palette, TokenBindings, Variable, VariableCollection, VariableValue, alias_of, modes_of};
use super::text_styles::MAX_TEXT_STYLES;
use crate::workspace::{BoardId, Workspace};
use std::collections::BTreeSet;

/// Copies into the project of `to` what `used` binds and that project lacks, from the project of `from`. Does
/// nothing when both boards are in one project, or `from` is gone. Returns how many variables and text styles
/// were added.
pub(crate) fn carry<'a>(
    ws: &mut Workspace,
    from: BoardId,
    to: BoardId,
    used: impl Iterator<Item = &'a TokenBindings>,
) -> usize {
    if ws.board(from).is_none() || ws.project_of(from) == ws.project_of(to) {
        return 0;
    }
    let source = Palette::of(ws, from);
    let (mut variable_names, mut style_names) = (BTreeSet::new(), BTreeSet::new());
    for bindings in used {
        let fields = [
            &bindings.fill,
            &bindings.stroke,
            &bindings.color,
            &bindings.stroke_width,
            &bindings.radius,
            &bindings.font_size,
            &bindings.gap,
            &bindings.padding,
            &bindings.visible,
            &bindings.font_family,
        ];
        variable_names.extend(fields.into_iter().flatten().cloned());
        style_names.extend(bindings.text_style.iter().cloned());
    }
    let variable_names = with_aliases(&source, variable_names);
    let Some(info) = ws.project_info_mut(to) else { return 0 };
    let known: BTreeSet<String> = info.variables.iter().map(|variable| variable.name.clone()).collect();
    let destination_modes = modes_of(&info.variable_modes);
    let mut added = 0;
    for name in variable_names.iter().filter(|name| !known.contains(*name)) {
        let Some(variable) = source.variables.get(name) else { continue };
        if info.variables.len() >= MAX_VARIABLES {
            break;
        }
        let collection_modes = match &variable.collection {
            None => destination_modes.clone(),
            Some(collection) => match info.variable_collections.iter().find(|known| known.name == *collection) {
                Some(known) => known.modes.clone(),
                None => {
                    let modes = source.collections.get(collection).cloned().unwrap_or_else(|| destination_modes.clone());
                    info.variable_collections.push(VariableCollection { name: collection.clone(), modes: modes.clone() });
                    modes
                }
            },
        };
        let values = remap_values(variable, source.modes_of(variable), &collection_modes);
        info.variables.push(Variable { values, ..variable.clone() });
        added += 1;
    }
    for name in style_names {
        let is_missing = !info.text_styles.iter().any(|style| style.name == name);
        let Some(style) = source.text_styles.get(&name).filter(|_| is_missing) else { continue };
        if info.text_styles.len() >= MAX_TEXT_STYLES {
            break;
        }
        info.text_styles.push(style.clone());
        added += 1;
    }
    added
}

/// `names` plus every variable they alias, however deep.
fn with_aliases(source: &Palette, names: BTreeSet<String>) -> BTreeSet<String> {
    let mut all = names;
    let mut pending: Vec<String> = all.iter().cloned().collect();
    while let Some(name) = pending.pop() {
        let Some(variable) = source.variables.get(&name) else { continue };
        for target in variable.values.values().filter_map(alias_of) {
            if all.insert(target.to_owned()) {
                pending.push(target.to_owned());
            }
        }
    }
    all
}

/// One value per mode of the destination: the source's value in the same-named mode, else its first mode's.
fn remap_values(
    variable: &Variable,
    source_modes: &[String],
    destination_modes: &[String],
) -> std::collections::BTreeMap<String, VariableValue> {
    destination_modes
        .iter()
        .filter_map(|mode| {
            let value = variable.value_in(mode, source_modes)?;
            Some((mode.clone(), value.clone()))
        })
        .collect()
}
