//! The design properties panel's shape sections (kit G-03, G-04 to G-09), shown under `inspector/design.rs`'s own:
//!
//! - one item: Polygon (corners, star, ratio), Group (ungroup), Effects (drop and inner shadows, layer and
//!   background blur) and Vector (edit points, flatten, outline stroke); plus pieces `inspector/design.rs` puts in
//!   its own sections: the extra fills (solid, gradients, images) under Fill, the stroke style under Stroke, the
//!   blend mode under Appearance;
//! - several items: Group, Use as mask, the booleans, flatten.
//!
//! Widgets edit copies and push one command per change: `paint_update` (each list replaced whole),
//! `polygon_update`, `group_create` / `group_ungroup`, `vector_*`.
//! ponytail: the canvas doesn't draw background blur or blend modes yet (egui has no render-to-texture here); their
//! rows say so. SVG export writes blend modes.

use super::{hint, menu_popup, section, section_with_action, wide_button};
use crate::app::FrankApp;
use crate::canvas;
use crate::design::{self, groups};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui;
use fc_core::kinds::group::GroupUngroup;
use fc_core::kinds::polygon::{MAX_CORNERS, MAX_STAR_RATIO, MIN_CORNERS, MIN_STAR_RATIO, PolygonUpdate};
use fc_core::kinds::{GroupCommand, PolygonCommand};
use fc_core::paint::{
    BlendMode, Effect, EffectKind, Fill, FillKind, GradientStop, ImageFit, Paint, PaintCommand, PaintUpdate, Shadow,
    StrokeAlign, StrokeCap, StrokeJoin, StrokeStyle, takes_effects, takes_fills,
};
use fc_core::vector::{BooleanOp, VectorCommand, VectorFlatten, VectorOutline};
use fc_core::{BoardId, Command, Item, ItemKind, MediaKind, Rgba};

mod projection;

/// Width of a number field in a row of several (screen points).
const FIELD_WIDTH: f32 = 48.0;
/// The new gradient's colours: the item's fill to white (a neutral start the user recolours).
// ponytail: no kit default for a new gradient; the item's fill fading to white is my choice.
const GRADIENT_END: Rgba = Rgba::rgb(255, 255, 255);
/// The new solid fill: black at 20 % (Figma adds its fills at the last colour; we have none to repeat).
const NEW_SOLID: Rgba = Rgba([0, 0, 0, 51]);
/// The new layer blur's and background blur's radius (world units), Figma's 4.
const NEW_BLUR: f32 = 4.0;
/// The largest blur, offset and spread the fields offer (world units), as `paint_update` accepts.
const MAX_BLUR: f32 = fc_core::paint::MAX_BLUR;
const MAX_OFFSET: f32 = fc_core::paint::MAX_OFFSET;

