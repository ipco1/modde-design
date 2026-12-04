//! The floating bar on a selection (pen `eGS4e`, X-03 to X-05, X-08, X-09; rules in
//! `docs/design/menus-and-bars.md`, "Floating bars on selection"): one item or a same-kind selection shows a dark
//! bar 8 px above the selection's top edge, centred, flipped below when there is no room (X-09). It holds the most
//! used properties of that kind; the inspector keeps the full set. It hides while a button is held on the board
//! (dragging, resizing, panning, marquee) and while text is edited, when the text format bar takes its place.
//!
//! This file decides whether a bar shows, which one, and where. Each kind's buttons live in its own file and are
//! built from the parts in `parts.rs`; every click emits a `Command` through `app.dispatch` (MCP parity).
//!
//! To add a bar: add a `BarKind` variant, pick it in [`bar_kind`], and write its `contents` in a new file.

mod board_card;
mod design_frame;
mod design_text;
mod image;
mod line;
mod locked;
mod media;
mod note;
pub(crate) mod parts;
mod several;
mod shape;

use crate::app::FrankApp;
use crate::tool::Tool;
use eframe::egui::{self, Align2, Order, Rect, Ui};
use fc_core::assets::MediaKind;
use fc_core::BoardId;
use fc_core::{Id, ItemKind};

/// Gap between the selection's edge and the bar (pen: 8 px).
pub const BAR_GAP: f32 = 8.0;

/// What the bar acts on, and where it sits this frame.
pub struct BarTarget {
    pub board: BoardId,
    /// The selected items, in selection order. Empty for a selected line.
    pub items: Vec<Id>,
    /// The selected line (connector), when the selection is a line.
    pub link: Option<Id>,
    /// The bar sits under the selection (no room above, X-09); popovers then open downwards too.
    pub is_below: bool,
}

/// Which bar a selection gets (the table in `menus-and-bars.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarKind {
    /// A note (X-03).
    Note,
    /// A text or heading: the note's bar with text colour + highlight.
    Text,
    /// A rectangle, ellipse or polygon, with or without text.
    Shape,
    /// An image or GIF (X-04).
    Image,
    /// A video or audio card.
    Media,
    /// A line or connector.
    Line,
    /// A board card or board shortcut.
    BoardCard,
    /// Two or more items of different kinds, or of a kind without its own bar (X-05).
    Several,
    /// One locked item: Unlock only.
    Locked,
    /// A text layer in a Design space (X-08).
    DesignText,
    /// A frame in a Design space.
    DesignFrame,
}

/// Shows the bar for the current selection, if it gets one. Called from the canvas after the items are drawn, only
/// while the board is not locked.
pub fn show(app: &mut FrankApp, ui: &mut Ui, canvas: Rect) {
    close_popover_on_new_selection(app, ui.ctx());
    let Some(kind) = bar_kind(app, ui.ctx()) else { return };
    let Some(screen) = selection_screen_rect(app, canvas) else { return };
    if !canvas.intersects(screen) {
        return;
    }
    // ponytail: the bar's height is the kit's 40 px; a bar that grows a second row would need its measured height.
    let room_above = screen.top() - canvas.top();
    let is_below = room_above < parts::BAR_HEIGHT + BAR_GAP * 2.0;
    let target = BarTarget {
        board: app.current,
        items: app.sel.items.clone(),
        link: app.sel.link,
        is_below,
    };
    let (pivot, at) = if is_below {
        (Align2::CENTER_TOP, egui::pos2(screen.center().x, screen.bottom() + BAR_GAP))
    } else {
        (Align2::CENTER_BOTTOM, egui::pos2(screen.center().x, screen.top() - BAR_GAP))
    };
    egui::Area::new(egui::Id::unique("selection_bar"))
        .order(Order::Foreground)
        .pivot(pivot)
        .fixed_pos(at)
        .constrain_to(canvas)
        .show(ui.ctx(), |ui| {
            parts::bar_frame().show(ui, |ui| {
                ui.set_height(parts::BAR_HEIGHT - 2.0 * parts::BAR_PADDING);
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = parts::BAR_GAP_INSIDE;
                    match kind {
                        BarKind::Note => note::contents(app, ui, &target, false),
                        BarKind::Text => note::contents(app, ui, &target, true),
                        BarKind::Shape => shape::contents(app, ui, &target),
                        BarKind::Image => image::contents(app, ui, &target),
                        BarKind::Media => media::contents(app, ui, &target),
                        BarKind::Line => line::contents(app, ui, &target),
                        BarKind::BoardCard => board_card::contents(app, ui, &target),
                        BarKind::Several => several::contents(app, ui, &target),
                        BarKind::Locked => locked::contents(app, ui, &target),
                        BarKind::DesignText => design_text::contents(app, ui, &target),
                        BarKind::DesignFrame => design_frame::contents(app, ui, &target),
                    }
                });
            });
        });
}

