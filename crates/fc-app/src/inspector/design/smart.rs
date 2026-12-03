//! Gap and spatial reorder in a free Design row or column. The controls only appear while the selection fits.

use super::super::section;
use super::bulk::number;
use crate::{app::FrankApp, canvas, theme};
use eframe::egui;
use fc_core::arrange::tidy::{SmartReorder, SmartSelection, smart_selection};
use fc_core::arrange::{ArrangeCommand, ItemsTidy, MAX_GAP};
use fc_core::{BoardId, Command, Document, Id};
use std::sync::Arc;

const LIST_HEIGHT: f32 = 144.0;
const DROP_LINE_WIDTH: f32 = 2.0;

struct CachedSelection {
    board: BoardId,
    revision: u64,
    items: Vec<Id>,
    smart: Option<SmartSelection>,
}

#[derive(Clone, Copy)]
struct SmartDrag {
    context: egui::Id,
    item: Id,
}

pub(super) fn section_for(app: &mut FrankApp, ui: &mut egui::Ui) {
    let cached = cached_selection(app, ui);
    let Some(smart) = &cached.smart else { return };
    // ponytail: Free rows/columns use an inspector list and exact gap field, not on-canvas drag handles.
    let (gap, reorder) = ui.push_id(("design-smart", app.current, &app.sel.items), |ui| {
        let mut change = (None, None);
        section(ui, "Smart selection", |ui| {
            change.0 = number(ui, "Gap", smart.gap, 0.0..=MAX_GAP);
            change.1 = reorder_rows(ui, &app.doc, &smart.order);
        });
        change
    }).inner;
    let gap = match gap {
        Some(Ok(gap)) => Some(gap),
        Some(Err(message)) => {
            app.status = message;
            return;
        }
        None => None,
    };
    if gap.is_some() || reorder.is_some() {
        let args = ItemsTidy { board: app.current, items: app.sel.items.clone(), gap, reorder };
        canvas::emit(app, Command::Arrange(ArrangeCommand::Tidy(args)));
    }
}

fn cached_selection(app: &FrankApp, ui: &egui::Ui) -> Arc<CachedSelection> {
    let key = ui.make_persistent_id("design-smart-selection");
    let cached = ui.data(|data| data.get_temp::<Arc<CachedSelection>>(key));
    if let Some(cached) = cached
        && cached.board == app.current
        && cached.revision == app.doc_revision
        && cached.items == app.sel.items
    {
        return cached;
    }
    let value = Arc::new(CachedSelection {
        board: app.current,
        revision: app.doc_revision,
        items: app.sel.items.clone(),
        smart: smart_selection(&app.doc, &app.sel.items).ok().flatten(),
    });
    ui.data_mut(|data| data.insert_temp(key, value.clone()));
    value
}

/// Reorder a free run by dropping above or below a row. The line appears only for moves that change the order.
fn reorder_rows(ui: &mut egui::Ui, doc: &Document, order: &[Id]) -> Option<SmartReorder> {
    let context = ui.scope_id();
    egui::ScrollArea::vertical().id_salt("smart-order").max_height(LIST_HEIGHT).show_rows(
        ui, theme::FIELD_HEIGHT, order.len(), |ui, rows| {
            let mut picked = None;
            for index in rows {
                let id = order[index];
                let Some(item) = doc.item(id) else { continue };
                let name = if item.name.is_empty() { item.kind.label() } else { item.name.as_str() };
                let label = egui::RichText::new(name).font(theme::regular(theme::UI_SM));
                let row = egui::Button::new(label).sense(egui::Sense::drag()).truncate();
                let response = ui.push_id(id, |ui| {
                    ui.add_sized([ui.available_width(), theme::FIELD_HEIGHT], row)
                        .on_hover_cursor(egui::CursorIcon::Grab)
                }).inner;
                response.dnd_set_drag_payload(SmartDrag { context, item: id });
                if let Some(move_to) = drop_slot(ui, &response, context, order, index) {
                    picked = Some(move_to);
                }
            }
            picked
        },
    ).inner
}

fn drop_slot(
    ui: &egui::Ui,
    response: &egui::Response,
    context: egui::Id,
    order: &[Id],
    row: usize,
) -> Option<SmartReorder> {
    let payload = response.dnd_hover_payload::<SmartDrag>()?;
    if payload.context != context {
        return None;
    }
    let pointer = ui.ctx().pointer_hover_pos()?;
    let from = order.iter().position(|id| *id == payload.item)?;
    let rect = response.rect;
    let is_before = pointer.y < rect.center().y;
    let slot = if is_before { row } else { row + 1 };
    if slot == from || slot == from + 1 {
        return None;
    }
    let y = if is_before { rect.top() + 1.0 } else { rect.bottom() - 1.0 };
    ui.painter().hline(rect.x_range(), y, egui::Stroke::new(DROP_LINE_WIDTH, theme::selection_box()));
    let released = response.dnd_release_payload::<SmartDrag>()?;
    Some(SmartReorder { item: released.item, before: order.get(slot).copied() })
}