/// The shape sections of one item.
pub(super) fn item_sections(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item) {
    let board = app.current;
    let mut commands = Vec::new();
    if let ItemKind::Polygon(polygon) = &item.kind {
        section(ui, if polygon.is_star() { "Star" } else { "Polygon" }, |ui| {
            polygon_rows(ui, item, board, &mut commands)
        });
    }
    let mut wants_ungroup = false;
    if let ItemKind::Group(group) = &item.kind {
        section(ui, if group.is_mask { "Mask group" } else { "Group" }, |ui| {
            if group.is_mask {
                hint(ui, "The lowest layer is the mask: the others show only inside it.");
            }
            wants_ungroup = wide_button(ui, "Ungroup  Ctrl+Shift+G", true);
        });
    }
    let paint = item.paint.clone().unwrap_or_default();
    if takes_effects(&item.kind) || fc_core::projection::supports(item) {
        let owns_depth = canvas::projection::scope_root(app, item.id).is_none_or(|root| root == item.id);
        effects_section(ui, item, board, &paint, owns_depth, &mut commands);
    }
    if item.projection.is_some() {
        projection::sections(ui, item, board, &mut commands);
    }
    let mut wants_edit_points = false;
    if is_vector_shape(&item.kind) {
        section(ui, "Vector", |ui| {
            let is_path = matches!(item.kind, ItemKind::Path { .. });
            if is_path {
                wants_edit_points = wide_button(ui, "Edit points  (double-click)", true);
            } else if wide_button(ui, "Flatten to a path  Ctrl+E", true) {
                let flatten = VectorFlatten { board, items: vec![item.id] };
                commands.push(Command::Vector(VectorCommand::Flatten(flatten)));
            }
            let has_stroke = item.style.stroke_width > 0.0 && item.style.stroke.0[3] > 0;
            if wide_button(ui, "Outline stroke  Ctrl+Shift+O", has_stroke) {
                let outline = VectorOutline { board, items: vec![item.id] };
                commands.push(Command::Vector(VectorCommand::Outline(outline)));
            }
        });
    }
    for command in commands {
        canvas::emit(app, command);
    }
    if wants_ungroup {
        let ungroup = GroupUngroup { board, groups: vec![item.id] };
        if let Ok(outcome) = app.dispatch(Command::Group(GroupCommand::Ungroup(ungroup))) {
            app.sel.items = outcome.items;
        }
    }
    if wants_edit_points {
        design::vector_edit::enter(app, item.id);
    }
    if canvas::projection::can_export(app, item.id) {
        projection::export_section(app, ui, item.id);
    }
}

/// Group, mask and the booleans for a selection of several items.
pub(super) fn selection_sections(app: &mut FrankApp, ui: &mut egui::Ui) {
    let mut wants_group = None;
    let mut wants_boolean = None;
    let can_combine = app.sel.items.len() >= 2
        && app.sel.items.iter().all(|id| app.doc.item(*id).is_some_and(|item| is_closed_shape(&item.kind)));
    section(ui, "Group", |ui| {
        ui.horizontal(|ui| {
            if ui.button("Group  Ctrl+G").clicked() {
                wants_group = Some(false);
            }
            if ui.button("Use as mask").on_hover_text("Ctrl+Alt+M: the lowest layer clips the others").clicked() {
                wants_group = Some(true);
            }
        });
    });
    section(ui, "Boolean", |ui| {
        ui.horizontal(|ui| {
            let choices = [
                (BooleanOp::Union, Icon::Unite, "Union"),
                (BooleanOp::Subtract, Icon::Subtract, "Subtract: the lowest shape minus the others"),
                (BooleanOp::Intersect, Icon::Intersect, "Intersect"),
                (BooleanOp::Exclude, Icon::Exclude, "Exclude"),
            ];
            for (op, icon, label) in choices {
                let button = ui.add_enabled_ui(can_combine, |ui| {
                    widgets::icon_button(ui, icon, IconButtonSize::Small, false, label)
                });
                if button.inner.clicked() {
                    wants_boolean = Some(op);
                }
            }
        });
        if !can_combine {
            hint(ui, "Pick two or more closed shapes.");
        }
    });
    if let Some(is_mask) = wants_group {
        groups::group_selection(app, is_mask);
    }
    if let Some(op) = wants_boolean {
        groups::combine_selection(app, op);
    }
}

fn is_closed_shape(kind: &ItemKind) -> bool {
    matches!(
        kind,
        ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Polygon(_) | ItemKind::Path { closed: true, .. }
    )
}

fn is_vector_shape(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Polygon(_) | ItemKind::Path { .. })
}

fn paint_update(board: BoardId, item: &Item) -> PaintUpdate {
    PaintUpdate { board, item: item.id, ..Default::default() }
}

