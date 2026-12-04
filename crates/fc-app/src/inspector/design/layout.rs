//! Layout in the Design properties panel (kit G-03, G-04):
//!
//! - the **Layout** section of every layer: W and H with the ratio lock, the sizing selects (Fixed, Fit, Fill) of a
//!   frame with auto layout and of a child of one, "+ Min and max", a grid child's cell, and for a frame the "Add
//!   auto layout" button on its title (a child's "Ignore auto layout" toggle sits there too);
//! - the **Auto layout** section of a frame that has it: direction, the 3 × 3 alignment box with the gap and the
//!   distribution, padding, a grid's tracks, a wrapped layout's row gap, and "Clip content";
//! - the **Constraints** of a layer the frame doesn't lay out, in a folded section (the kit has no screen for them).
//!
//! Every change is a `layout_*` command (`fc_core::auto_layout`), `item_transform` for the size, or `frame_update`
//! for clipping; the layout itself is applied by the command.

use super::panel::{ROW_GAP, hint, section_with_actions};
use super::rows::{self, Num};
use super::{MAX_SIZE, MIN_SIZE};
use crate::design;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::panel::HeaderAction;
use crate::widgets::{self, ButtonKind, ButtonSize, Segment, SegmentContent, SelectOption};
use eframe::egui::{self, Rect, Sense, Ui, vec2};
use fc_core::auto_layout::{
    AutoLayout, ChildLayout, Constraint, Direction, Distribution, FrameSizing, GAP_RANGE, LayoutChild, LayoutCommand,
    LayoutRemove, LayoutSet, PADDING_RANGE, PaddingUpdate, Place, Sizing,
};
use fc_core::command::ItemTransform;
use fc_core::kinds::frame::FrameUpdate;
use fc_core::kinds::{Frame, FrameCommand};
use fc_core::typography::{TextResize, TextTypography};
use fc_core::{BoardId, Command, Item, ItemKind, V2};

/// How the direction is picked: one icon per way the children flow.
const DIRECTIONS: [(Direction, Icon, &str); 4] = [
    (Direction::Horizontal, Icon::ArrowRight, "Horizontal"),
    (Direction::Vertical, Icon::ArrowDown, "Vertical"),
    (Direction::Wrap, Icon::ArrowUDownLeft, "Wrap"),
    (Direction::Grid, Icon::GridFour, "Grid"),
];
const PLACES: [Place; 3] = [Place::Start, Place::Center, Place::End];
/// Side of one cell of the alignment box (kit: 24, so the box is 72).
const ALIGN_CELL: f32 = 24.0;
/// The bar that marks the chosen cell of the alignment box.
const ALIGN_BAR: egui::Vec2 = vec2(12.0, 3.0);
const DISTRIBUTIONS: [SelectOption<'static, Distribution>; 4] = [
    SelectOption { value: Distribution::Packed, label: "Packed" },
    SelectOption { value: Distribution::SpaceBetween, label: "Space between" },
    SelectOption { value: Distribution::SpaceAround, label: "Space around" },
    SelectOption { value: Distribution::SpaceEvenly, label: "Space evenly" },
];
// The kit says "Fit" where the model says hug.
const FRAME_SIZINGS: [SelectOption<'static, FrameSizing>; 2] = [
    SelectOption { value: FrameSizing::Fixed, label: "Fixed" },
    SelectOption { value: FrameSizing::Hug, label: "Fit" },
];
const SIZINGS: [SelectOption<'static, Sizing>; 3] = [
    SelectOption { value: Sizing::Fixed, label: "Fixed" },
    SelectOption { value: Sizing::Hug, label: "Fit" },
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
/// The least gap and the most a limit takes, as `layout_child` accepts them.
const MAX_LIMIT: f32 = 100_000.0;

fn set(board: BoardId, frame: &Item) -> LayoutSet {
    LayoutSet { board, item: frame.id, ..Default::default() }
}

fn push(commands: &mut Vec<Command>, cmd: LayoutCommand) {
    commands.push(Command::Layout(cmd));
}

// ---------------------------------------------------------------------------------------------------------------
// Layout section
// ---------------------------------------------------------------------------------------------------------------

/// What a button on the Layout title does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TitleAction {
    AddAutoLayout,
    IgnoreAutoLayout,
}

