//! Layout in the Design properties panel (kit G-03, G-04):
//!
//! - the **Layout** section of every layer: W and H with the ratio lock, the sizing selects (Fixed, Fit, Fill) of a
//!   frame with auto layout and of a child of one, "+ Min and max", a grid child's cell, and for a frame the "Add
//!   auto layout" button on its title (a child's "Ignore auto layout" toggle sits there too);
//! - the **Auto layout** section of a frame that has it: direction, the 3 × 3 alignment box with the gap and the
//!   distribution, padding, a grid's tracks, a wrapped layout's row gap, and "Clip content";
//! - the **Constraints** of a layer the frame doesn't lay out: how it follows its frame, and the layout guide band it
//!   is measured against (kit `Track constraints`).
//!
//! Every change is a `layout_*` command (`fc_core::auto_layout`), `item_transform` for the size, or `frame_update`
//! for clipping; the layout itself is applied by the command.

use super::panel::{ROW_GAP, hint, section_with_actions};
use super::glyphs;
use super::rows::{self, Num};
use super::{MAX_SIZE, MIN_SIZE};
use crate::design;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::panel::HeaderAction;
use crate::widgets::{
    self, ButtonKind, ButtonSize, Segment, SegmentContent, SegmentedKind, SelectOption, TooltipExt,
};
use eframe::egui::{self, Rect, Sense, Ui, vec2};
use fc_core::auto_layout::{
    AutoLayout, ChildLayout, Constraint, ConstraintReference, Direction, Distribution, FrameSizing, GAP_RANGE,
    LayoutChild, LayoutCommand, LayoutRemove, LayoutSet, PADDING_RANGE, PaddingUpdate, Place, Sizing,
};
use fc_core::command::ItemTransform;
use fc_core::layout_guides::{GuideAlignment, GuideKind, LayoutGuide};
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
/// The three bars that mark the chosen cell of the alignment box (kit `Props/Layout/auto`: 14, 10 and 12 wide, 2 high
/// and 2 apart, as lines of text).
const ALIGN_BARS: [f32; 3] = [14.0, 10.0, 12.0];
const ALIGN_BAR_HEIGHT: f32 = 2.0;
const ALIGN_BAR_GAP: f32 = 2.0;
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
        actions.push(HeaderAction::new(Icon::AutoLayout, "Add auto layout (Shift+A)"));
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
        let has_own_layout = matches!(&item.kind, ItemKind::Frame(Frame { layout: Some(_), .. }));
        let is_laid_out = parent.is_some_and(|parent| parent.layout.is_some());
        if let ItemKind::Frame(Frame { layout: Some(layout), .. }) = &item.kind {
            frame_sizing_row(ui, item, layout, board, commands);
        }
        if !has_own_layout && !is_laid_out {
            resting_sizing_row(ui, item);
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
        // The kit's button is a closed lock either way; the accent fill says the ratio is locked.
        let tooltip = if is_locked { "Unlock the width to height ratio" } else { "Lock the width to height ratio" };
        wants_toggle = rows::icon_button(ui, Icon::LockSimple, tooltip, is_locked);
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

/// The sizing selects of a layer that nothing lays out (kit `Props/Layout`: Fixed and Fit are always there). They show
/// what the layer does now and can't be changed: only a frame with auto layout hugs, and only a child of one fills.
/// A text label that sizes itself to its text reads Fit (its Text section changes that).
fn resting_sizing_row(ui: &mut Ui, item: &Item) {
    let (is_width_fit, is_height_fit) = match item.kind {
        ItemKind::Text { .. } => match item.typeface.as_ref().map(|typeface| typeface.typography.resize) {
            Some(TextResize::AutoWidth) | None => (true, true),
            Some(TextResize::AutoHeight) => (false, true),
            Some(TextResize::Fixed) => (false, false),
        },
        _ => (false, false),
    };
    rows::row(ui, |ui| {
        let width = rows::half(ui);
        ui.add_enabled_ui(false, |ui| {
            let sizing = |is_fit| if is_fit { FrameSizing::Hug } else { FrameSizing::Fixed };
            let (mut horizontal, mut vertical) = (sizing(is_width_fit), sizing(is_height_fit));
            widgets::select(ui, ("fc-resting-width", item.id), &mut horizontal, &FRAME_SIZINGS, width);
            widgets::select(ui, ("fc-resting-height", item.id), &mut vertical, &FRAME_SIZINGS, width);
        })
        .response
        .tooltip("Turn on auto layout to size to the content, or put the layer in a frame that has it.");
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
        if widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, Some(Icon::Plus), "Min and max").clicked() {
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
    if widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, Some(Icon::Minus), "Min and max").clicked() {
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
        if widgets::segmented_as(ui, SegmentedKind::Props, &mut direction, &segments).changed() {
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
                paint_alignment_bars(painter, cell, color);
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

/// The chosen cell's mark: three bars of different lengths, left-aligned, centred as a block in the cell.
fn paint_alignment_bars(painter: &egui::Painter, cell: Rect, color: egui::Color32) {
    let block_height = ALIGN_BARS.len() as f32 * ALIGN_BAR_HEIGHT + (ALIGN_BARS.len() - 1) as f32 * ALIGN_BAR_GAP;
    let left = cell.center().x - ALIGN_BARS[0] / 2.0;
    let mut top = cell.center().y - block_height / 2.0;
    for width in ALIGN_BARS {
        let bar = Rect::from_min_size(egui::pos2(left, top), vec2(width, ALIGN_BAR_HEIGHT));
        painter.rect_filled(bar, 1.0, color);
        top += ALIGN_BAR_HEIGHT + ALIGN_BAR_GAP;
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
                    wants_toggle = rows::icon_button(ui, Icon::PaddingIndividual, tooltip, true);
                }
            });
        }
    } else {
        rows::row(ui, |ui| {
            let width = rows::half_with_button(ui);
            let mut horizontal = padding.left;
            let field = Num::glyph(glyphs::pad_horizontal).range(PADDING_RANGE).tip("Left and right padding");
            if rows::number(ui, ("fc-layout-pad-x", frame.id), &mut horizontal, &field, width) {
                commands.push(update(PaddingUpdate { left: Some(horizontal), right: Some(horizontal), ..Default::default() }));
            }
            let mut vertical = padding.top;
            let field = Num::glyph(glyphs::pad_vertical).range(PADDING_RANGE).tip("Top and bottom padding");
            if rows::number(ui, ("fc-layout-pad-y", frame.id), &mut vertical, &field, width) {
                commands.push(update(PaddingUpdate { top: Some(vertical), bottom: Some(vertical), ..Default::default() }));
            }
            wants_toggle = rows::icon_button(ui, Icon::PaddingIndividual, tooltip, false);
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

/// How a layer placed by hand follows its frame (left / right / both / centre / scale, top / bottom / …), and for a
/// frame with layout guides, the band it is measured against on each axis (kit `Track constraints`).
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
    let horizontal = Reference::new(Axis::Horizontal, &parent.guides, child.constraints.horizontal_reference);
    let vertical = Reference::new(Axis::Vertical, &parent.guides, child.constraints.vertical_reference);
    for reference in [&horizontal, &vertical].into_iter().filter(|reference| !reference.guides.is_empty()) {
        if let Some(picked) = reference_rows(ui, item, reference) {
            let update = match reference.axis {
                Axis::Horizontal => LayoutChild { horizontal_reference: Some(picked), ..update() },
                Axis::Vertical => LayoutChild { vertical_reference: Some(picked), ..update() },
            };
            push(commands, LayoutCommand::Child(update));
        }
    }
    let has_guides = !horizontal.guides.is_empty() || !vertical.guides.is_empty();
    let is_bound = horizontal.is_bound() || vertical.is_bound();
    if is_bound {
        hint(ui, "Choose Frame to remove a binding.");
    } else if has_guides {
        hint(ui, "Pick a guide to follow one of its columns or rows instead of the frame.");
    } else {
        hint(ui, "How it follows the frame when the frame is resized.");
    }
}

/// The two ways a constraint runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    /// The guide an axis takes bands from.
    fn guide_kind(self) -> GuideKind {
        match self {
            Axis::Horizontal => GuideKind::Columns,
            Axis::Vertical => GuideKind::Rows,
        }
    }

    /// The word a band of this axis's guides goes by.
    fn band_word(self) -> &'static str {
        match self {
            Axis::Horizontal => "Column",
            Axis::Vertical => "Row",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Axis::Horizontal => "Horizontal",
            Axis::Vertical => "Vertical",
        }
    }
}

/// What the reference rows of one axis offer and show now.
#[derive(Debug, PartialEq)]
pub(super) struct Reference {
    axis: Axis,
    /// The guides a constraint on this axis can follow: their position in the frame's `guides` and their name
    /// ("Columns 1", "Rows 2": the number counts guides of that kind). Guides that don't stretch with the frame, and
    /// guides of the other kind, aren't offered.
    pub guides: Vec<(u16, String)>,
    /// The bound guide and band, if one that is still offered; a binding the guides no longer back reads as the frame.
    pub bound: Option<(u16, u16)>,
    /// How many bands each offered guide has, by the same position.
    bands: Vec<(u16, u16)>,
}

impl Reference {
    pub(super) fn new(axis: Axis, guides: &[LayoutGuide], current: ConstraintReference) -> Self {
        let kind = axis.guide_kind();
        let mut offered = Vec::new();
        let mut bands = Vec::new();
        let same_kind = guides.iter().enumerate().filter(|(_, guide)| guide.kind == kind);
        for (ordinal, (position, guide)) in same_kind.enumerate() {
            if guide.alignment != GuideAlignment::Stretch {
                continue;
            }
            let position = as_u16(position);
            let plural = if kind == GuideKind::Columns { "Columns" } else { "Rows" };
            offered.push((position, format!("{plural} {}", ordinal + 1)));
            bands.push((position, guide.count));
        }
        let bound = match current {
            ConstraintReference::Track { guide, track } => {
                bands.iter().find(|(position, count)| *position == guide && track < *count).map(|_| (guide, track))
            }
            ConstraintReference::Frame => None,
        };
        Reference { axis, guides: offered, bound, bands }
    }

    pub(super) fn is_bound(&self) -> bool {
        self.bound.is_some()
    }

    /// The names of the bands of guide `position`: "Column 1" to "Column 12".
    pub(super) fn band_names(&self, position: u16) -> Vec<String> {
        let count = self.bands.iter().find(|(guide, _)| *guide == position).map_or(0, |(_, count)| *count);
        (1..=count).map(|number| format!("{} {number}", self.axis.band_word())).collect()
    }
}

/// The reference rows of one axis: a label, then the guide to follow ("Frame" for none) and its band. Returns the
/// reference the user picked.
fn reference_rows(ui: &mut Ui, item: &Item, reference: &Reference) -> Option<ConstraintReference> {
    hint(ui, &format!("{} reference", reference.axis.name()));
    // Option 0 is the frame; the guides follow, valued by their position in the frame's list plus one.
    let mut options = vec![SelectOption { value: 0_usize, label: "Frame" }];
    options.extend(reference.guides.iter().map(|(position, name)| SelectOption {
        value: usize::from(*position) + 1,
        label: name.as_str(),
    }));
    let mut guide = reference.bound.map_or(0, |(position, _)| usize::from(position) + 1);
    let mut track = reference.bound.map_or(0, |(_, track)| usize::from(track));
    let mut picked = None;
    rows::row(ui, |ui| {
        let width = rows::half(ui);
        let id = ("fc-constraint-guide", item.id, reference.axis.name());
        if widgets::select(ui, id, &mut guide, &options, width).changed() {
            picked = Some(match guide.checked_sub(1) {
                Some(position) => ConstraintReference::Track { guide: as_u16(position), track: 0 },
                None => ConstraintReference::Frame,
            });
        }
        // With the frame as the reference there is no band to pick; the field stays as a disabled placeholder.
        let bands = guide.checked_sub(1).map(|position| reference.band_names(as_u16(position))).unwrap_or_default();
        let mut band_options: Vec<SelectOption<'_, usize>> =
            bands.iter().enumerate().map(|(index, name)| SelectOption { value: index, label: name }).collect();
        if band_options.is_empty() {
            band_options.push(SelectOption { value: 0, label: "—" });
        }
        let id = ("fc-constraint-band", item.id, reference.axis.name());
        let is_changed = ui
            .add_enabled_ui(!bands.is_empty(), |ui| widgets::select(ui, id, &mut track, &band_options, width).changed())
            .inner;
        if is_changed && let Some(position) = guide.checked_sub(1) {
            picked = Some(ConstraintReference::Track { guide: as_u16(position), track: as_u16(track) });
        }
    });
    picked
}

/// A guide or band position as the model stores it. Frames have at most 16 guides of at most 1 000 bands, so the
/// clamp never changes a real one.
fn as_u16(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}
