//! Auto layout in the Design properties panel (kit G-04): the Auto layout section of a frame (add or remove it,
//! direction, the 3 × 3 alignment box, gap, distribution, padding, wrapped rows' gap), the frame's Hug or Fixed
//! width and height, and the child rows of an item inside a frame: Fixed / Hug / Fill, min and max and "Ignore
//! auto layout" when the frame has auto layout (and its constraints when it is out of the flow), its constraints
//! when it doesn't. Grid columns, rows and spans are in `grid.rs`.
//!
//! Every change is a `layout_*` command (`fc_core::auto_layout`); the layout itself is applied by the command.

use super::{HALF_FIELD_WIDTH, labelled};
use crate::icons::Icon;
use crate::widgets::{self, IconButtonSize, SelectOption};
use eframe::egui;
use fc_core::auto_layout::{
    AutoLayout, ChildLayout, Constraint, Direction, Distribution, FrameSizing, GAP_RANGE, LayoutChild,
    LayoutCommand, LayoutRemove, LayoutSet, PADDING_RANGE, PaddingUpdate, Place, Sizing,
};
use fc_core::kinds::Frame;
use fc_core::typography::{TextResize, TextTypography};
use fc_core::{BoardId, Command, Item, ItemKind};

const DIRECTIONS: [(Direction, Icon, &str); 4] = [
    (Direction::Horizontal, Icon::ArrowRight, "Horizontal"),
    (Direction::Vertical, Icon::ArrowDown, "Vertical"),
    (Direction::Wrap, Icon::ArrowUDownLeft, "Wrap"),
    (Direction::Grid, Icon::GridFour, "Grid"),
];
const PLACES: [Place; 3] = [Place::Start, Place::Center, Place::End];
/// Side of one cell of the alignment box (screen points).
const ALIGN_CELL: f32 = 16.0;
const DISTRIBUTIONS: [SelectOption<'static, Distribution>; 4] = [
    SelectOption { value: Distribution::Packed, label: "Packed" },
    SelectOption { value: Distribution::SpaceBetween, label: "Space between" },
    SelectOption { value: Distribution::SpaceAround, label: "Space around" },
    SelectOption { value: Distribution::SpaceEvenly, label: "Space evenly" },
];
const FRAME_SIZINGS: [SelectOption<'static, FrameSizing>; 2] = [
    SelectOption { value: FrameSizing::Fixed, label: "Fixed" },
    SelectOption { value: FrameSizing::Hug, label: "Hug" },
];
const SIZINGS: [SelectOption<'static, Sizing>; 3] = [
    SelectOption { value: Sizing::Fixed, label: "Fixed" },
    SelectOption { value: Sizing::Hug, label: "Hug" },
    SelectOption { value: Sizing::Fill, label: "Fill" },
];
const HORIZONTAL_CONSTRAINTS: [SelectOption<'static, Constraint>; 5] = [
    SelectOption { value: Constraint::Start, label: "Left" },
    SelectOption { value: Constraint::End, label: "Right" },
    SelectOption { value: Constraint::Both, label: "Left and right" },
    SelectOption { value: Constraint::Center, label: "Centre" },
    SelectOption { value: Constraint::Scale, label: "Scale" },
];
const VERTICAL_CONSTRAINTS: [SelectOption<'static, Constraint>; 5] = [
    SelectOption { value: Constraint::Start, label: "Top" },
    SelectOption { value: Constraint::End, label: "Bottom" },
    SelectOption { value: Constraint::Both, label: "Top and bottom" },
    SelectOption { value: Constraint::Center, label: "Centre" },
    SelectOption { value: Constraint::Scale, label: "Scale" },
];

fn set(board: BoardId, frame: &Item) -> LayoutSet {
    LayoutSet { board, item: frame.id, ..Default::default() }
}

fn push(commands: &mut Vec<Command>, cmd: LayoutCommand) {
    commands.push(Command::Layout(cmd));
}

/// The Auto layout section title's action: "+" adds auto layout, "−" removes it.
pub(super) fn header_action(frame: &Frame) -> (Icon, &'static str) {
    match frame.layout {
        Some(_) => (Icon::Minus, "Remove auto layout"),
        None => (Icon::Plus, "Add auto layout (Shift+A)"),
    }
}

