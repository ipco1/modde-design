//! Grid auto layout and layout guides in the Design properties panel: a grid frame's columns, rows and row gap, a
//! grid child's column and row span, and a frame's Layout guide section (Figma's layout grids: columns, rows or a
//! square grid, each with its count, gutter, margin and eye).
//!
//! Every change is one `design_apply` update (`Command::Design`), the command the `design_apply` MCP tool runs.

use super::{HALF_FIELD_WIDTH, labelled};
use crate::icons::Icon;
use crate::widgets::{self, IconButtonSize, SelectOption};
use eframe::egui;
use fc_core::auto_layout::grid::{GridCell, MAX_TRACKS};
use fc_core::auto_layout::AutoLayout;
use fc_core::design_tree::spec::{NodeProps, NumberValue, TracksValue};
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeRef};
use fc_core::kinds::Frame;
use fc_core::layout_guides::{GuideKind, LayoutGuide, MAX_GUIDE_COUNT, MAX_GUIDES};
use fc_core::{BoardId, Command, Item};

/// Columns a frame gets when it becomes a grid in the panel.
pub(super) const NEW_GRID_COLUMNS: u16 = 2;
const GUIDE_KINDS: [SelectOption<'static, GuideKind>; 3] = [
    SelectOption { value: GuideKind::Columns, label: "Columns" },
    SelectOption { value: GuideKind::Rows, label: "Rows" },
    SelectOption { value: GuideKind::Grid, label: "Grid" },
];

/// One `design_apply` update of `item`.
pub(super) fn update(board: BoardId, item: &Item, props: NodeProps) -> Command {
    let op = DesignOp::Update(fc_core::design_tree::apply::UpdateOp { node: NodeRef::Id(item.id), props });
    Command::Design(DesignCommand::Apply(DesignApply { board, ops: vec![op] }))
}

/// Columns, rows and the row gap of a grid frame.
pub(super) fn grid_rows(
    ui: &mut egui::Ui,
    frame: &Item,
    layout: &AutoLayout,
    board: BoardId,
    commands: &mut Vec<Command>,
) {
    let max_tracks = u16::try_from(MAX_TRACKS).unwrap_or(u16::MAX);
    ui.horizontal(|ui| {
        let mut columns = u16::try_from(layout.columns.len().max(1)).unwrap_or(max_tracks);
        let field = egui::DragValue::new(&mut columns).speed(0.1).range(1..=max_tracks);
        if labelled(ui, "Cols", field).on_hover_text("Columns, sharing the width").changed() {
            let props = NodeProps { columns: Some(TracksValue::Count(columns)), ..NodeProps::default() };
            commands.push(update(board, frame, props));
        }
        let mut rows = u16::try_from(layout.rows.len()).unwrap_or(max_tracks);
        let field = egui::DragValue::new(&mut rows).speed(0.1).range(0..=max_tracks);
        if labelled(ui, "Rows", field).on_hover_text("Rows (0: as many as the children need)").changed() {
            let rows = if rows == 0 { TracksValue::Tracks(vec![]) } else { TracksValue::Count(rows) };
            commands.push(update(board, frame, NodeProps { rows: Some(rows), ..NodeProps::default() }));
        }
    });
    let mut row_gap = layout.line_gap;
    let range = fc_core::auto_layout::GAP_RANGE;
    let field = egui::DragValue::new(&mut row_gap).speed(1.0).range(range).fixed_decimals(0);
    if labelled(ui, "Row gap", field).changed() {
        let props = NodeProps { row_gap: Some(NumberValue::Number(row_gap)), ..NodeProps::default() };
        commands.push(update(board, frame, props));
    }
}

