//! Opacity, corner radii and the stroke width per side in the Design properties panel (C2.1, C2.2, D5.3, D6.2).
//!
//! - **Appearance** (kit `Props/Appearance`): opacity and radius side by side, with the button that gives each
//!   corner its own radius (four fields under them, Shift keeps them linked while one is typed in).
//! - **Stroke weight** (kit `Props/Stroke`): the weight, the position select the stroke section passes in, and the
//!   button that gives each side its own width.
//!
//! Every edit is one `design_apply` update, as an agent sends it (`radius`, `corner_radii`, `stroke_width`,
//! `stroke_widths`), or `item_transform` for the opacity.

use super::rows::{self, Num};
use super::{MAX_RADIUS, MAX_STROKE_WIDTH, glyphs, transform};
use crate::icons::Icon;
use eframe::egui::Ui;
use fc_core::command::ItemTransform;
use fc_core::corners::{CornerRadii, CornerRadiiUpdate, radii_of, takes_corner_radii};
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::spec::NumberValue;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use fc_core::paint::{SideWidths, SideWidthsUpdate};
use fc_core::{BoardId, Command, Id, Item, ItemKind};

/// Corner fields in the order they are laid out in two rows, with their index in [`CornerRadii::to_array`] and the
/// tooltip.
const CORNER_FIELDS: [(&str, usize, &str); 4] =
    [("TL", 0, "Top left"), ("TR", 1, "Top right"), ("BL", 3, "Bottom left"), ("BR", 2, "Bottom right")];
/// Side fields in the order they are laid out in two rows, with their index in [`SideWidths::to_array`] and the
/// tooltip.
const SIDE_FIELDS: [(&str, usize, &str); 4] =
    [("T", 0, "Top"), ("R", 1, "Right"), ("B", 2, "Bottom"), ("L", 3, "Left")];

/// The Appearance rows: opacity, then the radius of a rectangle, frame or image with the independent corners button,
/// and the four corners when they are independent.
pub(super) fn appearance_rows(ui: &mut Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let can_round = takes_corner_radii(&item.kind);
    let radii = radii_of(item);
    let toggle_id = ui.make_persistent_id(("fc-independent-corners", item.id));
    let was_open = ui.data(|data| data.get_temp::<bool>(toggle_id)).unwrap_or(false);
    let is_open = can_round && (item.corners.is_some() || was_open);
    let mut wants_toggle = false;
    rows::row(ui, |ui| {
        let width = if can_round { rows::half_with_button(ui) } else { rows::half(ui) };
        let mut percent = item.transform.opacity * 100.0;
        let opacity = Num::icon(Icon::CircleHalf).range(0.0..=100.0).suffix("%").tip("Opacity");
        if rows::number(ui, ("fc-design-opacity", item.id), &mut percent, &opacity, width) {
            let opacity = Some(percent / 100.0);
            commands.push(Command::ItemTransform(ItemTransform { opacity, ..transform(board, item.id) }));
        }
        if !can_round {
            return;
        }
        let mut radius = radii.largest();
        let field = Num::glyph(glyphs::corner).range(0.0..=MAX_RADIUS).speed(0.5).tip("Corner radius");
        if rows::number(ui, ("fc-design-radius", item.id), &mut radius, &field, width) {
            let props = NodeProps { radius: Some(NumberValue::Number(radius)), ..Default::default() };
            update(commands, board, item.id, props);
        }
        wants_toggle = rows::icon_button(ui, Icon::CornersOut, "Independent corners", is_open);
    });
    if is_open {
        corner_fields(ui, item.id, radii, board, commands);
    }
    if wants_toggle {
        ui.data_mut(|data| data.insert_temp(toggle_id, !is_open));
        if is_open && item.corners.is_some() {
            // Linking the corners again keeps the largest, which is what the single radius mirrors.
            let props = NodeProps { radius: Some(NumberValue::Number(radii.largest())), ..Default::default() };
            update(commands, board, item.id, props);
        }
    }
}

