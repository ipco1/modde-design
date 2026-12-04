//! The extra fills under the Fill section (kit G-03, G-07): the list of solid colours, gradients and images that
//! paint over the item's own fill. Each fill has a kind picker (solid, linear, radial, angular), its opacity, an eye
//! and a remove button; a list of several also gets Order buttons that move a fill up or down the stack. A gradient
//! shows its gradient bar (`gradient_bar.rs`) and the selected stop's colour (which can follow a variable), place
//! and a remove button.
//!
//! The widgets edit a copy of the list and push one `paint_update` per change (each list replaced whole).

use super::gradient_bar::{gradient_bar, move_stop, remove_stop};
use super::variable_color::{PaintVariables, color_or_variable_row};
use super::{FIELD_WIDTH, hint, menu_popup, paint_update};
use crate::app::FrankApp;
use crate::design;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui;
use fc_core::paint::{Fill, FillKind, GradientStop, ImageFit, MIN_STOPS, PaintCommand, PaintUpdate, takes_fills};
use fc_core::{Command, Item, ItemKind, MediaKind, Rgba};

/// The new gradient's colours: the item's fill to white (a neutral start the user recolours).
// ponytail: no kit default for a new gradient; the item's fill fading to white is my choice.
const GRADIENT_END: Rgba = Rgba::rgb(255, 255, 255);
/// The new solid fill: black at 20 % (Figma adds its fills at the last colour; we have none to repeat).
const NEW_SOLID: Rgba = Rgba([0, 0, 0, 51]);
/// Where an angular gradient starts when made new: straight up, where CSS's `conic-gradient` starts.
// ponytail: Figma starts its angular gradient to the right; straight up matches the CSS the export writes.
const NEW_ANGULAR_START: f32 = -90.0;
/// A new linear gradient runs top to bottom.
const NEW_LINEAR_ANGLE: f32 = 90.0;

/// What a fill is, for the kind picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FillType {
    Solid,
    Linear,
    Radial,
    Angular,
    Image,
}

impl FillType {
    /// The kinds the picker offers; an image fill keeps its own rows.
    const PICKABLE: [FillType; 4] = [FillType::Solid, FillType::Linear, FillType::Radial, FillType::Angular];

    fn of(kind: &FillKind) -> FillType {
        match kind {
            FillKind::Solid { .. } => FillType::Solid,
            FillKind::Linear { .. } => FillType::Linear,
            FillKind::Radial { .. } => FillType::Radial,
            FillKind::Angular { .. } => FillType::Angular,
            FillKind::Image { .. } => FillType::Image,
        }
    }

    fn name(self) -> &'static str {
        match self {
            FillType::Solid => "Solid",
            FillType::Linear => "Linear",
            FillType::Radial => "Radial",
            FillType::Angular => "Angular",
            FillType::Image => "Image",
        }
    }
}

/// `kind` as another type: gradients keep their stops, a solid colour becomes a gradient from it to white, and a
/// gradient turned solid takes its first stop's colour. An image is left alone.
fn convert(kind: &FillKind, to: FillType) -> FillKind {
    let stops = match kind {
        FillKind::Solid { color } => {
            vec![GradientStop::new(0.0, *color), GradientStop::new(1.0, GRADIENT_END)]
        }
        FillKind::Image { .. } => return kind.clone(),
        gradient => gradient.stops().map(<[GradientStop]>::to_vec).unwrap_or_default(),
    };
    match to {
        FillType::Solid => {
            let first = stops.iter().min_by(|a, b| a.at.total_cmp(&b.at));
            FillKind::Solid { color: first.map_or(NEW_SOLID, |stop| stop.color) }
        }
        FillType::Linear => FillKind::Linear { angle_degrees: NEW_LINEAR_ANGLE, stops },
        FillType::Radial => FillKind::Radial { stops },
        FillType::Angular => FillKind::Angular { angle_degrees: NEW_ANGULAR_START, stops },
        FillType::Image => kind.clone(),
    }
}