fn polygon_rows(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let ItemKind::Polygon(polygon) = &item.kind else { return };
    let update = |changes: PolygonUpdate| Command::Polygon(PolygonCommand::Update(changes));
    let base = PolygonUpdate { board, item: item.id, ..Default::default() };
    let mut corners = polygon.corners;
    widgets::property_row(ui, if polygon.is_star() { "Points" } else { "Corners" }, |ui| {
        let field = egui::DragValue::new(&mut corners).speed(0.1).range(MIN_CORNERS..=MAX_CORNERS);
        if widgets::drag_value(ui, field, FIELD_WIDTH).changed() {
            commands.push(update(PolygonUpdate { corners: Some(corners), ..base.clone() }));
        }
    });
    let mut is_star = polygon.is_star();
    if widgets::switch(ui, &mut is_star, "Star").changed() {
        commands.push(update(PolygonUpdate { is_star: Some(is_star), ..base.clone() }));
    }
    if let Some(ratio) = polygon.star_ratio {
        let mut percent = ratio * 100.0;
        widgets::property_row(ui, "Ratio", |ui| {
            let range = MIN_STAR_RATIO * 100.0..=MAX_STAR_RATIO * 100.0;
            let field = egui::DragValue::new(&mut percent).speed(0.5).range(range).suffix("%").fixed_decimals(0);
            if widgets::drag_value(ui, field, FIELD_WIDTH).changed() {
                commands.push(update(PolygonUpdate { star_ratio: Some(percent / 100.0), ..base }));
            }
        });
    }
}

/// The extra fills, top of the list first as in Figma, each with its kind, eye and remove button.
pub(super) fn extra_fills(
    app: &FrankApp,
    ui: &mut egui::Ui,
    item: &Item,
    add: &egui::Response,
    commands: &mut Vec<Command>,
) {
    let paint = item.paint.clone().unwrap_or_default();
    let paint = &paint;
    let board = app.current;
    let images: Vec<(String, String)> = app
        .doc
        .items
        .iter()
        .filter_map(|found| match &found.kind {
            ItemKind::Media { asset, media: MediaKind::Image } => Some((asset.clone(), found.name.clone())),
            _ => None,
        })
        .collect();
    {
        let mut fills = paint.fills.clone();
        let mut is_changed = false;
        menu_popup(add, |ui| {
            let base = item.style.fill;
            let stops =
                vec![GradientStop { at: 0.0, color: opaque(base) }, GradientStop { at: 1.0, color: GRADIENT_END }];
            if ui.button("Solid").clicked() {
                fills.push(Fill::solid(NEW_SOLID));
                is_changed = true;
            }
            if ui.button("Linear gradient").clicked() {
                let kind = FillKind::Linear { angle_degrees: 90.0, stops: stops.clone() };
                fills.push(Fill { kind, opacity: 1.0, is_visible: true });
                is_changed = true;
            }
            if ui.button("Radial gradient").clicked() {
                fills.push(Fill { kind: FillKind::Radial { stops }, opacity: 1.0, is_visible: true });
                is_changed = true;
            }
            for (asset, name) in &images {
                if ui.button(format!("Image: {name}")).clicked() {
                    let kind = FillKind::Image { asset: asset.clone(), fit: ImageFit::Fill, scale: 1.0 };
                    fills.push(Fill { kind, opacity: 1.0, is_visible: true });
                    is_changed = true;
                }
            }
            if images.is_empty() {
                hint(ui, "Image fills use an image on this board: drop one in first.");
            }
        });
        let mut removed = None;
        for index in (0..fills.len()).rev() {
            ui.push_id(("fc-design-fill", index), |ui| {
                is_changed |= fill_rows(ui, &mut fills[index], &mut removed, index);
            });
        }
        if let Some(index) = removed {
            fills.remove(index);
            is_changed = true;
        }
        if is_changed {
            let update = PaintUpdate { fills: Some(fills), ..paint_update(board, item) };
            commands.push(Command::Paint(PaintCommand::Update(update)));
        }
    }
}

fn opaque(color: Rgba) -> Rgba {
    let [red, green, blue, _] = color.0;
    Rgba::rgb(red, green, blue)
}

