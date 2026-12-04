//! The Stroke section of the Design panel (kit G-03 `Props/Stroke`, after Figma): every stroke of a shape as a paint row
//! (swatch, hex, opacity %, eye, minus), the top stroke first. The shape's own stroke (`item_style`'s colour and
//! weight) is the bottom row; the strokes over it are `Paint::strokes`. Each stroke has its own weight, so with
//! several strokes a weight field and the order buttons sit under its row; the position (inside, centre, outside),
//! dashes, ends and joins are shared by all of them and come once, after the rows.
//!
//! The rows edit a copy of the stack (bottom first) and [`stack_commands`] turns the difference into commands: one
//! `item_style` for the bottom stroke's colour and weight, one `paint_update` for the strokes over it and the eye.

use super::variable_color::color_picker;
use super::{stroke_details, stroke_shared_rows};
use crate::icons::Icon;
use crate::inspector::design::glyphs;
use crate::inspector::design::rows::{self, Num, PaintButtons};
use crate::inspector::design::tokens::{self, ColorToken, TokenContext};
use crate::inspector::design::{section_with_action, style};
use crate::widgets::ColorFieldValue;
use eframe::egui;
use fc_core::command::ItemStyle;
use fc_core::paint::{PaintCommand, PaintUpdate, StrokeLayer, first_stroke, stroke_rows, takes_fills};
use fc_core::{BoardId, Command, Item, Rgba};

/// The widest stroke the weight fields take (world units), as `paint_update` accepts.
const MAX_WEIGHT: f32 = fc_core::paint::MAX_SIDE_WIDTH;
/// A new stroke's colour: near-black, Figma's default for an added stroke.
const NEW_STROKE_COLOR: Rgba = Rgba::rgb(0, 0, 0);
/// A new stroke's weight (world units).
const NEW_STROKE_WEIGHT: f32 = 1.0;

/// What the user did on the rows, applied to the copy of the stack after the rows are drawn.
#[derive(Default)]
struct RowEdits {
    removed: Option<usize>,
    /// Two indices to swap.
    moved: Option<(usize, usize)>,
}

/// The Stroke section: its title with a "+", then a row per stroke and the shared settings. A layer with no stroke is
/// only the title; a kind that takes no stroke list (an image, say) keeps the one row of its own stroke.
pub(in crate::inspector) fn stroke_section(
    ui: &mut egui::Ui,
    item: &Item,
    context: &TokenContext<'_>,
    commands: &mut Vec<Command>,
) {
    let board = context.board;
    let stack: Vec<StrokeLayer> = stroke_rows(item).collect();
    let can_stack = takes_fills(&item.kind);
    section_with_action(ui, "Stroke", (Icon::Plus, "Add a stroke"), |ui, add| {
        let mut edited = stack.clone();
        if add.clicked() && stack.is_empty() {
            let style = ItemStyle {
                stroke: Some(NEW_STROKE_COLOR),
                stroke_width: Some(NEW_STROKE_WEIGHT),
                ..style(board, item.id)
            };
            commands.push(Command::ItemStyle(style));
        } else if add.clicked() && can_stack {
            edited.push(StrokeLayer::new(NEW_STROKE_COLOR, NEW_STROKE_WEIGHT));
        }
        if stack.is_empty() {
            return;
        }
        if !can_stack {
            single_stroke(ui, item, context, commands);
            return;
        }
        let mut row_edits = RowEdits::default();
        let is_lone_first = stack.len() == 1 && first_stroke(item).is_some();
        let has_first = first_stroke(item).is_some();
        for index in (0..stack.len()).rev() {
            ui.push_id(("fc-design-stroke", item.id, index), |ui| {
                let is_first = has_first && index == 0;
                let row = StrokeRow { item, context, index, count: stack.len(), is_first };
                row.show(ui, &mut edited, &mut row_edits, !is_lone_first, commands);
            });
        }
        if let Some(index) = row_edits.removed {
            edited.remove(index);
        }
        if let Some((from, to)) = row_edits.moved {
            edited.swap(from, to);
        }
        if edited != stack {
            commands.extend(stack_commands(item, &edited, board));
        }
        if is_lone_first {
            stroke_details(ui, item, board, commands);
        } else if !edited.is_empty() {
            stroke_shared_rows(ui, item, board, commands);
        }
    });
}

