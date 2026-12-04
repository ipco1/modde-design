//! The handles of one selected layer in a design space, after Figma and the kit's `Canvas/Selection` (`QrfAc`):
//! eight 6 pt squares, four corners and the middle of four sides, that resize (the edges are grabbed anywhere along
//! them), rotation just outside each corner, the cursor that says which, and the size label under the selection
//! ("325 × 188", kit G-03). Handles, outline and label are violet for a component or an instance and blue for the
//! rest. No rotate knob and no connect port, which are the mood board's.
//!
//! A rectangle, frame or image also has a round handle inside each corner that sets its corner radius (C2.1): drag
//! one to round all four corners, Alt-drag to round that corner alone.
//!
//! The drag itself is the canvas's (`canvas/drag.rs`): Shift keeps the ratio, Alt resizes from the centre.

use super::is_design_board;
use crate::app::FrankApp;
use crate::canvas::Camera;
use crate::canvas::handles::{
    HANDLE_GRAB_SLOP, HANDLE_RADIUS, MIN_EDGE_HANDLE_SIDE, is_resizable, is_rotatable, paint_design_handle,
};
use crate::theme;
use crate::tool::Tool;
use eframe::egui::{Color32, CursorIcon, Painter, Pos2, Rect, Stroke, Vec2, pos2};
use fc_core::corners::{CornerRadii, CornerRadiiUpdate, radii_of, takes_corner_radii};
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::spec::NumberValue;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use fc_core::{Command, Id, Item, ItemKind, Transform, V2, v2};

/// How far either side of an edge a press grabs it (screen points).
const EDGE_GRAB: f32 = 4.0;
/// How far outside a corner the press rotates instead of resizing (screen points).
const ROTATE_ZONE: f32 = 20.0;
/// The size label under the selection: gap below it, height and text inset (screen points); the kit's label sits
/// 8 pt under the box, 18 pt high, with 4 pt either side of the text.
pub(super) const SIZE_LABEL_GAP: f32 = 8.0;
pub(super) const SIZE_LABEL_HEIGHT: f32 = 18.0;
const SIZE_LABEL_PADDING: f32 = 4.0;
/// A radius handle sits at least this far in from its corner along both axes, so it never covers the resize
/// handle (screen points).
const RADIUS_HANDLE_MIN_INSET: f32 = 14.0;
/// Radius of the round handle, and how far outside it a press still grabs it (screen points).
const RADIUS_HANDLE_SIZE: f32 = 4.0;
const RADIUS_HANDLE_SLOP: f32 = 3.0;
/// A layer smaller than this on screen, in either direction, shows no radius handles (screen points).
const RADIUS_HANDLE_MIN_BOX: f32 = 48.0;
/// Which way each corner is from the centre, in the order of [`CornerRadii::to_array`].
const CORNER_DIRECTIONS: [V2; 4] = [V2 { x: -1.0, y: -1.0 }, V2 { x: 1.0, y: -1.0 }, V2 { x: 1.0, y: 1.0 }, V2 { x: -1.0, y: 1.0 }];

/// What a press near the selected layer grabs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    /// Resize from a corner or an edge: per axis -1 is the left or top side, 1 the right or bottom, 0 an axis
    /// the drag leaves alone.
    Resize(V2),
    Rotate,
    /// The radius handle of a corner, as an index into [`CornerRadii::to_array`].
    Radius(usize),
}