/// The extra fills, top of the list first as in Figma, each with its kind, eye, order and remove buttons.
pub(in crate::inspector) fn extra_fills(
    app: &mut FrankApp,
    ui: &mut egui::Ui,
    item: &Item,
    add: &egui::Response,
    commands: &mut Vec<Command>,
) {
    let paint = item.paint.clone().unwrap_or_default();
    let board = app.current;
    let palette = design::variables::palette(app);
    let context = PaintVariables { palette: &palette, mode: design::variables::mode_of(app, item.id) };
    // A text can't be filled with a picture: the fills are painted over its glyphs.
    let can_use_images = takes_fills(&item.kind);
    let images: Vec<(String, String)> = app
        .doc
        .items
        .iter()
        .filter(|_| can_use_images)
        .filter_map(|found| match &found.kind {
            ItemKind::Media { asset, media: MediaKind::Image } => Some((asset.clone(), found.name.clone())),
            _ => None,
        })
        .collect();
    let mut fills = paint.fills.clone();
    let mut is_changed = false;
    menu_popup(add, |ui| {
        for (label, fill) in new_fill_choices(item.style.fill) {
            if ui.button(label).clicked() {
                fills.push(fill);
                is_changed = true;
            }
        }
        for (asset, name) in &images {
            if ui.button(format!("Image: {name}")).clicked() {
                let kind = FillKind::Image { asset: asset.clone(), fit: ImageFit::Fill, scale: 1.0 };
                fills.push(Fill { kind, opacity: 1.0, is_visible: true });
                is_changed = true;
            }
        }
        if images.is_empty() && can_use_images {
            hint(ui, "Image fills use an image on this board: drop one in first.");
        }
    });
    is_changed |= fill_list(ui, item.id, &mut fills, &context);
    if is_changed {
        let update = PaintUpdate { fills: Some(fills), ..paint_update(board, item) };
        commands.push(Command::Paint(PaintCommand::Update(update)));
    }
}

/// The fills a new one can be: a solid colour and the three gradients, which start from `base` (the item's own fill)
/// fading to white.
pub(in crate::inspector) fn new_fill_choices(base: Rgba) -> Vec<(&'static str, Fill)> {
    let [red, green, blue, _] = base.0;
    let stops = vec![GradientStop::new(0.0, Rgba::rgb(red, green, blue)), GradientStop::new(1.0, GRADIENT_END)];
    let gradient = |kind| Fill { kind, opacity: 1.0, is_visible: true };
    vec![
        ("Solid", Fill::solid(NEW_SOLID)),
        ("Linear gradient", gradient(FillKind::Linear { angle_degrees: NEW_LINEAR_ANGLE, stops: stops.clone() })),
        ("Radial gradient", gradient(FillKind::Radial { stops: stops.clone() })),
        ("Angular gradient", gradient(FillKind::Angular { angle_degrees: NEW_ANGULAR_START, stops })),
    ]
}

/// The rows of a list of fills, top of the list first, each with its kind, eye, order and remove buttons. `owner`
/// keeps the rows' widget ids apart (the item, or the first item of a multi-selection). Edits `fills` and returns
/// whether it changed.
pub(in crate::inspector) fn fill_list(
    ui: &mut egui::Ui,
    owner: fc_core::Id,
    fills: &mut Vec<Fill>,
    context: &PaintVariables<'_>,
) -> bool {
    let mut is_changed = false;
    let mut removed = None;
    let mut moved = None;
    let count = fills.len();
    for index in (0..count).rev() {
        ui.push_id(("fc-design-fill", owner, index), |ui| {
            let row = FillRow { item: owner, index, count, context };
            is_changed |= row.show(ui, &mut fills[index], &mut removed, &mut moved);
        });
    }
    if let Some(index) = removed {
        fills.remove(index);
        is_changed = true;
    }
    if let Some((from, to)) = moved {
        fills.swap(from, to);
        is_changed = true;
    }
    is_changed
}

/// One fill's place in the list, and the project's variables its stops can follow.
struct FillRow<'a> {
    item: fc_core::Id,
    index: usize,
    count: usize,
    context: &'a PaintVariables<'a>,
}

