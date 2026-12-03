//! Gap, spatial reorder and explicit reflow for free Design selections.

use super::super::section;
use super::{MAX_SIZE, MIN_SIZE, bulk::number};
use crate::{app::FrankApp, canvas, theme};
use eframe::egui;
use fc_core::arrange::tidy::reflow::{SmartEdit, SmartReflow, can_edit_item};
use fc_core::arrange::tidy::{SmartFlow, SmartReorder, SmartSelection, smart_selection};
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
    let active_key = ui.make_persistent_id(("smart-layer", app.current));
    let (gap, reorder, edit) = ui.push_id(("design-smart", app.current, &app.sel.items), |ui| {
        let mut change = (None, None, Ok(None));
        section(ui, "Smart selection", |ui| {
            if let SmartFlow::Grid { columns } = smart.flow {
                ui.label(format!("{columns} columns"));
            }
            change.0 = number(ui, "Gap", smart.gap, 0.0..=MAX_GAP);
            let mut active = ui.data(|data| data.get_temp::<Id>(active_key))
                .filter(|id| smart.order.contains(id));
            change.1 = reorder_rows(ui, &app.doc, smart, &mut active);
            if let Some(item) = active {
                ui.data_mut(|data| data.insert_temp(active_key, item));
                change.2 = edit_layer(ui, &app.doc, item, smart.gap.is_some());
            }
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
    let edit = match edit {
        Ok(edit) => edit,
        Err(message) => {
            app.status = message;
            return;
        }
    };
    if let Some(edit) = edit {
        let args = SmartReflow { board: app.current, items: app.sel.items.clone(), edit };
        if let Ok(outcome) = app.dispatch(Command::Arrange(ArrangeCommand::SmartReflow(args)))
            && let [copy] = outcome.items.as_slice()
        {
            app.sel.items.push(*copy);
            ui.data_mut(|data| data.insert_temp(active_key, *copy));
        }
    } else if gap.is_some() || reorder.is_some() {
        let args = ItemsTidy { board: app.current, items: app.sel.items.clone(), gap, reorder };
        canvas::emit(app, Command::Arrange(ArrangeCommand::Tidy(args)));
    }
}

fn edit_layer(ui: &mut egui::Ui, doc: &Document, id: Id, has_gap: bool) -> Result<Option<SmartEdit>, String> {
    let Some(item) = doc.item(id).filter(|item| can_edit_item(doc, item)) else { return Ok(None) };
    // ponytail: Clicking an inspector row chooses the edit target without replacing the canvas selection.
    if !has_gap {
        ui.label("Set a shared gap to edit within the selection.");
        return Ok(None);
    }
    ui.push_id(id, |ui| {
        let width = number(ui, "Width", Some(item.transform.size.x), MIN_SIZE..=MAX_SIZE).transpose()?;
        let height = number(ui, "Height", Some(item.transform.size.y), MIN_SIZE..=MAX_SIZE).transpose()?;
        if width.is_some() || height.is_some() {
            return Ok(Some(SmartEdit::Resize { item: id, width, height }));
        }
        Ok(ui.horizontal(|ui| {
            if ui.button("Duplicate").clicked() {
                Some(SmartEdit::Duplicate { item: id })
            } else if ui.button("Delete").clicked() {
                Some(SmartEdit::Delete { item: id })
            } else {
                None
            }
        }).inner)
    }).inner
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
fn reorder_rows(ui: &mut egui::Ui, doc: &Document, smart: &SmartSelection, active: &mut Option<Id>) -> Option<SmartReorder> {
    let context = ui.scope_id();
    egui::ScrollArea::vertical().id_salt("smart-order").max_height(LIST_HEIGHT).show_rows(
        ui, theme::FIELD_HEIGHT, smart.order.len(), |ui, rows| {
            let mut picked = None;
            for index in rows {
                let id = smart.order[index];
                let Some(item) = doc.item(id) else { continue };
                let name = if item.name.is_empty() { item.kind.label() } else { item.name.as_str() };
                let label = egui::RichText::new(name).font(theme::regular(theme::UI_SM));
                let row = egui::Button::new(label).selected(*active == Some(id))
                    .sense(egui::Sense::click_and_drag()).truncate();
                let response = ui.push_id(id, |ui| {
                    ui.add_sized([ui.available_width(), theme::FIELD_HEIGHT], row)
                        .on_hover_cursor(egui::CursorIcon::Grab)
                }).inner;
                if response.clicked() {
                    *active = Some(id);
                }
                response.dnd_set_drag_payload(SmartDrag { context, item: id });
                if let Some(move_to) = drop_slot(ui, &response, context, smart, index) {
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
    smart: &SmartSelection,
    row: usize,
) -> Option<SmartReorder> {
    let payload = response.dnd_hover_payload::<SmartDrag>()?;
    if payload.context != context {
        return None;
    }
    let pointer = ui.ctx().pointer_hover_pos()?;
    let rect = response.rect;
    let is_before = pointer.y < rect.center().y;
    let slot = if is_before { row } else { row + 1 };
    let reorder = smart.reorder_at_slot(payload.item, slot)?;
    let y = if is_before { rect.top() + 1.0 } else { rect.bottom() - 1.0 };
    ui.painter().hline(rect.x_range(), y, egui::Stroke::new(DROP_LINE_WIDTH, theme::selection_box()));
    response.dnd_release_payload::<SmartDrag>()?;
    Some(reorder)
}
