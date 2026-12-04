//! Project variables (Design tokens) with modes, such as light and dark (Design: Variables window, kit G-11;
//! Figma's variables, Pencil's themed variables).
//!
//! - A **variable** has a name (`surface`, `fg-2`, `gap-md`) and one value per mode: a colour (`"#FFFFFF"`), a
//!   number (`16`) or a string. A project has its variables and its modes (`light`, `dark` by default) in
//!   `ProjectInfo`, so every design space of the project shares them.
//! - An item **binds** a style field to a variable with [`TokenBindings`] (`Item::tokens`): fill, stroke, text
//!   colour, stroke width, corner radius, font size, and a frame's auto layout gap and padding. Agents write the
//!   binding as `"$surface"` in `design_apply`.
//! - The **mode** an item uses is the one of its nearest frame that sets one (`Frame::variable_mode`), else its
//!   board's (`BoardSettings::variable_mode`), else the project's first mode.
//!
//! **Resolved on apply.** After every board command, and after a variable or a mode changes, [`resolve`] writes
//! each bound value into the item's own fields (`style.fill`, the rectangle's radius, the layout's gap). So the app,
//! the SVG export and `design_check` read plain values and need no lookup, and switching a frame to dark is one
//! command. A binding to a variable that was removed keeps the last value it had.
//!
//! - **Collections** group variables with their own modes (Figma's collections): `Primitives` with one mode,
//!   `Semantic` with `light` and `dark`. Variables without a collection are in the project's default one, whose modes
//!   are the project's. A frame's or board's mode applies to every collection that has a mode of that name; a
//!   collection without it uses its first mode (its default), so modes inherit per collection.
//! - An **alias** is a value `"$other"`: the variable takes the other's value, in the other's collection's mode.
//! - **Text styles** (`text_styles.rs`) are named font settings a text binds as `text_style`; editing the style
//!   reaches every text that uses it.
//!
//! [`VariablesCommand`] is wrapped by `Command::Variables`: `variables_set` (add, change, remove variables and the
//! mode list), `variables_mode_set` (the mode of a board or a frame), `variables_duplicate` (copy variables) and
//! `variables_import_css` (`css_import.rs`: variables from CSS custom properties, the reverse of `variables_css`).
//! `variables_read` (fc-mcp) reads them.

use crate::author::Stamp;
use crate::color::Color16;
use crate::command::{CommandError, Outcome};
use crate::kinds::frame;
use crate::model::{Document, Id, ItemKind, Rgba};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

pub(crate) mod carry;
pub mod css;
pub mod css_import;
mod from_color;
mod paint_bindings;
mod text_styles;
#[cfg(test)]
mod css_import_tests;
#[cfg(test)]
mod paint_tests;
#[cfg(test)]
mod system_tests;
#[cfg(test)]
mod text_style_tests;
#[cfg(test)]
mod token_tests;
pub use css_import::CssImport;
pub use from_color::{ColorField, VariableFromColor, suggest_color_name};
pub use text_styles::{FontReplace, MAX_TEXT_STYLES, TextStyle, TextStyleSpec};

/// The modes a project has before anyone sets them.
pub const DEFAULT_MODES: [&str; 2] = ["light", "dark"];
/// Most variables a project holds, and most modes.
pub const MAX_VARIABLES: usize = 2_000;
pub const MAX_MODES: usize = 16;
/// Longest variable or mode name (characters).
pub const MAX_NAME_CHARS: usize = 64;
/// Most characters of a string variable's value.
pub const MAX_STRING_CHARS: usize = 1_000;
/// Most collections a project holds.
pub const MAX_COLLECTIONS: usize = 64;
/// Longest chain of aliases followed; a longer one (or a loop) is refused when set.
pub const MAX_ALIAS_DEPTH: usize = 16;

/// One value of a variable: a number, a yes/no, or text (a colour is text in `#RRGGBB` or `#RRGGBBAA`; `"$other"`
/// is an alias of another variable).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum VariableValue {
    Number(f32),
    Text(String),
    Bool(bool),
}

/// The variable an alias value points at (`"$brand"` → `brand`).
pub fn alias_of(value: &VariableValue) -> Option<&str> {
    match value {
        VariableValue::Text(text) => text.trim().strip_prefix('$').filter(|name| !name.is_empty()),
        VariableValue::Number(_) | VariableValue::Bool(_) => None,
    }
}

/// What a variable holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VariableKind {
    #[default]
    Color,
    Number,
    String,
    /// Yes or no; binds a node's visibility.
    Boolean,
    /// Milliseconds (Motion: a key's length, a style's or a variant transition's duration; MO16.3).
    Duration,
    /// A curve: a preset name (`ease_out`), `cubic-bezier(x1, y1, x2, y2)` or `spring(0.3)` (Motion: a key's easing;
    /// a saved easing, MO11.6).
    Easing,
}

/// A project variable: a name and one value per mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Variable {
    pub name: String,
    pub kind: VariableKind,
    /// The value in each mode, by mode name. A mode without a value uses the first mode's.
    pub values: BTreeMap<String, VariableValue>,
    /// The collection it is in; `None`: the project's default collection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection: Option<String>,
}

/// A collection of variables with its own modes (the first is its default).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VariableCollection {
    pub name: String,
    pub modes: Vec<String>,
}