impl FillRow<'_> {
    /// The fill's rows. Returns whether it changed; sets `removed` when its remove button is clicked and `moved`
    /// (two indices to swap) when an Order button is.
    fn show(
        &self,
        ui: &mut egui::Ui,
        fill: &mut Fill,
        removed: &mut Option<usize>,
        moved: &mut Option<(usize, usize)>,
    ) -> bool {
        let mut is_changed = self.header(ui, fill, removed);
        if self.count > 1 {
            widgets::property_row(ui, "Order", |ui| {
                let can_go_up = self.index + 1 < self.count;
                let up = ui.add_enabled_ui(can_go_up, |ui| {
                    widgets::icon_button(ui, Icon::CaretUp, IconButtonSize::Small, false, "Move up")
                });
                if up.inner.clicked() {
                    *moved = Some((self.index, self.index + 1));
                }
                let can_go_down = self.index > 0;
                let down = ui.add_enabled_ui(can_go_down, |ui| {
                    widgets::icon_button(ui, Icon::CaretDown, IconButtonSize::Small, false, "Move down")
                });
                if down.inner.clicked() {
                    *moved = Some((self.index, self.index - 1));
                }
            });
        }
        match &mut fill.kind {
            FillKind::Solid { color } => {
                if let Some(picked) = super::super::item::color_row(ui, "Colour", *color) {
                    *color = picked;
                    is_changed = true;
                }
            }
            FillKind::Linear { angle_degrees, stops } | FillKind::Angular { angle_degrees, stops } => {
                widgets::property_row(ui, "Angle", |ui| {
                    let field = egui::DragValue::new(angle_degrees).speed(1.0).suffix("°").fixed_decimals(0);
                    is_changed |= widgets::drag_value(ui, field, FIELD_WIDTH).changed();
                });
                is_changed |= self.stop_rows(ui, stops);
            }
            FillKind::Radial { stops } => is_changed |= self.stop_rows(ui, stops),
            FillKind::Image { fit, scale, .. } => is_changed |= image_rows(ui, fit, scale),
        }
        is_changed
    }

    /// The kind picker (an image just says so), the opacity, the eye and the remove button.
    fn header(&self, ui: &mut egui::Ui, fill: &mut Fill, removed: &mut Option<usize>) -> bool {
        let mut is_changed = false;
        ui.horizontal(|ui| {
            let current = FillType::of(&fill.kind);
            if current == FillType::Image {
                ui.label(egui::RichText::new(current.name()).font(theme::regular(theme::UI_SM)));
            } else {
                let id = ("fc-design-fill-type", self.item, self.index);
                egui::ComboBox::from_id_salt(id).width(KIND_PICKER_WIDTH).selected_text(current.name()).show_ui(
                    ui,
                    |ui| {
                        for choice in FillType::PICKABLE {
                            if ui.selectable_label(choice == current, choice.name()).clicked() && choice != current {
                                fill.kind = convert(&fill.kind, choice);
                                is_changed = true;
                            }
                        }
                    },
                );
            }
            let mut percent = fill.opacity * 100.0;
            let field = egui::DragValue::new(&mut percent).speed(1.0).range(0.0..=100.0).suffix("%").fixed_decimals(0);
            if widgets::drag_value(ui, field, FIELD_WIDTH).changed() {
                fill.opacity = percent / 100.0;
                is_changed = true;
            }
            let eye = if fill.is_visible { Icon::Eye } else { Icon::EyeSlash };
            if widgets::icon_button(ui, eye, IconButtonSize::Small, false, "Show or hide").clicked() {
                fill.is_visible = !fill.is_visible;
                is_changed = true;
            }
            if widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Remove").clicked() {
                *removed = Some(self.index);
            }
        });
        is_changed
    }

    /// The gradient bar and the selected stop's rows. Returns whether the stops changed.
    fn stop_rows(&self, ui: &mut egui::Ui, stops: &mut Vec<GradientStop>) -> bool {
        let selected_id = ui.make_persistent_id(("fc-design-stop-selected", self.item, self.index));
        let mut selected: usize = ui.data(|data| data.get_temp(selected_id)).unwrap_or(0);
        selected = selected.min(stops.len().saturating_sub(1));
        let mut is_changed = gradient_bar(ui, ("fc-design-gradient-bar", self.item, self.index), stops, &mut selected);
        let can_remove = stops.len() > MIN_STOPS;
        let mut new_place = None;
        let mut wants_remove = false;
        if let Some(stop) = stops.get_mut(selected) {
            is_changed |= color_or_variable_row(ui, "Colour", &mut stop.color, &mut stop.variable, self.context);
            let mut percent = stop.at * 100.0;
            widgets::property_row(ui, "Position", |ui| {
                let field =
                    egui::DragValue::new(&mut percent).speed(1.0).range(0.0..=100.0).suffix("%").fixed_decimals(0);
                if widgets::drag_value(ui, field, FIELD_WIDTH).changed() {
                    new_place = Some(percent / 100.0);
                }
                let remove = ui.add_enabled_ui(can_remove, |ui| {
                    widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Remove this stop")
                });
                wants_remove = remove.inner.clicked();
            });
        }
        if let Some(at) = new_place {
            selected = move_stop(stops, selected, at);
            is_changed = true;
        }
        if wants_remove && remove_stop(stops, selected) {
            selected = selected.saturating_sub(1);
            is_changed = true;
        }
        ui.data_mut(|data| data.insert_temp(selected_id, selected));
        is_changed
    }
}