/// The Layout section: its title buttons, W and H, the sizing selects, the limits and a grid cell.
pub(super) fn layout_section(
    ui: &mut Ui,
    item: &Item,
    parent: Option<&Frame>,
    board: BoardId,
    commands: &mut Vec<Command>,
) {
    let child = parent.and_then(|parent| parent.children.get(&item.id).copied()).unwrap_or_default();
    let is_in_layout = parent.is_some_and(|parent| parent.layout.is_some());
    let mut kinds = Vec::new();
    let mut actions = Vec::new();
    if matches!(&item.kind, ItemKind::Frame(frame) if frame.layout.is_none()) {
        kinds.push(TitleAction::AddAutoLayout);
        actions.push(HeaderAction::new(Icon::Layout, "Add auto layout (Shift+A)"));
    }
    if is_in_layout {
        kinds.push(TitleAction::IgnoreAutoLayout);
        // ponytail: the kit's `icon/layout/absolute` isn't vendored; the expand arrows stand in for it.
        actions.push(HeaderAction::new(Icon::ArrowsOut, "Ignore auto layout").on(child.is_absolute));
    }
    section_with_actions(ui, "Layout", &actions, |ui, responses| {
        for (response, kind) in responses.iter().zip(&kinds) {
            if !response.clicked() {
                continue;
            }
            match kind {
                TitleAction::AddAutoLayout => push(commands, LayoutCommand::Set(set(board, item))),
                TitleAction::IgnoreAutoLayout => {
                    let update = LayoutChild { board, item: item.id, is_absolute: Some(!child.is_absolute), ..Default::default() };
                    push(commands, LayoutCommand::Child(update));
                }
            }
        }
        size_rows(ui, item, board, commands);
        if let ItemKind::Frame(Frame { layout: Some(layout), .. }) = &item.kind {
            frame_sizing_row(ui, item, layout, board, commands);
        }
        if let Some(parent) = parent.filter(|parent| parent.layout.is_some()) {
            child_sizing_row(ui, item, &child, board, commands);
            limit_rows(ui, item, &child, board, commands);
            if parent.layout.as_ref().is_some_and(|layout| layout.direction == Direction::Grid) {
                super::grid::cell_rows(ui, item, parent, board, commands);
            }
        }
        // A frame with auto layout has its clip checkbox in the Auto layout section.
        if let ItemKind::Frame(frame) = &item.kind
            && frame.layout.is_none()
        {
            clip_row(ui, item, frame.clips_content, board, commands);
        }
    });
}

/// W and H of the layer, and the ratio lock. On an auto-width text label, typing a width fixes it (auto height) and
/// typing a height fixes both, as a handle drag does (`design::text_box_for_resize`).
pub(super) fn size_rows(ui: &mut Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let mut size = item.transform.size;
    let lock_id = ui.make_persistent_id(("fc-design-lock-ratio", item.id));
    // ponytail: the ratio lock is panel state, not saved in the file; the model has no aspect lock.
    let is_locked = ui.data(|data| data.get_temp::<bool>(lock_id)).unwrap_or(false);
    let mut changed = V2::ZERO;
    let mut wants_toggle = false;
    rows::row(ui, |ui| {
        let width = rows::half_with_button(ui);
        let field = |label| Num::text(label).range(MIN_SIZE..=MAX_SIZE).tip("Enter a value or an expression, for example 10*2 or 50%");
        if rows::number(ui, ("fc-design-width", item.id), &mut size.x, &field("W"), width) {
            changed.x = 1.0;
        }
        if rows::number(ui, ("fc-design-height", item.id), &mut size.y, &field("H"), width) {
            changed.y = 1.0;
        }
        let (icon, tooltip) = if is_locked {
            (Icon::Lock, "Unlock the width to height ratio")
        } else {
            (Icon::LockSimpleOpen, "Lock the width to height ratio")
        };
        wants_toggle = rows::icon_button(ui, icon, tooltip, is_locked);
    });
    if wants_toggle {
        ui.data_mut(|data| data.insert_temp(lock_id, !is_locked));
    }
    if changed == V2::ZERO {
        return;
    }
    let before = item.transform.size;
    if is_locked && before.x > 0.0 && before.y > 0.0 {
        if changed.x != 0.0 {
            size.y = (size.x * before.y / before.x).clamp(MIN_SIZE, MAX_SIZE);
        } else {
            size.x = (size.y * before.x / before.y).clamp(MIN_SIZE, MAX_SIZE);
        }
        changed = V2 { x: 1.0, y: 1.0 };
    }
    let is_auto_width_text = matches!(item.kind, ItemKind::Text { .. }) && !design::text_resizes_its_box(item);
    if is_auto_width_text {
        let resize = if changed.y == 0.0 { TextResize::AutoHeight } else { TextResize::Fixed };
        let typography = TextTypography { board, item: item.id, resize: Some(resize), ..Default::default() };
        commands.push(Command::TextTypography(typography));
    }
    // Paths scale their points with the box, as when a handle is dragged.
    let scale_content = matches!(item.kind, ItemKind::Path { .. });
    let resize = ItemTransform { size: Some(size), scale_content, ..super::transform(board, item.id) };
    commands.push(Command::ItemTransform(resize));
}