/// The Auto layout section's rows; `is_header_clicked` is its title action this frame.
pub(super) fn auto_layout_rows(
    ui: &mut egui::Ui,
    frame: &Item,
    board: BoardId,
    is_header_clicked: bool,
    commands: &mut Vec<Command>,
) {
    let ItemKind::Frame(data) = &frame.kind else { return };
    if is_header_clicked {
        match data.layout {
            Some(_) => push(commands, LayoutCommand::Remove(LayoutRemove { board, item: frame.id })),
            None => push(commands, LayoutCommand::Set(set(board, frame))),
        }
    }
    let Some(layout) = &data.layout else { return };
    ui.horizontal(|ui| {
        for (direction, icon, tooltip) in DIRECTIONS {
            let is_active = layout.direction == direction;
            if !widgets::icon_button(ui, icon, IconButtonSize::Small, is_active, tooltip).clicked() {
                continue;
            }
            if direction == Direction::Grid && layout.columns.is_empty() {
                let columns = Some(fc_core::design_tree::spec::TracksValue::Count(super::grid::NEW_GRID_COLUMNS));
                let props = fc_core::design_tree::spec::NodeProps { columns, ..Default::default() };
                commands.push(super::grid::update(board, frame, props));
                continue;
            }
            push(commands, LayoutCommand::Set(LayoutSet { direction: Some(direction), ..set(board, frame) }));
        }
    });
    ui.horizontal(|ui| {
        alignment_box(ui, layout, board, frame, commands);
        ui.vertical(|ui| {
            let mut gap = layout.gap;
            let field = egui::DragValue::new(&mut gap).speed(1.0).range(GAP_RANGE).fixed_decimals(0);
            if labelled(ui, "Gap", field).changed() {
                push(commands, LayoutCommand::Set(LayoutSet { gap: Some(gap), ..set(board, frame) }));
            }
            let mut distribution = layout.distribution;
            let id = ("fc-layout-distribution", frame.id);
            if widgets::select(ui, id, &mut distribution, &DISTRIBUTIONS, HALF_FIELD_WIDTH + 28.0).changed() {
                let update = LayoutSet { distribution: Some(distribution), ..set(board, frame) };
                push(commands, LayoutCommand::Set(update));
            }
            baseline_button(ui, layout, board, frame, commands);
        });
    });
    padding_rows(ui, layout, board, frame, commands);
    if layout.direction == Direction::Grid {
        super::grid::grid_rows(ui, frame, layout, board, commands);
    }
    if layout.direction == Direction::Wrap {
        let mut line_gap = layout.line_gap;
        let field = egui::DragValue::new(&mut line_gap).speed(1.0).range(GAP_RANGE).fixed_decimals(0);
        if labelled(ui, "Rows", field).on_hover_text("Gap between wrapped rows").changed() {
            push(commands, LayoutCommand::Set(LayoutSet { line_gap: Some(line_gap), ..set(board, frame) }));
        }
    }
}

/// Lines a row's texts up on their first baseline instead of the alignment box (CSS `align-items: baseline`).
/// Rows only: a column or a grid has no baseline to share.
fn baseline_button(ui: &mut egui::Ui, layout: &AutoLayout, board: BoardId, frame: &Item, commands: &mut Vec<Command>) {
    if matches!(layout.direction, Direction::Vertical | Direction::Grid) {
        return;
    }
    let tooltip = "Align text baselines";
    // ponytail: Phosphor has no baseline glyph; "Aa" stands for it until the kit draws one.
    if widgets::icon_button(ui, Icon::TextAa, IconButtonSize::Small, layout.is_baseline_aligned, tooltip).clicked() {
        let update = LayoutSet { is_baseline_aligned: Some(!layout.is_baseline_aligned), ..set(board, frame) };
        push(commands, LayoutCommand::Set(update));
    }
}

