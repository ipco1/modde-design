//! The extra fills under the Fill section (kit G-03, G-07): the list of solid colours, gradients and images that
//! paint over the item's own fill. Each fill is a paint row (swatch, hex or kind, opacity %, eye, minus; a click on a
//! colour fill opens the colour picker, with its fill types and gradient bar) with its settings under it: the kind picker and the opacity, Order buttons that
//! move a fill up or down a list of several, and, for a gradient, its bar, the selected stop's colour, place and a
//! remove button.
//!
//! The widgets edit a copy of the list and push one `paint_update` per change (each list replaced whole).

use super::gradient_bar::{gradient_bar, move_stop, remove_stop};
use super::fill_picker::fill_picker;
use super::variable_color::{PaintVariables, color_or_variable_row};
use super::{hint, menu_popup, paint_update};
use crate::app::FrankApp;
use crate::design;
use crate::icons::Icon;
use crate::inspector::design::glyphs;
use crate::inspector::design::rows::{self, Num, PaintButtons};
use crate::widgets::{self, ColorFieldValue, MenuRowKind, SelectOption};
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
pub(crate) enum FillType {
    Solid,
    Linear,
    Radial,
    Angular,
    Image,
}

impl FillType {
    /// The kinds the picker offers; an image fill keeps its own rows.
    pub(crate) const PICKABLE: [FillType; 4] = [FillType::Solid, FillType::Linear, FillType::Radial, FillType::Angular];

    pub(crate) fn of(kind: &FillKind) -> FillType {
        match kind {
            FillKind::Solid { .. } => FillType::Solid,
            FillKind::Linear { .. } => FillType::Linear,
            FillKind::Radial { .. } => FillType::Radial,
            FillKind::Angular { .. } => FillType::Angular,
            FillKind::Image { .. } => FillType::Image,
        }
    }

