//! Text layers in a design space, after Figma:
//!
//! - the Text tool's **click** puts an empty auto-width label with its top-left corner at the pointer and starts
//!   typing; a **drag** draws a fixed-width box (auto height) and starts typing in it;
//! - a label left empty when typing ends is deleted, so a stray click leaves nothing behind;
//! - while the text grows, its box keeps the side its alignment holds (the left edge of a left-aligned label, the
//!   top of every label), instead of growing around its centre as mood board labels do;
//! - Enter on a selected label starts typing (`pick.rs`), Esc or a click away ends it (the canvas editor), and a
//!   handle drag turns an auto-width label into a fixed width (`text_box_for_resize`).

use crate::app::FrankApp;
use crate::canvas::{self, Field};
use crate::tool::Tool;
use fc_core::command::{ItemCreate, ItemsDelete};
use fc_core::typography::{TextAlign, TextResize, TextTypography};
use fc_core::{Command, Id, ItemKind, V2, v2};

/// Font size of a new text layer (world units, which are pixels in Design).
// ponytail: the kit has no default text style for Design; 16 px is the lead's choice (Figma starts at 12).
const NEW_TEXT_FONT: f32 = 16.0;
/// The box a new label starts with before its text is measured (world units).
const NEW_TEXT_SIZE: V2 = v2(8.0, 20.0);
/// A Text tool drag narrower than this is a click (world units).
const MIN_BOX_WIDTH: f32 = 4.0;

/// The Text tool's click at `point`: an empty label with its top-left corner there, being typed in.
pub fn place(app: &mut FrankApp, point: V2) {
    let center = point + NEW_TEXT_SIZE * 0.5;
    let Some(id) = create(app, center, NEW_TEXT_SIZE) else { return };
    start_typing(app, id);
}

/// The Text tool's drag from `start` to `end`: a box of that width whose height follows the text.
pub fn place_box(app: &mut FrankApp, start: V2, end: V2) {
    let width = (end.x - start.x).abs();
    if width < MIN_BOX_WIDTH {
        place(app, start.min(end));
        return;
    }
    let top_left = start.min(end);
    let size = v2(width, NEW_TEXT_SIZE.y.max((end.y - start.y).abs()));
    let Some(id) = create(app, top_left + size * 0.5, size) else { return };
    let typography =
        TextTypography { board: app.current, item: id, resize: Some(TextResize::AutoHeight), ..Default::default() };
    canvas::emit(app, Command::TextTypography(typography));
    start_typing(app, id);
}

fn create(app: &mut FrankApp, center: V2, size: V2) -> Option<Id> {
    let create = ItemCreate {
        board: app.current,
        kind: ItemKind::Text { text: String::new(), font_size: NEW_TEXT_FONT },
        pos: Some(center),
        size: Some(size),
        name: None,
        wall: None,
        index: None,
    };
    app.dispatch(Command::ItemCreate(create)).ok()?.items.first().copied()
}

fn start_typing(app: &mut FrankApp, id: Id) {
    app.tool = Tool::Select;
    app.sel.set(id);
    app.canvas.start_editing(id, Field::Main);
    app.design_ui.new_text = Some(id);
}

/// Once typing in the Text tool's label ends: deletes it if it is still empty. Called every canvas frame.
pub fn drop_if_left_empty(app: &mut FrankApp) {
    let Some(id) = app.design_ui.new_text else { return };
    let is_still_typing = app.canvas.editing.is_some_and(|(editing, _)| editing == id);
    if is_still_typing {
        return;
    }
    app.design_ui.new_text = None;
    let is_empty = app.doc.item(id).is_some_and(|item| match &item.kind {
        ItemKind::Text { text, .. } => text.trim().is_empty(),
        _ => false,
    });
    if is_empty {
        app.sel.items.retain(|selected| *selected != id);
        canvas::emit(app, Command::ItemsDelete(ItemsDelete { board: app.current, items: vec![id] }));
    }
}

/// Where a design space's text label goes when its measured text gives it the box `size`: it keeps the side its
/// alignment holds and its top. `None` outside a design space or for other items (they grow around their centre).
pub fn grown_position(app: &FrankApp, item: Id, size: V2) -> Option<V2> {
    if !super::is_design_board(app) {
        return None;
    }
    let item = app.doc.item(item)?;
    if !matches!(item.kind, ItemKind::Text { .. }) {
        return None;
    }
    let align = item.typeface.as_ref().map(|typeface| typeface.typography.align).unwrap_or_default();
    let growth = size - item.transform.size;
    let shift_x = match align {
        TextAlign::Left | TextAlign::Justify => growth.x * 0.5,
        TextAlign::Center => 0.0,
        TextAlign::Right => -growth.x * 0.5,
    };
    let shift = v2(shift_x, growth.y * 0.5);
    Some(item.transform.local_to_world(shift))
}
