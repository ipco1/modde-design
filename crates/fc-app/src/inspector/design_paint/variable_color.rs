//! A colour row for the colours inside paint that can follow a colour variable: a gradient stop and a shadow
//! (`GradientStop::variable`, `Shadow::variable`). Like the fill and stroke rows (`design/tokens.rs`): a bound row
//! shows the variable's name in a pill, the drop button lists the project's colour variables to bind another, and
//! "Detach variable" keeps the colour as a plain one. The binding is stored in the paint, so the row edits the
//! paint's copy and the caller sends it as one `paint_update`.

use crate::design::color::{self, Picked, PickerContext};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ColorFieldValue, IconButtonSize};
use eframe::egui::{self, Sense, vec2};
use fc_core::Rgba;
use fc_core::variables::{Palette, VariableKind};

/// Gap between the colour field and the variable button (screen points).
const BUTTON_GAP: f32 = 4.0;
/// A row of the variable list: height, chip side, inset (screen points).
const LIST_ROW_HEIGHT: f32 = 28.0;
const LIST_CHIP_SIDE: f32 = 14.0;
const LIST_INSET: f32 = 8.0;

/// The project's variables, and the mode the item resolves them in (for the list's swatches).
pub(in crate::inspector) struct PaintVariables<'a> {
    pub palette: &'a Palette,
    pub mode: String,
}

/// A colour row of `label` that can follow a variable. Edits `color` and `variable`; returns whether either changed.
pub(super) fn color_or_variable_row(
    ui: &mut egui::Ui,
    label: &str,
    color: &mut Rgba,
    variable: &mut Option<String>,
    context: &PaintVariables<'_>,
) -> bool {
    widgets::property_row(ui, label, |ui| {
        let field_width = (ui.available_width() - theme::ICON_BUTTON_SIZE - BUTTON_GAP).max(0.0);
        let [red, green, blue, alpha] = color.0;
        let chip = egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha);
        let hex = format!("{red:02X}{green:02X}{blue:02X}");
        let shown = variable.clone().unwrap_or(hex);
        let is_opaque = alpha == u8::MAX;
        let opacity_percent =
            if variable.is_some() || is_opaque { None } else { Some((f32::from(alpha) / 2.55).round() as u8) };
        let value = ColorFieldValue { color: chip, label: &shown, is_variable: variable.is_some(), opacity_percent };
        let field = widgets::color_field(ui, &value, field_width);
        ui.add_space(BUTTON_GAP);
        let tip = "Apply a variable";
        let button = widgets::icon_button(ui, Icon::Drop, IconButtonSize::Small, variable.is_some(), tip);
        let mut is_changed = false;
        if variable.is_none()
            && let Some(picked) = color_picker(&field, *color)
        {
            *color = picked;
            is_changed = true;
        }
        // Both the field (when bound) and the button open the list.
        let from_field = if variable.is_some() { variable_list(&field, variable.as_deref(), context) } else { None };
        let from_button = variable_list(&button, variable.as_deref(), context);
        let chosen = from_field.or(from_button);
        if let Some(choice) = chosen {
            is_changed |= bind(color, variable, choice, context);
        }
        is_changed
    })
}

/// Binds `variable` to `choice` (`None` detaches it), taking the colour the variable has now. Whether it changed.
fn bind(color: &mut Rgba, variable: &mut Option<String>, choice: Option<String>, context: &PaintVariables<'_>) -> bool {
    if *variable == choice {
        return false;
    }
    if let Some(name) = &choice
        && let Some(now) = context.palette.color(name, &context.mode)
    {
        *color = now;
    }
    *variable = choice;
    true
}

/// The colour picker under an unbound row's field (Design's picker, kit G-07). Returns the colour while it changes.
/// No Variables tab: the row's own button lists the variables, and a stop or a shadow has no layer to bind.
fn color_picker(field: &egui::Response, color: Rgba) -> Option<Rgba> {
    let picked = super::super::popover(field, |ui| {
        let page_colors = color::current_page_colors(ui.ctx());
        let picker =
            PickerContext { id: field.id.with("picker"), page_colors: &page_colors, variables: None, text_contrast: None };
        color::show(ui, &picker, color)
    });
    match picked.flatten()? {
        Picked::Color(color) => Some(color),
        Picked::Variable(_) | Picked::CreateVariable => None,
    }
}

/// The project's colour variables under `anchor`, each with its colour in the item's mode; a click binds it.
/// "Detach variable" when the row is bound. `Some(choice)` when the user picked one (`None` inside: detach).
fn variable_list(
    anchor: &egui::Response,
    bound: Option<&str>,
    context: &PaintVariables<'_>,
) -> Option<Option<String>> {
    let palette = context.palette;
    let mut names: Vec<&String> = palette
        .variables
        .values()
        .filter(|variable| variable.kind == VariableKind::Color)
        .map(|variable| &variable.name)
        .collect();
    names.sort();
    super::super::popover(anchor, |ui| {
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
            if widgets::menu_row(ui, kind, Some(Icon::LinkBreak), "Detach variable", "").clicked() {
                chosen = Some(None);
            }
        }
        chosen
    })
    .flatten()
}

/// One variable in the list: its colour chip and its name, accent when it is the bound one.
fn list_row(ui: &mut egui::Ui, name: &str, swatch: Rgba, is_bound: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), LIST_ROW_HEIGHT), Sense::click());
    if is_bound {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::accent_subtle());
    } else if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    let chip_center = egui::pos2(rect.left() + LIST_INSET + LIST_CHIP_SIDE / 2.0, rect.center().y);
    let chip_rect = egui::Rect::from_center_size(chip_center, egui::Vec2::splat(LIST_CHIP_SIDE));
    let [red, green, blue, alpha] = swatch.0;
    let chip = egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha);
    widgets::paint_color_chip(ui.painter(), chip_rect, chip, theme::bg_panel());
    let text_pos = egui::pos2(chip_rect.right() + LIST_INSET, rect.center().y);
    let color = if is_bound { theme::accent_text() } else { theme::text_primary() };
    ui.painter().text(text_pos, egui::Align2::LEFT_CENTER, name, theme::regular(theme::UI_SM), color);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::variables::{Variable, VariableValue};
    use std::collections::{BTreeMap, HashMap};

    fn palette_with_brand() -> Palette {
        let values = BTreeMap::from([("light".to_owned(), VariableValue::Text("#FF0000".into()))]);
        let brand =
            Variable { name: "brand".into(), kind: VariableKind::Color, values, collection: None };
        Palette {
            variables: HashMap::from([("brand".to_owned(), brand)]),
            modes: vec!["light".into()],
            ..Palette::default()
        }
    }

    #[test]
    fn binding_takes_the_variables_colour_and_detaching_keeps_it() {
        let palette = palette_with_brand();
        let context = PaintVariables { palette: &palette, mode: "light".into() };
        let mut color = Rgba::rgb(1, 2, 3);
        let mut variable = None;
        assert!(bind(&mut color, &mut variable, Some("brand".into()), &context));
        assert_eq!((color, variable.as_deref()), (Rgba::rgb(255, 0, 0), Some("brand")));
        assert!(!bind(&mut color, &mut variable, Some("brand".into()), &context), "no change twice");
        assert!(bind(&mut color, &mut variable, None, &context));
        assert_eq!((color, variable), (Rgba::rgb(255, 0, 0), None));
    }
}
