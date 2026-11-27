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
//! [`VariablesCommand`] is wrapped by `Command::Variables`: `variables_set` (add, change, remove variables and the
//! mode list) and `variables_mode_set` (the mode of a board or a frame). `variables_read` (fc-mcp) reads them.

use crate::color::Color16;
use crate::command::{CommandError, Outcome};
use crate::kinds::frame;
use crate::model::{Document, Id, ItemKind, Rgba};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// The modes a project has before anyone sets them.
pub const DEFAULT_MODES: [&str; 2] = ["light", "dark"];
/// Most variables a project holds, and most modes.
pub const MAX_VARIABLES: usize = 2_000;
pub const MAX_MODES: usize = 16;
/// Longest variable or mode name (characters).
pub const MAX_NAME_CHARS: usize = 64;
/// Most characters of a string variable's value.
pub const MAX_STRING_CHARS: usize = 1_000;

/// One value of a variable: a number, or text (a colour is text in `#RRGGBB` or `#RRGGBBAA`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum VariableValue {
    Number(f32),
    Text(String),
}

/// What a variable holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VariableKind {
    #[default]
    Color,
    Number,
    String,
}

/// A project variable: a name and one value per mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Variable {
    pub name: String,
    pub kind: VariableKind,
    /// The value in each mode, by mode name. A mode without a value uses the first mode's.
    pub values: BTreeMap<String, VariableValue>,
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
}

impl TokenBindings {
    pub fn is_empty(&self) -> bool {
        *self == TokenBindings::default()
    }
}

/// The variables a board's items resolve against: its project's variables and modes, and the board's mode.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Palette {
    pub variables: HashMap<String, Variable>,
    pub modes: Vec<String>,
    pub board_mode: Option<String>,
}

impl Palette {
    /// The palette of `board`'s project.
    pub fn of(ws: &Workspace, board: BoardId) -> Palette {
        let info = ws.project_info(board);
        let variables = info.variables.iter().map(|variable| (variable.name.clone(), variable.clone())).collect();
        let board_mode = ws.board(board).and_then(|board| board.settings.variable_mode.clone());
        Palette { variables, modes: modes_of(&info.variable_modes), board_mode }
    }

    pub fn is_empty(&self) -> bool {
        self.variables.is_empty()
    }

    /// The colour of variable `name` in `mode` (the app's pickers and swatches). `None` for an unknown name or a
    /// variable that isn't a colour.
    pub fn color(&self, name: &str, mode: &str) -> Option<Rgba> {
        let variable = self.variables.get(name.trim_start_matches('$'))?;
        color_of(variable.value_in(mode, &self.modes)?)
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
        VariableValue::Number(_) => None,
    }
}

/// A number value.
pub fn number_of(value: &VariableValue) -> Option<f32> {
    match value {
        VariableValue::Number(number) => Some(*number),
        VariableValue::Text(text) => text.trim().parse().ok(),
    }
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

/// Writes every bound value into its item for the mode the item uses (see the module doc). One pass over the items
/// with bindings; nothing when the project has no variables.
pub fn resolve(doc: &mut Document, palette: &Palette) {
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
    let first_mode = palette.modes.first().cloned().unwrap_or_default();
    let default_mode = palette.board_mode.clone().unwrap_or(first_mode);
    for item in doc.items.iter_mut() {
        let Some(tokens) = item.tokens.clone() else { continue };
        let own = frame_modes.get(&item.id);
        let inherited = frame::ancestors(&parents, item.id).find_map(|frame| frame_modes.get(&frame));
        let mode = own.or(inherited).unwrap_or(&default_mode);
        let value = |name: &Option<String>| -> Option<&VariableValue> {
            let variable = palette.variables.get(name.as_deref()?)?;
            variable.value_in(mode, &palette.modes)
        };
        if let Some(color) = value(&tokens.fill).and_then(color_of) {
            item.style.fill = color;
        }
        if let Some(color) = value(&tokens.stroke).and_then(color_of) {
            item.style.stroke = color;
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
        let radius = value(&tokens.radius).and_then(number_of).map(|radius| radius.max(0.0));
        let font_size = value(&tokens.font_size).and_then(number_of);
        let gap = value(&tokens.gap).and_then(number_of);
        let padding = value(&tokens.padding).and_then(number_of).map(|padding| padding.max(0.0));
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
}

impl VariablesCommand {
    pub fn board(&self) -> BoardId {
        match self {
            VariablesCommand::Set(set) => set.board,
            VariablesCommand::ModeSet(mode) => mode.board,
        }
    }
}

/// One variable to add or change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VariableSpec {
    /// Letters, digits, `-`, `_`, `.` and `/`, without the `$`: `surface`, `fg-2`, `space/md`.
    pub name: String,
    /// The same value in every mode: `"#FFFFFF"`, `16` or a string.
    #[serde(default)]
    pub value: Option<VariableValue>,
    /// One value per mode: `{"light": "#FFFFFF", "dark": "#18181B"}`. Wins over `value` for the modes it names.
    #[serde(default)]
    pub values: BTreeMap<String, VariableValue>,
    /// Default: `color` when every value is a hex colour, `number` when every value is a number, else `string`.
    #[serde(default)]
    pub kind: Option<VariableKind>,
}

/// Adds, changes or removes project variables (Design: Variables window, kit G-11). Pass any board of the project.
/// Items bound to a variable (`"$name"` in `design_apply`) take the new value at once.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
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
}

/// A variable's new name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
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

pub(crate) fn apply(ws: &mut Workspace, cmd: &VariablesCommand) -> Result<Outcome, CommandError> {
    match cmd {
        VariablesCommand::Set(set) => set_variables(ws, set)?,
        VariablesCommand::ModeSet(mode) => set_mode(ws, mode)?,
    }
    resolve_project(ws, cmd.board());
    Ok(Outcome::default())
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
        Some(modes) if modes.is_empty() || modes.len() > MAX_MODES => {
            return Err(CommandError(format!("a project has 1–{MAX_MODES} modes")));
        }
        Some(modes) => Some(modes.iter().map(|mode| check_name(mode, "mode")).collect::<Result<Vec<_>, _>>()?),
        None => None,
    };
    let info = ws.project_info_mut(set.board).expect("the board exists");
    let stored_modes = modes.unwrap_or_else(|| info.variable_modes.clone());
    let modes = modes_of(&stored_modes);
    let mut variables = info.variables.clone();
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
    for name in &set.remove {
        let name = name.trim().trim_start_matches('$');
        variables.retain(|variable| variable.name != name);
    }
    for spec in &set.variables {
        let variable = variable_from(spec, &modes)?;
        match variables.iter_mut().find(|known| known.name == variable.name) {
            Some(known) => {
                known.kind = variable.kind;
                known.values.extend(variable.values);
            }
            None => variables.push(variable),
        }
    }
    if variables.len() > MAX_VARIABLES {
        return Err(CommandError(format!("a project holds at most {MAX_VARIABLES} variables")));
    }
    info.variables = variables;
    info.variable_modes = stored_modes;
    if !renames.is_empty() {
        rename_bindings(ws, set.board, &renames);
    }
    Ok(())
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
            ] {
                renamed(binding);
            }
        }
    }
}