impl Variable {
    /// The value in `mode`, else in the first mode that has one.
    pub fn value_in(&self, mode: &str, modes: &[String]) -> Option<&VariableValue> {
        self.values.get(mode).or_else(|| modes.iter().find_map(|mode| self.values.get(mode)))
    }
}

/// The style fields of an item that follow a variable, by variable name (without the `$`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TokenBindings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    /// A text label's text colour, an icon's colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<String>,
    /// A frame's auto layout gap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<String>,
    /// A frame's auto layout padding, every side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<String>,
    /// Shown or hidden, from a boolean variable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<String>,
    /// A text's font family, from a string variable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    /// A text's text style (`text_styles.rs`), by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_style: Option<String>,
}

impl TokenBindings {
    pub fn is_empty(&self) -> bool {
        *self == TokenBindings::default()
    }
}

/// The variables a board's items resolve against: its project's variables, collections, modes and text styles,
/// and the board's mode.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Palette {
    pub variables: HashMap<String, Variable>,
    /// The default collection's modes.
    pub modes: Vec<String>,
    /// The other collections' modes, by collection name.
    pub collections: HashMap<String, Vec<String>>,
    pub text_styles: HashMap<String, TextStyle>,
    pub board_mode: Option<String>,
}

impl Palette {
    /// The palette of `board`'s project.
    pub fn of(ws: &Workspace, board: BoardId) -> Palette {
        let board_mode = ws.board(board).and_then(|board| board.settings.variable_mode.clone());
        Palette::from_info(ws.project_info(board), board_mode)
    }

    /// The palette of a project's fields (what a board read carries), for a reader that has no `Workspace`.
    pub fn from_info(info: &crate::project_info::ProjectInfo, board_mode: Option<String>) -> Palette {
        let variables = info.variables.iter().map(|variable| (variable.name.clone(), variable.clone())).collect();
        let collections = info
            .variable_collections
            .iter()
            .map(|collection| (collection.name.clone(), collection.modes.clone()))
            .collect();
        let text_styles = info.text_styles.iter().map(|style| (style.name.clone(), style.clone())).collect();
        Palette { variables, modes: modes_of(&info.variable_modes), collections, text_styles, board_mode }
    }

    pub fn is_empty(&self) -> bool {
        self.variables.is_empty() && self.text_styles.is_empty()
    }

    /// Every mode of every collection, the default collection's first, each once.
    pub fn all_modes(&self) -> Vec<String> {
        let mut modes = self.modes.clone();
        let mut others: Vec<&String> = self.collections.values().flatten().collect();
        others.sort();
        for mode in others {
            if !modes.contains(mode) {
                modes.push(mode.clone());
            }
        }
        modes
    }

    /// The modes of the collection `variable` is in.
    pub fn modes_of(&self, variable: &Variable) -> &[String] {
        match &variable.collection {
            Some(collection) => self.collections.get(collection).map_or(&self.modes, |modes| modes),
            None => &self.modes,
        }
    }

    /// The value of variable `name` for something whose modes, nearest first, are `chain`: in its collection's first
    /// mode found in `chain` (else the collection's default), following aliases.
    pub fn value(&self, name: &str, chain: &[&str]) -> Option<&VariableValue> {
        let mut current = self.variables.get(name.trim().trim_start_matches('$'))?;
        for _ in 0..MAX_ALIAS_DEPTH {
            let modes = self.modes_of(current);
            let mode = chain.iter().find(|mode| modes.iter().any(|known| known == *mode)).copied();
            let mode = mode.or_else(|| modes.first().map(String::as_str)).unwrap_or_default();
            let value = current.value_in(mode, modes)?;
            match alias_of(value) {
                Some(target) => current = self.variables.get(target)?,
                None => return Some(value),
            }
        }
        None
    }

    /// The colour of variable `name` in `mode` (the app's pickers and swatches). `None` for an unknown name or a
    /// variable that isn't a colour.
    pub fn color(&self, name: &str, mode: &str) -> Option<Rgba> {
        color_of(self.value(name, &[mode])?)
    }

    /// The variable named `name` (with or without the `$`), or an error that lists close names.
    pub fn get(&self, name: &str) -> Result<&Variable, CommandError> {
        let name = name.trim_start_matches('$');
        if let Some(variable) = self.variables.get(name) {
            return Ok(variable);
        }
        let mut close: Vec<&str> = self
            .variables
            .keys()
            .filter(|known| known.contains(name) || name.contains(known.as_str()))
            .map(String::as_str)
            .collect();
        close.sort_unstable();
        close.truncate(5);
        let hint = if close.is_empty() { String::new() } else { format!("; close: {}", close.join(", ")) };
        Err(CommandError(format!("no variable `${name}` in this project (variables_set adds one){hint}")))
    }
}

/// The project's modes, or the default ones.
pub fn modes_of(stored: &[String]) -> Vec<String> {
    if stored.is_empty() { DEFAULT_MODES.iter().map(|mode| (*mode).to_owned()).collect() } else { stored.to_vec() }
}

/// A colour value as `Rgba`.
pub fn color_of(value: &VariableValue) -> Option<Rgba> {
    match value {
        VariableValue::Text(text) => Color16::from_hex(text).map(Rgba::from),
        VariableValue::Number(_) | VariableValue::Bool(_) => None,
    }
}

