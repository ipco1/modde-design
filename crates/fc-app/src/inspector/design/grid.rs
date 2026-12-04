//! Grid auto layout and layout guides in the Design properties panel: a grid frame's columns, rows and row gap, a
//! grid child's column and row span, and a frame's Layout guide section (Figma's layout grids: columns, rows or a
//! square grid, each with its count, gutter, margin and eye).
//!
//! Every change is one `design_apply` update (`Command::Design`), the command the `design_apply` MCP tool runs.

use super::{HALF_FIELD_WIDTH, labelled};
use crate::icons::Icon;
use crate::widgets::{self, IconButtonSize, SelectOption, TooltipExt};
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
        if labelled(ui, "Cols", field).tooltip("Columns, sharing the width").changed() {
            let props = NodeProps { columns: Some(TracksValue::Count(columns)), ..NodeProps::default() };
            commands.push(update(board, frame, props));
        }
        let mut rows = u16::try_from(layout.rows.len()).unwrap_or(max_tracks);
        let field = egui::DragValue::new(&mut rows).speed(0.1).range(0..=max_tracks);
        if labelled(ui, "Rows", field).tooltip("Rows (0: as many as the children need)").changed() {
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

/// What a cell field shows for a column or row start: "Auto" for the next free cell, else the 1-based number the
/// grid's own headers would use (the model and `design_apply` count from 0).
fn start_text(start: f64) -> String {
    if start < 1.0 { "Auto".to_owned() } else { format!("{start:.0}") }
}

/// The update for a start field typed as `shown` (0 is Auto, otherwise the 1-based column or row).
fn cell_start_props(shown: u16, is_column: bool) -> NodeProps {
    let mut props = NodeProps::default();
    match (shown, is_column) {
        (0, _) => props.is_grid_cell_auto = Some(true),
        (shown, true) => props.grid_column = Some(shown - 1),
        (shown, false) => props.grid_row = Some(shown - 1),
    }
    props
}

/// A grid child's column and row start, then its spans. Typing 0 (shown "Auto") sends it back to the next free
/// cell, and clears the row too.
pub(super) fn cell_rows(ui: &mut egui::Ui, item: &Item, parent: &Frame, board: BoardId, commands: &mut Vec<Command>) {
    let cell: GridCell = parent.children.get(&item.id).and_then(|child| child.grid).unwrap_or_default();
    let max_tracks = u16::try_from(MAX_TRACKS).unwrap_or(u16::MAX);
    ui.horizontal(|ui| {
        let columns = parent.layout.as_ref().map_or(1, |layout| layout.columns.len().max(1));
        let max_column = u16::try_from(columns).unwrap_or(max_tracks);
        for (label, start, max, is_column) in [("Col", cell.column, max_column, true), ("Row", cell.row, max_tracks, false)] {
            let mut shown = start.map_or(0, |start| start.saturating_add(1)).min(max);
            let field = egui::DragValue::new(&mut shown)
                .speed(0.1)
                .range(0..=max)
                .custom_formatter(|value, _| start_text(value));
            let hint = "Where it starts: Auto takes the next free cell (and frees the row too), a number pins it";
            if !labelled(ui, label, field).on_hover_text(hint).changed() {
                continue;
            }
            commands.push(update(board, item, cell_start_props(shown, is_column)));
        }
    });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_field_shows_auto_for_zero_and_the_one_based_number_otherwise() {
        assert_eq!(start_text(0.0), "Auto");
        assert_eq!(start_text(1.0), "1");
        assert_eq!(start_text(12.0), "12");
    }

    #[test]
    fn typing_a_start_pins_that_zero_based_cell_and_auto_frees_it() {
        assert_eq!(cell_start_props(3, true).grid_column, Some(2));
        assert_eq!(cell_start_props(1, false).grid_row, Some(0));
        let auto = cell_start_props(0, false);
        assert_eq!((auto.is_grid_cell_auto, auto.grid_column, auto.grid_row), (Some(true), None, None));
    }
}