/// The 3 × 3 alignment box: a dot per place, the chosen one as a bar.
fn alignment_box(ui: &mut egui::Ui, layout: &AutoLayout, board: BoardId, frame: &Item, commands: &mut Vec<Command>) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        for align_y in PLACES {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                for align_x in PLACES {
                    let is_chosen = layout.align_x == align_x && layout.align_y == align_y;
                    let cell = egui::vec2(ALIGN_CELL, ALIGN_CELL);
                    let (rect, response) = ui.allocate_exact_size(cell, egui::Sense::click());
                    let color = if is_chosen { crate::theme::accent() } else { crate::theme::text_secondary() };
                    if is_chosen {
                        let bar = egui::Rect::from_center_size(rect.center(), egui::vec2(8.0, 3.0));
                        ui.painter().rect_filled(bar, 1.0, color);
                    } else {
                        ui.painter().circle_filled(rect.center(), 1.5, color);
                    }
                    let response = response.on_hover_text("Align children here");
                    if response.clicked() {
                        let update = LayoutSet { align_x: Some(align_x), align_y: Some(align_y), ..set(board, frame) };
                        push(commands, LayoutCommand::Set(update));
                    }
                }
            });
        }
    });
}

/// Horizontal and vertical padding (left and right, top and bottom together), and each side when they differ.
fn padding_rows(ui: &mut egui::Ui, layout: &AutoLayout, board: BoardId, frame: &Item, commands: &mut Vec<Command>) {
    let padding = layout.padding;
    let is_even = padding.left == padding.right && padding.top == padding.bottom;
    let mut pairs = [
        ("Pad X", padding.left, true),
        ("Pad Y", padding.top, false),
    ];
    if !is_even {
        let sides =
            [("Left", padding.left), ("Right", padding.right), ("Top", padding.top), ("Bottom", padding.bottom)];
        for row in sides.chunks(2) {
            ui.horizontal(|ui| {
                for (label, value) in row {
                    let mut value = *value;
                    let field = egui::DragValue::new(&mut value).speed(1.0).range(PADDING_RANGE).fixed_decimals(0);
                    if labelled(ui, label, field).changed() {
                        let update = side_update(label, value);
                        push(commands, LayoutCommand::Set(LayoutSet { padding: Some(update), ..set(board, frame) }));
                    }
                }
            });
        }
        return;
    }
    ui.horizontal(|ui| {
        for (label, value, is_horizontal) in &mut pairs {
            let field = egui::DragValue::new(value).speed(1.0).range(PADDING_RANGE).fixed_decimals(0);
            if labelled(ui, label, field).changed() {
                let update = if *is_horizontal {
                    PaddingUpdate { left: Some(*value), right: Some(*value), ..Default::default() }
                } else {
                    PaddingUpdate { top: Some(*value), bottom: Some(*value), ..Default::default() }
                };
                push(commands, LayoutCommand::Set(LayoutSet { padding: Some(update), ..set(board, frame) }));
            }
        }
    });
}

fn side_update(label: &str, value: f32) -> PaddingUpdate {
    match label {
        "Left" => PaddingUpdate { left: Some(value), ..Default::default() },
        "Right" => PaddingUpdate { right: Some(value), ..Default::default() },
        "Top" => PaddingUpdate { top: Some(value), ..Default::default() },
        _ => PaddingUpdate { bottom: Some(value), ..Default::default() },
    }
}

/// Hug or Fixed under the frame's W and H, when it has auto layout.
pub(super) fn frame_sizing_rows(ui: &mut egui::Ui, frame: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let ItemKind::Frame(Frame { layout: Some(layout), .. }) = &frame.kind else { return };
    ui.horizontal(|ui| {
        let mut width = layout.width;
        let field_width = HALF_FIELD_WIDTH + 20.0;
        if widgets::select(ui, ("fc-frame-width", frame.id), &mut width, &FRAME_SIZINGS, field_width).changed() {
            push(commands, LayoutCommand::Set(LayoutSet { width: Some(width), ..set(board, frame) }));
        }
        let mut height = layout.height;
        if widgets::select(ui, ("fc-frame-height", frame.id), &mut height, &FRAME_SIZINGS, field_width).changed() {
            push(commands, LayoutCommand::Set(LayoutSet { height: Some(height), ..set(board, frame) }));
        }
    });
}