/// Two rows of two corner fields. Holding Shift while editing one sets all four (the corners are linked).
fn corner_fields(ui: &mut Ui, id: Id, radii: CornerRadii, board: BoardId, commands: &mut Vec<Command>) {
    let current = radii.to_array();
    for row in CORNER_FIELDS.chunks(2) {
        rows::row(ui, |ui| {
            let width = rows::half_with_button(ui);
            for (label, index, tooltip) in row {
                let mut value = current[*index];
                let field = Num::text(label).range(0.0..=MAX_RADIUS).speed(0.5).tip(tooltip);
                if !rows::number(ui, ("fc-design-corner", id, *index), &mut value, &field, width) {
                    continue;
                }
                let is_linked = ui.input(|input| input.modifiers.shift);
                let props = if is_linked {
                    NodeProps { radius: Some(NumberValue::Number(value)), ..Default::default() }
                } else {
                    NodeProps { corner_radii: Some(one_corner(*index, value)), ..Default::default() }
                };
                update(commands, board, id, props);
            }
        });
    }
}

pub(super) fn one_corner(index: usize, value: f32) -> CornerRadiiUpdate {
    let mut change = CornerRadiiUpdate::default();
    let slot = match index {
        0 => &mut change.top_left,
        1 => &mut change.top_right,
        2 => &mut change.bottom_right,
        _ => &mut change.bottom_left,
    };
    *slot = Some(value);
    change
}

/// Whether the item's border has a width of its own per side (the single weight gives way to four fields).
pub(super) fn has_sides(item: &Item) -> bool {
    item.paint.as_ref().is_some_and(|paint| paint.stroke.sides.is_some())
}

/// The weight of a stroke: one number, or four with "Independent sides" (rectangles and frames only). `position`
/// draws what goes between the weight and the button (the position select), `width` wide.
pub(in crate::inspector) fn weight_row(
    ui: &mut Ui,
    item: &Item,
    board: BoardId,
    commands: &mut Vec<Command>,
    position: impl FnOnce(&mut Ui, f32),
) {
    let can_have_sides = matches!(item.kind, ItemKind::Rect { .. } | ItemKind::Frame(_));
    let sides = item
        .paint
        .as_ref()
        .and_then(|paint| paint.stroke.sides)
        .unwrap_or(SideWidths::uniform(item.style.stroke_width));
    let toggle_id = ui.make_persistent_id(("fc-independent-sides", item.id));
    let was_open = ui.data(|data| data.get_temp::<bool>(toggle_id)).unwrap_or(false);
    let is_open = can_have_sides && (has_sides(item) || was_open);
    let mut wants_toggle = false;
    rows::row(ui, |ui| {
        let width = rows::half_with_button(ui);
        let mut weight = if is_open { sides.largest() } else { item.style.stroke_width };
        let field = Num::glyph(glyphs::weight).range(0.0..=MAX_STROKE_WIDTH).speed(0.2).decimals(1).tip("Stroke weight");
        if rows::number(ui, ("fc-design-weight", item.id), &mut weight, &field, width) {
            let props = NodeProps { stroke_width: Some(NumberValue::Number(weight)), ..Default::default() };
            update(commands, board, item.id, props);
        }
        position(ui, width);
        if can_have_sides {
            wants_toggle = rows::icon_button(ui, Icon::RectangleDashed, "Independent sides", is_open);
        }
    });
    if is_open {
        side_fields(ui, item.id, sides, board, commands);
    }
    if wants_toggle {
        ui.data_mut(|data| data.insert_temp(toggle_id, !is_open));
        if is_open && has_sides(item) {
            let props = NodeProps { stroke_width: Some(NumberValue::Number(sides.largest())), ..Default::default() };
            update(commands, board, item.id, props);
        }
    }
}

