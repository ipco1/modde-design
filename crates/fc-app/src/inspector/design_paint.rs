//! The design properties panel's shape sections (kit G-03, G-04 to G-09), shown by `inspector/design.rs` among its own:
//!
//! - one item: Polygon (corners, star, ratio) and Group (ungroup), Effects (drop and inner shadows, layer and
//!   background blur, as rows that open their settings) and the Vector actions (edit points, flatten, outline
//!   stroke, in a folded section: the kit puts them in the layer menu and the vector bar); plus pieces
//!   `inspector/design.rs` puts in its own sections: the extra fills (`fills.rs`: solid, gradients with their bar,
//!   images) under Fill, the stroke's details under Stroke, the blend mode menu under Appearance;
//! - several items: Group, Use as mask, the booleans, flatten.
//!
//! Widgets edit copies and push one command per change: `paint_update` (each list replaced whole),
//! `polygon_update`, `group_create` / `group_ungroup`, `vector_*`.
//! ponytail: the canvas doesn't draw blend modes yet (egui has no render-to-texture here). SVG export writes them.

use super::design::rows::{self, Num, PaintButtons};
use super::design::{corners, folded_section, glyphs, hint, section, section_with_action, wide_button};
use super::menu_popup;
use crate::app::FrankApp;
use crate::canvas;
use crate::design::{self, groups};
use crate::icons::Icon;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, MenuRowKind, Segment, SegmentContent, SelectOption};
use crate::widgets::TooltipExt;
use eframe::egui;
use fc_core::kinds::group::GroupUngroup;
use fc_core::kinds::polygon::{MAX_CORNERS, MAX_STAR_RATIO, MIN_CORNERS, MIN_STAR_RATIO, PolygonUpdate};
use fc_core::kinds::{GroupCommand, PolygonCommand};
use fc_core::paint::{
    BlendMode, Effect, EffectKind, Paint, PaintCommand, PaintUpdate, Shadow, StrokeAlign, StrokeCap, StrokeJoin,
    StrokeStyle, takes_effects, takes_fills,
};
use fc_core::vector::{BooleanOp, VectorCommand, VectorFlatten, VectorOutline};
use fc_core::{BoardId, Command, Item, ItemKind};

mod fills;
mod gradient_bar;
mod projection;
pub(super) mod strokes;
mod variable_color;

pub(super) use fills::{extra_fills, fill_list, new_fill_choices};
pub(super) use variable_color::PaintVariables;
use variable_color::color_or_variable_row;

/// The new layer blur's and background blur's radius (world units), Figma's 4.
pub(super) const NEW_BLUR: f32 = 4.0;
/// The largest blur, offset and spread the fields offer (world units), as `paint_update` accepts.
const MAX_BLUR: f32 = fc_core::paint::MAX_BLUR;
const MAX_OFFSET: f32 = fc_core::paint::MAX_OFFSET;
/// The dash and gap a line gets when it is made dashed (world units).
// ponytail: no kit value; 4 and 4 is Figma's first dash.
const NEW_DASH: f32 = 4.0;

/// The Polygon and Group sections of one item.
pub(super) fn shape_sections(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item) {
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
    for command in commands {
        canvas::emit(app, command);
    }
    if wants_ungroup {
        let ungroup = GroupUngroup { board, groups: vec![item.id] };
        if let Ok(outcome) = app.dispatch(Command::Group(GroupCommand::Ungroup(ungroup))) {
            app.sel.items = outcome.items;
        }
    }
}

/// The Effects section and, when the layer has them, the 3D transform and Perspective sections.
pub(super) fn effects_sections(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item) {
    let board = app.current;
    let mut commands = Vec::new();
    let paint = item.paint.clone().unwrap_or_default();
    if takes_effects(&item.kind) || fc_core::projection::supports(item) {
        let owns_depth = canvas::projection::scope_root(app, item.id).is_none_or(|root| root == item.id);
        let palette = design::variables::palette(app);
        let context = PaintVariables { palette: &palette, mode: design::variables::mode_of(app, item.id) };
        effects_section(ui, item, board, &paint, (owns_depth, &context), &mut commands);
    }
    if item.projection.is_some() {
        projection::sections(ui, item, board, &mut commands);
    }
    for command in commands {
        canvas::emit(app, command);
    }
}

