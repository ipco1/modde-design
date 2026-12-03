//! Colour rows that take a variable (kit G-03's `accent/default` pill, Figma's "Apply variable"): the fill, the
//! stroke and a text's colour. A row bound to a variable shows its name in a pill; a click there, or on the row's
//! variable button, lists the project's colour variables to bind another, and "Detach variable" keeps the colour
//! as a plain one. An unbound row is the usual colour field with its picker.
//!
//! Binding and detaching are `design_apply` updates (`"$name"` or the plain colour), which store the binding in
//! `Item::tokens` and resolve it in the item's mode (the list's swatches show that mode). A plain colour picked on
//! an unbound row is the caller's `item_style`, as before.

use super::super::popover;
use crate::design::color::{self, Choice, Picked, PickerContext, VariablesContext};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ColorFieldValue, IconButtonSize};
use eframe::egui;
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::check::TextContrast;
use fc_core::design_tree::spec::ColorValue;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use fc_core::variables::{ColorField, Palette, VariableFromColor, VariablesCommand};
use fc_core::{BoardId, Command, Item, Rgba};
use std::sync::Arc;

/// Gap between the colour field and the variable button (screen points).
const BUTTON_GAP: f32 = 4.0;

/// Which colour of the item a row edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::inspector) enum ColorToken {
    Fill,
    Stroke,
    /// A text's or an icon's colour.
    Text,
}

/// What a colour row needs besides the item: the board and the project's variables.
pub(in crate::inspector) struct TokenContext<'a> {
    pub board: BoardId,
    pub palette: &'a Palette,
    /// The mode the item resolves its variables in (`variables::mode_of`), for the swatches of the list.
    pub mode: String,
    /// The picker's "On this page" colours (`color::refresh_page_colors`).
    pub page_colors: Arc<Vec<Rgba>>,
    /// What a text's colour must reach, for the picker's contrast line. `None` unless the item is a text.
    pub text_contrast: Option<TextContrast>,
}

/// A colour row of `item` that can follow a variable. Pushes a bind or detach command into `commands`; returns a
/// plain colour picked on an unbound row, for the caller's `item_style`.
pub(in crate::inspector) fn color_row(
    ui: &mut egui::Ui,
    label: &str,
    item: &Item,
    token: ColorToken,
    color: Rgba,
    context: &TokenContext<'_>,
    commands: &mut Vec<Command>,
) -> Option<Rgba> {
    let bound = bound_variable(item, token);
    widgets::property_row(ui, label, |ui| {
        let field_width = (ui.available_width() - theme::ICON_BUTTON_SIZE - BUTTON_GAP).max(0.0);
        let [red, green, blue, alpha] = color.0;
        let chip = egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha);
        // `RRGGBB` and the alpha as a percentage, as Figma shows them (not an 8-digit hex).
        let hex = format!("{red:02X}{green:02X}{blue:02X}");
        let label = bound.as_deref().unwrap_or(&hex);
        // Only a see-through colour shows its opacity, so the hex keeps the room it needs in a 240 px panel.
        let is_opaque = alpha == u8::MAX;
        let opacity_percent =
            if bound.is_some() || is_opaque { None } else { Some((f32::from(alpha) / 2.55).round() as u8) };
        let value = ColorFieldValue { color: chip, label, is_variable: bound.is_some(), opacity_percent };
        let field = widgets::color_field(ui, &value, field_width);
        ui.add_space(BUTTON_GAP);
        let button = widgets::icon_button(ui, Icon::Drop, IconButtonSize::Small, bound.is_some(), "Apply a variable");
        let mut picked = None;
        if bound.is_some() {
            variable_list(&field, item, token, color, bound.as_deref(), context, commands);
        } else {
            picked = color_picker(&field, item, token, color, context, commands);
        }
        variable_list(&button, item, token, color, bound.as_deref(), context, commands);
        picked
    })
}

/// The variable the item's `token` colour follows, if any.
fn bound_variable(item: &Item, token: ColorToken) -> Option<String> {
    let tokens = item.tokens.as_ref()?;
    match token {
        ColorToken::Fill => tokens.fill.clone(),
        ColorToken::Stroke => tokens.stroke.clone(),
        ColorToken::Text => tokens.color.clone(),
    }
}

/// The colour picker under an unbound row's field. Returns the colour while it changes; a variable chosen in its
/// Variables tab, or made from the colour, goes into `commands`.
fn color_picker(
    field: &egui::Response,
    item: &Item,
    token: ColorToken,
    color: Rgba,
    context: &TokenContext<'_>,
    commands: &mut Vec<Command>,
) -> Option<Rgba> {
    let picker = PickerContext {
        id: field.id.with("picker"),
        page_colors: &context.page_colors,
        variables: Some(VariablesContext { palette: context.palette, mode: &context.mode }),
        text_contrast: if token == ColorToken::Text { context.text_contrast } else { None },
    };
    let picked = popover(field, |ui| color::show(ui, &picker, color)).flatten()?;
    match picked {
        Picked::Color(color) => Some(color),
        Picked::Variable(name) => {
            commands.push(bind_command(item, token, Some(name), color, context.board));
            None
        }
        Picked::CreateVariable => {
            commands.push(create_variable_command(item, token, color, context));
            None
        }
    }
}

/// "Create variable": a colour variable from the colour the row shows, bound to the row, in one command.
fn create_variable_command(item: &Item, token: ColorToken, color: Rgba, context: &TokenContext<'_>) -> Command {
    let field = match token {
        ColorToken::Fill => ColorField::Fill,
        ColorToken::Stroke => ColorField::Stroke,
        ColorToken::Text => ColorField::Color,
    };
    let name = Some(fc_core::variables::suggest_color_name(context.palette, color));
    let from = VariableFromColor { board: context.board, node: item.id, field, name, collection: None };
    Command::Variables(VariablesCommand::FromColor(from))
}

/// The project's colour variables under `button`, each with its colour in the board's mode; a click binds it.
/// "Detach variable" when the row is bound.
fn variable_list(
    button: &egui::Response,
    item: &Item,
    token: ColorToken,
    color: Rgba,
    bound: Option<&str>,
    context: &TokenContext<'_>,
    commands: &mut Vec<Command>,
) {
    let chosen = popover(button, |ui| color::variable_list(ui, context.palette, &context.mode, bound));
    let Some(Some(choice)) = chosen else { return };
    let name = match choice {
        Choice::Variable(name) => Some(name),
        Choice::Detach => None,
    };
    commands.push(bind_command(item, token, name, color, context.board));
}

/// Binds the row to variable `name`, or, for `None`, gives it the plain `color` it shows (`design_apply` update).
fn bind_command(item: &Item, token: ColorToken, name: Option<String>, color: Rgba, board: BoardId) -> Command {
    let value = match name {
        Some(name) => ColorValue::Text(format!("${name}")),
        None => ColorValue::Rgba(color.0),
    };
    let mut props = NodeProps::default();
    match token {
        ColorToken::Fill => props.fill = Some(value),
        ColorToken::Stroke => props.stroke = Some(value),
        ColorToken::Text => props.color = Some(value),
    }
    let update = DesignOp::Update(UpdateOp { node: NodeRef::Id(item.id), props });
    Command::Design(DesignCommand::Apply(DesignApply { board, ops: vec![update] }))
}