/// Fixed or Fit under the frame's W and H, when it has auto layout.
fn frame_sizing_row(ui: &mut Ui, frame: &Item, layout: &AutoLayout, board: BoardId, commands: &mut Vec<Command>) {
    let (mut width, mut height) = (layout.width, layout.height);
    rows::row(ui, |ui| {
        let field_width = rows::half(ui);
        if widgets::select(ui, ("fc-frame-width", frame.id), &mut width, &FRAME_SIZINGS, field_width).changed() {
            push(commands, LayoutCommand::Set(LayoutSet { width: Some(width), ..set(board, frame) }));
        }
        if widgets::select(ui, ("fc-frame-height", frame.id), &mut height, &FRAME_SIZINGS, field_width).changed() {
            push(commands, LayoutCommand::Set(LayoutSet { height: Some(height), ..set(board, frame) }));
        }
    });
}

/// Fixed, Fit or Fill of a child of a frame with auto layout, across and along.
fn child_sizing_row(ui: &mut Ui, item: &Item, child: &ChildLayout, board: BoardId, commands: &mut Vec<Command>) {
    let update = || LayoutChild { board, item: item.id, ..Default::default() };
    rows::row(ui, |ui| {
        let field_width = rows::half(ui);
        let mut width = child.width;
        if widgets::select(ui, ("fc-child-width", item.id), &mut width, &SIZINGS, field_width).changed() {
            push(commands, LayoutCommand::Child(LayoutChild { width: Some(width), ..update() }));
            // A text label that fills a width wraps at it, so it stops hugging its text.
            let is_hugging_label =
                matches!(item.kind, ItemKind::Text { .. }) && !design::text_resizes_its_box(item);
            if width == Sizing::Fill && is_hugging_label {
                let resize = Some(TextResize::AutoHeight);
                let wrap = TextTypography { board, item: item.id, resize, ..Default::default() };
                commands.push(Command::TextTypography(wrap));
            }
        }
        let mut height = child.height;
        if widgets::select(ui, ("fc-child-height", item.id), &mut height, &SIZINGS, field_width).changed() {
            push(commands, LayoutCommand::Child(LayoutChild { height: Some(height), ..update() }));
        }
    });
}

/// "+ Min and max" until a limit is set (or the button was clicked), then the four limits; `0` is no limit.
fn limit_rows(ui: &mut Ui, item: &Item, child: &ChildLayout, board: BoardId, commands: &mut Vec<Command>) {
    let open_id = ui.make_persistent_id(("fc-design-limits-open", item.id));
    let has_limit = [child.min_width, child.max_width, child.min_height, child.max_height]
        .into_iter()
        .any(|limit| limit.is_some_and(|value| value > 0.0));
    let is_open = has_limit || ui.data(|data| data.get_temp::<bool>(open_id)).unwrap_or(false);
    if !is_open {
        if widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, "+ Min and max").clicked() {
            ui.data_mut(|data| data.insert_temp(open_id, true));
        }
        return;
    }
    let limits = [
        ("Min W", child.min_width, "Minimum width (0: none)"),
        ("Max W", child.max_width, "Maximum width (0: none)"),
        ("Min H", child.min_height, "Minimum height (0: none)"),
        ("Max H", child.max_height, "Maximum height (0: none)"),
    ];
    for (line, pair) in limits.chunks(2).enumerate() {
        rows::row(ui, |ui| {
            let width = rows::half(ui);
            for (column, (label, value, tip)) in pair.iter().enumerate() {
                let mut value = value.unwrap_or(0.0);
                let field = Num::text(label).range(0.0..=MAX_LIMIT).tip(tip);
                if !rows::number(ui, ("fc-design-limit", item.id, line, column), &mut value, &field, width) {
                    continue;
                }
                let mut update = LayoutChild { board, item: item.id, ..Default::default() };
                let target = match (line, column) {
                    (0, 0) => &mut update.min_width,
                    (0, _) => &mut update.max_width,
                    (_, 0) => &mut update.min_height,
                    _ => &mut update.max_height,
                };
                *target = Some(value);
                push(commands, LayoutCommand::Child(update));
            }
        });
    }
    if widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, "- Min and max").clicked() {
        ui.data_mut(|data| data.insert_temp(open_id, false));
        let update = LayoutChild {
            board,
            item: item.id,
            min_width: Some(0.0),
            max_width: Some(0.0),
            min_height: Some(0.0),
            max_height: Some(0.0),
            ..Default::default()
        };
        push(commands, LayoutCommand::Child(update));
    }
}