/// A number value.
pub fn number_of(value: &VariableValue) -> Option<f32> {
    match value {
        VariableValue::Number(number) => Some(*number),
        VariableValue::Text(text) => text.trim().parse().ok(),
        VariableValue::Bool(_) => None,
    }
}

/// A yes/no value.
pub fn bool_of(value: &VariableValue) -> Option<bool> {
    match value {
        VariableValue::Bool(is_on) => Some(*is_on),
        VariableValue::Text(_) | VariableValue::Number(_) => None,
    }
}

/// The modes something inside `item` (itself included) sees, nearest first: the frames' around it, then the board's.
pub fn mode_chain(doc: &Document, palette: &Palette, item: Id) -> Vec<String> {
    mode_chain_in(doc, &frame::parents(doc), palette, item)
}

/// [`mode_chain`] with the board's frame tree (`frame::parents`) built once by a caller that asks for many items.
pub fn mode_chain_in(doc: &Document, parents: &HashMap<Id, Id>, palette: &Palette, item: Id) -> Vec<String> {
    let frame_mode = |id: Id| match doc.item(id).map(|item| &item.kind) {
        Some(ItemKind::Frame(data)) => data.variable_mode.clone(),
        _ => None,
    };
    std::iter::once(item)
        .chain(frame::ancestors(parents, item))
        .filter_map(frame_mode)
        .chain(palette.board_mode.clone())
        .collect()
}

/// The mode `item` uses: its own frame's, the nearest frame around it that sets one, the board's, or the first.
pub fn mode_of(doc: &Document, palette: &Palette, item: Id) -> String {
    let parents = frame::parents(doc);
    let frame_mode = |id: Id| match doc.item(id).map(|item| &item.kind) {
        Some(ItemKind::Frame(data)) => data.variable_mode.clone(),
        _ => None,
    };
    std::iter::once(item)
        .chain(frame::ancestors(&parents, item))
        .find_map(frame_mode)
        .or_else(|| palette.board_mode.clone())
        .or_else(|| palette.modes.first().cloned())
        .unwrap_or_default()
}

/// Writes every bound value into its item for the modes the item sees (see the module doc). One pass over the items
/// with bindings; nothing when the project has no variables or text styles.
pub fn resolve(doc: &mut Document, palette: &Palette) {
    crate::motion::variables::resolve_keys(doc, palette);
    paint_bindings::resolve(doc, palette);
    if palette.is_empty() || !doc.items.iter().any(|item| item.tokens.is_some()) {
        return;
    }
    let parents = frame::parents(doc);
    let frame_modes: HashMap<Id, String> = doc
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Frame(data) => data.variable_mode.clone().map(|mode| (item.id, mode)),
            _ => None,
        })
        .collect();
    for item in doc.items.iter_mut() {
        let Some(tokens) = item.tokens.clone() else { continue };
        let mut chain: Vec<&str> = std::iter::once(item.id)
            .chain(frame::ancestors(&parents, item.id))
            .filter_map(|frame| frame_modes.get(&frame).map(String::as_str))
            .collect();
        if let Some(mode) = &palette.board_mode {
            chain.push(mode);
        }
        let value = |name: &Option<String>| -> Option<&VariableValue> { palette.value(name.as_deref()?, &chain) };
        if let Some(color) = value(&tokens.fill).and_then(color_of) {
            crate::paint::set_own_fill(item, color);
        }
        if let Some(color) = value(&tokens.stroke).and_then(color_of) {
            crate::paint::set_own_stroke(item, color);
        }
        if let Some(color) = value(&tokens.color).and_then(color_of) {
            item.style.text_color = color;
            if matches!(item.kind, ItemKind::Icon(_)) {
                item.style.fill = color;
            }
        }
        if let Some(width) = value(&tokens.stroke_width).and_then(number_of) {
            item.style.stroke_width = width.max(0.0);
        }
        if let Some(is_visible) = value(&tokens.visible).and_then(bool_of) {
            item.is_hidden = !is_visible;
        }
        let style = tokens.text_style.as_ref().and_then(|name| palette.text_styles.get(name));
        if let Some(style) = style {
            style.apply_to(item);
        }
        if let (Some(VariableValue::Text(family)), Some(typeface)) =
            (value(&tokens.font_family), item.typeface.as_mut().filter(|_| matches!(item.kind, ItemKind::Text { .. })))
        {
            typeface.family = Some(family.clone());
        }
        let radius = value(&tokens.radius).and_then(number_of).map(|radius| radius.max(0.0));
        let font_size = value(&tokens.font_size).and_then(number_of);
        let gap = value(&tokens.gap).and_then(number_of);
        let padding = value(&tokens.padding).and_then(number_of).map(|padding| padding.max(0.0));
        if radius.is_some() && matches!(item.kind, ItemKind::Rect { .. } | ItemKind::Frame(_)) {
            // A bound radius is one number for the four corners.
            item.corners = None;
        }
        match &mut item.kind {
            ItemKind::Rect { radius: own } => *own = radius.unwrap_or(*own),
            ItemKind::Text { font_size: own, .. } => *own = font_size.map_or(*own, |size| size.clamp(1.0, 1_000.0)),
            ItemKind::Frame(data) => {
                data.radius = radius.unwrap_or(data.radius);
                if let Some(layout) = &mut data.layout {
                    layout.gap = gap.unwrap_or(layout.gap);
                    if let Some(padding) = padding {
                        layout.padding = crate::auto_layout::Padding::uniform(padding);
                    }
                }
            }
            _ => {}
        }
    }
}