/// One fill's rows. Returns whether it changed; sets `removed` when its remove button is clicked.
fn fill_rows(ui: &mut egui::Ui, fill: &mut Fill, removed: &mut Option<usize>, index: usize) -> bool {
    let mut is_changed = false;
    ui.horizontal(|ui| {
        let title = match &fill.kind {
            FillKind::Solid { .. } => "Solid",
            FillKind::Linear { .. } => "Linear",
            FillKind::Radial { .. } => "Radial",
            FillKind::Image { .. } => "Image",
        };
        ui.label(egui::RichText::new(title).font(theme::regular(theme::UI_SM)));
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
            *removed = Some(index);
        }
    });
    match &mut fill.kind {
        FillKind::Solid { color } => {
            if let Some(picked) = super::item::color_row(ui, "Colour", *color) {
                *color = picked;
                is_changed = true;
            }
        }
        FillKind::Linear { angle_degrees, stops } => {
            widgets::property_row(ui, "Angle", |ui| {
                let field = egui::DragValue::new(angle_degrees).speed(1.0).suffix("°").fixed_decimals(0);
                is_changed |= widgets::drag_value(ui, field, FIELD_WIDTH).changed();
            });
            is_changed |= stop_rows(ui, stops);
        }
        FillKind::Radial { stops } => is_changed |= stop_rows(ui, stops),
        FillKind::Image { fit, scale, .. } => {
            widgets::property_row(ui, "Fit", |ui| {
                let names = [
                    (ImageFit::Fill, "Fill"),
                    (ImageFit::Fit, "Fit"),
                    (ImageFit::Crop, "Crop"),
                    (ImageFit::Tile, "Tile"),
                ];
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
                    let field = egui::DragValue::new(&mut percent)
                        .speed(1.0)
                        .range(1.0..=10_000.0)
                        .suffix("%")
                        .fixed_decimals(0);
                    if widgets::drag_value(ui, field, FIELD_WIDTH).changed() {
                        *scale = percent / 100.0;
                        is_changed = true;
                    }
                });
            }
        }
    }
    is_changed
}

/// A colour row per gradient stop, with its place along the gradient.
fn stop_rows(ui: &mut egui::Ui, stops: &mut [GradientStop]) -> bool {
    let mut is_changed = false;
    for (index, stop) in stops.iter_mut().enumerate() {
        ui.push_id(("fc-design-stop", index), |ui| {
            if let Some(picked) = super::item::color_row(ui, &format!("Stop {}", index + 1), stop.color) {
                stop.color = picked;
                is_changed = true;
            }
            let mut percent = stop.at * 100.0;
            widgets::property_row(ui, "At", |ui| {
                let field =
                    egui::DragValue::new(&mut percent).speed(1.0).range(0.0..=100.0).suffix("%").fixed_decimals(0);
                if widgets::drag_value(ui, field, FIELD_WIDTH).changed() {
                    stop.at = percent / 100.0;
                    is_changed = true;
                }
            });
        });
    }
    is_changed
}

/// Position, dashes, caps and joins of the item's stroke (its colour and width are the Stroke section's).
/// Position, dashes, caps and joins of a shape that has a stroke, under the Stroke section's colour and width.
pub(super) fn stroke_style(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    if !takes_fills(&item.kind) {
        return;
    }
    let paint = item.paint.clone().unwrap_or_default();
    stroke_style_rows(ui, item, board, &paint, commands);
}

/// The layer's blend mode, a row of the Appearance section.
pub(super) fn blend(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    if !takes_effects(&item.kind) {
        return;
    }
    let paint = item.paint.clone().unwrap_or_default();
    blend_row(ui, item, board, &paint, commands);
}