/// The rows of an item inside `parent`: sizing, limits and "Ignore auto layout" in an auto layout, constraints
/// otherwise.
pub(super) fn child_rows(ui: &mut egui::Ui, item: &Item, parent: &Frame, board: BoardId, commands: &mut Vec<Command>) {
    let child = parent.children.get(&item.id).copied().unwrap_or_default();
    let update = || LayoutChild { board, item: item.id, ..Default::default() };
    if parent.layout.is_none() {
        constraint_rows(ui, item, &child, board, commands);
        return;
    }
    ui.horizontal(|ui| {
        let mut width = child.width;
        if widgets::select(ui, ("fc-child-width", item.id), &mut width, &SIZINGS, HALF_FIELD_WIDTH + 20.0).changed() {
            push(commands, LayoutCommand::Child(LayoutChild { width: Some(width), ..update() }));
            // A text label that fills a width wraps at it, so it stops hugging its text.
            let is_hugging_label =
                matches!(item.kind, ItemKind::Text { .. }) && !crate::design::text_resizes_its_box(item);
            if width == Sizing::Fill && is_hugging_label {
                let resize = Some(TextResize::AutoHeight);
                let wrap = TextTypography { board, item: item.id, resize, ..Default::default() };
                commands.push(Command::TextTypography(wrap));
            }
        }
        let mut height = child.height;
        if widgets::select(ui, ("fc-child-height", item.id), &mut height, &SIZINGS, HALF_FIELD_WIDTH + 20.0).changed() {
            push(commands, LayoutCommand::Child(LayoutChild { height: Some(height), ..update() }));
        }
    });
    limit_rows(ui, item, &child, board, commands);
    if parent.layout.as_ref().is_some_and(|layout| layout.direction == Direction::Grid) {
        super::grid::cell_rows(ui, item, parent, board, commands);
    }
    let mut is_absolute = child.is_absolute;
    if widgets::switch(ui, &mut is_absolute, "Ignore auto layout").changed() {
        push(commands, LayoutCommand::Child(LayoutChild { is_absolute: Some(is_absolute), ..update() }));
    }
    // A child out of the flow is placed by hand, so it follows the frame by its constraints (Figma's rule).
    if child.is_absolute {
        constraint_rows(ui, item, &child, board, commands);
    }
}

/// Left / right / both / centre / scale and top / bottom / … for a child placed by hand.
fn constraint_rows(ui: &mut egui::Ui, item: &Item, child: &ChildLayout, board: BoardId, commands: &mut Vec<Command>) {
    let update = || LayoutChild { board, item: item.id, ..Default::default() };
    ui.horizontal(|ui| {
        let mut horizontal = child.constraints.horizontal;
        let id = ("fc-constraint-x", item.id);
        if widgets::select(ui, id, &mut horizontal, &HORIZONTAL_CONSTRAINTS, HALF_FIELD_WIDTH + 20.0).changed() {
            push(commands, LayoutCommand::Child(LayoutChild { horizontal: Some(horizontal), ..update() }));
        }
        let mut vertical = child.constraints.vertical;
        let id = ("fc-constraint-y", item.id);
        if widgets::select(ui, id, &mut vertical, &VERTICAL_CONSTRAINTS, HALF_FIELD_WIDTH + 20.0).changed() {
            push(commands, LayoutCommand::Child(LayoutChild { vertical: Some(vertical), ..update() }));
        }
    });
    crate::inspector::hint(ui, "Constraints: how it follows the frame when the frame is resized.");
}

/// Min and max width and height; `0` is no limit.
fn limit_rows(ui: &mut egui::Ui, item: &Item, child: &ChildLayout, board: BoardId, commands: &mut Vec<Command>) {
    let limits = [
        ("Min W", child.min_width, "Minimum width (0: none)"),
        ("Max W", child.max_width, "Maximum width (0: none)"),
        ("Min H", child.min_height, "Minimum height (0: none)"),
        ("Max H", child.max_height, "Maximum height (0: none)"),
    ];
    for (row, pair) in limits.chunks(2).enumerate() {
        ui.horizontal(|ui| {
            for (column, (label, value, hint)) in pair.iter().enumerate() {
                let mut value = value.unwrap_or(0.0);
                let field = egui::DragValue::new(&mut value).speed(1.0).range(0.0..=100_000.0).fixed_decimals(0);
                if labelled(ui, label, field).on_hover_text(*hint).changed() {
                    let mut update = LayoutChild { board, item: item.id, ..Default::default() };
                    let target = match (row, column) {
                        (0, 0) => &mut update.min_width,
                        (0, _) => &mut update.max_width,
                        (_, 0) => &mut update.min_height,
                        _ => &mut update.max_height,
                    };
                    *target = Some(value);
                    push(commands, LayoutCommand::Child(update));
                }
            }
        });
    }
}