// ------------------------------------------------------------------ commands

/// Variable edits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum VariablesCommand {
    Set(VariablesSet),
    ModeSet(VariableModeSet),
    /// Swaps a font for another across a board and the project's text styles (the missing-fonts list).
    ReplaceFont(FontReplace),
    /// A new colour variable from a layer's colour, bound to it.
    FromColor(VariableFromColor),
    /// Copies variables under new names (the Variables window's Duplicate).
    Duplicate(VariableDuplicate),
    /// Adds variables from CSS custom properties (the Variables window's Import CSS).
    ImportCss(CssImport),
}

impl VariablesCommand {
    pub fn board(&self) -> BoardId {
        match self {
            VariablesCommand::Set(set) => set.board,
            VariablesCommand::ModeSet(mode) => mode.board,
            VariablesCommand::ReplaceFont(replace) => replace.board,
            VariablesCommand::FromColor(from) => from.board,
            VariablesCommand::Duplicate(duplicate) => duplicate.board,
            VariablesCommand::ImportCss(import) => import.board,
        }
    }
}

/// One variable to add or change.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VariableSpec {
    /// Letters, digits, `-`, `_`, `.` and `/`, without the `$`: `surface`, `fg-2`, `space/md`.
    pub name: String,
    /// The same value in every mode: `"#FFFFFF"`, `16` or a string.
    #[serde(default)]
    pub value: Option<VariableValue>,
    /// One value per mode: `{"light": "#FFFFFF", "dark": "#18181B"}`. Wins over `value` for the modes it names.
    #[serde(default)]
    pub values: BTreeMap<String, VariableValue>,
    /// Default: `color` when every value is a hex colour, `number` when every value is a number, `boolean` when
    /// every value is `true`/`false`, the target's kind for aliases (`"$other"`), else `string`.
    #[serde(default)]
    pub kind: Option<VariableKind>,
    /// The collection it goes in (made in `collections`, or already in the project). Default: the project's default
    /// collection. Its `values` are keyed by that collection's modes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection: Option<String>,
}

/// A collection to add, or whose modes or name change.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CollectionSpec {
    pub name: String,
    /// Its modes, in order; the first is its default. Default for a new collection: `["value"]`.
    #[serde(default)]
    pub modes: Option<Vec<String>>,
}

/// A mode's new name, in a collection (`None`: the default collection). Values, frames and boards follow it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ModeRename {
    #[serde(default)]
    pub collection: Option<String>,
    pub from: String,
    pub to: String,
}

/// Adds, changes or removes project variables, collections, modes and text styles (Design: Variables window, kit
/// G-11; text styles in the Assets tab). Pass any board of the project. Items bound to a variable (`"$name"` in
/// `design_apply`) or a text style take the new value at once.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VariablesSet {
    pub board: BoardId,
    /// Variables to add, or to change (by name).
    #[serde(default)]
    pub variables: Vec<VariableSpec>,
    /// Names of variables to remove. Items bound to them keep their last value.
    #[serde(default)]
    pub remove: Vec<String>,
    /// Variables to rename; items bound to them follow the new name. Applied before `variables`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rename: Vec<VariableRename>,
    /// The project's modes, in order (the first is the default). Default: `["light", "dark"]`.
    #[serde(default)]
    pub modes: Option<Vec<String>>,
    /// Collections to add or change, applied first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<CollectionSpec>,
    /// Modes to rename, applied after `collections` and before `variables`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mode_renames: Vec<ModeRename>,
    /// Text styles to add, or to change (by name; only the fields given).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub text_styles: Vec<TextStyleSpec>,
    /// Names of text styles to remove. Texts using one keep their look.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove_text_styles: Vec<String>,
}

/// Copies variables (Design: the Variables window's Duplicate). A copy has the original's kind, collection and value
/// in every mode (an alias keeps following its target) and sits right after the original. Pass any board of the
/// project. Rename a copy with `variables_set`'s `rename`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VariableDuplicate {
    pub board: BoardId,
    /// The variables to copy, by name (with or without `$`).
    pub names: Vec<String>,
    /// The copy's name, when `names` has one variable. Default: `<name>-copy`, then `<name>-copy-2`…
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

/// A variable's new name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VariableRename {
    pub from: String,
    pub to: String,
}

/// Picks the mode a design space or a frame (and what is inside it) uses: `"dark"`, or `null` to inherit
/// (Design: the mode menu of the properties panel).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VariableModeSet {
    pub board: BoardId,
    /// A frame; leave out to set the board's mode.
    #[serde(default)]
    pub item: Option<Id>,
    #[serde(default)]
    pub mode: Option<String>,
}

pub(crate) fn apply(ws: &mut Workspace, cmd: &VariablesCommand, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let outcome = match cmd {
        VariablesCommand::Set(set) => {
            set_variables(ws, set)?;
            Outcome::default()
        }
        VariablesCommand::ModeSet(mode) => {
            set_mode(ws, mode)?;
            Outcome::default()
        }
        VariablesCommand::ReplaceFont(replace) => {
            text_styles::replace_font(ws, replace)?;
            Outcome::default()
        }
        VariablesCommand::FromColor(from) => from_color::apply(ws, from, stamp)?,
        VariablesCommand::Duplicate(duplicate) => duplicate_variables(ws, duplicate)?,
        VariablesCommand::ImportCss(import) => css_import::apply(ws, import)?,
    };
    resolve_project(ws, cmd.board());
    Ok(outcome)
}