fn stroke_style_rows(ui: &mut egui::Ui, item: &Item, board: BoardId, paint: &Paint, commands: &mut Vec<Command>) {
    let mut style: StrokeStyle = paint.stroke.clone();
    let mut is_changed = false;
    let align = style.align.unwrap_or(fc_core::vector::default_align(&item.kind));
    let is_closed = !matches!(item.kind, ItemKind::Path { closed: false, .. });
    if is_closed {
        let choices =
            [(StrokeAlign::Inside, "Inside"), (StrokeAlign::Center, "Center"), (StrokeAlign::Outside, "Outside")];
        is_changed |= choice_row(ui, "Position", ("fc-design-stroke-align", item.id), align, &choices, |value| {
            style.align = Some(value);
        });
    }
    let mut dash = style.dashes.first().copied().unwrap_or(0.0);
    let mut gap = style.dashes.get(1).copied().unwrap_or(dash);
    widgets::property_row(ui, "Dash", |ui| {
        let dash_field =
            egui::DragValue::new(&mut dash).speed(0.5).range(0.0..=fc_core::paint::MAX_DASH).fixed_decimals(0);
        let gap_field =
            egui::DragValue::new(&mut gap).speed(0.5).range(0.0..=fc_core::paint::MAX_DASH).fixed_decimals(0);
        let dash_changed =
            widgets::drag_value(ui, dash_field, FIELD_WIDTH).on_hover_text("Dash length; 0 is a solid line").changed();
        let gap_changed = widgets::drag_value(ui, gap_field, FIELD_WIDTH).on_hover_text("Gap").changed();
        if dash_changed || gap_changed {
            style.dashes = if dash > 0.0 { vec![dash, gap] } else { Vec::new() };
            is_changed = true;
        }
    });
    let caps = [(StrokeCap::Butt, "None"), (StrokeCap::Round, "Round"), (StrokeCap::Square, "Square")];
    let cap = style.cap;
    is_changed |= choice_row(ui, "Ends", ("fc-design-stroke-cap", item.id), cap, &caps, |value| style.cap = value);
    let joins = [(StrokeJoin::Miter, "Miter"), (StrokeJoin::Round, "Round"), (StrokeJoin::Bevel, "Bevel")];
    let join = style.join;
    is_changed |= choice_row(ui, "Join", ("fc-design-stroke-join", item.id), join, &joins, |value| style.join = value);
    if is_changed {
        let update = PaintUpdate { stroke: Some(style), ..paint_update(board, item) };
        commands.push(Command::Paint(PaintCommand::Update(update)));
    }
}

/// A row with a combo box of named choices. Calls `set` with the picked one; returns whether it changed.
fn choice_row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    id: impl std::hash::Hash + std::fmt::Debug,
    current: T,
    choices: &[(T, &str)],
    mut set: impl FnMut(T),
) -> bool {
    let mut is_changed = false;
    widgets::property_row(ui, label, |ui| {
        let shown = choices.iter().find(|(value, _)| *value == current).map_or("", |(_, name)| name);
        egui::ComboBox::from_id_salt(id).selected_text(shown).show_ui(ui, |ui| {
            for (value, name) in choices {
                if ui.selectable_label(*value == current, *name).clicked() && *value != current {
                    set(*value);
                    is_changed = true;
                }
            }
        });
    });
    is_changed
}

fn effects_section(
    ui: &mut egui::Ui, item: &Item, board: BoardId, paint: &Paint, owns_depth: bool, commands: &mut Vec<Command>,
) {
    section_with_action(ui, "Effects", (Icon::Plus, "Add an effect"), |ui, add| {
        let mut effects = paint.effects.clone();
        let mut is_changed = false;
        menu_popup(add, |ui| {
            let choices = [
                ("Drop shadow", EffectKind::DropShadow(Shadow::new_drop())),
                ("Inner shadow", EffectKind::InnerShadow(Shadow::new_drop())),
                ("Layer blur", EffectKind::LayerBlur { radius: NEW_BLUR }),
                ("Background blur", EffectKind::BackgroundBlur { radius: NEW_BLUR }),
            ];
            for (label, kind) in choices {
                if takes_effects(&item.kind) && ui.button(label).clicked() {
                    effects.push(Effect { kind, is_visible: true });
                    is_changed = true;
                }
            }
            projection::add_choices(ui, item, board, owns_depth, commands);
        });
        if effects.is_empty() {
            hint(ui, "Shadows and blurs.");
        }
        let mut removed = None;
        for (index, effect) in effects.iter_mut().enumerate() {
            ui.push_id(("fc-design-effect", index), |ui| {
                is_changed |= effect_rows(ui, effect, &mut removed, index);
            });
        }
        if let Some(index) = removed {
            effects.remove(index);
            is_changed = true;
        }
        if is_changed {
            let update = PaintUpdate { effects: Some(effects), ..paint_update(board, item) };
            commands.push(Command::Paint(PaintCommand::Update(update)));
        }
    });
}

