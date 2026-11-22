//! Pointer input on the canvas: the cursor per tool, then drags (`drag.rs`), clicks, double-clicks and the
//! right-click that opens the context menu.

use super::cards::{self, DoubleClick};
use super::create::{TextItem, add_board, add_shape, add_wall, create_text_item, pen_add_point};
use super::drag::{self, CLICKED_SHAPE_SIZE, Drag, shape_kind};
use super::hit::{hit, link_at};
use crate::app::FrankApp;
use crate::tool::Tool;
use eframe::egui::{self, CursorIcon, PointerButton, Pos2, Rect};
use fc_core::{BoardKind, V2};

pub fn handle(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    // Draw mode and the line handles take the pointer first when it is theirs.
    if super::draw_mode::handle(app, ui, response, rect) || super::connectors::handle(app, ui, response, rect) {
        return;
    }
    let cam = app.canvas.cam;
    let Some(screen) = response.interact_pointer_pos().or(response.hover_pos()) else { return };
    let point = cam.to_world(rect, screen);
    let is_shift = ui.input(|i| i.modifiers.shift);
    if let Some(icon) = cursor(app.tool) {
        ui.ctx().set_cursor_icon(icon);
    }

    if response.drag_started_by(PointerButton::Primary) {
        let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(screen);
        drag::begin(app, cam.to_world(rect, origin), origin, rect, is_shift);
    }
    if response.dragged_by(PointerButton::Primary) {
        drag::update(app, point, is_shift);
    }
    if response.drag_stopped() && !matches!(app.canvas.drag, Drag::None) {
        drag::end(app, point);
    }
    if response.clicked() {
        click(app, point, screen, rect, is_shift);
    }
    if response.double_clicked() {
        double_click(app, point);
    }
    if response.secondary_clicked() {
        app.canvas.menu_world = point;
        if let Some(id) = hit(&app.doc, point, app.time)
            && !app.sel.items.contains(&id)
        {
            app.sel.set(id);
        }
    }
}

/// The cursor over the canvas for a tool, or `None` for egui's default arrow.
fn cursor(tool: Tool) -> Option<CursorIcon> {
    match tool {
        Tool::Note
        | Tool::Wall
        | Tool::Board
        | Tool::Scene
        | Tool::Text
        | Tool::Rect
        | Tool::Ellipse
        | Tool::Pen => Some(CursorIcon::Crosshair),
        Tool::Hand => Some(CursorIcon::Grab),
        Tool::Select | Tool::Connect | Tool::Draw => None,
    }
}

fn click(app: &mut FrankApp, point: V2, screen: Pos2, rect: Rect, is_shift: bool) {
    match app.tool {
        Tool::Select | Tool::Connect | Tool::Draw => click_select(app, point, screen, rect, is_shift),
        Tool::Note => create_text_item(app, TextItem::Note, point),
        Tool::Scene => create_text_item(app, TextItem::Scene, point),
        Tool::Text => create_text_item(app, TextItem::Label, point),
        Tool::Wall => add_wall(app, point),
        Tool::Board => add_board(app, point, BoardKind::Board),
        Tool::Rect | Tool::Ellipse => add_shape(app, shape_kind(app.tool), point, CLICKED_SHAPE_SIZE),
        Tool::Pen => {
            pen_add_point(app, point, screen, rect);
        }
        Tool::Hand => {}
    }
}

/// Selects the item (Shift toggles it) or the link under the pointer, or clears the selection on empty space.
fn click_select(app: &mut FrankApp, point: V2, screen: Pos2, rect: Rect, is_shift: bool) {
    if let Some(id) = hit(&app.doc, point, app.time) {
        if !is_shift {
            app.sel.set(id);
        } else if let Some(index) = app.sel.items.iter().position(|selected| *selected == id) {
            app.sel.items.remove(index);
        } else {
            app.sel.items.push(id);
        }
    } else if let Some(link) = link_at(app, screen, rect) {
        app.sel.clear();
        app.sel.link = Some(link);
    } else if !is_shift {
        app.sel.clear();
    }
}

/// Select tool: double-click on empty space adds a note; on a card, the card decides (`Card::double_click`).
fn double_click(app: &mut FrankApp, point: V2) {
    if app.tool != Tool::Select {
        return;
    }
    let Some(id) = hit(&app.doc, point, app.time) else {
        if app.canvas.view.prefs.double_click_creates_note {
            create_text_item(app, TextItem::Note, point);
        }
        return;
    };
    let Some(item) = app.doc.item(id) else { return };
    let transform = app.doc.transform_at(item, app.time);
    let local = transform.world_to_local(point) + transform.size * 0.5; // from the top-left corner
    match cards::card(&item.kind).double_click(item, local, transform.size) {
        DoubleClick::Nothing => {}
        DoubleClick::Edit(field) => {
            app.sel.set(id);
            app.canvas.start_editing(id, field);
        }
        DoubleClick::OpenBoard(board) => app.open_board(board),
        DoubleClick::OpenLink => crate::web::open_link(app, id),
        DoubleClick::AddNote => create_text_item(app, TextItem::Note, point),
        DoubleClick::OpenViewer => crate::image_viewer::open(app, id),
    }
}