fn check_name(name: &str, what: &str) -> Result<String, CommandError> {
    let name = name.trim().trim_start_matches('$');
    let is_valid = !name.is_empty()
        && name.chars().count() <= MAX_NAME_CHARS
        && name.chars().all(|character| character.is_alphanumeric() || "-_./".contains(character));
    if is_valid {
        return Ok(name.to_owned());
    }
    Err(CommandError(format!(
        "a {what} name has 1–{MAX_NAME_CHARS} letters, digits, `-`, `_`, `.` or `/`, not `{name}`"
    )))
}

fn set_variables(ws: &mut Workspace, set: &VariablesSet) -> Result<(), CommandError> {
    if ws.board(set.board).is_none() {
        return Err(CommandError(format!("board {} does not exist", set.board)));
    }
    let modes = match &set.modes {
        Some(modes) => Some(check_modes(modes)?),
        None => None,
    };
    let style_specs = text_styles::expand_from_items(ws, set.board, &set.text_styles)?;
    let info = ws.project_info_mut(set.board).expect("the board exists");
    let mut stored_modes = modes.unwrap_or_else(|| info.variable_modes.clone());
    let mut collections = info.variable_collections.clone();
    for spec in &set.collections {
        let name = check_name(&spec.name, "collection")?;
        let modes = spec.modes.as_ref().map(|modes| check_modes(modes)).transpose()?;
        match collections.iter_mut().find(|known| known.name == name) {
            Some(known) => known.modes = modes.unwrap_or_else(|| known.modes.clone()),
            None => collections.push(VariableCollection { name, modes: modes.unwrap_or_else(|| vec!["value".into()]) }),
        }
    }
    if collections.len() > MAX_COLLECTIONS {
        return Err(CommandError(format!("a project holds at most {MAX_COLLECTIONS} collections")));
    }
    let mut variables = info.variables.clone();
    let mut mode_renames: Vec<(String, String)> = Vec::new();
    for rename in &set.mode_renames {
        let from = rename.from.trim().to_owned();
        let to = check_name(&rename.to, "mode")?;
        let modes = match &rename.collection {
            None => {
                if stored_modes.is_empty() {
                    stored_modes = modes_of(&stored_modes);
                }
                &mut stored_modes
            }
            Some(collection) => match collections.iter_mut().find(|known| known.name == *collection) {
                Some(known) => &mut known.modes,
                None => return Err(CommandError(format!("no collection `{collection}`"))),
            },
        };
        if modes.contains(&to) {
            return Err(CommandError(format!("a mode `{to}` exists already")));
        }
        let Some(slot) = modes.iter_mut().find(|mode| **mode == from) else {
            return Err(CommandError(format!("no mode `{from}` to rename; the modes are {}", modes.join(", "))));
        };
        *slot = to.clone();
        for variable in variables.iter_mut().filter(|variable| variable.collection == rename.collection) {
            if let Some(value) = variable.values.remove(&from) {
                variable.values.insert(to.clone(), value);
            }
        }
        mode_renames.push((from, to));
    }
    let default_modes = modes_of(&stored_modes);
    let mut renames: Vec<(String, String)> = Vec::new();
    for rename in &set.rename {
        let from = rename.from.trim().trim_start_matches('$').to_owned();
        let to = check_name(&rename.to, "variable")?;
        if variables.iter().any(|variable| variable.name == to) {
            return Err(CommandError(format!("a variable `{to}` exists already")));
        }
        let Some(variable) = variables.iter_mut().find(|variable| variable.name == from) else {
            return Err(CommandError(format!("no variable `{from}` to rename")));
        };
        variable.name = to.clone();
        renames.push((from, to));
    }
    for variable in variables.iter_mut() {
        for value in variable.values.values_mut() {
            if let Some((_, to)) = alias_of(value).and_then(|target| renames.iter().find(|(from, _)| from == target)) {
                *value = VariableValue::Text(format!("${to}"));
            }
        }
    }
    for name in &set.remove {
        let name = name.trim().trim_start_matches('$');
        variables.retain(|variable| variable.name != name);
    }
    for spec in &set.variables {
        let name = spec.name.trim().trim_start_matches('$');
        let existing = variables.iter().find(|variable| variable.name == name);
        let existing = existing.and_then(|variable| variable.collection.clone());
        let collection = spec.collection.clone().or(existing);
        let collection_modes = match &collection {
            None => default_modes.clone(),
            Some(collection) => match collections.iter().find(|known| known.name == *collection) {
                Some(known) => known.modes.clone(),
                None => {
                    return Err(CommandError(format!(
                        "no collection `{collection}`; add it in `collections` (with its modes) first"
                    )));
                }
            },
        };
        let variable = variable_from(spec, &collection_modes, &variables)?;
        match variables.iter_mut().find(|known| known.name == variable.name) {
            Some(known) => {
                known.kind = variable.kind;
                known.collection = variable.collection;
                known.values.extend(variable.values);
            }
            None => variables.push(variable),
        }
    }
    if variables.len() > MAX_VARIABLES {
        return Err(CommandError(format!("a project holds at most {MAX_VARIABLES} variables")));
    }
    check_aliases(&variables)?;
    let text_styles = text_styles::apply(&info.text_styles, &style_specs, &set.remove_text_styles)?;
    info.variables = variables;
    info.variable_modes = stored_modes;
    info.variable_collections = collections;
    info.text_styles = text_styles;
    text_styles::unbind_removed(ws, set.board, &set.remove_text_styles);
    if !renames.is_empty() {
        rename_bindings(ws, set.board, &renames);
    }
    if !mode_renames.is_empty() {
        rename_modes(ws, set.board, &mode_renames);
    }
    Ok(())
}