/// "Clip content": what is outside the frame is cut off.
pub(super) fn clip_row(ui: &mut Ui, item: &Item, clips_content: bool, board: BoardId, commands: &mut Vec<Command>) {
    let mut clips = clips_content;
    if widgets::checkbox(ui, &mut clips, "Clip content").changed() {
        let update = FrameUpdate { board, item: item.id, clips_content: Some(clips), is_cover: None };
        commands.push(Command::Frame(FrameCommand::Update(update)));
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Auto layout section
// ---------------------------------------------------------------------------------------------------------------

/// The Auto layout section title's action: "−" removes auto layout. A frame without it has the Layout title's
/// "Add auto layout" button instead, so this is only asked for frames that have it.
pub(super) fn header_action() -> (Icon, &'static str) {
    (Icon::Minus, "Remove auto layout")
}

/// The Auto layout section's rows; `is_header_clicked` is its title action this frame.
pub(super) fn auto_layout_rows(
    ui: &mut Ui,
    frame: &Item,
    board: BoardId,
    is_header_clicked: bool,
    commands: &mut Vec<Command>,
) {
    let ItemKind::Frame(data) = &frame.kind else { return };
    if is_header_clicked {
        push(commands, LayoutCommand::Remove(LayoutRemove { board, item: frame.id }));
    }
    let Some(layout) = &data.layout else { return };
    direction_row(ui, frame, layout, board, commands);
    alignment_row(ui, frame, layout, board, commands);
    padding_rows(ui, layout, board, frame, commands);
    if layout.direction == Direction::Grid {
        super::grid::grid_rows(ui, frame, layout, board, commands);
    }
    if layout.direction == Direction::Wrap {
        let mut line_gap = layout.line_gap;
        rows::row(ui, |ui| {
            let width = rows::half(ui);
            let field = Num::icon(Icon::ArrowsVertical).range(GAP_RANGE).tip("Gap between wrapped rows");
            if rows::number(ui, ("fc-layout-line-gap", frame.id), &mut line_gap, &field, width) {
                push(commands, LayoutCommand::Set(LayoutSet { line_gap: Some(line_gap), ..set(board, frame) }));
            }
        });
    }
    clip_row(ui, frame, data.clips_content, board, commands);
}

/// The direction, as a segmented control, and the text baseline toggle of a row.
fn direction_row(ui: &mut Ui, frame: &Item, layout: &AutoLayout, board: BoardId, commands: &mut Vec<Command>) {
    let segments: Vec<Segment<'_, Direction>> = DIRECTIONS
        .iter()
        .map(|(direction, icon, tooltip)| Segment::new(*direction, SegmentContent::Icon(*icon, tooltip)))
        .collect();
    let mut direction = layout.direction;
    rows::row(ui, |ui| {
        if widgets::segmented(ui, &mut direction, &segments).changed() {
            if direction == Direction::Grid && layout.columns.is_empty() {
                let columns = Some(fc_core::design_tree::spec::TracksValue::Count(super::grid::NEW_GRID_COLUMNS));
                let props = fc_core::design_tree::spec::NodeProps { columns, ..Default::default() };
                commands.push(super::grid::update(board, frame, props));
            } else {
                push(commands, LayoutCommand::Set(LayoutSet { direction: Some(direction), ..set(board, frame) }));
            }
        }
        // Lines a row's texts up on their first baseline instead of the alignment box (CSS `align-items: baseline`).
        // Rows only: a column or a grid has no baseline to share.
        if matches!(layout.direction, Direction::Vertical | Direction::Grid) {
            return;
        }
        // ponytail: Phosphor has no baseline glyph; "Aa" stands for it until the kit draws one.
        let tooltip = "Align text baselines";
        let is_on = layout.is_baseline_aligned;
        let space = (ui.available_width() - theme::ICON_BUTTON_SIZE).max(0.0);
        ui.add_space(space);
        if rows::icon_button(ui, Icon::TextAa, tooltip, is_on) {
            let update = LayoutSet { is_baseline_aligned: Some(!is_on), ..set(board, frame) };
            push(commands, LayoutCommand::Set(update));
        }
    });
}

/// The 3 × 3 alignment box on the left, the gap and the distribution on the right.
fn alignment_row(ui: &mut Ui, frame: &Item, layout: &AutoLayout, board: BoardId, commands: &mut Vec<Command>) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_GAP;
        let right_width = (ui.available_width() - 3.0 * ALIGN_CELL - ROW_GAP).max(0.0);
        alignment_box(ui, layout, board, frame, commands);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = ROW_GAP;
            let mut gap = layout.gap;
            let icon = if layout.direction == Direction::Vertical { Icon::ArrowsVertical } else { Icon::ArrowsHorizontal };
            let field = Num::icon(icon).range(GAP_RANGE).tip("Gap between children");
            if rows::number(ui, ("fc-layout-gap", frame.id), &mut gap, &field, right_width) {
                push(commands, LayoutCommand::Set(LayoutSet { gap: Some(gap), ..set(board, frame) }));
            }
            let mut distribution = layout.distribution;
            let id = ("fc-layout-distribution", frame.id);
            if widgets::select(ui, id, &mut distribution, &DISTRIBUTIONS, right_width).changed() {
                let update = LayoutSet { distribution: Some(distribution), ..set(board, frame) };
                push(commands, LayoutCommand::Set(update));
            }
        });
    });
}

