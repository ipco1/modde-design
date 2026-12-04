//! Handles of the selection. One selected item has four resize corners and four edge handles (the pen's eight), a
//! rotate knob above and a connect port on the right. An edge handle changes one side; a card whose height follows
//! its content (a note, a wall) has only the left and right ones. Two or more items get a box around them with four
//! corners that scale them together (DR4.4.1). Their positions are shared by the overlay that paints them and the
//! drag that grabs them. Locked items have no resize or rotate handles (DR4.8).

use super::camera::Camera;
use super::cards::is_wall_item;
use crate::app::FrankApp;
use crate::theme;
use crate::tool::Tool;
use super::paint::knob_fill;
use eframe::egui::{Color32, CursorIcon, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, vec2};
use fc_core::place::{ResizeRule, resize_rule};
use fc_core::{Aabb, Id, Item, Transform, V2, v2};
use std::collections::HashSet;

/// Handle radius (screen points).
pub const HANDLE_RADIUS: f32 = 6.0;
/// A press this far outside a handle's radius still grabs it (screen points).
pub const HANDLE_GRAB_SLOP: f32 = 3.0;
/// Distance of the rotate knob above the top edge, and of the connect port right of the right edge (screen points).
const ROTATE_OFFSET: f32 = 26.0;
const PORT_OFFSET: f32 = 18.0;
/// Half-length of the plus drawn in the connect port (screen points).
const PORT_PLUS: f32 = 3.5;
/// Gap between a multi-selection and the box drawn around it (screen points).
const SELECTION_BOX_MARGIN: f32 = 4.0;
/// Side of a corner handle (screen points): the pen's 8 pt squares.
const CORNER_SIDE: f32 = 8.0;
/// Edge handles need the item to be at least this big on screen both ways: a shorter side would put its handle on
/// its corners' handles, and a thinner item would put the handle over the middle that a drag moves it by.
pub(crate) const MIN_EDGE_HANDLE_SIDE: f32 = 28.0;
/// Side of a Design handle (screen points): the kit's `Canvas/Selection` handles are 6 pt squares (Draft's are 8).
pub(crate) const DESIGN_HANDLE_SIDE: f32 = 6.0;
/// What each corner handle resizes by, in [`Handles::corners`] order (the sign `Drag::Resize` reads: per axis -1 the
/// left or top side, 1 the right or bottom, 0 an axis that stays).
const CORNER_SIGNS: [V2; 4] = [v2(-1.0, -1.0), v2(1.0, -1.0), v2(1.0, 1.0), v2(-1.0, 1.0)];
/// The same for the edge handles, in [`Handles::edges`] order: top, right, bottom, left.
const EDGE_SIGNS: [V2; 4] = [v2(0.0, -1.0), v2(1.0, 0.0), v2(0.0, 1.0), v2(-1.0, 0.0)];
/// Opacity of the selection blue inside a multi-selection's box.
const SELECTION_BOX_FILL: f32 = 0.06;
/// The "4 items" tag above a multi-selection: height, padding, text size and gap above the box (screen points).
const COUNT_TAG_HEIGHT: f32 = 20.0;
const COUNT_TAG_PAD: f32 = 6.0;
const COUNT_TAG_GAP: f32 = 4.0;

/// Screen positions of an item's handles.
#[derive(Clone, Copy)]
pub struct Handles {
    /// Top-left, top-right, bottom-right, bottom-left.
    pub corners: [Pos2; 4],
    /// The middle of the top, right, bottom and left sides.
    pub edges: [Pos2; 4],
    pub rotate: Pos2,
    /// Where the rotate knob's stem meets the item.
    pub rotate_base: Pos2,
    pub port: Pos2,
}

pub fn handles(transform: &Transform, cam: &Camera, rect: Rect) -> Handles {
    let scale = (cam.zoom * transform.scale).max(1e-4);
    let half = transform.size * 0.5;
    let to_screen = |local: V2| cam.to_screen(rect, transform.local_to_world(local));
    let corners = transform.corners().map(|corner| cam.to_screen(rect, corner));
    Handles {
        corners,
        edges: std::array::from_fn(|side| corners[side].lerp(corners[(side + 1) % 4], 0.5)),
        rotate: to_screen(v2(0.0, -half.y - ROTATE_OFFSET / scale)),
        rotate_base: to_screen(v2(0.0, -half.y)),
        port: to_screen(v2(half.x + PORT_OFFSET / scale, 0.0)),
    }
}

/// Walls and stacked cards stay upright (the wall layout resets rotation), and locked items stay as they are.
pub fn is_rotatable(item: &Item) -> bool {
    !is_wall_item(item) && item.parent.is_none() && !item.is_locked
}