/// Column and row span of a child of a grid frame.
pub(super) fn cell_rows(ui: &mut egui::Ui, item: &Item, parent: &Frame, board: BoardId, commands: &mut Vec<Command>) {
    let cell: GridCell = parent.children.get(&item.id).and_then(|child| child.grid).unwrap_or_default();
    let max_tracks = u16::try_from(MAX_TRACKS).unwrap_or(u16::MAX);
    ui.horizontal(|ui| {
        let mut column_span = cell.column_span.max(1);
        let field = egui::DragValue::new(&mut column_span).speed(0.1).range(1..=max_tracks);
        if labelled(ui, "Col span", field).changed() {
            commands.push(update(board, item, NodeProps { column_span: Some(column_span), ..NodeProps::default() }));
        }
        let mut row_span = cell.row_span.max(1);
        let field = egui::DragValue::new(&mut row_span).speed(0.1).range(1..=max_tracks);
        if labelled(ui, "Row span", field).changed() {
            commands.push(update(board, item, NodeProps { row_span: Some(row_span), ..NodeProps::default() }));
        }
    });
}

/// The eye button of a guide: shown guides offer to hide.
fn eye(is_visible: bool) -> (Icon, &'static str) {
    if is_visible { (Icon::Eye, "Hide guide") } else { (Icon::EyeSlash, "Show guide") }
}

/// The Layout guide section's title action: add a 12-column guide.
pub(super) fn guides_action() -> (Icon, &'static str) {
    (Icon::Plus, "Add layout guide")
}

/// The frame's layout guides, one block each: kind, eye, remove; count and gutter; margin. `is_add_clicked` is
/// the section title's "+".
pub(super) fn guide_rows(
    ui: &mut egui::Ui,
    frame: &Item,
    data: &Frame,
    board: BoardId,
    is_add_clicked: bool,
    commands: &mut Vec<Command>,
) {
    let mut guides = data.guides.clone();
    let mut is_changed = false;
    if is_add_clicked && guides.len() < MAX_GUIDES {
        guides.push(LayoutGuide::default());
        is_changed = true;
    }
    let mut removed = None;
    for (index, guide) in guides.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let id = ("fc-guide-kind", frame.id, index);
            is_changed |= widgets::select(ui, id, &mut guide.kind, &GUIDE_KINDS, HALF_FIELD_WIDTH + 40.0).changed();
            let (icon, tooltip) = eye(guide.is_visible);
            if widgets::icon_button(ui, icon, IconButtonSize::Small, false, tooltip).clicked() {
                guide.is_visible = !guide.is_visible;
                is_changed = true;
            }
            if widgets::icon_button(ui, Icon::Minus, IconButtonSize::Small, false, "Remove guide").clicked() {
                removed = Some(index);
            }
        });
        ui.horizontal(|ui| {
            if guide.kind == GuideKind::Grid {
                let mut size = guide.size.unwrap_or(fc_core::layout_guides::DEFAULT_GRID_SIZE);
                let field = egui::DragValue::new(&mut size).speed(1.0).range(1.0..=1_000.0).fixed_decimals(0);
                if labelled(ui, "Size", field).changed() {
                    guide.size = Some(size);
                    is_changed = true;
                }
                return;
            }
            let field = egui::DragValue::new(&mut guide.count).speed(0.1).range(1..=MAX_GUIDE_COUNT);
            is_changed |= labelled(ui, "Count", field).changed();
            let field = egui::DragValue::new(&mut guide.gutter).speed(1.0).range(0.0..=1_000.0).fixed_decimals(0);
            is_changed |= labelled(ui, "Gutter", field).changed();
        });
        if guide.kind != GuideKind::Grid {
            let field = egui::DragValue::new(&mut guide.margin).speed(1.0).range(0.0..=1_000.0).fixed_decimals(0);
            is_changed |= labelled(ui, "Margin", field).changed();
        }
    }
    if let Some(index) = removed {
        guides.remove(index);
        is_changed = true;
    }
    if is_changed {
        commands.push(update(board, frame, NodeProps { guides: Some(guides), ..NodeProps::default() }));
    }
}
