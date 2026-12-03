//! Native smart-selection drag handles. Ordinary body drags still move the selection.

use crate::{app::FrankApp, design, present, theme, tool::Tool};
use eframe::egui::{self, CursorIcon, Painter, PointerButton, Pos2, Rect, Stroke, pos2, vec2};
use fc_core::arrange::tidy::{SmartFlow, SmartReorder, SmartSelection, smart_selection};
use fc_core::arrange::{ArrangeCommand, ItemsTidy};
use fc_core::{Aabb, BoardId, Command, Id, V2, v2};
use std::collections::HashMap;
use std::sync::Arc;

const HANDLE_RADIUS: f32 = 6.0;
const HANDLE_INSET: f32 = 14.0;
const CACHE: &str = "canvas-smart-selection";
const DRAG: &str = "canvas-smart-drag";

struct Cached {
    board: BoardId,
    revision: u64,
    selection: Vec<Id>,
    geometry: Option<Geometry>,
}

struct Geometry {
    smart: SmartSelection,
    boxes: Vec<Aabb>,
    bounds: Aabb,
}

#[derive(Clone, Copy)]
struct DropTarget {
    reorder: SmartReorder,
    line: [V2; 2],
}

impl Geometry {
    fn new(app: &FrankApp) -> Option<Self> {
        let smart = smart_selection(&app.doc, &app.sel.items).ok()??;
        let items: HashMap<_, _> = app.doc.items.iter().map(|item| (item.id, item)).collect();
        let boxes: Vec<_> = smart.order.iter()
            .map(|id| app.doc.transform_at(items[id], 0.0).aabb()).collect();
        let bounds = boxes.iter().copied().reduce(|a, b| Aabb { min: a.min.min(b.min), max: a.max.max(b.max) })?;
        Some(Self { smart, boxes, bounds })
    }

    fn target(&self, item: Id, pointer: V2) -> Option<DropTarget> {
        if !self.bounds.contains(pointer) {
            return None;
        }
        let (start, end, vertical) = match self.smart.flow {
            SmartFlow::Row => (0, self.boxes.len(), false),
            SmartFlow::Column => (0, self.boxes.len(), true),
            SmartFlow::Grid { columns } => {
                let row = self.boxes.chunks(columns).enumerate().min_by(|(_, a), (_, b)| {
                    row_distance(a, pointer.y).total_cmp(&row_distance(b, pointer.y))
                })?.0;
                let start = row * columns;
                (start, (start + columns).min(self.boxes.len()), false)
            }
        };
        let along = |point: V2| if vertical { point.y } else { point.x };
        let slice = &self.boxes[start..end];
        let offset = slice.partition_point(|bounds| along(pointer) >= along((bounds.min + bounds.max) * 0.5));
        let reorder = self.smart.reorder_at_slot(item, start + offset)?;
        let adjacent = slice.get(offset).unwrap_or(&slice[slice.len() - 1]);
        let marker = match (offset.checked_sub(1).and_then(|i| slice.get(i)), slice.get(offset)) {
            (Some(before), Some(after)) => (along(before.max) + along(after.min)) * 0.5,
            (None, _) => along(adjacent.min),
            (_, None) => along(adjacent.max),
        };
        let line = if vertical {
            [v2(adjacent.min.x, marker), v2(adjacent.max.x, marker)]
        } else {
            [v2(marker, adjacent.min.y), v2(marker, adjacent.max.y)]
        };
        Some(DropTarget { reorder, line })
    }
}

fn row_distance(row: &[Aabb], y: f32) -> f32 {
    let bottom = row.iter().map(|bounds| bounds.max.y).fold(f32::NEG_INFINITY, f32::max);
    (row[0].min.y - y).max(y - bottom).max(0.0)
}

fn cached(app: &FrankApp, ctx: &egui::Context) -> Arc<Cached> {
    let key = egui::Id::unique(CACHE);
    if let Some(value) = ctx.data(|data| data.get_temp::<Arc<Cached>>(key))
        && value.board == app.current && value.revision == app.doc_revision && value.selection == app.sel.items
    {
        return value;
    }
    let value = Arc::new(Cached {
        board: app.current,
        revision: app.doc_revision,
        selection: app.sel.items.clone(),
        geometry: Geometry::new(app),
    });
    ctx.data_mut(|data| data.insert_temp(key, value.clone()));
    value
}

fn enabled(app: &FrankApp) -> bool {
    design::is_design_board(app) && app.tool == Tool::Select && app.sel.items.len() > 1
        && app.canvas.editing.is_none() && app.design_ui.vector_edit.is_none()
        && matches!(app.canvas.drag, super::Drag::None)
        && !app.canvas.view.is_space_panning && !present::is_locked(app)
}

fn handle_center(app: &FrankApp, rect: Rect, bounds: Aabb) -> Option<Pos2> {
    let min = app.canvas.cam.to_screen(rect, bounds.min);
    let max = app.canvas.cam.to_screen(rect, bounds.max);
    // ponytail: Fixed screen-space dots, shown only when the item is large enough to keep the body draggable.
    (max.x - min.x >= 40.0 && max.y - min.y >= 28.0)
        .then(|| pos2(max.x - HANDLE_INSET, (min.y + max.y) * 0.5))
}