/// The bar for the selection, or `None` when no bar shows: another tool, text being edited, a button held on the
/// board, a menu or a dialog over it, or nothing selected.
fn bar_kind(app: &FrankApp, ctx: &egui::Context) -> Option<BarKind> {
    if app.tool != Tool::Select || app.canvas.editing.is_some() || app.canvas.draw.is_in_session() {
        return None;
    }
    // ponytail: any open popup hides the bar, so a bar's own popover must stay open through its own state, not an
    // egui `Popup` (see `parts::popover`).
    if egui::Popup::is_any_open(ctx) || is_pressed_on_board(ctx) {
        return None;
    }
    if app.sel.items.is_empty() {
        return app.sel.link.map(|_| BarKind::Line);
    }
    let is_design = crate::design::is_design_board(app);
    let items: Vec<&fc_core::Item> = app.sel.items.iter().filter_map(|id| app.doc.item(*id)).collect();
    let [item] = items.as_slice() else {
        return Some(BarKind::Several);
    };
    if item.is_locked {
        return Some(BarKind::Locked);
    }
    let kind = match &item.kind {
        ItemKind::Text { .. } if is_design => BarKind::DesignText,
        ItemKind::Frame(_) if is_design => BarKind::DesignFrame,
        ItemKind::Note { .. } => BarKind::Note,
        ItemKind::Text { .. } => BarKind::Text,
        ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Polygon(_) => BarKind::Shape,
        ItemKind::Media { media: MediaKind::Image | MediaKind::Gif, .. } => BarKind::Image,
        ItemKind::Media { media: MediaKind::Video, .. } | ItemKind::Audio(_) => BarKind::Media,
        ItemKind::BoardRef { .. } | ItemKind::BoardShortcut { .. } => BarKind::BoardCard,
        _ => return None,
    };
    Some(kind)
}

/// A popover left open on one selection doesn't follow the bar to the next one.
fn close_popover_on_new_selection(app: &FrankApp, ctx: &egui::Context) {
    let id = egui::Id::unique("selection_bar_last_selection");
    let current = (app.current, app.sel.items.clone(), app.sel.link);
    let previous = ctx.data_mut(|data| data.get_temp::<(BoardId, Vec<Id>, Option<Id>)>(id));
    if previous.as_ref() != Some(&current) {
        parts::close_popover(ctx);
        ctx.data_mut(|data| data.insert_temp(id, current));
    }
}

/// A button is held and the press started under the bar's layer (dragging, resizing, panning, a marquee). A press on
/// the bar or its popovers (foreground areas) keeps the bar, so its buttons get their click and its fields their drag.
fn is_pressed_on_board(ctx: &egui::Context) -> bool {
    let Some(origin) = ctx.input(|input| input.pointer.any_down().then(|| input.pointer.press_origin()).flatten())
    else {
        return false;
    };
    ctx.layer_id_at(origin).is_none_or(|layer| layer.order != Order::Foreground)
}

/// The selection's box on screen: the selected items' boxes joined, or the selected line's end points.
fn selection_screen_rect(app: &FrankApp, canvas: Rect) -> Option<Rect> {
    let cam = app.canvas.cam;
    let boxes = app
        .sel
        .items
        .iter()
        .filter_map(|id| app.doc.item(*id))
        .map(|item| app.doc.transform_at(item, app.time).aabb())
        .map(|aabb| Rect::from_two_pos(cam.to_screen(canvas, aabb.min), cam.to_screen(canvas, aabb.max)));
    if let Some(joined) = boxes.reduce(|a, b| a.union(b)) {
        return Some(joined);
    }
    let link = app.doc.links.iter().find(|link| Some(link.id) == app.sel.link)?;
    let items_by_id = super::links::items_by_id(&app.doc);
    let points = super::links::path(&app.doc, link, &items_by_id, app.time)?;
    points.into_iter().map(|point| Rect::from_center_size(cam.to_screen(canvas, point), egui::Vec2::ZERO)).reduce(|a, b| a.union(b))
}
