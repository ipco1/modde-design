//! "Copy as CSS" for variables (Design: the Variables window): the chosen variables as CSS custom properties. The
//! first mode of a variable's collection goes in `:root`; every other mode only overrides what differs, in
//! `[data-mode="<mode>"]`, as the code export writes them. An alias becomes `var(--other)`.

use super::{Palette, Variable, VariableKind, VariableValue, alias_of, color_of, number_of};
use crate::color::Color16;
use crate::command::CommandError;
use std::fmt::Write;

/// A variable's name as a CSS custom property name (without `--`): letters, digits, `-` and `_`.
pub fn property_name(name: &str) -> String {
    let is_kept = |character: char| character.is_ascii_alphanumeric() || character == '_';
    name.chars().map(|character| if is_kept(character) { character } else { '-' }).collect()
}

/// Whether a number variable holds a plain number rather than a length, going by the words of its name: `opacity`,
/// `weight`, `ratio`, `scale`, `leading`, `order`, `flex`, `line-height` or `z-index` in any part of it
/// (`Text/line-height`, `font_weight`; not `border-radius` or `duration`). Every other number is a length in pixels.
// ponytail: a number variable has no unit in the model, so the name decides. Add a unit to `VariableKind::Number`
// if designers name these differently.
pub fn is_unitless(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let words: Vec<&str> = lower.split(|character: char| !character.is_ascii_alphanumeric()).collect();
    let is_word = |wanted: &str| words.contains(&wanted);
    let is_pair = |first: &str, second: &str| words.windows(2).any(|pair| pair[0] == first && pair[1] == second);
    ["opacity", "weight", "ratio", "scale", "leading", "order", "flex"].iter().any(|word| is_word(word))
        || is_pair("line", "height")
        || is_pair("z", "index")
}

/// The CSS for the variables called `names` (every variable when empty), sorted by name. A name that isn't a
/// variable is an error that lists close ones. Booleans and easings have no CSS form and are left out.
pub fn to_css(palette: &Palette, names: &[String]) -> Result<String, CommandError> {
    let mut chosen: Vec<&Variable> = if names.is_empty() {
        palette.variables.values().collect()
    } else {
        names.iter().map(|name| palette.get(name)).collect::<Result<_, _>>()?
    };
    chosen.sort_by(|a, b| a.name.cmp(&b.name));
    chosen.dedup_by(|a, b| a.name == b.name);
    // `:root` first, then one block per other mode in the order modes first appear.
    let mut blocks: Vec<(String, String)> = vec![(":root".to_owned(), String::new())];
    for variable in chosen {
        let modes = palette.modes_of(variable);
        let first = modes.first().and_then(|first| variable.value_in(first, modes));
        let property = property_name(&variable.name);
        if let Some(value) = first.and_then(|value| css_value(variable, value)) {
            let _ = writeln!(blocks[0].1, "  --{property}: {value};");
        }
        for mode in modes.iter().skip(1) {
            let differs = variable.values.get(mode).filter(|value| Some(*value) != first);
            let Some(value) = differs.and_then(|value| css_value(variable, value)) else { continue };
            let selector = format!("[data-mode=\"{mode}\"]");
            let index = match blocks.iter().position(|(known, _)| *known == selector) {
                Some(index) => index,
                None => {
                    blocks.push((selector, String::new()));
                    blocks.len() - 1
                }
            };
            let _ = writeln!(blocks[index].1, "  --{property}: {value};");
        }
    }
    let rules: Vec<String> = blocks
        .into_iter()
        .filter(|(_, lines)| !lines.is_empty())
        .map(|(selector, lines)| format!("{selector} {{\n{lines}}}\n"))
        .collect();
    Ok(rules.join("\n"))
}

/// The CSS value of one mode's value, `None` for a kind CSS has no custom property form for.
fn css_value(variable: &Variable, value: &VariableValue) -> Option<String> {
    if let Some(target) = alias_of(value) {
        return Some(format!("var(--{})", property_name(target)));
    }
    match variable.kind {
        VariableKind::Color => color_of(value).map(|color| Color16::from(color).to_hex()),
        VariableKind::Number if is_unitless(&variable.name) => number_of(value).map(|number| number.to_string()),
        VariableKind::Number => number_of(value).map(|number| format!("{number}px")),
        VariableKind::Duration => number_of(value).map(|duration_ms| format!("{duration_ms}ms")),
        VariableKind::String => match value {
            VariableValue::Text(text) => {
                let escaped = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " ");
                Some(format!("\"{escaped}\""))
            }
            VariableValue::Number(_) | VariableValue::Bool(_) => None,
        },
        VariableKind::Boolean | VariableKind::Easing => None,
    }
}