/// Width of the kind picker in a fill's header (screen points).
const KIND_PICKER_WIDTH: f32 = 72.0;

/// Fit and scale rows of an image fill. Returns whether they changed.
fn image_rows(ui: &mut egui::Ui, fit: &mut ImageFit, scale: &mut f32) -> bool {
    let mut is_changed = false;
    widgets::property_row(ui, "Fit", |ui| {
        let names =
            [(ImageFit::Fill, "Fill"), (ImageFit::Fit, "Fit"), (ImageFit::Crop, "Crop"), (ImageFit::Tile, "Tile")];
        let current = names.iter().find(|(value, _)| value == fit).map_or("Fill", |(_, name)| name);
        egui::ComboBox::from_id_salt("fc-design-image-fit").selected_text(current).show_ui(ui, |ui| {
            for (value, name) in names {
                if ui.selectable_label(*fit == value, name).clicked() && *fit != value {
                    *fit = value;
                    is_changed = true;
                }
            }
        });
    });
    if matches!(fit, ImageFit::Crop | ImageFit::Tile) {
        let mut percent = *scale * 100.0;
        widgets::property_row(ui, "Scale", |ui| {
            let field =
                egui::DragValue::new(&mut percent).speed(1.0).range(1.0..=10_000.0).suffix("%").fixed_decimals(0);
            if widgets::drag_value(ui, field, FIELD_WIDTH).changed() {
                *scale = percent / 100.0;
                is_changed = true;
            }
        });
    }
    is_changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stops() -> Vec<GradientStop> {
        let mut first = GradientStop::new(0.0, Rgba::rgb(255, 0, 0));
        first.variable = Some("brand".into());
        vec![first, GradientStop::new(1.0, Rgba::rgb(0, 0, 255))]
    }

    #[test]
    fn gradients_change_kind_keeping_their_stops_and_variables() {
        let linear = FillKind::Linear { angle_degrees: 45.0, stops: stops() };
        let angular = convert(&linear, FillType::Angular);
        assert_eq!(angular, FillKind::Angular { angle_degrees: NEW_ANGULAR_START, stops: stops() });
        assert_eq!(convert(&angular, FillType::Radial), FillKind::Radial { stops: stops() });
        let back = convert(&angular, FillType::Linear);
        assert_eq!(back, FillKind::Linear { angle_degrees: NEW_LINEAR_ANGLE, stops: stops() });
    }

    #[test]
    fn a_solid_becomes_a_gradient_from_its_colour_and_a_gradient_becomes_its_first_colour() {
        let solid = FillKind::Solid { color: Rgba::rgb(9, 8, 7) };
        let FillKind::Angular { stops: made, .. } = convert(&solid, FillType::Angular) else { panic!("angular") };
        assert_eq!((made[0].color, made[1].color), (Rgba::rgb(9, 8, 7), GRADIENT_END));
        let radial = FillKind::Radial { stops: stops() };
        assert_eq!(convert(&radial, FillType::Solid), FillKind::Solid { color: Rgba::rgb(255, 0, 0) });
    }

    #[test]
    fn an_image_fill_keeps_its_own_kind() {
        let image = FillKind::Image { asset: "a".repeat(64), fit: ImageFit::Tile, scale: 2.0 };
        assert_eq!(convert(&image, FillType::Linear), image);
        assert!(!FillType::PICKABLE.contains(&FillType::of(&image)));
    }
}
