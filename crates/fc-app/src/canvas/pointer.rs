//! Pointer input on the canvas: the cursor per tool, then drags (`drag.rs`), clicks, double-clicks, the right-click
//! that opens the context menu, and a tool button dropped from the toolbar.

use super::cards::{self, DoubleClick};
use super::create::{TextItem, create_text_item, pen_add_point, place_with_tool};
use super::drag::{self, Drag, Held};
use super::hit::{hit, link_at, pick};
use super::select;
use super::rich_card;
use crate::app::FrankApp;
use crate::tool::{DraggedTool, Tool};
use eframe::egui::{self, CursorIcon, Order, PointerButton, Pos2, Rect};
use fc_core::V2;

pub fn handle(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    // Draw mode, vector edit and the line handles take the pointer first when it is theirs.
    if super::draw_mode::handle(app, ui, response, rect)
        || crate::design::vector_edit::handle(app, ui, response, rect)
        || super::connectors::handle(app, ui, response, rect)
    {
        return;
    }
    let cam = app.canvas.cam;
    // Before the tool drop: egui's `take_payload` drops a payload of another type.
    crate::organise::tray::drop_on_canvas(app, ui, response, rect);
    drop_dragged_tool(app, ui, response, rect);
    let Some(screen) = response.interact_pointer_pos().or(response.hover_pos()) else { return };
    let point = cam.to_world(rect, screen);
    let held = ui.input(|i| Held::of(i.modifiers));
    if let Some(icon) = cursor(app.tool) {
        ui.ctx().set_cursor_icon(icon);
    }

    if response.drag_started_by(PointerButton::Primary) {
        let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(screen);
        drag::begin(app, cam.to_world(rect, origin), origin, rect, held);
    }
    if response.dragged_by(PointerButton::Primary) {
        drag::update(app, point, held.is_shift);
    }
    if response.drag_stopped() && !matches!(app.canvas.drag, Drag::None) {
        drag::end(app, point);
    }
    // A click on a checkbox, toggle arrow or link in a card's text acts on it instead of selecting.
    if response.clicked()
        && !(app.tool == Tool::Select && !held.is_shift && rich_card::click(app, ui.ctx(), point, screen))
    {
        click(app, point, screen, rect, held);
    }
    if response.double_clicked() {
        double_click(app, point, screen, rect);
    }
    if response.secondary_clicked() {
        app.canvas.menu_world = point;
        if let Some(id) = pick(app, point, screen, rect)
            && !app.sel.items.contains(&id)
        {
            app.sel.set(id);
        }
    }
}

/// A tool button dragged from the toolbar and released over the canvas puts its card down there (DR4.1.1).
fn drop_dragged_tool(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    let Some(dragged) = response.dnd_release_payload::<DraggedTool>() else { return };
    let Some(screen) = ui.input(|i| i.pointer.latest_pos()) else { return };
    let point = app.canvas.cam.to_world(rect, screen);
    place_with_tool(app, dragged.0, point);
}

/// The world point under the pointer while it is over the canvas itself, not over a floating island (toolbar, zoom
/// pill, a menu) on top of it.
pub fn pointer_world(app: &FrankApp, ctx: &egui::Context) -> Option<V2> {
    let screen = ctx.input(|i| i.pointer.hover_pos())?;
    let rect = app.canvas.rect;
    if !is_over_canvas(ctx, rect, screen) {
        return None;
    }
    Some(app.canvas.cam.to_world(rect, screen))
}

/// Whether the screen point is inside the canvas `rect` and no floating island covers it there.
pub fn is_over_canvas(ctx: &egui::Context, rect: Rect, screen: Pos2) -> bool {
    let is_covered = ctx.layer_id_at(screen).is_some_and(|layer| layer.order != Order::Background);
    rect.contains(screen) && !is_covered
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
        | Tool::Pen
        | Tool::Frame
        | Tool::Line
        | Tool::Polygon
        | Tool::Star => Some(CursorIcon::Crosshair),
        Tool::Hand => Some(CursorIcon::Grab),
        Tool::Select | Tool::Connect | Tool::Draw => None,
    }
}