fn variable_from(spec: &VariableSpec, modes: &[String]) -> Result<Variable, CommandError> {
    let name = check_name(&spec.name, "variable")?;
    let mut values: BTreeMap<String, VariableValue> = BTreeMap::new();
    if let Some(value) = &spec.value {
        for mode in modes {
            values.insert(mode.clone(), value.clone());
        }
    }
    for (mode, value) in &spec.values {
        values.insert(check_name(mode, "mode")?, value.clone());
    }
    if values.is_empty() {
        return Err(CommandError(format!("variable `{name}` needs a `value` or `values`")));
    }
    let kind = spec.kind.unwrap_or_else(|| guess_kind(values.values()));
    for (mode, value) in &values {
        let is_valid = match (kind, value) {
            (VariableKind::Color, value) => color_of(value).is_some(),
            (VariableKind::Number, value) => number_of(value).is_some_and(f32::is_finite),
            (VariableKind::String, VariableValue::Text(text)) => text.chars().count() <= MAX_STRING_CHARS,
            (VariableKind::String, VariableValue::Number(number)) => number.is_finite(),
        };
        if !is_valid {
            return Err(CommandError(format!("variable `{name}` has a bad {kind:?} value in mode `{mode}`")));
        }
    }
    Ok(Variable { name, kind, values })
}

fn guess_kind<'a>(values: impl Iterator<Item = &'a VariableValue> + Clone) -> VariableKind {
    if values.clone().all(|value| matches!(value, VariableValue::Number(_))) {
        return VariableKind::Number;
    }
    if values.clone().all(|value| color_of(value).is_some()) {
        return VariableKind::Color;
    }
    VariableKind::String
}

fn set_mode(ws: &mut Workspace, set: &VariableModeSet) -> Result<(), CommandError> {
    let mode = set.mode.as_deref().map(|mode| check_name(mode, "mode")).transpose()?;
    if let Some(mode) = &mode {
        let modes = modes_of(&ws.project_info(set.board).variable_modes);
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
fn resolve_project(ws: &mut Workspace, board: BoardId) {
    let project = ws.project_of(board);
    let boards: Vec<BoardId> = ws.boards.keys().copied().filter(|id| ws.project_of(*id) == project).collect();
    for id in boards {
        let palette = Palette::of(ws, id);
        if let Some(board) = ws.board_mut(id) {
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
        VariableSpec { name: "surface".into(), value: None, values, kind: None }
    }

    #[test]
    fn a_bound_fill_follows_the_frames_mode_and_the_variables_value() {
        let mut ws = Workspace::default();
        let board = ws.add_project("Design");
        let set = VariablesSet { board, variables: vec![surface()], remove: vec![], rename: vec![], modes: None };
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
        let set = VariablesSet { board, variables: vec![grey], remove: vec![], rename, modes: None };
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
            values: BTreeMap::new(),
            kind: Some(VariableKind::Color),
        };
        for spec in [bad_name, bad_value] {
            let set = VariablesSet { board, variables: vec![spec], remove: vec![], rename: vec![], modes: None };
            assert!(command::apply(&mut ws, &Command::Variables(VariablesCommand::Set(set)), &stamp()).is_err());
        }
        let mode = VariableModeSet { board, item: None, mode: Some("sepia".into()) };
        assert!(command::apply(&mut ws, &Command::Variables(VariablesCommand::ModeSet(mode)), &stamp()).is_err());
        assert!(ws.project_info(board).variables.is_empty());
    }
}
