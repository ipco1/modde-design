//! The Unsorted tray in the app (DR7.3): an island at the canvas's bottom-left, above the toolbar's hint line,
//! with the tray's count, which opens into the list of what waits there. Drag an entry onto the canvas to place it there (DR7.3.2), or click it to
//! place it in the middle of the view. The same island holds the label manager button and the active label filter.
//! "Send to Unsorted tray" in the item menu sends the selection (DR7.3.3).

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align2, Margin, Order, Rect, RichText, Sense, Stroke, StrokeKind, pos2, vec2};
use fc_core::command::Command;
use fc_core::items::clip::item_plain_text;
use fc_core::model::{Id, Item, ItemKind};
use fc_core::tray::{TrayCommand, TrayPlace, TraySend};

/// Gap between the island and the canvas's left edge (screen points).
const ISLAND_INSET: f32 = 12.0;
/// Gap between the island's bottom and the canvas's bottom (screen points): above the toolbar row and its hint line
/// (the toolbar's 48 px island, 12 px from the edge, plus a 12 px gap).
const ISLAND_BOTTOM_OFFSET: f32 = 72.0;
/// Inner padding of the island (points).
const ISLAND_PADDING: i8 = 6;
/// Width of the open tray list (points).
const LIST_WIDTH: f32 = 280.0;
/// Most height the open list takes before it scrolls (points).
const LIST_MAX_HEIGHT: f32 = 320.0;
/// Height of one entry row (points), on the 4 px grid.
const ROW_HEIGHT: f32 = 40.0;
/// Icon size on the island's buttons (points).
const ICON_SIZE: f32 = 16.0;
/// Longest preview shown for an entry (characters).
const PREVIEW_CHARS: usize = 60;

/// An Unsorted tray entry being dragged onto the canvas.
#[derive(Clone, Copy, Debug)]
pub struct TrayDrag(pub Id);

/// The island at the canvas's bottom-left: tray count (when the tray has anything), labels, active filter.
pub fn show(app: &mut FrankApp, ui: &egui::Ui, rect: Rect) {
    let ctx = ui.ctx().clone();
    let corner = pos2(rect.left() + ISLAND_INSET, rect.bottom() - ISLAND_BOTTOM_OFFSET);
    let mut place: Option<Id> = None;
    egui::Area::new(egui::Id::unique("fc-organise-island"))
        .order(Order::Foreground)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(corner)
        .constrain(false)
        .show(&ctx, |ui| {
            theme::island_frame().inner_margin(Margin::same(ISLAND_PADDING)).show(ui, |ui| {
                if app.organise_ui.is_tray_open {
                    place = tray_list(app, ui);
                    ui.separator();
                }
                ui.horizontal(|ui| buttons(app, ui));
            });
        });
    if let Some(item) = place {
        let center = app.canvas.cam.to_world(rect, rect.center());
        place_entry(app, item, center);
    }
    paint_drag_ghost(app, &ctx);
}

fn buttons(app: &mut FrankApp, ui: &mut egui::Ui) {
    let count = app.doc.tray.count();
    if count > 0 || app.organise_ui.is_tray_open {
        let is_open = app.organise_ui.is_tray_open;
        let tray = icons::icon_button(ui, Icon::Tray, ICON_SIZE, is_open).on_hover_text("Unsorted tray");
        let count_text = RichText::new(format!("Unsorted {count}")).color(theme::text_secondary());
        let count_label = ui.add(egui::Label::new(count_text).sense(Sense::click()));
        if tray.clicked() || count_label.clicked() {
            app.organise_ui.is_tray_open = !is_open;
        }
    }
    let is_manager_open = app.organise_ui.is_manager_open;
    if icons::icon_button(ui, Icon::Tag, ICON_SIZE, is_manager_open).on_hover_text("Labels").clicked() {
        app.organise_ui.is_manager_open = !is_manager_open;
    }
    let Some(filter) = app.organise_ui.filter else { return };
    let labels = &app.ws.project_info(app.current).labels;
    let name = labels.iter().find(|label| label.id == filter).map(|label| label.name.clone());
    let Some(name) = name else { return };
    let chip_text = RichText::new(format!("Showing {name}")).color(theme::accent());
    let chip = ui.add(egui::Button::new(chip_text).fill(theme::accent_subtle()));
    let clear = icons::icon_button(ui, Icon::X, ICON_SIZE, false).on_hover_text("Clear the label filter");
    if clear.clicked() || chip.clicked() {
        app.organise_ui.filter = None;
    }
}

