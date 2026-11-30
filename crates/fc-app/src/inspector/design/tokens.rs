//! Colour rows that take a variable (kit G-03's `accent/default` pill, Figma's "Apply variable"): the fill, the
//! stroke and a text's colour. A row bound to a variable shows its name in a pill; a click there, or on the row's
//! variable button, lists the project's colour variables to bind another, and "Detach variable" keeps the colour
//! as a plain one. An unbound row is the usual colour field with its picker.
//!
//! Binding and detaching are `design_apply` updates (`"$name"` or the plain colour), which store the binding in
//! `Item::tokens` and resolve it in the item's mode (the list's swatches show that mode). A plain colour picked on
//! an unbound row is the caller's `item_style`, as before.

use super::super::popover;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ColorFieldValue, IconButtonSize};
use eframe::egui::{self, Sense, vec2};
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::spec::ColorValue;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use fc_core::variables::{Palette, VariableKind};
use fc_core::{BoardId, Command, Item, Rgba};

/// Gap between the colour field and the variable button (screen points).
const BUTTON_GAP: f32 = 4.0;
/// A row of the variable list: height, chip side, inset (screen points).
const LIST_ROW_HEIGHT: f32 = 28.0;
const LIST_CHIP_SIDE: f32 = 14.0;
const LIST_INSET: f32 = 8.0;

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
            picked = color_picker(&field, color);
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

/// The colour picker under an unbound row's field. Returns the colour while it changes.
fn color_picker(field: &egui::Response, color: Rgba) -> Option<Rgba> {
    // Edited as unmultiplied HSVA, so a translucent colour keeps its RGB from edit to edit.
    let picked = popover(field, |ui| {
        let mut edited = egui::ecolor::Hsva::from_srgba_unmultiplied(color.0);
        let alpha = egui::color_picker::Alpha::OnlyBlend;
        egui::color_picker::color_picker_hsva_2d(ui, &mut edited, alpha).then_some(edited)
    });
    picked.flatten().map(|edited| Rgba(edited.to_srgba_unmultiplied()))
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
    let palette = context.palette;
    let mut names: Vec<&String> = palette
        .variables
        .values()
        .filter(|variable| variable.kind == VariableKind::Color)
        .map(|variable| &variable.name)
        .collect();
    names.sort();
    let chosen = popover(button, |ui| {
        if names.is_empty() {
            let empty = "No colour variables yet. Add them in Local variables.";
            ui.label(egui::RichText::new(empty).color(theme::text_secondary()));
        }
        let mut chosen: Option<Option<String>> = None;
        for name in &names {
            let swatch = palette.color(name, &context.mode).unwrap_or(Rgba([0, 0, 0, 0]));
            if list_row(ui, name, swatch, bound == Some(name.as_str())).clicked() {
                chosen = Some(Some((*name).clone()));
            }
        }
        if bound.is_some() {
            widgets::separator(ui);
            let kind = widgets::MenuRowKind::Default;
            let detach = widgets::menu_row(ui, kind, Some(Icon::LinkBreak), "Detach variable", "");
            if detach.clicked() {
                chosen = Some(None);
            }
        }
        chosen
    });
    let Some(Some(choice)) = chosen else { return };
    let value = match choice {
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
    let apply = DesignApply { board: context.board, ops: vec![update] };
    commands.push(Command::Design(DesignCommand::Apply(apply)));
}

/// One variable in the list: its colour chip and its name, accent when it is the bound one.
fn list_row(ui: &mut egui::Ui, name: &str, swatch: Rgba, is_bound: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), LIST_ROW_HEIGHT), Sense::click());
    if is_bound {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::accent_subtle());
    } else if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    let chip_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + LIST_INSET + LIST_CHIP_SIDE / 2.0, rect.center().y),
        egui::Vec2::splat(LIST_CHIP_SIDE),
    );
    let [red, green, blue, alpha] = swatch.0;
    let chip = egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha);
    widgets::paint_color_chip(ui.painter(), chip_rect, chip, theme::bg_panel());
    let text_pos = egui::pos2(chip_rect.right() + LIST_INSET, rect.center().y);
    let color = if is_bound { theme::accent_text() } else { theme::text_primary() };
    ui.painter().text(text_pos, egui::Align2::LEFT_CENTER, name, theme::regular(theme::UI_SM), color);
    response
}