/// The 3 × 3 alignment box: a dot per place, the chosen one as a bar in the accent.
fn alignment_box(ui: &mut Ui, layout: &AutoLayout, board: BoardId, frame: &Item, commands: &mut Vec<Command>) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(3.0 * ALIGN_CELL), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, theme::palette().bg_input);
    for (row, align_y) in PLACES.into_iter().enumerate() {
        for (column, align_x) in PLACES.into_iter().enumerate() {
            let min = rect.min + vec2(column as f32 * ALIGN_CELL, row as f32 * ALIGN_CELL);
            let cell = Rect::from_min_size(min, egui::Vec2::splat(ALIGN_CELL));
            let id = ui.make_persistent_id(("fc-align-cell", frame.id, row, column));
            let response = ui.interact(cell, id, Sense::click());
            let is_chosen = layout.align_x == align_x && layout.align_y == align_y;
            let color = if is_chosen { theme::accent() } else { theme::text_secondary() };
            let painter = ui.painter();
            if is_chosen {
                painter.rect_filled(Rect::from_center_size(cell.center(), ALIGN_BAR), 1.5, color);
            } else {
                painter.circle_filled(cell.center(), 1.5, color);
            }
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                let update = LayoutSet { align_x: Some(align_x), align_y: Some(align_y), ..set(board, frame) };
                push(commands, LayoutCommand::Set(update));
            }
        }
    }
}