/// The one row of an item that takes no stroke list: its own colour with a minus, then weight and details.
fn single_stroke(ui: &mut egui::Ui, item: &Item, context: &TokenContext<'_>, commands: &mut Vec<Command>) {
    let board = context.board;
    let buttons = PaintButtons { eye: None, can_remove: true };
    let row = tokens::color_row(ui, item, ColorToken::Stroke, item.style.stroke, context, (&mut *commands, buttons));
    if row.is_remove_clicked {
        commands.push(Command::ItemStyle(ItemStyle { stroke_width: Some(0.0), ..style(board, item.id) }));
        return;
    }
    if let Some(stroke) = row.picked {
        commands.push(Command::ItemStyle(ItemStyle { stroke: Some(stroke), ..style(board, item.id) }));
    }
    stroke_details(ui, item, board, commands);
}

/// One stroke's place in the stack, for its row.
struct StrokeRow<'a> {
    item: &'a Item,
    context: &'a TokenContext<'a>,
    index: usize,
    count: usize,
    /// The item's own stroke (the bottom row), which can follow a colour variable.
    is_first: bool,
}

impl StrokeRow<'_> {
    /// The paint row, then (with several strokes) its weight and order buttons. Edits the stack's copy.
    fn show(
        &self,
        ui: &mut egui::Ui,
        stack: &mut [StrokeLayer],
        row_edits: &mut RowEdits,
        wants_weight: bool,
        commands: &mut Vec<Command>,
    ) {
        let layer = &mut stack[self.index];
        let buttons = PaintButtons { eye: Some(layer.is_visible), can_remove: true };
        let (is_eye_clicked, is_remove_clicked, picked) = if self.is_first {
            let row = tokens::color_row(
                ui,
                self.item,
                ColorToken::Stroke,
                layer.color,
                self.context,
                (&mut *commands, buttons),
            );
            (row.is_eye_clicked, row.is_remove_clicked, row.picked)
        } else {
            self.plain_row(ui, layer, buttons)
        };
        if is_eye_clicked {
            layer.is_visible = !layer.is_visible;
        }
        if is_remove_clicked {
            row_edits.removed = Some(self.index);
        }
        if let Some(color) = picked {
            layer.color = color;
        }
        if wants_weight {
            self.weight_row(ui, stack, row_edits);
        }
    }

    /// A stroke over the first: swatch, hex and opacity, with the colour picker under the field.
    fn plain_row(&self, ui: &mut egui::Ui, layer: &StrokeLayer, buttons: PaintButtons) -> (bool, bool, Option<Rgba>) {
        let [red, green, blue, alpha] = layer.color.0;
        let chip = egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha);
        let hex = format!("{red:02X}{green:02X}{blue:02X}");
        let opacity_percent = Some((f32::from(alpha) / 2.55).round() as u8);
        let value = ColorFieldValue { color: chip, label: &hex, is_variable: false, opacity_percent };
        let row = rows::paint_row(ui, &value, buttons);
        let picked = color_picker(&row.field, layer.color);
        (row.is_eye_clicked, row.is_remove_clicked, picked)
    }

    /// This stroke's own weight and, with several strokes, the buttons that move it up or down the stack.
    fn weight_row(&self, ui: &mut egui::Ui, stack: &mut [StrokeLayer], row_edits: &mut RowEdits) {
        rows::row(ui, |ui| {
            let width = rows::half(ui);
            let field = Num::glyph(glyphs::weight).range(0.0..=MAX_WEIGHT).speed(0.2).decimals(1).tip("Weight of this stroke");
            let id = ("fc-design-stroke-weight", self.item.id, self.index);
            rows::number(ui, id, &mut stack[self.index].width, &field, width);
            if self.count > 1 {
                self.order_buttons(ui, row_edits);
            }
        });
    }

    /// Buttons that move the stroke up or down the stack (the list's last is its top).
    fn order_buttons(&self, ui: &mut egui::Ui, row_edits: &mut RowEdits) {
        rows::button_group(ui, |ui| {
            let can_go_up = self.index + 1 < self.count;
            let up = ui.add_enabled_ui(can_go_up, |ui| rows::icon_button(ui, Icon::CaretUp, "Move up", false));
            if up.inner {
                row_edits.moved = Some((self.index, self.index + 1));
            }
            let can_go_down = self.index > 0;
            let down = ui.add_enabled_ui(can_go_down, |ui| rows::icon_button(ui, Icon::CaretDown, "Move down", false));
            if down.inner {
                row_edits.moved = Some((self.index, self.index - 1));
            }
        });
    }
}