    pub(crate) fn name(self) -> &'static str {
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
pub(crate) fn convert(kind: &FillKind, to: FillType) -> FillKind {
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
            if widgets::menu_row(ui, MenuRowKind::Default, None, label, "").clicked() {
                fills.push(fill);
                is_changed = true;
                ui.close();
            }
        }
        for (asset, name) in &images {
            if widgets::menu_row_verbatim(ui, MenuRowKind::Default, None, &format!("Image: {name}"), "").clicked() {
                let kind = FillKind::Image { asset: asset.clone(), fit: ImageFit::Fill, scale: 1.0 };
                fills.push(Fill { kind, opacity: 1.0, is_visible: true });
                is_changed = true;
                ui.close();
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
    /// The fill's row and settings. Returns whether it changed; sets `removed` when its minus is clicked and `moved`
    /// (two indices to swap) when an Order button is.
    fn show(
        &self,
        ui: &mut egui::Ui,
        fill: &mut Fill,
        removed: &mut Option<usize>,
        moved: &mut Option<(usize, usize)>,
    ) -> bool {
        let mut is_changed = self.paint_row(ui, fill, removed);
        is_changed |= self.settings(ui, fill);
        if self.count > 1 {
            self.order_row(ui, moved);
        }
        match &mut fill.kind {
            FillKind::Solid { .. } => {}
            FillKind::Linear { angle_degrees, stops } | FillKind::Angular { angle_degrees, stops } => {
                rows::row(ui, |ui| {
                    let width = rows::half(ui);
                    let field = Num::glyph(glyphs::angle).suffix("\u{b0}").tip("Angle");
                    is_changed |= rows::number(ui, ("fc-design-fill-angle", self.item, self.index), angle_degrees, &field, width);
                });
                is_changed |= self.stop_rows(ui, stops);
            }
            FillKind::Radial { stops } => is_changed |= self.stop_rows(ui, stops),
            FillKind::Image { fit, scale, .. } => is_changed |= image_rows(ui, (self.item, self.index), fit, scale),
        }
        is_changed
    }

    /// The paint row: swatch, hex or kind, opacity, eye and minus. A solid fill's field opens the colour picker.
    fn paint_row(&self, ui: &mut egui::Ui, fill: &mut Fill, removed: &mut Option<usize>) -> bool {
        let mut is_changed = false;
        let (chip, label) = match &fill.kind {
            FillKind::Solid { color } => (*color, format!("{:02X}{:02X}{:02X}", color.0[0], color.0[1], color.0[2])),
            kind => {
                let first = kind.stops().and_then(|stops| stops.first()).map_or(Rgba([128, 128, 128, 255]), |stop| stop.color);
                (first, FillType::of(kind).name().to_owned())
            }
        };
        let [red, green, blue, alpha] = chip.0;
        let color = egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha);
        let opacity_percent = Some((fill.opacity * 100.0).round() as u8);
        let value = ColorFieldValue { color, label: &label, is_variable: false, opacity_percent };
        let buttons = PaintButtons { eye: Some(fill.is_visible), can_remove: true };
        let row = rows::paint_row(ui, &value, buttons);
        if row.is_eye_clicked {
            fill.is_visible = !fill.is_visible;
            is_changed = true;
        }
        if row.is_remove_clicked {
            *removed = Some(self.index);
        }
        // Every colour fill opens the picker with its type row and gradient bar; an image has no colour to pick.
        if !matches!(fill.kind, FillKind::Image { .. })
            && let Some(edited) = fill_picker(&row.field, &fill.kind)
        {
            fill.kind = edited;
            is_changed = true;
        }
        is_changed
    }

    /// The kind picker (an image just says so) and the fill's opacity.
    fn settings(&self, ui: &mut egui::Ui, fill: &mut Fill) -> bool {
        let mut is_changed = false;
        rows::row(ui, |ui| {
            let width = rows::half(ui);
            let current = FillType::of(&fill.kind);
            if current == FillType::Image {
                let id = ("fc-design-fill-type", self.item, self.index);
                ui.add_enabled_ui(false, |ui| widgets::select_menu(ui, id, current.name(), width, |_| {}));
            } else {
                let options = FillType::PICKABLE.map(|kind| SelectOption { value: kind, label: kind.name() });
                let mut picked = current;
                let id = ("fc-design-fill-type", self.item, self.index);
                if widgets::select(ui, id, &mut picked, &options, width).changed() {
                    fill.kind = convert(&fill.kind, picked);
                    is_changed = true;
                }
            }
            let mut percent = fill.opacity * 100.0;
            let field = Num::icon(Icon::CircleHalf).range(0.0..=100.0).suffix("%").tip("Opacity of this fill");
            if rows::number(ui, ("fc-design-fill-opacity", self.item, self.index), &mut percent, &field, width) {
                fill.opacity = percent / 100.0;
                is_changed = true;
            }
        });
        is_changed
    }

    /// Order buttons that move the fill up or down the stack (the list's last is its top).
    fn order_row(&self, ui: &mut egui::Ui, moved: &mut Option<(usize, usize)>) {
        rows::button_group(ui, |ui| {
            let can_go_up = self.index + 1 < self.count;
            let up = ui.add_enabled_ui(can_go_up, |ui| rows::icon_button(ui, Icon::CaretUp, "Move up", false));
            if up.inner {
                *moved = Some((self.index, self.index + 1));
            }
            let can_go_down = self.index > 0;
            let down = ui.add_enabled_ui(can_go_down, |ui| rows::icon_button(ui, Icon::CaretDown, "Move down", false));
            if down.inner {
                *moved = Some((self.index, self.index - 1));
            }
        });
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
            rows::row(ui, |ui| {
                let width = rows::half(ui);
                let field = Num::text("Stop").range(0.0..=100.0).suffix("%").tip("Where the selected stop sits");
                if rows::number(ui, ("fc-design-stop-place", self.item, self.index), &mut percent, &field, width) {
                    new_place = Some(percent / 100.0);
                }
                let remove = ui.add_enabled_ui(can_remove, |ui| {
                    rows::icon_button(ui, Icon::Minus, "Remove this stop", false)
                });
                wants_remove = remove.inner;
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

/// Fit and scale rows of an image fill. Returns whether they changed.
fn image_rows(ui: &mut egui::Ui, owner: (fc_core::Id, usize), fit: &mut ImageFit, scale: &mut f32) -> bool {
    let mut is_changed = false;
    let fits = [
        SelectOption { value: ImageFit::Fill, label: "Fill" },
        SelectOption { value: ImageFit::Fit, label: "Fit" },
        SelectOption { value: ImageFit::Crop, label: "Crop" },
        SelectOption { value: ImageFit::Tile, label: "Tile" },
    ];
    rows::row(ui, |ui| {
        let width = rows::half(ui);
        if widgets::select(ui, ("fc-design-image-fit", owner.0, owner.1), fit, &fits, width).changed() {
            is_changed = true;
        }
        if matches!(fit, ImageFit::Crop | ImageFit::Tile) {
            let mut percent = *scale * 100.0;
            let field = Num::text("Scale").range(1.0..=10_000.0).suffix("%").tip("Scale of the picture");
            if rows::number(ui, ("fc-design-image-scale", owner.0, owner.1), &mut percent, &field, width) {
                *scale = percent / 100.0;
                is_changed = true;
            }
        }
    });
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
