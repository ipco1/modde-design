//! The hover outline in a design space, after Figma: a selection-blue hairline around the layer a click would
//! select (`pick.rs`; with Ctrl/⌘ held, the deepest one), or around the layer whose row the pointer is over in the
//! layers panel. UI only.

use super::pick::{self, Depth};
use crate::app::FrankApp;
use crate::canvas::drag::Drag;
use crate::theme;
use crate::tool::Tool;
use eframe::egui::{self, Painter, Pos2, Rect, Stroke, StrokeKind, epaint};
use fc_core::Id;

/// Width of the hover outline (screen points).
const HOVER_WIDTH: f32 = 1.5;

/// Paints the hover outline when the open board is a design space. Returns whether it is one (the canvas's own
/// hover outline is then skipped).
pub fn paint(app: &FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect, pointer: Option<Pos2>) -> bool {
    if !super::is_design_board(app) {
        return false;
    }
    if app.canvas.view.hides_design_highlight {
        return true;
    }
    let Some(id) = hovered_layer(app, ui, rect, pointer) else { return true };
    if app.sel.items.contains(&id) {
        return true;
    }
    let Some(item) = app.doc.item(id) else { return true };
    let transform = app.doc.transform_at(item, app.time);
    let geo = crate::canvas::paint::Geo::new(&app.canvas.cam, rect, &transform);
    let stroke = Stroke::new(HOVER_WIDTH, theme::selection_box());
    let outline = epaint::RectShape::stroke(geo.full(), 0.0, stroke, StrokeKind::Outside);
    painter.add(outline.with_angle(transform.rotation));
    true
}

/// The layer under the pointer that a click would select, or the layer of the hovered row in the layers panel.
/// Only with the Select tool, nothing dragged or edited.
fn hovered_layer(app: &FrankApp, ui: &egui::Ui, rect: Rect, pointer: Option<Pos2>) -> Option<Id> {
    let is_idle = app.tool == Tool::Select && matches!(app.canvas.drag(), Drag::None) && app.canvas.editing.is_none();
    if !is_idle {
        return None;
    }
    if let Some(row) = app.design_ui.layers.hovered_row(ui.ctx().cumulative_pass_nr()) {
        return Some(row);
    }
    let pointer = pointer.filter(|pointer| rect.contains(*pointer))?;
    if ui.ctx().layer_id_at(pointer) != Some(ui.layer_id()) {
        return None;
    }
    let world = app.canvas.cam.to_world(rect, pointer);
    if let Some(frame) = super::frames::title_at(app, pointer, rect) {
        return Some(frame);
    }
    let hit = crate::canvas::hit::hit_at(app, world)?;
    let depth = if ui.input(|input| input.modifiers.command) { Depth::Deepest } else { Depth::Context };
    pick::target(&app.design_ui.tree, &app.doc, hit, &app.sel.items, depth)
}