/// Stacked cards take the wall's width, so they have no resize handles; locked items keep their size.
pub fn is_resizable(item: &Item) -> bool {
    item.parent.is_none() && !item.is_locked
}

/// The resize handles of `item` and the sign each resizes by: its four corners, and the middle of every side long
/// enough for one. A card whose height follows its content has no top or bottom handle.
pub fn resize_handles(item: &Item, handles: Handles) -> impl Iterator<Item = (Pos2, V2)> {
    let rule = resize_rule(&item.kind);
    let corners = handles.corners.into_iter().zip(CORNER_SIGNS);
    let width = handles.corners[0].distance(handles.corners[1]);
    let height = handles.corners[1].distance(handles.corners[2]);
    let is_big_enough = width >= MIN_EDGE_HANDLE_SIDE && height >= MIN_EDGE_HANDLE_SIDE;
    let edges = (0..4).filter_map(move |side| {
        let sign = EDGE_SIGNS[side];
        let is_height_free = !(rule == ResizeRule::WidthOnly && sign.x == 0.0);
        (is_big_enough && is_height_free).then_some((handles.edges[side], sign))
    });
    corners.chain(edges)
}

/// The resize handle of the single selected item that the screen point `screen` is on, with the sign it resizes by,
/// in a Draft board with the Select tool. A design space has its own (`design::handles`).
pub fn resize_grab_at(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<(Id, V2)> {
    let is_single = app.sel.items.len() == 1 && app.tool == Tool::Select && app.canvas.editing.is_none();
    if !is_single || crate::design::is_design_board(app) {
        return None;
    }
    let id = app.sel.single()?;
    let item = app.doc.item(id)?;
    if !is_resizable(item) {
        return None;
    }
    let transform = app.doc.transform_at(item, app.time);
    let handles = handles(&transform, &app.canvas.cam, rect);
    let (_, sign) = resize_handles(item, handles).find(|(position, _)| is_over_handle(*position, screen))?;
    Some((id, sign))
}

/// Whether the screen point `screen` grabs the handle at `handle`.
pub fn is_over_handle(handle: Pos2, screen: Pos2) -> bool {
    handle.distance(screen) <= HANDLE_RADIUS + HANDLE_GRAB_SLOP
}

/// The cursor over a resize handle, turned with the item's rotation (the same four cursors as a design layer's).
pub fn resize_cursor(app: &FrankApp, id: Id, sign: V2) -> CursorIcon {
    crate::design::handles::cursor(app, id, crate::design::handles::Grab::Resize(sign))
}

/// Angle of a direction, in radians.
pub fn angle(direction: V2) -> f32 {
    direction.y.atan2(direction.x)
}

/// The world box around a selection of two or more items, while the Select tool is active and nothing is edited.
pub fn selection_box(app: &FrankApp) -> Option<Aabb> {
    if app.sel.items.len() < 2 || app.tool != Tool::Select || app.canvas.editing.is_some() {
        return None;
    }
    let selected: HashSet<_> = app.sel.items.iter().copied().collect();
    let mut boxes = app
        .doc
        .items
        .iter()
        .filter(|item| selected.contains(&item.id))
        .map(|item| app.doc.transform_at(item, app.time).aabb());
    let first = boxes.next()?;
    Some(boxes.fold(first, |bounds, other| Aabb { min: bounds.min.min(other.min), max: bounds.max.max(other.max) }))
}

/// Screen corners of the box around the multi-selection (top-left, top-right, bottom-right, bottom-left), a few
/// points outside the items.
pub fn selection_corners(app: &FrankApp, bounds: Aabb, rect: Rect) -> [Pos2; 4] {
    let cam = app.canvas.cam;
    let outer = Rect::from_two_pos(cam.to_screen(rect, bounds.min), cam.to_screen(rect, bounds.max))
        .expand(SELECTION_BOX_MARGIN);
    [outer.left_top(), outer.right_top(), outer.right_bottom(), outer.left_bottom()]
}

/// The world corners of `bounds` in the same order as [`selection_corners`].
pub fn world_corners(bounds: Aabb) -> [V2; 4] {
    [bounds.min, v2(bounds.max.x, bounds.min.y), bounds.max, v2(bounds.min.x, bounds.max.y)]
}

pub(super) fn scale_corners(
    app: &FrankApp,
    bounds: Aabb,
    anchor: V2,
    rect: Rect,
) -> impl Iterator<Item = Pos2> {
    world_corners(bounds).into_iter().zip(selection_corners(app, bounds, rect))
        .filter_map(move |(world, screen)| (world != anchor).then_some(screen))
}

/// Paints the handles of the selection, while the Select tool is active and nothing is being edited.
pub fn paint(app: &FrankApp, painter: &Painter, rect: Rect) {
    if app.tool == Tool::Scale {
        if let Some(selection) = crate::design::scale::selection(app) {
            let pivot = app.design_ui.scale.pivot(selection.bounds);
            let outer = selection_corners(app, selection.bounds, rect);
            let outline = Rect::from_two_pos(outer[0], outer[2]);
            let ink = theme::selection_box();
            painter.rect_stroke(outline, 0.0, Stroke::new(1.0, ink), StrokeKind::Middle);
            for corner in scale_corners(app, selection.bounds, pivot, rect) {
                paint_corner(painter, corner);
            }
            painter.circle(app.canvas.cam.to_screen(rect, pivot), 3.0, knob_fill(), Stroke::new(1.0, ink));
        }
        return;
    }
    if let Some(bounds) = selection_box(app) {
        paint_selection_box(app, painter, rect, bounds);
        return;
    }
    if crate::design::handles::paint(app, painter, rect) {
        return;
    }
    let (Some(id), Tool::Select, None) = (app.sel.single(), app.tool, app.canvas.editing) else { return };
    let Some(item) = app.doc.item(id) else { return };
    let transform = app.doc.transform_at(item, app.time);
    let handles = handles(&transform, &app.canvas.cam, rect);
    let blue = theme::selection_box();
    if is_rotatable(item) {
        painter.line_segment([handles.rotate_base, handles.rotate], Stroke::new(1.0, blue));
        painter.circle(handles.rotate, HANDLE_RADIUS * 0.8, knob_fill(), Stroke::new(1.0, blue));
    }
    if is_resizable(item) {
        for (position, _) in resize_handles(item, handles) {
            paint_corner(painter, position);
        }
    }
    // Connect port: blue disc with a white plus.
    let port = handles.port;
    let white = Stroke::new(1.5, knob_fill());
    painter.circle(port, HANDLE_RADIUS + 1.0, blue, white);
    painter.line_segment([port - vec2(PORT_PLUS, 0.0), port + vec2(PORT_PLUS, 0.0)], white);
    painter.line_segment([port - vec2(0.0, PORT_PLUS), port + vec2(0.0, PORT_PLUS)], white);
}

/// The box around a multi-selection (the pen's `SelectionOverlay` multiple): a light blue fill, a corner handle at
/// each corner that scales the selection, and a tag above it with the number of items.
fn paint_selection_box(app: &FrankApp, painter: &Painter, rect: Rect, bounds: Aabb) {
    let corners = selection_corners(app, bounds, rect);
    let outline = Rect::from_two_pos(corners[0], corners[2]);
    let blue = theme::selection_box();
    painter.rect(outline, 0.0, blue.gamma_multiply(SELECTION_BOX_FILL), Stroke::new(1.0, blue), StrokeKind::Middle);
    paint_count_tag(painter, outline, app.sel.items.len());
    for corner in corners {
        paint_corner(painter, corner);
    }
}

/// "4 items" on an accent tag centred above the selection box.
fn paint_count_tag(painter: &Painter, outline: Rect, count: usize) {
    // ponytail: one short string per frame while two or more items are selected; cache it if that ever shows.
    let text = format!("{count} items");
    let galley = painter.layout_no_wrap(text, theme::semibold(theme::UI_XS), theme::text_on_accent());
    let size = Vec2::new(galley.size().x + COUNT_TAG_PAD * 2.0, COUNT_TAG_HEIGHT);
    let tag = Rect::from_center_size(
        Pos2::new(outline.center().x, outline.top() - COUNT_TAG_GAP - size.y * 0.5),
        size,
    );
    // The accent, not the selection blue: white text on #0D99FF is under 4.5:1.
    painter.rect_filled(tag, theme::RADIUS_SM, theme::accent());
    painter.galley(tag.center() - galley.size() * 0.5, galley, theme::text_on_accent());
}

/// One Design handle (a corner or the middle of a side): the kit's 6 pt white square with a 1 pt outline in the
/// selection colour of the layer (blue, violet for a component).
pub(crate) fn paint_design_handle(painter: &Painter, position: Pos2, outline: Color32) {
    let square = Rect::from_center_size(position, Vec2::splat(DESIGN_HANDLE_SIDE));
    painter.rect(square, 0.0, knob_fill(), Stroke::new(1.0, outline), StrokeKind::Inside);
}

/// One corner handle: the pen's 8 pt white square with a selection-blue outline.
pub(crate) fn paint_corner(painter: &Painter, corner: Pos2) {
    let square = Rect::from_center_size(corner, Vec2::splat(CORNER_SIDE));
    painter.rect(square, 1.0, knob_fill(), Stroke::new(1.0, theme::selection_box()), StrokeKind::Middle);
}