/// The handle of the single selected layer under the screen point `screen`, with the Select tool.
pub fn grab_at(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<(Id, Grab)> {
    if !shows_handles(app) {
        return None;
    }
    let id = app.sel.single()?;
    let item = app.doc.item(id)?;
    let transform = app.doc.transform_at(item, app.time);
    let handle = grab(&transform, &app.canvas.cam, rect, screen, is_resizable(item), is_rotatable(item));
    if let Some(grab) = handle {
        return Some((id, grab));
    }
    let corner = radius_handle_at(item, &transform, &app.canvas.cam, rect, screen)?;
    Some((id, Grab::Radius(corner)))
}

/// The cursor over a handle, turned with the layer's rotation.
pub fn cursor(app: &FrankApp, id: Id, grab: Grab) -> CursorIcon {
    if matches!(grab, Grab::Radius(_)) {
        return CursorIcon::PointingHand;
    }
    let Grab::Resize(sign) = grab else { return CursorIcon::Crosshair };
    let rotation = app.doc.item(id).map_or(0.0, |item| item.transform.rotation);
    let direction = sign.rotate(rotation);
    // The direction's angle folded to 0..180°, in four 45° sectors around the four resize cursors.
    let degrees = direction.y.atan2(direction.x).to_degrees().rem_euclid(180.0);
    let sector = ((degrees + 22.5) / 45.0).floor() as i32 % 4;
    match sector {
        0 => CursorIcon::ResizeHorizontal,
        1 => CursorIcon::ResizeNwSe,
        2 => CursorIcon::ResizeVertical,
        _ => CursorIcon::ResizeNeSw,
    }
}

/// Paints the handles, the radius handles and the size label of the single selected layer. Returns whether it did
/// (the canvas's own handles are then skipped).
pub fn paint(app: &FrankApp, painter: &Painter, rect: Rect) -> bool {
    if !shows_handles(app) {
        return false;
    }
    let Some(item) = app.sel.single().and_then(|id| app.doc.item(id)) else { return false };
    let transform = app.doc.transform_at(item, app.time);
    let cam = app.canvas.cam;
    let corners = transform.corners().map(|corner| cam.to_screen(rect, corner));
    let ink = super::components::selection_color(item);
    if is_resizable(item) {
        for position in handle_positions(&corners) {
            paint_design_handle(painter, position, ink);
        }
    }
    paint_size_label(painter, &corners, transform.size * transform.scale, ink);
    if let Some(handles) = radius_handles(item, &transform, &cam, rect) {
        // The round radius handles are Design's own (the kit has none): the same white fill and 1 pt outline.
        let stroke = Stroke::new(1.0, ink);
        for handle in handles {
            painter.circle(handle, RADIUS_HANDLE_SIZE, crate::canvas::paint::knob_fill(), stroke);
        }
    }
    true
}

/// Where the resize handles are on screen: the four corners, then the middle of each side when the layer is
/// big enough on screen for them not to crowd the corners (the kit shows eight).
pub(super) fn handle_positions(corners: &[Pos2; 4]) -> Vec<Pos2> {
    let mut positions = corners.to_vec();
    let width = corners[0].distance(corners[1]);
    let height = corners[1].distance(corners[2]);
    if width >= MIN_EDGE_HANDLE_SIDE && height >= MIN_EDGE_HANDLE_SIDE {
        positions.extend((0..4).map(|side| corners[side].lerp(corners[(side + 1) % 4], 0.5)));
    }
    positions
}

/// Where the four radius handles are on screen, in the order of [`CornerRadii::to_array`]; `None` for a layer
/// without corners to round, a locked or tiny one. A handle sits where the corner's arc begins, but never nearer
/// than [`RADIUS_HANDLE_MIN_INSET`] to the corner.
fn radius_handles(item: &Item, transform: &Transform, cam: &Camera, rect: Rect) -> Option<[Pos2; 4]> {
    let is_region = matches!(&item.kind, ItemKind::Frame(frame) if !frame.role.is_artboard());
    if item.is_locked || is_region || !takes_corner_radii(&item.kind) {
        return None;
    }
    let scale = (cam.zoom * transform.scale).max(1e-4);
    let on_screen = transform.size * scale;
    if on_screen.x.min(on_screen.y) < RADIUS_HANDLE_MIN_BOX {
        return None;
    }
    let half = transform.size * 0.5;
    let radii = radii_of(item).fitted(transform.size).to_array();
    Some(std::array::from_fn(|corner| {
        let inset = radii[corner].max(RADIUS_HANDLE_MIN_INSET / scale).min(half.x.min(half.y));
        let direction = CORNER_DIRECTIONS[corner];
        let local = v2(direction.x * (half.x - inset), direction.y * (half.y - inset));
        cam.to_screen(rect, transform.local_to_world(local))
    }))
}

/// The corner whose radius handle is under `screen`.
fn radius_handle_at(item: &Item, transform: &Transform, cam: &Camera, rect: Rect, screen: Pos2) -> Option<usize> {
    let handles = radius_handles(item, transform, cam, rect)?;
    let reach = RADIUS_HANDLE_SIZE + RADIUS_HANDLE_SLOP;
    handles.iter().position(|handle| handle.distance(screen) <= reach)
}

/// Sets the radius while a radius handle is dragged from `grabbed` to `point`: the handle moving toward the centre
/// along both axes grows the radius. Without `rounds_one_corner` every corner gets the new radius, else only
/// `corner`. `original` is the layer's radii when the drag began, so the pointer's whole path counts.
pub fn drag_radius(
    app: &mut FrankApp,
    id: Id,
    corner: usize,
    original: CornerRadii,
    (grabbed, point): (V2, V2),
    rounds_one_corner: bool,
) {
    let Some(item) = app.doc.item(id) else { return };
    let transform = app.doc.transform_at(item, app.time);
    let inward = CORNER_DIRECTIONS[corner] * -1.0;
    let moved = transform.world_to_local(point) - transform.world_to_local(grabbed);
    let progress = (moved.x * inward.x + moved.y * inward.y) * 0.5;
    let widest = transform.size.x.min(transform.size.y) * 0.5;
    let radius = (original.to_array()[corner] + progress).clamp(0.0, widest).round();
    let now = radii_of(item);
    let props = if rounds_one_corner {
        if now.to_array()[corner] == radius {
            return;
        }
        let mut change = CornerRadiiUpdate::default();
        let slot = match corner {
            0 => &mut change.top_left,
            1 => &mut change.top_right,
            2 => &mut change.bottom_right,
            _ => &mut change.bottom_left,
        };
        *slot = Some(radius);
        NodeProps { corner_radii: Some(change), ..Default::default() }
    } else {
        if now == CornerRadii::uniform(radius) {
            return;
        }
        NodeProps { radius: Some(NumberValue::Number(radius)), ..Default::default() }
    };
    let ops = vec![DesignOp::Update(UpdateOp { node: NodeRef::Id(id), props })];
    crate::canvas::emit(app, Command::Design(DesignCommand::Apply(DesignApply { board: app.current, ops })));
}

/// Whether one layer's design handles show: a design space, the Select tool, nothing edited.
fn shows_handles(app: &FrankApp) -> bool {
    is_design_board(app) && app.tool == Tool::Select && app.canvas.editing.is_none() && app.sel.items.len() == 1
}

/// What a press at `screen` grabs on a layer placed by `transform`. Measured in the layer's own axes, in screen
/// points, so a rotated layer's edges are found along its sides. On a small layer the grab reaches less far inside
/// it, so a press in its middle still moves it.
fn grab(
    transform: &Transform,
    cam: &Camera,
    rect: Rect,
    screen: Pos2,
    can_resize: bool,
    can_rotate: bool,
) -> Option<Grab> {
    let scale = cam.zoom * transform.scale;
    let local = transform.world_to_local(cam.to_world(rect, screen)) * scale;
    let half = transform.size * 0.5 * scale;
    // How far outside each pair of edges the press is (negative inside).
    let outside_x = local.x.abs() - half.x;
    let outside_y = local.y.abs() - half.y;
    let inner_x = EDGE_GRAB.min(half.x * 0.25);
    let inner_y = EDGE_GRAB.min(half.y * 0.25);
    let corner_reach = HANDLE_RADIUS + HANDLE_GRAB_SLOP;
    let sign = v2(local.x.signum(), local.y.signum());
    let is_near_x = |reach: f32| (-inner_x..=reach).contains(&outside_x);
    let is_near_y = |reach: f32| (-inner_y..=reach).contains(&outside_y);
    if can_resize {
        if is_near_x(corner_reach) && is_near_y(corner_reach) {
            return Some(Grab::Resize(sign));
        }
        if is_near_x(EDGE_GRAB) && outside_y < -inner_y {
            return Some(Grab::Resize(v2(sign.x, 0.0)));
        }
        if is_near_y(EDGE_GRAB) && outside_x < -inner_x {
            return Some(Grab::Resize(v2(0.0, sign.y)));
        }
    }
    let is_past_corner = outside_x > -inner_x && outside_y > -inner_y && (outside_x > 0.0 || outside_y > 0.0);
    let corner_distance = v2(outside_x.max(0.0), outside_y.max(0.0)).length();
    if can_rotate && is_past_corner && corner_distance <= ROTATE_ZONE {
        return Some(Grab::Rotate);
    }
    None
}

/// The size label's box: centred under the layer's box on screen, `text_width` wide inside its padding.
pub(super) fn size_label_rect(corners: &[Pos2; 4], text_width: f32) -> Rect {
    let left = corners.iter().map(|corner| corner.x).fold(f32::INFINITY, f32::min);
    let right = corners.iter().map(|corner| corner.x).fold(f32::NEG_INFINITY, f32::max);
    let bottom = corners.iter().map(|corner| corner.y).fold(f32::NEG_INFINITY, f32::max);
    let size = Vec2::new(text_width + SIZE_LABEL_PADDING * 2.0, SIZE_LABEL_HEIGHT);
    Rect::from_center_size(pos2((left + right) * 0.5, bottom + SIZE_LABEL_GAP + SIZE_LABEL_HEIGHT * 0.5), size)
}

/// What the size label is filled with: the selection colour of `ink`, darkened as far as white text needs.
// ponytail: differs from the kit because the kit's fill under white text fails 4.5:1 (blue #0D99FF is 3:1,
// violet #9747FF 4.5:1, dark violet #A866FF 3.5:1); `theme::label_fill` darkens it only that far.
pub(super) fn size_label_fill(ink: Color32) -> Color32 {
    theme::label_fill(ink)
}

/// "W × H" on a label centred under the layer's box, filled in the layer's selection colour (kit `Size label`).
fn paint_size_label(painter: &Painter, corners: &[Pos2; 4], size: V2, ink: Color32) {
    // ponytail: one short string per frame while one layer is selected, as the count tag does; cache it if that
    // ever shows in a profile.
    let text = format!("{} × {}", number(size.x), number(size.y));
    let galley = painter.layout_no_wrap(text, theme::medium(theme::UI_XS), theme::text_on_accent());
    let label = size_label_rect(corners, galley.size().x);
    painter.rect_filled(label, theme::RADIUS_XS, size_label_fill(ink));
    painter.galley(label.center() - galley.size() * 0.5, galley, theme::text_on_accent());
}

/// A size as Figma shows it: whole numbers without decimals, others with one.
pub(crate) fn number(value: f32) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 { format!("{rounded:.0}") } else { format!("{rounded:.1}") }
}