fn item_at(app: &FrankApp, rect: Rect, geometry: &Geometry, point: Pos2) -> Option<Id> {
    geometry.boxes.iter().zip(&geometry.smart.order).find_map(|(&bounds, &id)| {
        let center = handle_center(app, rect, bounds)?;
        Rect::from_center_size(center, vec2(16.0, 16.0)).contains(point).then_some(id)
    })
}

#[derive(Clone)]
struct DragState {
    snapshot: Arc<Cached>,
    item: Id,
    cancelled: bool,
}

pub(super) fn handle(app: &mut FrankApp, response: &egui::Response, rect: Rect) -> bool {
    let ctx = &response.ctx;
    let key = egui::Id::unique(DRAG);
    if let Some(mut drag) = ctx.data(|data| data.get_temp::<DragState>(key)) {
        drag.cancelled |= !enabled(app) || ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if response.drag_stopped_by(PointerButton::Primary) || !ctx.input(|i| i.pointer.primary_down()) {
            ctx.data_mut(|data| data.remove::<DragState>(key));
            if !drag.cancelled && Arc::ptr_eq(&cached(app, ctx), &drag.snapshot)
                && let Some(target) = current_target(app, ctx, rect, &drag)
            {
                let args = ItemsTidy {
                    board: app.current, items: app.sel.items.clone(), gap: None, reorder: Some(target.reorder),
                };
                super::emit(app, Command::Arrange(ArrangeCommand::Tidy(args)));
            }
        } else {
            ctx.set_cursor_icon(CursorIcon::Grabbing);
            ctx.data_mut(|data| data.insert_temp(key, drag));
        }
        return true;
    }
    if !enabled(app) || ctx.input(|i| i.modifiers.any()) {
        return false;
    }
    let snapshot = cached(app, ctx);
    let Some(geometry) = &snapshot.geometry else { return false };
    if response.drag_started_by(PointerButton::Primary)
        && let Some(origin) = ctx.input(|i| i.pointer.press_origin())
        && let Some(item) = item_at(app, rect, geometry, origin)
    {
        ctx.data_mut(|data| data.insert_temp(key, DragState { snapshot, item, cancelled: false }));
        ctx.set_cursor_icon(CursorIcon::Grabbing);
        return true;
    }
    if let Some(screen) = response.hover_pos().or(response.interact_pointer_pos())
        && item_at(app, rect, geometry, screen).is_some()
    {
        ctx.set_cursor_icon(CursorIcon::Grab);
        return response.clicked_by(PointerButton::Primary);
    }
    false
}

fn current_target(app: &FrankApp, ctx: &egui::Context, rect: Rect, drag: &DragState) -> Option<DropTarget> {
    let screen = ctx.input(|i| i.pointer.latest_pos())?;
    if !super::pointer::is_over_canvas(ctx, rect, screen) {
        return None;
    }
    drag.snapshot.geometry.as_ref()?.target(drag.item, app.canvas.cam.to_world(rect, screen))
}

pub(super) fn paint(app: &FrankApp, painter: &Painter, rect: Rect) {
    let ctx = painter.ctx();
    if !ctx.input(|i| i.pointer.primary_down() || i.pointer.primary_released()) {
        ctx.data_mut(|data| data.remove::<DragState>(egui::Id::unique(DRAG)));
    }

    if !enabled(app) {
        return;
    }
    let snapshot = cached(app, ctx);
    let Some(geometry) = &snapshot.geometry else { return };
    let blue = theme::selection_box();
    for &bounds in &geometry.boxes {
        if let Some(center) = handle_center(app, rect, bounds) && rect.contains(center) {
            painter.circle_filled(center, HANDLE_RADIUS, blue);
        }
    }
    if let Some(drag) = ctx.data(|data| data.get_temp::<DragState>(egui::Id::unique(DRAG)))
        && !drag.cancelled && Arc::ptr_eq(&snapshot, &drag.snapshot)
        && let Some(target) = current_target(app, ctx, rect, &drag)
    {
        painter.line_segment(target.line.map(|point| app.canvas.cam.to_screen(rect, point)), Stroke::new(2.0, blue));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_grid_line_and_inspector_list_address_the_same_slot() {
        let boxes = [(0.0_f32, 0.0_f32), (56.0, 0.0), (0.0, 56.0), (56.0, 56.0)].map(|(x, y)| {
            Aabb { min: v2(x, y), max: v2(x + 40.0, y + 40.0) }
        });
        let geometry = Geometry {
            smart: SmartSelection { order: vec![1, 2, 3, 4], gap: Some(16.0), flow: SmartFlow::Grid { columns: 2 } },
            boxes: boxes.to_vec(),
            bounds: Aabb { min: boxes[0].min, max: boxes[3].max },
        };
        let target = geometry.target(3, v2(52.0, 20.0)).unwrap();
        assert_eq!(Some(target.reorder), geometry.smart.reorder_at_slot(3, 1));
        assert_eq!(target.reorder.before, Some(2));
        assert_eq!(target.line, [v2(48.0, 0.0), v2(48.0, 40.0)]);
        assert!(geometry.target(3, v2(120.0, 20.0)).is_none());
        assert!(geometry.target(3, v2(4.0, 76.0)).is_none());
    }
}