fn effect_rows(ui: &mut egui::Ui, effect: &mut Effect, removed: &mut Option<usize>, index: usize) -> bool {
    let mut is_changed = false;
    ui.horizontal(|ui| {
        let title = match effect.kind {
            EffectKind::DropShadow(_) => "Drop shadow",
            EffectKind::InnerShadow(_) => "Inner shadow",
            EffectKind::LayerBlur { .. } => "Layer blur",
            EffectKind::BackgroundBlur { .. } => "Background blur",
        };
        ui.label(egui::RichText::new(title).font(theme::regular(theme::UI_SM)));
        let eye = if effect.is_visible { Icon::Eye } else { Icon::EyeSlash };
        if widgets::icon_button(ui, eye, IconButtonSize::Small, false, "Show or hide").clicked() {
            effect.is_visible = !effect.is_visible;
            is_changed = true;
        }
        if widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Remove").clicked() {
            *removed = Some(index);
        }
    });
    match &mut effect.kind {
        EffectKind::DropShadow(shadow) | EffectKind::InnerShadow(shadow) => {
            ui.horizontal(|ui| {
                is_changed |= small_number(ui, "X", &mut shadow.offset.x, -MAX_OFFSET..=MAX_OFFSET);
                is_changed |= small_number(ui, "Y", &mut shadow.offset.y, -MAX_OFFSET..=MAX_OFFSET);
            });
            ui.horizontal(|ui| {
                is_changed |= small_number(ui, "Blur", &mut shadow.blur, 0.0..=MAX_BLUR);
                is_changed |= small_number(ui, "Spread", &mut shadow.spread, -MAX_OFFSET..=MAX_OFFSET);
            });
            if let Some(picked) = super::item::color_row(ui, "Colour", shadow.color) {
                shadow.color = picked;
                is_changed = true;
            }
        }
        EffectKind::LayerBlur { radius } => {
            ui.horizontal(|ui| is_changed |= small_number(ui, "Blur", radius, 0.0..=MAX_BLUR));
        }
        EffectKind::BackgroundBlur { radius } => {
            ui.horizontal(|ui| is_changed |= small_number(ui, "Blur", radius, 0.0..=MAX_BLUR));
            hint(ui, "Soon on the canvas. Kept in the file.");
        }
    }
    is_changed
}

fn small_number(ui: &mut egui::Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>) -> bool {
    ui.label(egui::RichText::new(label).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    let field = egui::DragValue::new(value).speed(0.5).range(range).fixed_decimals(0);
    widgets::drag_value(ui, field, FIELD_WIDTH).changed()
}

fn blend_row(ui: &mut egui::Ui, item: &Item, board: BoardId, paint: &Paint, commands: &mut Vec<Command>) {
    let current = paint.blend;
    widgets::property_row(ui, "Mode", |ui| {
        egui::ComboBox::from_id_salt(("fc-design-blend", item.id)).selected_text(blend_name(current)).show_ui(
            ui,
            |ui| {
                for mode in BlendMode::ALL {
                    if ui.selectable_label(mode == current, blend_name(mode)).clicked() && mode != current {
                        let update = PaintUpdate { blend: Some(mode), ..paint_update(board, item) };
                        commands.push(Command::Paint(PaintCommand::Update(update)));
                    }
                }
            },
        );
    });
    if !current.is_normal() {
        hint(ui, "Soon on the canvas; SVG export keeps it.");
    }
}

/// A blend mode as the panel names it: the CSS name with spaces and a capital ("Color dodge").
fn blend_name(mode: BlendMode) -> String {
    let words = mode.css_name().replace('-', " ");
    let mut characters = words.chars();
    characters.next().map(|first| first.to_uppercase().chain(characters).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_modes_read_as_words() {
        assert_eq!(blend_name(BlendMode::ColorDodge), "Color dodge");
        assert_eq!(blend_name(BlendMode::Normal), "Normal");
    }
}