/// Horizontal and vertical padding (left and right, top and bottom together), and each side when they differ or the
/// button next to them is on.
fn padding_rows(ui: &mut Ui, layout: &AutoLayout, board: BoardId, frame: &Item, commands: &mut Vec<Command>) {
    let padding = layout.padding;
    let is_even = padding.left == padding.right && padding.top == padding.bottom;
    let toggle_id = ui.make_persistent_id(("fc-independent-padding", frame.id));
    let was_open = ui.data(|data| data.get_temp::<bool>(toggle_id)).unwrap_or(false);
    let is_open = !is_even || was_open;
    let mut wants_toggle = false;
    let update = |padding: PaddingUpdate| {
        Command::Layout(LayoutCommand::Set(LayoutSet { padding: Some(padding), ..set(board, frame) }))
    };
    let tooltip = "Independent padding";
    if is_open {
        let sides = [("Left", padding.left), ("Right", padding.right), ("Top", padding.top), ("Bottom", padding.bottom)];
        for (line, pair) in sides.chunks(2).enumerate() {
            rows::row(ui, |ui| {
                let width = rows::half_with_button(ui);
                for (label, value) in pair {
                    let mut value = *value;
                    let field = Num::text(label).range(PADDING_RANGE);
                    if rows::number(ui, ("fc-layout-padding", frame.id, *label), &mut value, &field, width) {
                        commands.push(update(side_update(label, value)));
                    }
                }
                if line == 0 {
                    wants_toggle = rows::icon_button(ui, Icon::BoundingBox, tooltip, true);
                }
            });
        }
    } else {
        rows::row(ui, |ui| {
            let width = rows::half_with_button(ui);
            let mut horizontal = padding.left;
            let field = Num::text("Pad X").range(PADDING_RANGE).tip("Left and right padding");
            if rows::number(ui, ("fc-layout-pad-x", frame.id), &mut horizontal, &field, width) {
                commands.push(update(PaddingUpdate { left: Some(horizontal), right: Some(horizontal), ..Default::default() }));
            }
            let mut vertical = padding.top;
            let field = Num::text("Pad Y").range(PADDING_RANGE).tip("Top and bottom padding");
            if rows::number(ui, ("fc-layout-pad-y", frame.id), &mut vertical, &field, width) {
                commands.push(update(PaddingUpdate { top: Some(vertical), bottom: Some(vertical), ..Default::default() }));
            }
            wants_toggle = rows::icon_button(ui, Icon::BoundingBox, tooltip, false);
        });
    }
    if !wants_toggle {
        return;
    }
    ui.data_mut(|data| data.insert_temp(toggle_id, !is_open));
    if is_open && !is_even {
        // Linking the sides again keeps the largest of each pair, which is what the two fields mirror.
        let horizontal = padding.left.max(padding.right);
        let vertical = padding.top.max(padding.bottom);
        let all = PaddingUpdate {
            left: Some(horizontal),
            right: Some(horizontal),
            top: Some(vertical),
            bottom: Some(vertical),
        };
        commands.push(update(all));
    }
}

fn side_update(label: &str, value: f32) -> PaddingUpdate {
    match label {
        "Left" => PaddingUpdate { left: Some(value), ..Default::default() },
        "Right" => PaddingUpdate { right: Some(value), ..Default::default() },
        "Top" => PaddingUpdate { top: Some(value), ..Default::default() },
        _ => PaddingUpdate { bottom: Some(value), ..Default::default() },
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Constraints
// ---------------------------------------------------------------------------------------------------------------

/// Whether the layer follows its frame by constraints: it is in a frame without auto layout, or out of the flow.
pub(super) fn has_constraints(item: &Item, parent: Option<&Frame>) -> bool {
    let Some(parent) = parent else { return false };
    let child = parent.children.get(&item.id).copied().unwrap_or_default();
    parent.layout.is_none() || child.is_absolute
}

/// Left / right / both / centre / scale and top / bottom / … for a layer placed by hand.
pub(super) fn constraint_rows(ui: &mut Ui, item: &Item, parent: &Frame, board: BoardId, commands: &mut Vec<Command>) {
    let child = parent.children.get(&item.id).copied().unwrap_or_default();
    let update = || LayoutChild { board, item: item.id, ..Default::default() };
    rows::row(ui, |ui| {
        let width = rows::half(ui);
        let mut horizontal = child.constraints.horizontal;
        let id = ("fc-constraint-x", item.id);
        if widgets::select(ui, id, &mut horizontal, &HORIZONTAL_CONSTRAINTS, width).changed() {
            push(commands, LayoutCommand::Child(LayoutChild { horizontal: Some(horizontal), ..update() }));
        }
        let mut vertical = child.constraints.vertical;
        let id = ("fc-constraint-y", item.id);
        if widgets::select(ui, id, &mut vertical, &VERTICAL_CONSTRAINTS, width).changed() {
            push(commands, LayoutCommand::Child(LayoutChild { vertical: Some(vertical), ..update() }));
        }
    });
    hint(ui, "How it follows the frame when the frame is resized.");
}