/// The commands that make the item's strokes `stack` (bottom first): the bottom stroke's colour and weight through
/// `item_style` (only what differs, so the per-side widths stay while they aren't touched), then the strokes over it
/// and its eye through one `paint_update`. An empty stack removes every stroke.
pub(in crate::inspector) fn stack_commands(item: &Item, stack: &[StrokeLayer], board: BoardId) -> Vec<Command> {
    let current_first = first_stroke(item);
    let current_rest: Vec<StrokeLayer> = item.paint.as_ref().map(|paint| paint.strokes.clone()).unwrap_or_default();
    let mut commands = Vec::new();
    let Some((first, rest)) = stack.split_first() else {
        commands.push(Command::ItemStyle(ItemStyle { stroke_width: Some(0.0), ..style(board, item.id) }));
        if !current_rest.is_empty() {
            let clear = PaintUpdate { strokes: Some(Vec::new()), ..paint_update(board, item) };
            commands.push(Command::Paint(PaintCommand::Update(clear)));
        }
        return commands;
    };
    let current_color = current_first.map(|stroke| stroke.color);
    let current_width = current_first.map(|stroke| stroke.width);
    let mut style_update = style(board, item.id);
    if current_color != Some(first.color) {
        style_update.stroke = Some(first.color);
    }
    if current_width != Some(first.width) {
        style_update.stroke_width = Some(first.width);
    }
    if style_update.stroke.is_some() || style_update.stroke_width.is_some() {
        commands.push(Command::ItemStyle(style_update));
    }
    let was_visible = current_first.is_none_or(|stroke| stroke.is_visible);
    let wants_strokes = rest != current_rest.as_slice();
    if wants_strokes || first.is_visible != was_visible {
        let update = PaintUpdate {
            strokes: wants_strokes.then(|| rest.to_vec()),
            is_stroke_visible: Some(first.is_visible),
            ..paint_update(board, item)
        };
        commands.push(Command::Paint(PaintCommand::Update(update)));
    }
    commands
}