/// The first free name of `name-copy`, `name-copy-2`… among `variables`, cut so it stays a valid name.
pub fn duplicate_name(variables: &[Variable], name: &str) -> String {
    let is_taken = |candidate: &str| variables.iter().any(|variable| variable.name == candidate);
    let suffixes = std::iter::once("-copy".to_owned()).chain((2..).map(|number| format!("-copy-{number}")));
    let candidates = suffixes.map(|suffix| {
        let room = MAX_NAME_CHARS.saturating_sub(suffix.chars().count());
        name.chars().take(room).chain(suffix.chars()).collect::<String>()
    });
    candidates.into_iter().find(|candidate| !is_taken(candidate)).expect("an unbounded series")
}

fn duplicate_variables(ws: &mut Workspace, duplicate: &VariableDuplicate) -> Result<Outcome, CommandError> {
    if ws.board(duplicate.board).is_none() {
        return Err(CommandError(format!("board {} does not exist", duplicate.board)));
    }
    if duplicate.names.is_empty() {
        return Err(CommandError("name the variables to duplicate".into()));
    }
    if duplicate.to.is_some() && duplicate.names.len() != 1 {
        return Err(CommandError("`to` names the copy of one variable; give one name".into()));
    }
    let info = ws.project_info_mut(duplicate.board).expect("the board exists");
    let mut variables = info.variables.clone();
    let mut notes = Vec::new();
    for name in &duplicate.names {
        let name = name.trim().trim_start_matches('$');
        let Some(at) = variables.iter().position(|variable| variable.name == name) else {
            let palette = Palette::from_info(info, None);
            return Err(palette.get(name).err().unwrap_or_else(|| CommandError(format!("no variable `${name}`"))));
        };
        let copy_name = match &duplicate.to {
            Some(to) => check_name(to, "variable")?,
            None => duplicate_name(&variables, name),
        };
        if variables.iter().any(|variable| variable.name == copy_name) {
            return Err(CommandError(format!("a variable `{copy_name}` exists already")));
        }
        let mut copy = variables[at].clone();
        copy.name = copy_name.clone();
        variables.insert(at + 1, copy);
        notes.push(format!("`{name}` copied as `{copy_name}`"));
    }
    if variables.len() > MAX_VARIABLES {
        return Err(CommandError(format!("a project holds at most {MAX_VARIABLES} variables")));
    }
    info.variables = variables;
    Ok(Outcome { notes, ..Outcome::default() })
}

fn check_modes(modes: &[String]) -> Result<Vec<String>, CommandError> {
    if modes.is_empty() || modes.len() > MAX_MODES {
        return Err(CommandError(format!("a collection has 1–{MAX_MODES} modes")));
    }
    let checked = modes.iter().map(|mode| check_name(mode, "mode")).collect::<Result<Vec<_>, _>>()?;
    let unique: HashSet<&String> = checked.iter().collect();
    if unique.len() != checked.len() {
        return Err(CommandError("mode names must be unique".into()));
    }
    Ok(checked)
}

/// Refuses aliases to missing variables, of another kind, or in a loop.
fn check_aliases(variables: &[Variable]) -> Result<(), CommandError> {
    let by_name: HashMap<&str, &Variable> =
        variables.iter().map(|variable| (variable.name.as_str(), variable)).collect();
    for variable in variables {
        for value in variable.values.values() {
            let Some(mut target) = alias_of(value) else { continue };
            let mut seen: HashSet<&str> = HashSet::from([variable.name.as_str()]);
            for _ in 0..=MAX_ALIAS_DEPTH {
                let Some(found) = by_name.get(target) else {
                    let name = &variable.name;
                    return Err(CommandError(format!("`{name}` is an alias of `${target}`, which doesn't exist")));
                };
                if found.kind != variable.kind {
                    return Err(CommandError(format!(
                        "`{}` ({:?}) can't alias `{target}` ({:?})",
                        variable.name, variable.kind, found.kind
                    )));
                }
                if !seen.insert(found.name.as_str()) {
                    return Err(CommandError(format!("the aliases of `{}` loop", variable.name)));
                }
                let next = found.values.values().find_map(alias_of);
                match next {
                    Some(next) => target = next,
                    None => break,
                }
            }
        }
    }
    Ok(())
}

/// Points frames and boards of the project that used a renamed mode at its new name.
fn rename_modes(ws: &mut Workspace, board: BoardId, renames: &[(String, String)]) {
    let project = ws.project_of(board);
    let boards: Vec<BoardId> = ws.boards.keys().copied().filter(|id| ws.project_of(*id) == project).collect();
    let renamed = |mode: &mut Option<String>| {
        if let Some((_, to)) = renames.iter().find(|(from, _)| mode.as_deref() == Some(from.as_str())) {
            *mode = Some(to.clone());
        }
    };
    for id in boards {
        let Some(board) = ws.board_mut(id) else { continue };
        renamed(&mut board.settings.variable_mode);
        for item in board.doc.items.iter_mut() {
            if let ItemKind::Frame(data) = &mut item.kind {
                renamed(&mut data.variable_mode);
            }
        }
    }
}