/// Edit points, flatten and outline stroke of a vector shape, in a folded section at the end of the panel.
// ponytail: the kit puts these in the layer menu (Flatten, Outline stroke) and the vector bar (G-09); "Edit points"
// has no menu row yet, so the three stay here, folded, until it has.
pub(super) fn vector_section(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item) {
    if !is_vector_shape(&item.kind) {
        return;
    }
    let board = app.current;
    let mut commands = Vec::new();
    let mut wants_edit_points = false;
    folded_section(ui, "Vector", |ui| {
        if matches!(item.kind, ItemKind::Path { .. }) {
            wants_edit_points = rows::small_wide_button(ui, "Edit points  (double-click)", true);
        } else if rows::small_wide_button(ui, "Flatten to a path  Ctrl+E", true) {
            let flatten = VectorFlatten { board, items: vec![item.id] };
            commands.push(Command::Vector(VectorCommand::Flatten(flatten)));
        }
        let has_stroke = item.style.stroke_width > 0.0 && item.style.stroke.0[3] > 0;
        if rows::small_wide_button(ui, "Outline stroke  Ctrl+Shift+O", has_stroke) {
            let outline = VectorOutline { board, items: vec![item.id] };
            commands.push(Command::Vector(VectorCommand::Outline(outline)));
        }
    });
    for command in commands {
        canvas::emit(app, command);
    }
    if wants_edit_points {
        design::vector_edit::enter(app, item.id);
    }
}