/// The handle of the multi-selection's box (`bounds`) under `screen` in a design space: its corners and edges
/// resize it freely, just outside a corner rotates it, as for one layer.
pub fn group_grab_at(app: &FrankApp, bounds: fc_core::Aabb, screen: Pos2, rect: Rect) -> Option<Grab> {
    if !is_design_board(app) || app.tool != Tool::Select || app.canvas.editing.is_some() {
        return None;
    }
    let size = bounds.max - bounds.min;
    let transform = Transform::new((bounds.min + bounds.max) * 0.5, size);
    grab(&transform, &app.canvas.cam, rect, screen, true, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    fn layer() -> Transform {
        Transform { pos: v2(0.0, 0.0), size: v2(200.0, 100.0), rotation: 0.0, scale: 1.0, opacity: 1.0 }
    }

    fn grab_at_world(world: V2) -> Option<Grab> {
        let cam = Camera { offset: vec2(400.0, 300.0), zoom: 1.0 };
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        let screen = cam.to_screen(rect, world);
        grab(&layer(), &cam, rect, screen, true, true)
    }

    #[test]
    fn corners_and_edges_resize_and_just_outside_a_corner_rotates() {
        assert_eq!(grab_at_world(v2(100.0, 50.0)), Some(Grab::Resize(v2(1.0, 1.0))));
        assert_eq!(grab_at_world(v2(-101.0, 0.0)), Some(Grab::Resize(v2(-1.0, 0.0))));
        assert_eq!(grab_at_world(v2(20.0, -52.0)), Some(Grab::Resize(v2(0.0, -1.0))));
        assert_eq!(grab_at_world(v2(112.0, 62.0)), Some(Grab::Rotate));
        assert_eq!(grab_at_world(v2(0.0, 0.0)), None, "the middle moves the layer");
        assert_eq!(grab_at_world(v2(160.0, 0.0)), None, "far from the edge");
    }

    #[test]
    fn a_layer_shows_the_kits_eight_handles_and_a_small_one_only_its_corners() {
        let square = |side: f32| [pos2(0.0, 0.0), pos2(side, 0.0), pos2(side, side), pos2(0.0, side)];
        let big = handle_positions(&square(100.0));
        assert_eq!(big.len(), 8);
        assert_eq!(big[4], pos2(50.0, 0.0), "top middle first");
        assert_eq!(big[7], pos2(0.0, 50.0), "left middle last");
        assert_eq!(handle_positions(&square(20.0)).len(), 4);
    }

    #[test]
    fn the_size_label_sits_8_below_the_box_and_is_18_high() {
        let corners = [pos2(100.0, 100.0), pos2(200.0, 100.0), pos2(200.0, 200.0), pos2(100.0, 200.0)];
        let label = size_label_rect(&corners, 40.0);
        assert_eq!(label.top(), 208.0);
        assert_eq!(label.height(), 18.0);
        assert_eq!(label.width(), 48.0);
        assert_eq!(label.center().x, 150.0);
    }

    #[test]
    fn the_size_label_keeps_white_text_at_4_5_to_1_in_both_themes_and_both_kinds() {
        let ctx = eframe::egui::Context::default();
        for mode in [theme::ThemeMode::Light, theme::ThemeMode::Dark] {
            theme::set_mode(&ctx, mode);
            for ink in [theme::selection_box(), theme::selection_component()] {
                let fill = size_label_fill(ink);
                assert!(theme::contrast_ratio(theme::text_on_accent(), fill) >= theme::MIN_TEXT_CONTRAST);
                // Still the kit's hue, only darker: red never outgrows the kit's.
                assert!(fill.r() <= ink.r() && fill.g() <= ink.g() && fill.b() <= ink.b());
            }
        }
    }

    #[test]
    fn the_dark_component_colour_is_the_kits() {
        let ctx = eframe::egui::Context::default();
        theme::set_mode(&ctx, theme::ThemeMode::Dark);
        assert_eq!(theme::selection_component(), Color32::from_rgb(0xA8, 0x66, 0xFF));
        theme::set_mode(&ctx, theme::ThemeMode::Light);
        assert_eq!(theme::selection_component(), Color32::from_rgb(0x97, 0x47, 0xFF));
    }

    #[test]
    fn sizes_show_whole_numbers_without_decimals() {
        assert_eq!(number(325.0), "325");
        assert_eq!(number(187.96), "188");
        assert_eq!(number(12.25), "12.3");
    }
}