/// Points every binding in the project at the variables' new names.
fn rename_bindings(ws: &mut Workspace, board: BoardId, renames: &[(String, String)]) {
    let project = ws.project_of(board);
    let boards: Vec<BoardId> = ws.boards.keys().copied().filter(|id| ws.project_of(*id) == project).collect();
    let renamed = |name: &mut Option<String>| {
        if let Some((_, to)) = renames.iter().find(|(from, _)| name.as_deref() == Some(from.as_str())) {
            *name = Some(to.clone());
        }
    };
    for id in boards {
        let Some(board) = ws.board_mut(id) else { continue };
        for paint in board.doc.items.iter_mut().filter_map(|item| item.paint.as_mut()) {
            paint_bindings::rename(paint, renames);
        }
        for tokens in board.doc.items.iter_mut().filter_map(|item| item.tokens.as_mut()) {
            for binding in [
                &mut tokens.fill,
                &mut tokens.stroke,
                &mut tokens.color,
                &mut tokens.stroke_width,
                &mut tokens.radius,
                &mut tokens.font_size,
                &mut tokens.gap,
                &mut tokens.padding,
                &mut tokens.visible,
                &mut tokens.font_family,
            ] {
                renamed(binding);
            }
        }
    }
}

fn variable_from(spec: &VariableSpec, modes: &[String], known: &[Variable]) -> Result<Variable, CommandError> {
    let name = check_name(&spec.name, "variable")?;
    let mut values: BTreeMap<String, VariableValue> = BTreeMap::new();
    if let Some(value) = &spec.value {
        for mode in modes {
            values.insert(mode.clone(), value.clone());
        }
    }
    for (mode, value) in &spec.values {
        let mode = check_name(mode, "mode")?;
        if !modes.contains(&mode) {
            let known = modes.join(", ");
            return Err(CommandError(format!("variable `{name}`: no mode `{mode}`; its modes are {known}")));
        }
        values.insert(mode, value.clone());
    }
    if values.is_empty() {
        return Err(CommandError(format!("variable `{name}` needs a `value` or `values`")));
    }
    let existing = known.iter().find(|variable| variable.name == name);
    let kind = spec
        .kind
        .or_else(|| existing.map(|variable| variable.kind))
        .unwrap_or_else(|| guess_kind(values.values(), known));
    for (mode, value) in &values {
        if alias_of(value).is_some() {
            continue;
        }
        let is_valid = match (kind, value) {
            (VariableKind::Color, value) => color_of(value).is_some(),
            (VariableKind::Number, value) => number_of(value).is_some_and(f32::is_finite),
            (VariableKind::Boolean, value) => bool_of(value).is_some(),
            (VariableKind::String, VariableValue::Text(text)) => text.chars().count() <= MAX_STRING_CHARS,
            (VariableKind::String, VariableValue::Number(number)) => number.is_finite(),
            (VariableKind::String, VariableValue::Bool(_)) => false,
            (VariableKind::Duration, value) => number_of(value)
                .is_some_and(|duration_ms| (0.0..=crate::motion::timing::MAX_DURATION_VALUE_MS).contains(&duration_ms)),
            (VariableKind::Easing, VariableValue::Text(text)) => crate::motion::timing::parse_easing(text).is_ok(),
            (VariableKind::Easing, VariableValue::Number(_) | VariableValue::Bool(_)) => false,
        };
        if !is_valid {
            return Err(CommandError(format!("variable `{name}` has a bad {kind:?} value in mode `{mode}`")));
        }
    }
    let collection = spec.collection.clone().or_else(|| existing.and_then(|variable| variable.collection.clone()));
    Ok(Variable { name, kind, values, collection })
}

fn guess_kind<'a>(values: impl Iterator<Item = &'a VariableValue> + Clone, known: &[Variable]) -> VariableKind {
    if let Some(target) = values.clone().find_map(alias_of)
        && let Some(found) = known.iter().find(|variable| variable.name == target)
    {
        return found.kind;
    }
    if values.clone().all(|value| matches!(value, VariableValue::Number(_))) {
        return VariableKind::Number;
    }
    if values.clone().all(|value| matches!(value, VariableValue::Bool(_))) {
        return VariableKind::Boolean;
    }
    if values.clone().all(|value| color_of(value).is_some()) {
        return VariableKind::Color;
    }
    let is_curve = |value: &VariableValue| match value {
        VariableValue::Text(text) => {
            let text = text.trim();
            (text.starts_with("cubic-bezier(") || text.starts_with("spring("))
                && crate::motion::timing::parse_easing(text).is_ok()
        }
        VariableValue::Number(_) | VariableValue::Bool(_) => false,
    };
    if values.clone().all(is_curve) {
        return VariableKind::Easing;
    }
    VariableKind::String
}