fn paint_update(board: BoardId, item: &Item) -> PaintUpdate {
    PaintUpdate { board, item: item.id, ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::paint::Paint;
    use fc_core::{ItemKind, Workspace, command, v2};

    fn rect_with_strokes(extra: Vec<StrokeLayer>) -> (Workspace, BoardId, fc_core::Id) {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let create = command::ItemCreate {
            board,
            kind: ItemKind::Rect { radius: 0.0 },
            pos: Some(v2(0.0, 0.0)),
            size: Some(v2(100.0, 100.0)),
            name: None,
            wall: None,
            index: None,
        };
        let stamp = fc_core::Stamp { by: fc_core::Author::User, at_ms: 0 };
        let item = command::apply(&mut workspace, &Command::ItemCreate(create), &stamp).unwrap().items[0];
        let own = ItemStyle {
            board,
            item,
            stroke: Some(Rgba::rgb(255, 0, 0)),
            stroke_width: Some(4.0),
            ..Default::default()
        };
        command::apply(&mut workspace, &Command::ItemStyle(own), &stamp).unwrap();
        if !extra.is_empty() {
            let update = PaintUpdate { board, item, strokes: Some(extra), ..Default::default() };
            command::apply(&mut workspace, &Command::Paint(PaintCommand::Update(update)), &stamp).unwrap();
        }
        (workspace, board, item)
    }

    fn run(workspace: &mut Workspace, commands: Vec<Command>) {
        let stamp = fc_core::Stamp { by: fc_core::Author::User, at_ms: 0 };
        for command in commands {
            command::apply(workspace, &command, &stamp).unwrap();
        }
    }

    fn item_of(workspace: &Workspace, board: BoardId, item: fc_core::Id) -> Item {
        workspace.board(board).unwrap().doc.item(item).unwrap().clone()
    }

    #[test]
    fn adding_a_stroke_puts_it_on_top_with_its_own_weight_and_keeps_the_first_untouched() {
        let (mut workspace, board, id) = rect_with_strokes(Vec::new());
        let item = item_of(&workspace, board, id);
        let mut stack: Vec<StrokeLayer> = stroke_rows(&item).collect();
        stack.push(StrokeLayer::new(Rgba::rgb(0, 0, 255), 12.0));
        let commands = stack_commands(&item, &stack, board);
        assert_eq!(commands.len(), 1, "only the strokes over the first change: {commands:?}");
        run(&mut workspace, commands);
        let widths: Vec<f32> = fc_core::paint::strokes(&item_of(&workspace, board, id)).map(|s| s.width).collect();
        assert_eq!(widths, [4.0, 12.0]);
    }

    #[test]
    fn hiding_the_first_stroke_and_showing_it_again_keeps_its_colour_and_weight() {
        let (mut workspace, board, id) = rect_with_strokes(vec![StrokeLayer::new(Rgba::rgb(0, 0, 255), 12.0)]);
        let item = item_of(&workspace, board, id);
        let mut stack: Vec<StrokeLayer> = stroke_rows(&item).collect();
        stack[0].is_visible = false;
        run(&mut workspace, stack_commands(&item, &stack, board));
        let hidden = item_of(&workspace, board, id);
        assert_eq!(fc_core::paint::strokes(&hidden).count(), 1, "only the stroke over it is painted");
        let mut again: Vec<StrokeLayer> = stroke_rows(&hidden).collect();
        again[0].is_visible = true;
        run(&mut workspace, stack_commands(&hidden, &again, board));
        let shown = item_of(&workspace, board, id);
        assert_eq!((shown.style.stroke, shown.style.stroke_width), (Rgba::rgb(255, 0, 0), 4.0));
        assert_eq!(fc_core::paint::strokes(&shown).count(), 2);
    }

    #[test]
    fn removing_the_first_stroke_promotes_the_next_and_removing_the_last_leaves_no_stroke() {
        let (mut workspace, board, id) = rect_with_strokes(vec![StrokeLayer::new(Rgba::rgb(0, 0, 255), 12.0)]);
        let item = item_of(&workspace, board, id);
        let mut stack: Vec<StrokeLayer> = stroke_rows(&item).collect();
        stack.remove(0);
        run(&mut workspace, stack_commands(&item, &stack, board));
        let promoted = item_of(&workspace, board, id);
        assert_eq!((promoted.style.stroke, promoted.style.stroke_width), (Rgba::rgb(0, 0, 255), 12.0));
        assert_eq!(promoted.paint, None);
        run(&mut workspace, stack_commands(&promoted, &[], board));
        let bare = item_of(&workspace, board, id);
        assert!(!fc_core::paint::has_stroke(&bare));
    }

    #[test]
    fn moving_a_stroke_swaps_it_with_its_neighbour_including_the_first() {
        let (mut workspace, board, id) = rect_with_strokes(vec![StrokeLayer::new(Rgba::rgb(0, 0, 255), 12.0)]);
        let item = item_of(&workspace, board, id);
        let mut stack: Vec<StrokeLayer> = stroke_rows(&item).collect();
        stack.swap(0, 1);
        run(&mut workspace, stack_commands(&item, &stack, board));
        let swapped = item_of(&workspace, board, id);
        let widths: Vec<f32> = fc_core::paint::strokes(&swapped).map(|stroke| stroke.width).collect();
        assert_eq!(widths, [12.0, 4.0]);
        assert_eq!(swapped.paint.map(|paint: Paint| paint.strokes.len()), Some(1));
    }
}
