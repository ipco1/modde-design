//! Dragging a layer's row by its name onto another row (MO8.1): the drop zones and their feedback. The move itself is
//! Design's `design_move` (`edit::move_layers`), the command the Design layers panel sends, so stacking order and
//! nesting are the same operation in both.

use super::rows::{CONTAINER_EDGE, DROP_LINE_WIDTH, NAME_X, RowEvent, TimeDrag};
use crate::app::FrankApp;
use crate::motion::edit;
use crate::theme;
use eframe::egui::{self, Rect, Stroke, Ui};
use fc_core::{Id, ItemKind};

/// While a layer row is dragged by its name: where it would land on the row under the pointer, drawn as Design's
/// layers panel does (a line before or after the row, or the row outlined for a drop inside).
pub(super) fn paint_row_drop(app: &FrankApp, ui: &Ui, list: Rect, node: Id, events: &mut Vec<RowEvent>) {
    let Some(TimeDrag::Row { node: dragged }) = &app.motion_ui.timeline.drag else { return };
    let Some(pointer) = ui.ctx().pointer_latest_pos().filter(|pointer| list.contains(*pointer)) else { return };
    if *dragged == node {
        return;
    }
    let is_container = app
        .doc
        .item(node)
        .is_some_and(|item| fc_core::kinds::frame::is_frame(&item.kind) || matches!(item.kind, ItemKind::Group(_)));
    let fraction = (pointer.y - list.top()) / list.height();
    let drop = drop_zone(fraction, is_container);
    let stroke = Stroke::new(DROP_LINE_WIDTH, theme::accent());
    let x_range = (list.left() + NAME_X)..=(list.right() - 8.0);
    match drop {
        edit::LayerDrop::InFront => {
            ui.painter().hline(x_range, list.top(), stroke);
        }
        edit::LayerDrop::Behind => {
            ui.painter().hline(x_range, list.bottom(), stroke);
        }
        edit::LayerDrop::Inside => {
            ui.painter().rect_stroke(list.shrink(1.0), theme::RADIUS_MD, stroke, egui::StrokeKind::Inside);
        }
    }
    events.push(RowEvent::RowDropOver { node, drop });
}

/// Where in a row the pointer is, from 0 (top) to 1 (bottom), means: the upper part puts the layer in front of the
/// row's, the lower part behind it, and the middle of a frame or group puts it inside.
pub(super) fn drop_zone(fraction: f32, is_container: bool) -> edit::LayerDrop {
    if !is_container {
        return if fraction < 0.5 { edit::LayerDrop::InFront } else { edit::LayerDrop::Behind };
    }
    if fraction < CONTAINER_EDGE {
        edit::LayerDrop::InFront
    } else if fraction > 1.0 - CONTAINER_EDGE {
        edit::LayerDrop::Behind
    } else {
        edit::LayerDrop::Inside
    }
}