fn set_mode(ws: &mut Workspace, set: &VariableModeSet) -> Result<(), CommandError> {
    let mode = set.mode.as_deref().map(|mode| check_name(mode, "mode")).transpose()?;
    if let Some(mode) = &mode {
        let info = ws.project_info(set.board);
        let mut modes = modes_of(&info.variable_modes);
        modes.extend(info.variable_collections.iter().flat_map(|collection| collection.modes.iter().cloned()));
        if !modes.contains(mode) {
            return Err(CommandError(format!("no mode `{mode}`; the project's modes are {}", modes.join(", "))));
        }
    }
    let board = ws.board_mut(set.board).ok_or_else(|| CommandError(format!("board {} does not exist", set.board)))?;
    let Some(item) = set.item else {
        board.settings.variable_mode = mode;
        return Ok(());
    };
    match board.doc.item_mut(item).map(|item| &mut item.kind) {
        Some(ItemKind::Frame(data)) => {
            data.variable_mode = mode;
            Ok(())
        }
        Some(_) => Err(CommandError(format!("item {item} is not a frame; only frames and boards have a mode"))),
        None => Err(CommandError(format!("item {item} does not exist"))),
    }
}

/// Resolves every board of `board`'s project again.
pub(crate) fn resolve_project(ws: &mut Workspace, board: BoardId) {
    let project = ws.project_of(board);
    let boards: Vec<BoardId> = ws.boards.keys().copied().filter(|id| ws.project_of(*id) == project).collect();
    for id in boards {
        let palette = Palette::of(ws, id);
        if let Some(board) = ws.board_mut(id) {
            // A size or a text style that changed re-measures texts and lays the frames out again.
            let laid_out = crate::auto_layout::Before::note(&board.doc);
            resolve(&mut board.doc, &palette);
            laid_out.reflow(&mut board.doc, frame::Adoption::Explicit);
            resolve(&mut board.doc, &palette);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate};
    use crate::math::v2;

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    fn surface() -> VariableSpec {
        let values = BTreeMap::from([
            ("light".to_owned(), VariableValue::Text("#FFFFFF".into())),
            ("dark".to_owned(), VariableValue::Text("#18181B".into())),
        ]);
        VariableSpec { name: "surface".into(), values, ..VariableSpec::default() }
    }

    #[test]
    fn a_bound_fill_follows_the_frames_mode_and_the_variables_value() {
        let mut ws = Workspace::default();
        let board = ws.add_project("Design");
        let set = VariablesSet { board, variables: vec![surface()], ..VariablesSet::default() };
        command::apply(&mut ws, &Command::Variables(VariablesCommand::Set(set)), &stamp()).unwrap();
        let kind = ItemKind::Frame(crate::kinds::Frame::default());
        let create = ItemCreate {
            board,
            kind,
            pos: Some(v2(0.0, 0.0)),
            size: Some(v2(100.0, 100.0)),
            name: None,
            wall: None,
            index: None,
        };
        let frame = command::apply(&mut ws, &Command::ItemCreate(create), &stamp()).unwrap().items[0];
        let doc = &mut ws.board_mut(board).unwrap().doc;
        doc.item_mut(frame).unwrap().tokens = Some(TokenBindings { fill: Some("surface".into()), ..Default::default() });
        let fill = |ws: &Workspace| ws.board(board).unwrap().doc.item(frame).unwrap().style.fill;
        let dark = VariableModeSet { board, item: Some(frame), mode: Some("dark".into()) };
        command::apply(&mut ws, &Command::Variables(VariablesCommand::ModeSet(dark)), &stamp()).unwrap();
        assert_eq!(fill(&ws), Rgba::rgb(0x18, 0x18, 0x1B));
        let light = VariableModeSet { board, item: Some(frame), mode: None };
        command::apply(&mut ws, &Command::Variables(VariablesCommand::ModeSet(light)), &stamp()).unwrap();
        assert_eq!(fill(&ws), Rgba::rgb(255, 255, 255));
        let mut grey = VariableSpec { name: "bg".into(), ..surface() };
        grey.values.insert("light".into(), VariableValue::Text("#EEEEEE".into()));
        let rename = vec![VariableRename { from: "surface".into(), to: "bg".into() }];
        let set = VariablesSet { board, variables: vec![grey], rename, ..VariablesSet::default() };
        command::apply(&mut ws, &Command::Variables(VariablesCommand::Set(set)), &stamp()).unwrap();
        assert_eq!(fill(&ws), Rgba::rgb(0xEE, 0xEE, 0xEE));
        let bound = ws.board(board).unwrap().doc.item(frame).unwrap().tokens.clone().unwrap();
        assert_eq!(bound.fill.as_deref(), Some("bg"));
    }

    #[test]
    fn bad_names_values_and_modes_are_refused() {
        let mut ws = Workspace::default();
        let board = ws.add_project("Design");
        let bad_name = VariableSpec { name: "two words".into(), ..surface() };
        let bad_value = VariableSpec {
            name: "x".into(),
            value: Some(VariableValue::Text("#GGGGGG".into())),
            kind: Some(VariableKind::Color),
            ..VariableSpec::default()
        };
        for spec in [bad_name, bad_value] {
            let set = VariablesSet { board, variables: vec![spec], ..VariablesSet::default() };
            assert!(command::apply(&mut ws, &Command::Variables(VariablesCommand::Set(set)), &stamp()).is_err());
        }
        let mode = VariableModeSet { board, item: None, mode: Some("sepia".into()) };
        assert!(command::apply(&mut ws, &Command::Variables(VariablesCommand::ModeSet(mode)), &stamp()).is_err());
        assert!(ws.project_info(board).variables.is_empty());
    }
}