/// The PNG export of a layer with a 3D transform or perspective.
pub(super) fn projection_export(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item) {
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
        rows::row(ui, |ui| {
            let width = rows::half(ui);
            let group = widgets::sized_button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Group", width);
            if group.tooltip("Ctrl+G").clicked() {
                wants_group = Some(false);
            }
            let mask = widgets::sized_button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Use as mask", width);
            if mask.tooltip("Ctrl+Alt+M: the lowest layer clips the others").clicked() {
                wants_group = Some(true);
            }
        });
    });
    section(ui, "Boolean", |ui| {
        rows::button_group(ui, |ui| {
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
    let mut corner_count = polygon.corners;
    rows::row(ui, |ui| {
        let width = rows::half(ui);
        let label = if polygon.is_star() { "Points" } else { "Corners" };
        let field = Num::text(label).range(MIN_CORNERS as f32..=MAX_CORNERS as f32).speed(0.1);
        if rows::whole(ui, ("fc-design-corners", item.id), &mut corner_count, &field, width) {
            commands.push(update(PolygonUpdate { corners: Some(corner_count), ..base.clone() }));
        }
        if let Some(ratio) = polygon.star_ratio {
            let mut percent = ratio * 100.0;
            let range = MIN_STAR_RATIO * 100.0..=MAX_STAR_RATIO * 100.0;
            let field = Num::text("Ratio").range(range).speed(0.5).suffix("%");
            if rows::number(ui, ("fc-design-star-ratio", item.id), &mut percent, &field, width) {
                commands.push(update(PolygonUpdate { star_ratio: Some(percent / 100.0), ..base.clone() }));
            }
        }
    });
    let mut is_star = polygon.is_star();
    if widgets::switch(ui, &mut is_star, "Star").changed() {
        commands.push(update(PolygonUpdate { is_star: Some(is_star), ..base }));
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Stroke details
// ---------------------------------------------------------------------------------------------------------------

/// Whether a stroke is a solid line or dashed, as the segmented control says it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dashing {
    Solid,
    Dashed,
}

/// The rows under the stroke's colour (kit `Props/Stroke`): the weight, the position and the sides button, then the
/// dashes, the line ends and the joins as segmented controls. Their weight and sides are `corners.rs`'s; what a
/// shape that takes no fills (a bare line) has is its weight.
pub(super) fn stroke_details(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let has_style = takes_fills(&item.kind);
    let mut style: StrokeStyle = item.paint.as_ref().map(|paint| paint.stroke.clone()).unwrap_or_default();
    let mut is_changed = false;
    corners::weight_row(ui, item, board, commands, |ui, width| {
        if has_style {
            is_changed |= position_select(ui, item, &mut style, width);
        }
    });
    if has_style {
        is_changed |= line_rows(ui, item, &mut style);
    }
    if is_changed {
        let update = PaintUpdate { stroke: Some(style), ..paint_update(board, item) };
        commands.push(Command::Paint(PaintCommand::Update(update)));
    }
}

/// What every stroke of a stack shares: the position select and the dashes, ends and joins. Each stroke's weight is
/// in its own row (`strokes.rs`).
pub(super) fn stroke_shared_rows(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let mut style: StrokeStyle = item.paint.as_ref().map(|paint| paint.stroke.clone()).unwrap_or_default();
    let mut is_changed = rows::row(ui, |ui| {
        let width = rows::half(ui);
        position_select(ui, item, &mut style, width)
    });
    is_changed |= line_rows(ui, item, &mut style);
    if is_changed {
        let update = PaintUpdate { stroke: Some(style), ..paint_update(board, item) };
        commands.push(Command::Paint(PaintCommand::Update(update)));
    }
}

/// The select for where the strokes sit on the outline (an open path has only its centre). Returns whether it changed.
fn position_select(ui: &mut egui::Ui, item: &Item, style: &mut StrokeStyle, width: f32) -> bool {
    let is_closed = !matches!(item.kind, ItemKind::Path { closed: false, .. });
    if !is_closed {
        return false;
    }
    let options = [
        SelectOption { value: StrokeAlign::Inside, label: "Inside" },
        SelectOption { value: StrokeAlign::Center, label: "Center" },
        SelectOption { value: StrokeAlign::Outside, label: "Outside" },
    ];
    let mut picked = style.align.unwrap_or(fc_core::vector::default_align(&item.kind));
    if !widgets::select(ui, ("fc-design-stroke-align", item.id), &mut picked, &options, width).changed() {
        return false;
    }
    style.align = Some(picked);
    true
}

/// Dash, ends and joins; returns whether the style changed.
fn line_rows(ui: &mut egui::Ui, item: &Item, style: &mut StrokeStyle) -> bool {
    let mut is_changed = false;
    let mut dashing = if style.dashes.first().is_some_and(|dash| *dash > 0.0) { Dashing::Dashed } else { Dashing::Solid };
    let dashes = [
        Segment::new(Dashing::Solid, SegmentContent::Glyph(glyphs::dash_solid, "Solid line")),
        Segment::new(Dashing::Dashed, SegmentContent::Glyph(glyphs::dash_dashed, "Dashed line")),
    ];
    let ends = [
        Segment::new(StrokeCap::Butt, SegmentContent::Glyph(glyphs::end_flat, "Flat ends")),
        Segment::new(StrokeCap::Round, SegmentContent::Glyph(glyphs::end_round, "Round ends")),
        Segment::new(StrokeCap::Square, SegmentContent::Glyph(glyphs::end_square, "Square ends")),
    ];
    let joins = [
        Segment::new(StrokeJoin::Miter, SegmentContent::Glyph(glyphs::join_miter, "Miter corners")),
        Segment::new(StrokeJoin::Round, SegmentContent::Glyph(glyphs::join_round, "Round corners")),
        Segment::new(StrokeJoin::Bevel, SegmentContent::Glyph(glyphs::join_bevel, "Bevel corners")),
    ];
    rows::row(ui, |ui| {
        if widgets::segmented(ui, &mut dashing, &dashes).changed() {
            style.dashes = if dashing == Dashing::Dashed { vec![NEW_DASH, NEW_DASH] } else { Vec::new() };
            is_changed = true;
        }
        is_changed |= widgets::segmented(ui, &mut style.cap, &ends).changed();
    });
    is_changed |= rows::row(ui, |ui| widgets::segmented(ui, &mut style.join, &joins).changed());
    if dashing == Dashing::Dashed {
        let mut dash = style.dashes.first().copied().unwrap_or(NEW_DASH);
        let mut gap = style.dashes.get(1).copied().unwrap_or(dash);
        rows::row(ui, |ui| {
            let width = rows::half(ui);
            let range = 0.0..=fc_core::paint::MAX_DASH;
            let dash_field = Num::text("Dash").range(range.clone()).speed(0.5).tip("Dash length; 0 is a solid line");
            let is_dash_changed = rows::number(ui, ("fc-design-dash", item.id), &mut dash, &dash_field, width);
            let gap_field = Num::text("Gap").range(range).speed(0.5).tip("Gap between dashes");
            let is_gap_changed = rows::number(ui, ("fc-design-dash-gap", item.id), &mut gap, &gap_field, width);
            if is_dash_changed || is_gap_changed {
                style.dashes = if dash > 0.0 { vec![dash, gap] } else { Vec::new() };
                is_changed = true;
            }
        });
    }
    is_changed
}

// ---------------------------------------------------------------------------------------------------------------
// Blend mode
// ---------------------------------------------------------------------------------------------------------------

/// Whether the layer has a blend mode other than normal (its button on the Appearance title shows it).
pub(super) fn has_blend(item: &Item) -> bool {
    takes_effects(&item.kind) && item.paint.as_ref().is_some_and(|paint| paint.blend != BlendMode::Normal)
}

/// The menu of blend modes under the Appearance title's blend button (kit `icon/prop/blend`).
pub(super) fn blend_menu(button: &egui::Response, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let current = item.paint.as_ref().map_or(BlendMode::Normal, |paint| paint.blend);
    menu_popup(button, |ui| {
        for mode in BlendMode::ALL {
            let kind = if mode == current { MenuRowKind::Checked } else { MenuRowKind::Default };
            if widgets::menu_row(ui, kind, None, &blend_name(mode), "").clicked() {
                if mode != current {
                    let update = PaintUpdate { blend: Some(mode), ..paint_update(board, item) };
                    commands.push(Command::Paint(PaintCommand::Update(update)));
                }
                ui.close();
            }
        }
    });
}

/// A blend mode as the panel names it: the CSS name with spaces and a capital ("Color dodge").
fn blend_name(mode: BlendMode) -> String {
    let words = mode.css_name().replace('-', " ");
    let mut characters = words.chars();
    characters.next().map(|first| first.to_uppercase().chain(characters).collect()).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------------------------
// Effects
// ---------------------------------------------------------------------------------------------------------------

fn effects_section(
    ui: &mut egui::Ui,
    item: &Item,
    board: BoardId,
    paint: &Paint,
    (owns_depth, context): (bool, &PaintVariables<'_>),
    commands: &mut Vec<Command>,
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
                if takes_effects(&item.kind) && widgets::menu_row(ui, MenuRowKind::Default, None, label, "").clicked() {
                    effects.push(Effect { kind, is_visible: true });
                    is_changed = true;
                    ui.close();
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
                is_changed |= effect_rows(ui, effect, &mut removed, index, context);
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

/// One effect: its row (icon and name, the eye, the minus); a click on the name opens its settings. Edits `effect`,
/// sets `removed` when the minus is clicked, and returns whether the effect changed.
pub(super) fn effect_rows(
    ui: &mut egui::Ui,
    effect: &mut Effect,
    removed: &mut Option<usize>,
    index: usize,
    context: &PaintVariables<'_>,
) -> bool {
    let mut is_changed = false;
    let (icon, title) = match effect.kind {
        EffectKind::DropShadow(_) => (Icon::Copy, "Drop shadow"),
        EffectKind::InnerShadow(_) => (Icon::Square, "Inner shadow"),
        EffectKind::LayerBlur { .. } => (Icon::DropHalf, "Layer blur"),
        EffectKind::BackgroundBlur { .. } => (Icon::DotsNine, "Background blur"),
    };
    let buttons = PaintButtons { eye: Some(effect.is_visible), can_remove: true };
    let row = rows::field_row(ui, buttons, |ui, width| rows::label_field(ui, icon, title, width));
    if row.is_eye_clicked {
        effect.is_visible = !effect.is_visible;
        is_changed = true;
    }
    if row.is_remove_clicked {
        *removed = Some(index);
    }
    let settings = super::popover(&row.field, |ui| effect_settings(ui, effect, context));
    is_changed || settings.unwrap_or(false)
}

/// The settings of an effect, in the popover its row opens: offset, blur, spread and colour of a shadow, the radius
/// of a blur. Returns whether they changed.
fn effect_settings(ui: &mut egui::Ui, effect: &mut Effect, context: &PaintVariables<'_>) -> bool {
    let mut is_changed = false;
    match &mut effect.kind {
        EffectKind::DropShadow(shadow) | EffectKind::InnerShadow(shadow) => {
            let offsets = -MAX_OFFSET..=MAX_OFFSET;
            rows::row(ui, |ui| {
                let width = rows::half(ui);
                is_changed |= effect_number(ui, "X", &mut shadow.offset.x, offsets.clone(), width);
                is_changed |= effect_number(ui, "Y", &mut shadow.offset.y, offsets.clone(), width);
            });
            rows::row(ui, |ui| {
                let width = rows::half(ui);
                is_changed |= effect_number(ui, "Blur", &mut shadow.blur, 0.0..=MAX_BLUR, width);
                is_changed |= effect_number(ui, "Spread", &mut shadow.spread, offsets, width);
            });
            is_changed |= color_or_variable_row(ui, "Colour", &mut shadow.color, &mut shadow.variable, context);
        }
        EffectKind::LayerBlur { radius } | EffectKind::BackgroundBlur { radius } => {
            rows::row(ui, |ui| {
                let width = rows::half(ui);
                is_changed |= effect_number(ui, "Blur", radius, 0.0..=MAX_BLUR, width);
            });
        }
    }
    is_changed
}

fn effect_number(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    width: f32,
) -> bool {
    let field = Num::text(label).range(range).speed(0.5);
    rows::number(ui, ("fc-design-effect-field", label), value, &field, width)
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