/// The entries, newest first. Returns the entry clicked this frame.
fn tray_list(app: &FrankApp, ui: &mut egui::Ui) -> Option<Id> {
    ui.set_width(LIST_WIDTH);
    let entries: Vec<&Item> = app.doc.tray.entries().collect();
    if entries.is_empty() {
        let hint = "Nothing waits here. Cards dropped on this board's card, or sent from the item menu, land here.";
        ui.label(RichText::new(hint).color(theme::text_secondary()));
        return None;
    }
    ui.label(RichText::new("Drag onto the board to place, or click").color(theme::text_secondary()).small());
    let mut clicked = None;
    egui::ScrollArea::vertical().max_height(LIST_MAX_HEIGHT).show(ui, |ui| {
        for item in entries.iter().rev() {
            if entry_row(ui, item).clicked() {
                clicked = Some(item.id);
            }
        }
    });
    clicked
}

/// One entry: its kind and a preview of its text, draggable.
fn entry_row(ui: &mut egui::Ui, item: &Item) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click_and_drag());
    response.dnd_set_drag_payload(TrayDrag(item.id));
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, 6.0, theme::bg_hover());
    }
    let kind = painter.layout_no_wrap(item.kind.label().to_owned(), theme::regular(11.0), theme::text_secondary());
    let preview = preview(item);
    let mut job = egui::text::LayoutJob::simple_singleline(preview, theme::regular(13.0), theme::text_primary());
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 16.0);
    let text = painter.layout_job(job);
    painter.galley(pos2(rect.left() + 8.0, rect.top() + 4.0), kind, theme::text_secondary());
    painter.galley(pos2(rect.left() + 8.0, rect.bottom() - 4.0 - text.size().y), text, theme::text_primary());
    response.on_hover_cursor(egui::CursorIcon::Grab)
}

/// The first line of an entry's words, or its name.
fn preview(item: &Item) -> String {
    let words = item_plain_text(item).unwrap_or_default();
    let first_line = words.lines().find(|line| !line.trim().is_empty()).unwrap_or("").trim();
    let text = if first_line.is_empty() { item.name.as_str() } else { first_line };
    text.chars().take(PREVIEW_CHARS).collect()
}

/// An entry dragged from the island and released over the canvas lands under the pointer (DR7.3.2).
pub fn drop_on_canvas(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    // `dnd_release_payload` takes any payload, so look at its type first and leave other drags alone.
    if !egui::DragAndDrop::has_payload_of_type::<TrayDrag>(ui.ctx()) {
        return;
    }
    let Some(dragged) = response.dnd_release_payload::<TrayDrag>() else { return };
    let Some(screen) = ui.input(|input| input.pointer.latest_pos()) else { return };
    let point = app.canvas.cam.to_world(rect, screen);
    place_entry(app, dragged.0, point);
}

/// Places a tray entry centred at `point` (world units) and selects it.
pub fn place_entry(app: &mut FrankApp, item: Id, point: fc_core::math::V2) {
    let place = TrayPlace { board: app.current, items: vec![item], at: Some(point) };
    if app.dispatch(Command::Tray(TrayCommand::Place(place))).is_ok() {
        app.sel.set(item);
    }
}

fn paint_drag_ghost(app: &FrankApp, ctx: &egui::Context) {
    let Some(drag) = egui::DragAndDrop::payload::<TrayDrag>(ctx) else { return };
    let Some(pos) = ctx.pointer_interact_pos() else { return };
    let Some(item) = app.doc.tray.items.iter().find(|item| item.id == drag.0) else { return };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let painter = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, egui::Id::unique("fc-tray-drag")));
    let text = painter.layout_no_wrap(preview(item), theme::regular(13.0), theme::text_primary());
    let ghost = Rect::from_min_size(pos + vec2(12.0, 8.0), vec2(text.size().x + 24.0, 28.0));
    painter.rect(ghost, 8.0, theme::bg_panel(), Stroke::new(1.0, theme::border()), StrokeKind::Inside);
    painter.galley(pos2(ghost.left() + 12.0, ghost.center().y - text.size().y * 0.5), text, theme::text_primary());
}

/// "Send to Unsorted tray" for the selection's unlocked items that aren't board cards.
pub fn send_entry(app: &mut FrankApp, ui: &mut egui::Ui) {
    let is_sendable = |item: &Item| !item.is_locked && !matches!(item.kind, ItemKind::BoardRef { .. });
    let selected: std::collections::HashSet<Id> = app.sel.items.iter().copied().collect();
    let is_picked = |item: &&Item| selected.contains(&item.id) && is_sendable(item);
    let items: Vec<Id> = app.doc.items.iter().filter(is_picked).map(|item| item.id).collect();
    if items.is_empty() {
        return;
    }
    if ui.button("Send to Unsorted tray").clicked() {
        ui.close();
        let send = TraySend { board: app.current, items };
        if app.dispatch(Command::Tray(TrayCommand::Send(send))).is_ok() {
            app.sel.clear();
            app.organise_ui.is_tray_open = true;
        }
    }
}