fn click(app: &mut FrankApp, point: V2, screen: Pos2, rect: Rect, held: Held) {
    match app.tool {
        Tool::Select | Tool::Connect | Tool::Draw => click_select(app, point, screen, rect, held.is_shift || held.is_command),
        Tool::Note
        | Tool::Scene
        | Tool::Text
        | Tool::Wall
        | Tool::Board
        | Tool::Rect
        | Tool::Ellipse
        | Tool::Frame
        | Tool::Polygon
        | Tool::Star => {
            place_with_tool(app, app.tool, point);
        }
        // A line needs a drag; a click draws nothing.
        Tool::Line => {}
        Tool::Pen => {
            pen_add_point(app, point, screen, rect);
        }
        Tool::Hand => {}
    }
}

/// Selects the item (Shift or Ctrl toggles it, DR4.2.2) or the link under the pointer, or clears the selection on
/// empty space.
fn click_select(app: &mut FrankApp, point: V2, screen: Pos2, rect: Rect, is_toggle: bool) {
    if let Some(id) = pick(app, point, screen, rect) {
        if is_toggle {
            select::toggle(app, id);
        } else {
            app.sel.set(id);
        }
    } else if let Some(link) = link_at(app, screen, rect) {
        app.sel.clear();
        app.sel.link = Some(link);
    } else if !is_toggle {
        app.sel.clear();
    }
}

/// Select tool: double-click on empty space adds a note; on a card, the card decides (`Card::double_click`). A
/// line isn't empty space: the first click selected it, and the second must not drop a note on it.
fn double_click(app: &mut FrankApp, point: V2, screen: Pos2, rect: Rect) {
    if app.tool != Tool::Select {
        return;
    }
    let Some(id) = hit(&app.doc, point, app.time) else {
        if crate::design::is_design_board(app) {
            return;
        }
        if app.canvas.view.prefs.double_click_creates_note && link_at(app, screen, rect).is_none() {
            create_text_item(app, TextItem::Note, point);
        }
        return;
    };
    // Design: a double-click goes into a group, then into a path's points.
    if crate::design::groups::enter_group_at(app, id) || crate::design::vector_edit::enter(app, id) {
        return;
    }
    let Some(item) = app.doc.item(id) else { return };
    let transform = app.doc.transform_at(item, app.time);
    let local = transform.world_to_local(point) + transform.size * 0.5; // from the top-left corner
    let card = cards::card(&item.kind);
    match card.double_click(item, local, transform.size) {
        DoubleClick::Nothing => {}
        DoubleClick::Edit(field) => {
            app.sel.set(id);
            app.canvas.start_editing(id, field);
        }
        DoubleClick::OpenBoard(board) => app.open_board(board),
        DoubleClick::OpenLink => crate::web::open_link(app, id),
        DoubleClick::AddNote => create_text_item(app, TextItem::Note, point),
        DoubleClick::OpenViewer => crate::image_viewer::open(app, id),
        DoubleClick::Act => card.act(app, id),
        DoubleClick::OpenItem(other) => {
            let Some(found) = app.doc.item(other) else { return };
            let size = app.doc.transform_at(found, app.time).size;
            let other_card = cards::card(&found.kind);
            let action = other_card.double_click(found, size * 0.5, size);
            app.sel.set(other);
            match action {
                DoubleClick::Edit(field) => app.canvas.start_editing(other, field),
                DoubleClick::Act => other_card.act(app, other),
                // A page opens by editing or by its own action; nothing else applies to it.
                DoubleClick::Nothing
                | DoubleClick::OpenBoard(_)
                | DoubleClick::OpenLink
                | DoubleClick::AddNote
                | DoubleClick::OpenViewer
                | DoubleClick::OpenItem(_) => {}
            }
        }
    }
}
