//! Pointer input on the canvas: the cursor per tool, then drags (`drag.rs`), clicks, double-clicks, the right-click
//! that opens the context menu, and a tool button dropped from the toolbar.

use super::cards::{self, DoubleClick};
use super::create::{TextItem, create_text_item, pen_add_point, place_with_tool};
use super::drag::{self, Drag, Held};
use super::hit::{Depth, hit, link_at, pick};
use super::select;
use super::rich_card;
use crate::app::FrankApp;
use crate::tool::{DraggedTool, Tool};
use eframe::egui::{self, CursorIcon, Order, PointerButton, Pos2, Rect};
use fc_core::V2;

/// A read-only click selects using the same picking rules as the Select tool; dragging only pans.
pub(super) fn inspect(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    if response.dragged_by(PointerButton::Primary) {
        app.canvas.cam.offset += response.drag_delta();
    }
    if response.clicked()
        && let Some(screen) = response.interact_pointer_pos()
    {
        let point = app.canvas.cam.to_world(rect, screen);
        let held = ui.input(|input| Held::of(input.modifiers));
        click_select(app, point, screen, rect, held);
    }
}

pub fn handle(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    if app.design_ui.vector_edit.is_none()
        && opens_context_menu_on_ctrl_click(app, response)
        && let Some(screen) = response.interact_pointer_pos()
    {
        target_context_menu(app, screen, rect);
        return;
    }
    // Draw mode, vector edit and the line handles take the pointer first when it is theirs.
    if super::draw_mode::handle(app, ui, response, rect)
        || crate::design::vector_edit::handle(app, ui, response, rect)
        || super::connectors::handle(app, ui, response, rect)
    {
        return;
    }
    if super::smart_reflow::handle(app, response, rect) {
        return;
    }
    let cam = app.canvas.cam;
    handle_drops(app, ui, response, rect);
    let Some(screen) = response.interact_pointer_pos().or(response.hover_pos()) else { return };
    let point = cam.to_world(rect, screen);
    let held = ui.input(|i| Held::of(i.modifiers));
    if let Some(icon) = cursor(app.tool) {
        ui.ctx().set_cursor_icon(icon);
    }
    if matches!(app.canvas.drag, Drag::None) {
        if let Some((id, grab)) = crate::design::handles::grab_at(app, screen, rect) {
            ui.ctx().set_cursor_icon(crate::design::handles::cursor(app, id, grab));
        } else if let Some((id, sign)) = super::handles::resize_grab_at(app, screen, rect) {
            ui.ctx().set_cursor_icon(super::handles::resize_cursor(app, id, sign));
        }
    }
    if crate::design::is_design_board(app) {
        crate::design::rotate_cursor::show(app, ui.ctx(), screen, rect);
    }

    if response.drag_started_by(PointerButton::Primary) {
        let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(screen);
        drag::begin(app, cam.to_world(rect, origin), origin, rect, held);
    }
    if response.dragged_by(PointerButton::Primary) {
        drag::update(app, point, held);
    }
    if response.drag_stopped() && !matches!(app.canvas.drag, Drag::None) {
        drag::end(app, point);
    }
    if response.secondary_clicked() {
        target_context_menu(app, screen, rect);
        return;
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
}

fn target_context_menu(app: &mut FrankApp, screen: Pos2, rect: Rect) {
    let point = app.canvas.cam.to_world(rect, screen);
    app.canvas.menu_world = point;
    if let Some(id) = pick(app, point, screen, rect, Depth::Context)
        && !app.sel.items.contains(&id)
    {
        app.sel.set(id);
    }
}

pub(super) fn opens_context_menu_on_ctrl_click(app: &FrankApp, response: &egui::Response) -> bool {
    crate::design::is_design_board(app)
        && app.canvas.view.opens_context_menu_on_ctrl_click
        && response.clicked_by(PointerButton::Primary)
        && response.ctx.input(|input| {
            let modifiers = input.modifiers;
            modifiers.ctrl && !modifiers.shift && !modifiers.alt && !modifiers.mac_cmd
        })
}

/// What was dragged onto the board from elsewhere and released over it: a card from the Unsorted tray, a tool
/// button from the toolbar. These drags start off the board, so they run even when the press was elsewhere.
pub fn handle_drops(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    // Before the tool drop: egui's `take_payload` drops a payload of another type.
    crate::organise::tray::drop_on_canvas(app, ui, response, rect);
    drop_dragged_tool(app, ui, response, rect);
}

/// A tool button dragged from the toolbar and released over the canvas puts its card down there (DR4.1.1).
fn drop_dragged_tool(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    // `dnd_release_payload` takes the payload whatever its type, so look at the type first: another drag released
    // over the canvas (a design asset, a calendar pill) stays for the widget that owns it.
    if !egui::DragAndDrop::has_payload_of_type::<DraggedTool>(ui.ctx()) {
        return;
    }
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

/// Keeps track of where the press in progress started, and returns whether it started over something on top of
/// the board: a menu, a panel island, a window, or anywhere while a modal (Settings) is open. Such a press never
/// clicks or drags the board, also when the thing on top closes during the press or egui runs the frame twice.
pub fn note_press(app: &mut FrankApp, ctx: &egui::Context, rect: Rect) -> bool {
    let (pressed_at, is_released) = ctx.input(|input| {
        let pressed_at = if input.pointer.any_pressed() { input.pointer.press_origin() } else { None };
        (pressed_at, input.pointer.any_released())
    });
    if let Some(origin) = pressed_at {
        let is_modal_open = ctx.memory(|memory| memory.top_modal_layer().is_some());
        app.canvas.is_press_elsewhere = is_modal_open || !is_over_canvas(ctx, rect, origin);
    }
    let is_press_elsewhere = app.canvas.is_press_elsewhere;
    if is_released {
        app.canvas.is_press_elsewhere = false;
    }
    is_press_elsewhere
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
        | Tool::Section
        | Tool::Slice
        | Tool::Line
        | Tool::Arrow
        | Tool::Polygon
        | Tool::Star => Some(CursorIcon::Crosshair),
        Tool::Hand => Some(CursorIcon::Grab),
        Tool::Select | Tool::Scale | Tool::Connect | Tool::Draw => None,
    }
}

fn click(app: &mut FrankApp, point: V2, screen: Pos2, rect: Rect, held: Held) {
    match app.tool {
        Tool::Select | Tool::Scale | Tool::Connect | Tool::Draw => click_select(app, point, screen, rect, held),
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
        Tool::Line | Tool::Arrow | Tool::Section | Tool::Slice => {}
        Tool::Pen => {
            pen_add_point(app, point, screen, rect);
        }
        Tool::Hand => {}
    }
}

/// Selects the item (Shift or Ctrl toggles it, DR4.2.2) or the link under the pointer, or clears the selection on
/// empty space. In a design space Shift toggles and Ctrl/⌘ selects the deepest layer (`design::pick`).
fn click_select(app: &mut FrankApp, point: V2, screen: Pos2, rect: Rect, held: Held) {
    let (is_toggle, depth) = click_rule(app, held);
    if let Some(id) = pick(app, point, screen, rect, depth) {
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

/// Whether a click or drag with `held` adds to the selection, and how deep it picks.
pub(super) fn click_rule(app: &FrankApp, held: Held) -> (bool, Depth) {
    if !crate::design::is_design_board(app) {
        return (held.is_shift || held.is_command, Depth::Context);
    }
    let depth = if held.is_command { Depth::Deepest } else { Depth::Context };
    (held.is_shift, depth)
}

/// Select tool: double-click on empty space adds a note; on a card, the card decides (`Card::double_click`). A
/// line isn't empty space: the first click selected it, and the second must not drop a note on it.
fn double_click(app: &mut FrankApp, point: V2, screen: Pos2, rect: Rect) {
    if app.tool != Tool::Select {
        return;
    }
    // Design: a double-click on a frame's title renames it, in the layers panel.
    if let Some(frame) = crate::design::frames::title_at(app, screen, rect) {
        let name = app.doc.item(frame).map(|item| item.name.clone()).unwrap_or_default();
        app.design_ui.layers.start_rename(frame, &name);
        app.design_ui.left_tab = crate::design::LeftTab::Layers;
        app.show_projects = true;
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
    // Design: a double-click goes one layer deeper, then into a path's points.
    if crate::design::is_design_board(app) {
        if let Some(deeper) = crate::design::pick::deeper_target(app, id) {
            app.sel.set(deeper);
            return;
        }
        if crate::design::vector_edit::enter(app, id) {
            return;
        }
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