/// Two rows of two side fields. Every edit sends the four widths, so the sides left alone keep what they show.
fn side_fields(ui: &mut Ui, id: Id, sides: SideWidths, board: BoardId, commands: &mut Vec<Command>) {
    let current = sides.to_array();
    for row in SIDE_FIELDS.chunks(2) {
        rows::row(ui, |ui| {
            let width = rows::half_with_button(ui);
            for (label, index, tooltip) in row {
                let mut value = current[*index];
                let field = Num::text(label).range(0.0..=MAX_STROKE_WIDTH).speed(0.2).decimals(1).tip(tooltip);
                if !rows::number(ui, ("fc-design-side", id, *index), &mut value, &field, width) {
                    continue;
                }
                let mut widths = current;
                widths[*index] = value;
                let [top, right, bottom, left] = widths.map(Some);
                let update_widths = SideWidthsUpdate { top, right, bottom, left };
                let props = NodeProps { stroke_widths: Some(update_widths), ..Default::default() };
                update(commands, board, id, props);
            }
        });
    }
}

/// Queues one `design_apply` update of the layer.
fn update(commands: &mut Vec<Command>, board: BoardId, id: Id, props: NodeProps) {
    let ops = vec![DesignOp::Update(UpdateOp { node: NodeRef::Id(id), props })];
    commands.push(Command::Design(DesignCommand::Apply(DesignApply { board, ops })));
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;
    use fc_core::corners::CornerRadii;
    use fc_core::design_tree::{DesignCommand, DesignOp};
    use fc_core::{Transform, v2};

    fn rectangle() -> Item {
        Item::new(7, "Rect".into(), ItemKind::Rect { radius: 0.0 }, Transform::new(v2(0.0, 0.0), v2(100.0, 60.0)))
    }

    /// Runs the appearance and weight rows in a UI and returns the commands they queued.
    fn rows_of(item: &Item) -> Vec<Command> {
        let ctx = egui::Context::default();
        let mut commands = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            appearance_rows(ui, item, 1, &mut commands);
            weight_row(ui, item, 1, &mut commands, |_, _| {});
        });
        output.textures_delta.clear();
        commands
    }

    #[test]
    fn the_rows_of_an_untouched_rectangle_queue_nothing() {
        assert!(rows_of(&rectangle()).is_empty());
    }

    #[test]
    fn a_rectangle_with_four_corners_and_a_border_per_side_shows_its_rows_and_queues_nothing() {
        let mut item = rectangle();
        let radii = CornerRadii { top_left: 8.0, top_right: 0.0, bottom_right: 3.0, bottom_left: 0.0 };
        fc_core::corners::set_radii(&mut item, radii).unwrap();
        fc_core::paint::set_side_widths(&mut item, SideWidths { top: 0.0, right: 0.0, bottom: 2.0, left: 0.0 })
            .unwrap();
        assert!(has_sides(&item));
        assert!(rows_of(&item).is_empty());
    }

    #[test]
    fn a_queued_update_is_one_design_apply_with_one_op() {
        let mut commands = Vec::new();
        update(&mut commands, 1, 7, NodeProps { radius: Some(NumberValue::Number(4.0)), ..Default::default() });
        let [Command::Design(DesignCommand::Apply(apply))] = commands.as_slice() else { panic!("one design_apply") };
        assert!(matches!(apply.ops.as_slice(), [DesignOp::Update(_)]));
    }

    #[test]
    fn naming_one_corner_changes_only_that_corner() {
        let change = one_corner(2, 9.0);
        let radii = change.over(CornerRadii::uniform(4.0));
        assert_eq!(radii, CornerRadii { top_left: 4.0, top_right: 4.0, bottom_right: 9.0, bottom_left: 4.0 });
    }

    #[test]
    fn the_corner_fields_cover_each_corner_once_and_the_side_fields_each_side_once() {
        let mut corners: Vec<usize> = CORNER_FIELDS.iter().map(|(_, index, _)| *index).collect();
        corners.sort_unstable();
        assert_eq!(corners, [0, 1, 2, 3]);
        let mut sides: Vec<usize> = SIDE_FIELDS.iter().map(|(_, index, _)| *index).collect();
        sides.sort_unstable();
        assert_eq!(sides, [0, 1, 2, 3]);
    }
}
