//! "Create a variable from this colour" (Design's colour picker, Paper's sampled tokens): adds a colour variable
//! holding the colour a layer shows now, in every mode of its collection, and binds the layer's field to it. It is
//! one command, so one undo step brings both back.

use super::{Palette, VariableKind, VariableSpec, VariableValue, check_name, set_variables, VariablesSet};
use crate::author::Stamp;
use crate::color::Color16;
use crate::command::{Command, CommandError, Outcome};
use crate::design_tree::apply::UpdateOp;
use crate::design_tree::spec::ColorValue;
use crate::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use crate::model::{Id, Item, ItemKind, Rgba};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Which colour of a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ColorField {
    /// The fill of a frame, shape or path (an icon's colour is its `color`).
    Fill,
    Stroke,
    /// A text's colour, or an icon's.
    Color,
}

/// Makes a colour variable from the colour a layer shows now and binds the layer to it (Design: the colour picker's
/// "Create variable"). The variable holds that colour in every mode of its collection; edit its values per mode in
/// the Variables window or with `variables_set`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VariableFromColor {
    /// Any board of the project, the one with the layer.
    pub board: BoardId,
    /// The layer.
    pub node: Id,
    pub field: ColorField,
    /// The new variable's name (letters, digits, `-`, `_`, `.` or `/`). Default: `color-` and the colour's hex,
    /// numbered when that name is taken. A name that exists is refused.
    #[serde(default)]
    pub name: Option<String>,
    /// The collection it goes in. Default: the project's default collection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection: Option<String>,
}

/// The name "Create variable" proposes for `color`: `color-f08c2e`, then `color-f08c2e-2` while taken.
pub fn suggest_color_name(palette: &Palette, color: Rgba) -> String {
    let [red, green, blue, alpha] = color.0;
    let hex = if alpha == u8::MAX {
        format!("{red:02x}{green:02x}{blue:02x}")
    } else {
        format!("{red:02x}{green:02x}{blue:02x}{alpha:02x}")
    };
    let base = format!("color-{hex}");
    if !palette.variables.contains_key(&base) {
        return base;
    }
    (2..)
        .map(|number| format!("{base}-{number}"))
        .find(|name| !palette.variables.contains_key(name))
        .expect("an unbounded range always yields an unused name")
}

/// The colour `field` shows on `item`.
pub fn current_color(item: &Item, field: ColorField) -> Rgba {
    match field {
        ColorField::Fill => item.style.fill,
        ColorField::Stroke => item.style.stroke,
        // An icon's colour is its fill; a text's is its text colour.
        ColorField::Color if matches!(item.kind, ItemKind::Icon(_)) => item.style.fill,
        ColorField::Color => item.style.text_color,
    }
}

/// The variable `field` of `item` follows, if any.
pub fn bound_to(item: &Item, field: ColorField) -> Option<&str> {
    let tokens = item.tokens.as_ref()?;
    let name = match field {
        ColorField::Fill => &tokens.fill,
        ColorField::Stroke => &tokens.stroke,
        ColorField::Color => &tokens.color,
    };
    name.as_deref()
}

pub(super) fn apply(ws: &mut Workspace, from: &VariableFromColor, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let board = ws.board(from.board).ok_or_else(|| CommandError(format!("board {} does not exist", from.board)))?;
    let item = board
        .doc
        .item(from.node)
        .ok_or_else(|| CommandError(format!("item {} does not exist on board {}", from.node, from.board)))?;
    if let Some(bound) = bound_to(item, from.field) {
        return Err(CommandError(format!("{:?} of item {} already follows `${bound}`", from.field, from.node)));
    }
    let color = current_color(item, from.field);
    let palette = Palette::of(ws, from.board);
    let name = match &from.name {
        Some(name) => check_name(name, "variable")?,
        None => suggest_color_name(&palette, color),
    };
    if palette.variables.contains_key(&name) {
        return Err(CommandError(format!("a variable `{name}` exists already; pick another name")));
    }
    let spec = VariableSpec {
        name: name.clone(),
        value: Some(VariableValue::Text(Color16::from(color).to_hex())),
        kind: Some(VariableKind::Color),
        collection: from.collection.clone(),
        ..VariableSpec::default()
    };
    let known_variables = ws.project_info(from.board).variables.clone();
    set_variables(ws, &VariablesSet { board: from.board, variables: vec![spec], ..VariablesSet::default() })?;
    if let Err(error) = bind(ws, from, &name, stamp) {
        // Nothing may stay half done: the variable goes again.
        if let Some(info) = ws.project_info_mut(from.board) {
            info.variables = known_variables;
        }
        return Err(error);
    }
    Ok(Outcome { notes: vec![format!("created variable `${name}` and bound it")], ..Outcome::default() })
}

/// Points the layer's field at the variable, through the same update `design_apply` makes, so instances keep their
/// overrides and the layer is stamped as edited.
fn bind(ws: &mut Workspace, from: &VariableFromColor, name: &str, stamp: &Stamp) -> Result<(), CommandError> {
    let value = Some(ColorValue::Text(format!("${name}")));
    let mut props = NodeProps::default();
    match from.field {
        ColorField::Fill => props.fill = value,
        ColorField::Stroke => props.stroke = value,
        ColorField::Color => props.color = value,
    }
    let update = DesignOp::Update(UpdateOp { node: NodeRef::Id(from.node), props });
    let apply = DesignApply { board: from.board, ops: vec![update] };
    crate::command::apply(ws, &Command::Design(DesignCommand::Apply(apply)), stamp)?;
    Ok(())
}
