//! Grid auto layout and layout guides in the Design properties panel: a grid frame's columns, rows and row gap, a
//! grid child's column and row span, and a frame's Layout guide section (Figma's layout grids: columns, rows or a
//! square grid, each with its count, gutter, margin and eye).
//!
//! Every change is one `design_apply` update (`Command::Design`), the command the `design_apply` MCP tool runs.

use super::rows::{self, Num};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, SelectOption};
use eframe::egui::Ui;
use fc_core::auto_layout::AutoLayout;
use fc_core::auto_layout::grid::{GridCell, MAX_TRACKS};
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
/// Space between a guide's select and its eye and minus (the paint rows' 4).
const GUIDE_GAP: f32 = 4.0;

/// One `design_apply` update of `item`.
pub(super) fn update(board: BoardId, item: &Item, props: NodeProps) -> Command {
    let op = DesignOp::Update(fc_core::design_tree::apply::UpdateOp { node: NodeRef::Id(item.id), props });
    Command::Design(DesignCommand::Apply(DesignApply { board, ops: vec![op] }))
}

/// The most tracks a grid has, as the fields take them.
fn max_tracks() -> u32 {
    u32::try_from(MAX_TRACKS).unwrap_or(u32::MAX)
}

/// Columns, rows and the row gap of a grid frame.
pub(super) fn grid_rows(
    ui: &mut Ui,
    frame: &Item,
    layout: &AutoLayout,
    board: BoardId,
    commands: &mut Vec<Command>,
) {
    let max = max_tracks();
    rows::row(ui, |ui| {
        let width = rows::half(ui);
        let mut columns = u32::try_from(layout.columns.len().max(1)).unwrap_or(max);
        let field = Num::text("Cols").range(1.0..=max as f32).speed(0.1).tip("Columns, sharing the width");
        if rows::whole(ui, ("fc-grid-columns", frame.id), &mut columns, &field, width) {
            let count = u16::try_from(columns).unwrap_or(u16::MAX);
            let props = NodeProps { columns: Some(TracksValue::Count(count)), ..NodeProps::default() };
            commands.push(update(board, frame, props));
        }
        let mut grid_rows = u32::try_from(layout.rows.len()).unwrap_or(max);
        let field = Num::text("Rows").range(0.0..=max as f32).speed(0.1).tip("Rows (0: as many as the children need)");
        if rows::whole(ui, ("fc-grid-rows", frame.id), &mut grid_rows, &field, width) {
            let count = u16::try_from(grid_rows).unwrap_or(u16::MAX);
            let tracks = if count == 0 { TracksValue::Tracks(vec![]) } else { TracksValue::Count(count) };
            commands.push(update(board, frame, NodeProps { rows: Some(tracks), ..NodeProps::default() }));
        }
    });
    let mut row_gap = layout.line_gap;
    rows::row(ui, |ui| {
        let width = rows::half(ui);
        let field = Num::text("Row gap").range(fc_core::auto_layout::GAP_RANGE).tip("Gap between the rows");
        if rows::number(ui, ("fc-grid-row-gap", frame.id), &mut row_gap, &field, width) {
            let props = NodeProps { row_gap: Some(NumberValue::Number(row_gap)), ..NodeProps::default() };
            commands.push(update(board, frame, props));
        }
    });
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

/// A grid child's column and row start, then its spans. A start field shows "Auto" for the next free cell and the
/// 1-based number the grid's own headers would use otherwise (the model and `design_apply` count from 0). Typing 0
/// sends it back to the next free cell, and clears the row too.
pub(super) fn cell_rows(ui: &mut Ui, item: &Item, parent: &Frame, board: BoardId, commands: &mut Vec<Command>) {
    let cell: GridCell = parent.children.get(&item.id).and_then(|child| child.grid).unwrap_or_default();
    let max = max_tracks();
    let columns = parent.layout.as_ref().map_or(1, |layout| layout.columns.len().max(1));
    let max_column = u32::try_from(columns).unwrap_or(max);
    rows::row(ui, |ui| {
        let width = rows::half(ui);
        for (label, start, limit, is_column) in [("Col", cell.column, max_column, true), ("Row", cell.row, max, false)] {
            let mut shown = start.map_or(0, |start| u32::from(start).saturating_add(1)).min(limit);
            let hint = "Where it starts: Auto takes the next free cell (and frees the row too), a number pins it";
            let field = Num::text(label).range(0.0..=limit as f32).speed(0.1).zero_text("Auto").tip(hint);
            if !rows::whole(ui, ("fc-grid-start", item.id, label), &mut shown, &field, width) {
                continue;
            }
            let shown = u16::try_from(shown).unwrap_or(u16::MAX);
            commands.push(update(board, item, cell_start_props(shown, is_column)));
        }
    });
    rows::row(ui, |ui| {
        let width = rows::half(ui);
        let mut column_span = u32::from(cell.column_span.max(1));
        let field = Num::text("Col span").range(1.0..=max as f32).speed(0.1);
        if rows::whole(ui, ("fc-grid-column-span", item.id), &mut column_span, &field, width) {
            let span = u16::try_from(column_span).unwrap_or(u16::MAX);
            commands.push(update(board, item, NodeProps { column_span: Some(span), ..NodeProps::default() }));
        }
        let mut row_span = u32::from(cell.row_span.max(1));
        let field = Num::text("Row span").range(1.0..=max as f32).speed(0.1);
        if rows::whole(ui, ("fc-grid-row-span", item.id), &mut row_span, &field, width) {
            let span = u16::try_from(row_span).unwrap_or(u16::MAX);
            commands.push(update(board, item, NodeProps { row_span: Some(span), ..NodeProps::default() }));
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
    ui: &mut Ui,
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
            ui.spacing_mut().item_spacing.x = GUIDE_GAP;
            ui.set_min_height(theme::FIELD_HEIGHT);
            let width = (ui.available_width() - 2.0 * (theme::ICON_BUTTON_SIZE + GUIDE_GAP)).max(0.0);
            let id = ("fc-guide-kind", frame.id, index);
            is_changed |= widgets::select(ui, id, &mut guide.kind, &GUIDE_KINDS, width).changed();
            let (icon, tooltip) = eye(guide.is_visible);
            if rows::icon_button(ui, icon, tooltip, false) {
                guide.is_visible = !guide.is_visible;
                is_changed = true;
            }
            if rows::icon_button(ui, Icon::Minus, "Remove guide", false) {
                removed = Some(index);
            }
        });
        rows::row(ui, |ui| {
            let width = rows::half(ui);
            if guide.kind == GuideKind::Grid {
                let mut size = guide.size.unwrap_or(fc_core::layout_guides::DEFAULT_GRID_SIZE);
                let field = Num::text("Size").range(1.0..=1_000.0);
                if rows::number(ui, ("fc-guide-size", frame.id, index), &mut size, &field, width) {
                    guide.size = Some(size);
                    is_changed = true;
                }
                return;
            }
            let mut count = u32::from(guide.count);
            let field = Num::text("Count").range(1.0..=f32::from(MAX_GUIDE_COUNT)).speed(0.1);
            if rows::whole(ui, ("fc-guide-count", frame.id, index), &mut count, &field, width) {
                guide.count = u16::try_from(count).unwrap_or(MAX_GUIDE_COUNT);
                is_changed = true;
            }
            let field = Num::text("Gutter").range(0.0..=1_000.0);
            is_changed |= rows::number(ui, ("fc-guide-gutter", frame.id, index), &mut guide.gutter, &field, width);
        });
        if guide.kind != GuideKind::Grid {
            rows::row(ui, |ui| {
                let width = rows::half(ui);
                let field = Num::text("Margin").range(0.0..=1_000.0);
                is_changed |= rows::number(ui, ("fc-guide-margin", frame.id, index), &mut guide.margin, &field, width);
            });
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
    fn typing_a_start_pins_that_zero_based_cell_and_auto_frees_it() {
        assert_eq!(cell_start_props(3, true).grid_column, Some(2));
        assert_eq!(cell_start_props(1, false).grid_row, Some(0));
        let auto = cell_start_props(0, false);
        assert_eq!((auto.is_grid_cell_auto, auto.grid_column, auto.grid_row), (Some(true), None, None));
    }
}
