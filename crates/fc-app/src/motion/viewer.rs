//! The viewer (MO4): the open composition's frame drawn at the playhead with Design's own cards, from the posed copy
//! of the board, with the Motion toolbar floating at its top and the transport right below (`bars.rs`).
//!
//! Editing in place (MO4.2): a click selects a layer (the frame's direct child under the pointer; a second click on
//! a selected one goes one level deeper), a drag moves the selection and on release writes position keys when
//! recording is on or the position is animated, else moves the design (`edit::move_nodes`). The Rotate tool turns
//! the selection the same way. A single selected layer shows Design's eight handles: a drag scales it around its
//! anchor and Ctrl (⌘) resizes it (`handles.rs`); the Anchor tool (Y) moves the anchor (`anchor_tool.rs`). The
//! Rectangle, Ellipse, Polygon, Star and Text tools add a layer to the frame at the click, starting at the
//! playhead; the Line tool draws one with a drag and the Pen (G) clicks points (`create_tools.rs`). Holding a
//! tool's key keeps the tool only while it is down (`held_tool.rs`). The selected layers show their motion path with its points and handles (MO4.6,
//! `path.rs`): dragging a handle bends the path, double-clicking a point straightens it. With recording on, a red
//! border and a "Recording" pill say so (pen M-05).
//!
//! Track mattes (MO8.9) come from a picture `matte_preview.rs` renders; a matte source isn't drawn, and selecting a
//! matted layer or its source shows the source as a dashed outline. A selected layer with a parent (MO8.10) shows a
//! dashed line to it (pen `Motion · MOA10 + MOA11`, Viewer); chips at the frame's corner name its switches
//! (`switch_chips.rs`).

use super::{MotionTool, anchor_tool, bars, create_tools, edit, handles, held_tool, motion_pen, onion, path, view_aids};
use crate::app::FrankApp;
use crate::canvas::camera::Camera;
use crate::canvas::cards::{self, CardPaint, CardView};
use crate::canvas::paint::{Fonts, Geo};
use crate::theme;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};
use fc_core::motion::composition::{KeyValue, Property};
use fc_core::{Id, V2, v2};
use std::collections::{HashMap, HashSet};

/// Room around the frame when the viewer fits it (points).
const FIT_MARGIN: f32 = 48.0;
const MIN_ZOOM: f32 = 0.02;
const MAX_ZOOM: f32 = 32.0;
/// One wheel notch with Ctrl, or one click of the Zoom tool, zooms by this.
const ZOOM_STEP: f32 = 1.25;
/// The transport strip under the viewer (points).
pub const TRANSPORT_HEIGHT: f32 = 40.0;
/// The recording border (points) and its pill.
const RECORDING_BORDER: f32 = 2.0;
const PILL_HEIGHT: f32 = 24.0;
const PILL_PADDING: f32 = 10.0;
/// A press that moves less than this is a click, not a drag (points).
const DRAG_THRESHOLD: f32 = 3.0;
/// Size of a layer the Rectangle, Ellipse or Text tool adds with a click (world units).
const NEW_LAYER_SIZE: f32 = 120.0;
/// The dashes of a matte source's outline and a parent link, and the dot on the parent (points).
const LINK_DASH: f32 = 4.0;
const LINK_GAP: f32 = 3.0;
const LINK_DOT_RADIUS: f32 = 3.0;

/// The viewer's view state.
#[derive(Default)]
pub struct ViewerState {
    pub cam: Camera,
    pub fit_requested: bool,
    /// The viewer's rect last frame.
    pub rect: super::LastRect,
    pub drag: Option<ViewerDrag>,
    /// The frame's items in draw order, for the open board's revision (indexes into `doc.items`).
    members: Option<Members>,
    /// Space is held over the viewer: a drag pans, whatever the tool.
    pub is_space_panning: bool,
    /// The Rectangle, Ellipse or Text tool, until its click adds the layer.
    pub create_tool: CreateTool,
    /// The keys held this frame, for drags that read Shift, Alt and Ctrl (⌘).
    pub modifiers: egui::Modifiers,
    /// The tool-key rule: a tool picked by a held key lasts while the key is down.
    pub held_tool: held_tool::HeldTool,
    /// The view aids (MO4.3.1, MO4.4, MO4.5, MO2.5): preview resolution, safe areas, grid, rulers, onion skin...
    pub aids: fc_core::motion::viewer_view::ViewerAids,
    /// The posed copies the onion skin draws (`onion.rs`).
    pub onion: onion::OnionCache,
    /// The path the Motion pen is drawing (`motion_pen.rs`).
    pub pen: motion_pen::PenState,
    /// The points of the path the Pen tool is drawing (`create_tools.rs`).
    pub pen_draft: create_tools::PenDraft,
    /// The share of full resolution the last frame was drawn at (0 before the first one).
    pub preview_scale: f32,
}

struct Members {
    revision: u64,
    frame: Id,
    order: Vec<usize>,
}

/// A drag in the viewer.
#[derive(Clone, Debug)]
pub enum ViewerDrag {
    /// Moving the selected layers: where it started (world) and how far it went.
    Move { nodes: Vec<Id>, moved: Vec<usize>, delta: V2 },
    /// Turning the selected layers around their centres (radians so far).
    Rotate { nodes: Vec<Id>, start: V2, center: V2, angle: f32 },
    /// Bending a motion path by one of its handles.
    Path(path::PathDrag),
    /// Scaling or resizing the selected layer by one of its handles.
    Handle(handles::HandleDrag),
    /// Moving the selected layer's anchor point.
    Anchor(anchor_tool::AnchorDrag),
    /// Drawing a line with the Line tool, from where the drag started to where it is (world).
    Line { start: V2, end: V2 },
    Pan,
}

/// The tools a click in the viewer can create with (MO2.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CreateTool {
    #[default]
    None,
    Rectangle,
    Ellipse,
    Polygon,
    Star,
    /// A drag from one end to the other makes a two-point path.
    Line,
    /// Clicks add points to a path; a click on the first point closes it and a double-click ends it.
    Pen,
    Text,
    /// The Motion pen (MO2.3.4): clicks draw the selected layer's position path.
    MotionPath,
}

/// Draws the viewer, its toolbar and the transport. Returns the viewer's rect.
pub fn show(app: &mut FrankApp, ui: &mut egui::Ui) -> Rect {
    held_tool::update(app, ui.ctx());
    let full = ui.available_rect_before_wrap();
    let viewer_rect = Rect::from_min_max(full.min, pos2(full.max.x, full.max.y - TRANSPORT_HEIGHT));
    let transport_rect = Rect::from_min_max(pos2(full.min.x, viewer_rect.max.y), full.max);
    let response = ui.allocate_rect(viewer_rect, Sense::click_and_drag());
    let painter = ui.painter_at(viewer_rect);
    painter.rect_filled(viewer_rect, 0.0, view_aids::background(app));
    app.motion_ui.viewer.rect = super::LastRect(viewer_rect);
    let has_composition = super::composition(app).is_some();
    if has_composition {
        super::pose(app);
        onion::prepare(app);
        fit_if_requested(app, viewer_rect);
        navigate(app, ui, &response, viewer_rect);
        interact(app, ui, &response, viewer_rect);
        preview_drag(app);
        view_aids::paint_under(app, &painter, viewer_rect);
        paint_frame(app, ui, &painter, viewer_rect);
        view_aids::paint_over(app, &painter, viewer_rect);
        paint_selection(app, &painter, viewer_rect);
        handles::paint(app, &painter, viewer_rect);
        anchor_tool::paint(app, &painter, viewer_rect);
        create_tools::paint_pending(app, ui, &painter, viewer_rect);
        motion_pen::paint(app, ui, &painter, viewer_rect);
        paint_links(app, &painter, viewer_rect);
        super::switch_chips::paint(app, &painter, viewer_rect);
        super::comments::viewer_pins(app, ui, &painter, viewer_rect);
        super::comments::viewer_menu(app, &response, viewer_rect);
        let path_drag = match &app.motion_ui.viewer.drag {
            Some(ViewerDrag::Path(drag)) => Some(*drag),
            _ => None,
        };
        if app.motion_ui.viewer.aids.show_paths {
            path::paint(app, &painter, viewer_rect, path_drag.as_ref());
        }
    } else {
        paint_empty(app, &painter, viewer_rect);
    }
    if app.motion_ui.is_recording {
        paint_recording(&painter, viewer_rect);
    }
    super::comments::popover(app, ui.ctx());
    bars::toolbar(app, ui, viewer_rect);
    let mut transport = ui.new_child(egui::UiBuilder::new().max_rect(transport_rect));
    bars::transport(app, &mut transport);
    viewer_rect
}

fn frame_bounds(app: &FrankApp) -> Option<fc_core::math::Aabb> {
    let frame = super::active_frame(app)?;
    Some(app.doc.item(frame)?.transform.aabb())
}

fn fit_if_requested(app: &mut FrankApp, rect: Rect) {
    if !app.motion_ui.viewer.fit_requested || rect.width() < 1.0 {
        return;
    }
    app.motion_ui.viewer.fit_requested = false;
    let Some(bounds) = frame_bounds(app) else { return };
    fit(&mut app.motion_ui.viewer.cam, rect, bounds, f32::INFINITY);
}

/// Fits `bounds` in `rect` (Fit, Shift+/), never past `max_zoom` (Alt+/ fits without passing 100 %).
pub fn fit(cam: &mut Camera, rect: Rect, bounds: fc_core::math::Aabb, max_zoom: f32) {
    let size = bounds.max - bounds.min;
    let room = (rect.size() - Vec2::splat(2.0 * FIT_MARGIN)).max(Vec2::splat(1.0));
    let zoom = (room.x / size.x.max(1.0)).min(room.y / size.y.max(1.0)).clamp(MIN_ZOOM, max_zoom.min(MAX_ZOOM));
    cam.zoom = zoom;
    cam.center_on(rect, (bounds.min + bounds.max) * 0.5);
}

/// Sets the zoom around the viewer's centre (the zoom menu, `.` and `,`, `/`).
pub fn zoom_to(app: &mut FrankApp, zoom: f32) {
    let rect = app.motion_ui.viewer.rect.0;
    let cam = &mut app.motion_ui.viewer.cam;
    let factor = zoom.clamp(MIN_ZOOM, MAX_ZOOM) / cam.zoom;
    cam.zoom_at(rect, rect.center(), factor);
}

/// Wheel, pinch, middle drag, Space+drag and the Hand tool move the view.
fn navigate(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    let (scroll, zoom_delta, is_command) =
        ui.input(|input| (input.smooth_scroll_delta, input.zoom_delta(), input.modifiers.command));
    let viewer = &mut app.motion_ui.viewer;
    if response.hovered() {
        if zoom_delta != 1.0 {
            let at = response.hover_pos().unwrap_or(rect.center());
            viewer.cam.zoom_at(rect, at, zoom_delta.clamp(0.5, 2.0));
        } else if scroll != Vec2::ZERO && !is_command {
            viewer.cam.offset += scroll;
        }
    }
    viewer.is_space_panning = response.hovered() && ui.input(|input| crate::shortcuts::is_held(input, "motion.hand_hold"));
    let pans = response.dragged_by(egui::PointerButton::Middle)
        || (response.dragged_by(egui::PointerButton::Primary)
            && (app.motion_ui.tool == MotionTool::Hand || viewer.is_space_panning));
    if pans {
        viewer.cam.offset += response.drag_delta();
        viewer.drag = Some(ViewerDrag::Pan);
    }
}

/// The frame's items in draw order, rebuilt when the board changes.
fn members(app: &mut FrankApp) -> Vec<usize> {
    let Some(frame) = super::active_frame(app) else { return Vec::new() };
    let revision = app.doc_revision;
    let is_fresh = app.motion_ui.viewer.members.as_ref().is_some_and(|members| {
        members.revision == revision && members.frame == frame
    });
    if !is_fresh {
        let (order, _) = crate::canvas::items::draw_order(&app.doc);
        let inside: HashSet<Id> = inside_frame(&app.doc, frame);
        let order = order.into_iter().filter(|&index| inside.contains(&app.doc.items[index].id)).collect();
        app.motion_ui.viewer.members = Some(Members { revision, frame, order });
    }
    app.motion_ui.viewer.members.as_ref().map(|members| members.order.clone()).unwrap_or_default()
}

/// The frame and everything inside it, at any depth.
pub fn inside_frame(doc: &fc_core::Document, frame: Id) -> HashSet<Id> {
    let mut children: HashMap<Id, Vec<Id>> = HashMap::new();
    for item in &doc.items {
        if let Some(parent) = fc_core::design_tree::tree_parent(item) {
            children.entry(parent).or_default().push(item.id);
        }
    }
    let mut inside = HashSet::from([frame]);
    let mut stack = vec![frame];
    while let Some(parent) = stack.pop() {
        for &child in children.get(&parent).into_iter().flatten() {
            if inside.insert(child) {
                stack.push(child);
            }
        }
    }
    inside
}

/// Paints the posed frame and its content, clipped to the frame (MO4.1: nothing outside it shows unless "Show
/// outside the frame" is on, MO4.4), then the onion skin's faint copies (MO4.5). Media decodes at the preview
/// resolution's share of the size the cards ask for (MO4.3.1).
fn paint_frame(app: &mut FrankApp, ui: &egui::Ui, painter: &egui::Painter, rect: Rect) {
    let order = members(app);
    let Some(frame) = super::active_frame(app) else { return };
    let cam = app.motion_ui.viewer.cam;
    let scale = preview_scale(app, ui, rect);
    app.motion_ui.viewer.preview_scale = scale;
    let matted = matted(app);
    let matte_picture = matte_picture(app, ui, &matted, rect, scale);
    let blurred = blurred(app);
    let blur_picture = blur_picture(app, ui, &blurred, rect, scale);
    let onion_ids = if app.motion_ui.viewer.aids.onion.is_on { onion::drawn_ids(app) } else { None };
    let FrankApp { motion_ui, media, canvas, ws, sel, web, design_ui, current, doc, doc_revision, .. } = app;
    let posed = &motion_ui.posed.doc;
    let Some(frame_item) = posed.item(frame) else { return };
    let frame_bounds = frame_item.transform.aabb();
    let frame_screen = Rect::from_min_max(cam.to_screen(rect, frame_bounds.min), cam.to_screen(rect, frame_bounds.max));
    let clip_rect = if motion_ui.viewer.aids.show_outside_frame { rect } else { frame_screen.intersect(rect) };
    let clipped = painter.with_clip_rect(clip_rect);
    let frames = design_ui.frames.refresh(doc, *current, *doc_revision);
    let clip_painters = crate::canvas::items::frame_clip_painters(posed, frames, &cam, &clipped, rect, 0.0);
    let fonts = Fonts::new(painter);
    let wall_counts = HashMap::new();
    let solo = &motion_ui.timeline.solo;
    let ghosts = motion_ui.viewer.onion.copies(&motion_ui.viewer.aids.onion);
    let ghost_painters: Vec<egui::Painter> = ghosts
        .iter()
        .map(|ghost| {
            let mut faded = clipped.clone();
            faded.set_opacity(ghost.opacity);
            faded
        })
        .collect();
    media.set_preview_scale(scale);
    let mut paint = CardPaint {
        painter: &clipped,
        fonts: &fonts,
        cam,
        rect,
        board: *current,
        ws,
        doc: posed,
        media,
        sized_media: &mut canvas.sized,
        wall_counts: &wall_counts,
        selection: &sel.items,
        hovered: None,
        is_loading: false,
        fetching: &web.fetching,
        commands: Vec::new(),
        date_format: crate::prefs::get().date_format,
        helpers: crate::prefs::helpers(),
    };
    let mut is_picture_drawn = false;
    let mut is_blur_drawn = false;
    let faded_by = inherited_opacity(posed);
    for &index in &order {
        let Some(item) = posed.items.get(index) else { continue };
        if item.is_hidden || frames.is_hidden_by_frame(item.id) || matted.hidden.contains(&item.id) {
            continue;
        }
        let fade = faded_by.get(&item.id).copied().unwrap_or(1.0);
        if fade <= 0.0 {
            continue;
        }
        if matted.in_picture.contains(&item.id) {
            if let Some(texture) = matte_picture.filter(|_| !is_picture_drawn) {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                clipped.image(texture, frame_screen, uv, Color32::WHITE);
            }
            is_picture_drawn = true;
            continue;
        }
        if !solo.is_empty() && item.id != frame && !is_soloed(posed, item.id, solo) {
            continue;
        }
        // Layers with motion blur come from their picture once it is ready (sharp until then).
        if blurred.in_picture.contains(&item.id) && !matted.in_picture.contains(&item.id) && blur_picture.is_some() {
            if let Some(texture) = blur_picture.filter(|_| !is_blur_drawn) {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                clipped.image(texture, frame_screen, uv, Color32::WHITE);
            }
            is_blur_drawn = true;
            continue;
        }
        let clip = frames.clipping_frame(item.id).and_then(|clipper| clip_painters.get(&clipper));
        paint.painter = clip.unwrap_or(&clipped);
        if fade < 1.0 {
            let mut faded = item.clone();
            faded.transform.opacity *= fade;
            paint_card(&mut paint, &faded, &cam, rect);
        } else {
            paint_card(&mut paint, item, &cam, rect);
        }
    }
    // The onion skin: the copies' layers faded over the frame, farthest first, each with an outline.
    // ponytail: copies ignore a nested frame's clipping, mattes and blur (they are hints, not renders).
    for (ghost, faded) in ghosts.iter().zip(&ghost_painters) {
        paint.painter = faded;
        paint.doc = ghost.doc;
        for &index in &order {
            let Some(item) = ghost.doc.items.get(index) else { continue };
            let is_drawn = onion_ids.as_ref().is_none_or(|ids| ids.contains(&item.id));
            if item.id == frame || item.is_hidden || frames.is_hidden_by_frame(item.id) || !is_drawn {
                continue;
            }
            paint_card(&mut paint, item, &cam, rect);
        }
        let outline = Stroke::new(1.0, ghost.color.gamma_multiply((ghost.opacity * 2.0).min(1.0)));
        for id in &sel.items {
            let Some(item) = ghost.doc.item(*id) else { continue };
            let geo = Geo::new(&cam, rect, &item.transform);
            let shape = egui::epaint::RectShape::stroke(geo.full(), 0.0, outline, StrokeKind::Outside);
            clipped.add(shape.with_angle(geo.rotation));
        }
    }
    let is_loading = paint.is_loading;
    media.set_preview_scale(1.0);
    if is_loading {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    }
}

/// How much the frames and groups holding each node fade it: the product of its ancestors' opacities, as the
/// export's nested `<g opacity>` does (a pose fades only the node's own opacity). Only nodes under a faded
/// ancestor are listed.
fn inherited_opacity(doc: &fc_core::Document) -> HashMap<Id, f32> {
    let by_id: HashMap<Id, &fc_core::Item> = doc.items.iter().map(|item| (item.id, item)).collect();
    let mut faded = HashMap::new();
    for item in &doc.items {
        let mut product = 1.0;
        let mut parent = fc_core::design_tree::tree_parent(item);
        // Bounded by the item count, so a broken parent loop can't hang the viewer.
        for _ in 0..doc.items.len() {
            let Some(holder) = parent.and_then(|id| by_id.get(&id)) else { break };
            product *= holder.transform.opacity;
            parent = fc_core::design_tree::tree_parent(holder);
        }
        if product < 1.0 {
            faded.insert(item.id, product.max(0.0));
        }
    }
    faded
}

/// Paints one item's card in the viewer; the sizes cards measure are Design's business, so they are dropped.
fn paint_card(paint: &mut CardPaint, item: &fc_core::Item, cam: &Camera, rect: Rect) {
    let transform = item.transform;
    let geo = Geo::new(cam, rect, &transform);
    let view = CardView { item, transform: &transform, geo: &geo, editing: None, has_literal_colors: true };
    let _ = cards::card(&item.kind).paint(paint, &view);
}

/// The share of full resolution this frame draws at (MO4.3.1), from the frame's longest side on screen.
fn preview_scale(app: &FrankApp, ui: &egui::Ui, rect: Rect) -> f32 {
    let Some(frame) = view_aids::frame_screen(app, rect) else { return 1.0 };
    let side_px = frame.size().max_elem() * ui.ctx().pixels_per_point();
    view_aids::preview_scale(app, side_px)
}

/// The open composition's mattes and the layers they take out of the cards, read again when the board changes.
fn matted(app: &mut FrankApp) -> super::matte_preview::Matted {
    let Some(frame) = app.motion_ui.active else { return Default::default() };
    let revision = app.doc_revision;
    let is_fresh = app.motion_ui.matted.as_ref().is_some_and(|(at, at_frame, _)| *at == revision && *at_frame == frame);
    if !is_fresh {
        let mattes = match app.doc.timeline.composition(frame) {
            Some(composition) => fc_core::motion::evaluate::mattes(&app.doc, composition),
            None => Default::default(),
        };
        let matted = super::matte_preview::Matted::of(&app.doc, mattes);
        app.motion_ui.matted = Some((revision, frame, matted));
    }
    app.motion_ui.matted.as_ref().map(|(_, _, matted)| matted.clone()).unwrap_or_default()
}

/// The picture of the matted layers at the playhead, over the frame's box on screen (`matte_preview.rs`).
fn matte_picture(
    app: &mut FrankApp,
    ui: &egui::Ui,
    matted: &super::matte_preview::Matted,
    rect: Rect,
    scale: f32,
) -> Option<egui::TextureId> {
    if matted.is_empty() {
        return None;
    }
    let frame = app.motion_ui.active?;
    let cam = app.motion_ui.viewer.cam;
    let area = app.motion_ui.posed.doc.item(frame)?.transform.aabb();
    let screen = Rect::from_min_max(cam.to_screen(rect, area.min), cam.to_screen(rect, area.max));
    let request = super::matte_preview::PictureRequest {
        revision: app.doc_revision,
        frame,
        time_ms: app.motion_ui.playhead_ms,
        area,
        screen_px: screen.size() * ui.ctx().pixels_per_point() * scale,
        assets: fc_core::project::assets_dir(&app.root),
    };
    let super::MotionState { posed, matte_preview, .. } = &mut app.motion_ui;
    matte_preview.picture(ui.ctx(), &posed.doc, matted, &request)
}

/// The open composition's layers with motion blur on and what is inside them, read again when the board changes.
fn blurred(app: &mut FrankApp) -> super::blur_preview::Blurred {
    let Some(frame) = app.motion_ui.active else { return Default::default() };
    let revision = app.doc_revision;
    let is_fresh = app.motion_ui.blurred.as_ref().is_some_and(|(at, at_frame, _)| *at == revision && *at_frame == frame);
    if !is_fresh {
        let blurred = match app.doc.timeline.composition_by_id(frame) {
            Some(composition) => super::blur_preview::Blurred::of(&app.doc, composition),
            None => Default::default(),
        };
        app.motion_ui.blurred = Some((revision, frame, blurred));
    }
    app.motion_ui.blurred.as_ref().map(|(_, _, blurred)| blurred.clone()).unwrap_or_default()
}

/// The picture of the blurred layers at the playhead, over the frame's box on screen (`blur_preview.rs`).
fn blur_picture(
    app: &mut FrankApp,
    ui: &egui::Ui,
    blurred: &super::blur_preview::Blurred,
    rect: Rect,
    scale: f32,
) -> Option<egui::TextureId> {
    if blurred.is_empty() {
        app.motion_ui.blur_preview.clear();
        return None;
    }
    let active = app.motion_ui.active?;
    let composition = app.doc.timeline.composition_by_id(active)?;
    let cam = app.motion_ui.viewer.cam;
    let area = app.doc.item(composition.frame)?.transform.aabb();
    let screen = Rect::from_min_max(cam.to_screen(rect, area.min), cam.to_screen(rect, area.max));
    let frame = composition.frame;
    let doc = &app.doc;
    let inside = move || inside_frame(doc, frame);
    let request = super::blur_preview::PictureRequest {
        revision: app.doc_revision,
        doc: &app.doc,
        composition,
        time_ms: app.motion_ui.playhead_ms,
        area,
        screen_px: screen.size() * ui.ctx().pixels_per_point() * scale,
        assets: fc_core::project::assets_dir(&app.root),
        inside_frame: &inside,
    };
    // `request` borrows the board and `blur_preview` is another field, so take it out for the call.
    let mut preview = std::mem::take(&mut app.motion_ui.blur_preview);
    let texture = preview.picture(ui.ctx(), &request);
    app.motion_ui.blur_preview = preview;
    texture
}

/// For the selected layers: the matte source of a matted one (or a selected source itself) as a dashed outline,
/// since a source isn't drawn, and a dashed line from a linked layer to its parent with a dot on the parent.
fn paint_links(app: &FrankApp, painter: &egui::Painter, rect: Rect) {
    let Some(composition) = super::composition(app) else { return };
    let cam = app.motion_ui.viewer.cam;
    let posed = &app.motion_ui.posed.doc;
    let accent = theme::accent();
    let dashed = Stroke::new(1.5, accent);
    let sources: Vec<Id> = composition.mattes().into_values().map(|matte| matte.source).collect();
    for id in &app.sel.items {
        let layer = composition.layer(*id);
        let mut outlined: Vec<Id> = layer.and_then(|layer| layer.matte).map(|matte| matte.source).into_iter().collect();
        if sources.contains(id) {
            outlined.push(*id);
        }
        for source in outlined {
            let Some(item) = posed.item(source) else { continue };
            let geo = Geo::new(&cam, rect, &item.transform);
            let full = geo.full();
            let corners = [full.left_top(), full.right_top(), full.right_bottom(), full.left_bottom(), full.left_top()];
            let turned: Vec<Pos2> =
                corners.iter().map(|corner| rotate_about(*corner, full.center(), geo.rotation)).collect();
            painter.extend(egui::Shape::dashed_line(&turned, dashed, LINK_DASH, LINK_GAP));
        }
        let parent = layer.and_then(|layer| layer.parent).and_then(|parent| posed.item(parent));
        if let (Some(parent), Some(child)) = (parent, posed.item(*id)) {
            let from = cam.to_screen(rect, child.transform.pos);
            let to = cam.to_screen(rect, parent.transform.pos);
            painter.extend(egui::Shape::dashed_line(&[from, to], dashed, LINK_DASH, LINK_GAP));
            painter.circle_filled(to, LINK_DOT_RADIUS, accent);
        }
    }
}

fn rotate_about(point: Pos2, center: Pos2, angle: f32) -> Pos2 {
    let (sin, cos) = angle.sin_cos();
    let offset = point - center;
    center + vec2(offset.x * cos - offset.y * sin, offset.x * sin + offset.y * cos)
}

/// Whether `id` or one of its ancestors is soloed (MO8.2: solo shows only those layers in the preview).
fn is_soloed(doc: &fc_core::Document, id: Id, solo: &HashSet<Id>) -> bool {
    let mut current = doc.item(id);
    for _ in 0..=fc_core::kinds::frame::MAX_DEPTH {
        let Some(item) = current else { return false };
        if solo.contains(&item.id) {
            return true;
        }
        current = fc_core::design_tree::tree_parent(item).and_then(|parent| doc.item(parent));
    }
    false
}

/// The layer a click at `world` picks: the frame's direct child under it, or one level deeper inside a selected
/// one; `None` on empty space.
pub(super) fn hit(app: &FrankApp, world: V2) -> Option<Id> {
    let frame = super::active_frame(app)?;
    let posed = &app.motion_ui.posed.doc;
    let order = app.motion_ui.viewer.members.as_ref()?.order.clone();
    // A matte source that only mattes isn't drawn, so a click goes through it.
    let is_unseen = |id: Id| app.motion_ui.matted.as_ref().is_some_and(|(_, _, matted)| matted.hidden.contains(&id));
    let under = order.iter().rev().filter_map(|&index| posed.items.get(index)).find(|item| {
        item.id != frame && !item.is_hidden && !is_unseen(item.id) && item.transform.aabb().contains(world)
    })?;
    // Walk up to the frame's child; stop one below a selected layer, so clicking inside it goes deeper.
    let mut chain = vec![under.id];
    let mut current = under;
    while let Some(parent) = fc_core::design_tree::tree_parent(current).and_then(|parent| posed.item(parent)) {
        if parent.id == frame {
            break;
        }
        chain.push(parent.id);
        current = parent;
    }
    chain.reverse();
    let selected_depth = chain.iter().position(|id| app.sel.items.contains(id));
    match selected_depth {
        Some(depth) if depth + 1 < chain.len() => Some(chain[depth + 1]),
        Some(depth) => Some(chain[depth]),
        None => chain.first().copied(),
    }
}

/// Clicks and drags of the Select, Rotate, Anchor, Zoom and create tools.
fn interact(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    let cam = app.motion_ui.viewer.cam;
    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    let Some(pointer) = pointer else { return };
    let world = cam.to_world(rect, pointer);
    // A comment pin takes the click (and a press on it is no drag).
    if app.motion_ui.comments.is_over_viewer_pin(pointer) {
        return;
    }
    if app.motion_ui.viewer.is_space_panning {
        return;
    }
    let modifiers = ui.input(|input| input.modifiers);
    app.motion_ui.viewer.modifiers = modifiers;
    let tool = app.motion_ui.tool;
    let create = app.motion_ui.viewer.create_tool;
    let is_path_tool = matches!(tool, MotionTool::Select) && create == CreateTool::None;
    if is_path_tool
        && response.double_clicked()
        && let Some((node, time_ms)) = path::point_at(app, rect, pointer)
    {
        edit::straighten_path_point(app, node, time_ms);
        return;
    }
    if create == CreateTool::MotionPath {
        motion_pen::interact(app, ui, response, rect);
        return;
    }
    if matches!(create, CreateTool::Line | CreateTool::Pen) {
        create_tools::interact(app, response, rect, pointer, create);
        return;
    }
    if tool == MotionTool::Anchor && create == CreateTool::None && response.double_clicked() {
        let nodes = edit::selected_nodes(app);
        anchor_tool::reset(app, &nodes);
        return;
    }
    if response.clicked_by(egui::PointerButton::Primary) {
        // A click on a path's point or handle keeps the selection, so the path stays to work on.
        let is_on_path = is_path_tool
            && (path::point_at(app, rect, pointer).is_some() || path::handle_at(app, rect, pointer).is_some());
        if is_on_path {
            return;
        }
        if create != CreateTool::None {
            add_layer(app, create, world);
            return;
        }
        match tool {
            MotionTool::Zoom => {
                let is_out = ui.input(|input| input.modifiers.alt);
                let factor = if is_out { 1.0 / ZOOM_STEP } else { ZOOM_STEP };
                app.motion_ui.viewer.cam.zoom_at(rect, pointer, factor);
            }
            MotionTool::Select | MotionTool::Rotate | MotionTool::Anchor => select_at(app, ui, world),
            MotionTool::Hand => {}
        }
        return;
    }
    let drags = matches!(tool, MotionTool::Select | MotionTool::Rotate | MotionTool::Anchor);
    if !drags || create != CreateTool::None {
        return;
    }
    if response.drag_started_by(egui::PointerButton::Primary) {
        let press = ui.input(|input| input.pointer.press_origin()).unwrap_or(pointer);
        begin_pointer_drag(app, rect, press, world, modifiers);
    }
    if response.dragged_by(egui::PointerButton::Primary) {
        update_drag(app, world, response.drag_delta() / cam.zoom);
    }
    if response.drag_stopped() {
        end_drag(app, response);
    }
    if app.motion_ui.viewer.drag.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
}

/// What a press that turns into a drag grabs: a scale or resize handle, a path handle, the anchor, or layers to
/// move or turn.
fn begin_pointer_drag(app: &mut FrankApp, rect: Rect, press: Pos2, world: V2, modifiers: egui::Modifiers) {
    let tool = app.motion_ui.tool;
    if tool == MotionTool::Anchor {
        if let Some(id) = hit(app, world).filter(|id| !app.sel.items.contains(id)) {
            app.sel.set(id);
        }
        app.motion_ui.playback = None;
        app.motion_ui.viewer.drag = anchor_tool::begin(app, world).map(ViewerDrag::Anchor);
        return;
    }
    if tool == MotionTool::Select {
        let press_world = app.motion_ui.viewer.cam.to_world(rect, press);
        if let Some(handle) = handles::handle_at(app, rect, press) {
            app.motion_ui.playback = None;
            let drag = handles::begin(app, handle, press_world, modifiers.command);
            app.motion_ui.viewer.drag = drag.map(ViewerDrag::Handle);
            return;
        }
        if let Some(drag) = path::handle_at(app, rect, press) {
            app.motion_ui.viewer.drag = Some(ViewerDrag::Path(drag));
            return;
        }
    }
    begin_drag(app, world);
}

fn select_at(app: &mut FrankApp, ui: &egui::Ui, world: V2) {
    let is_adding = ui.input(|input| input.modifiers.shift);
    match hit(app, world) {
        Some(id) if is_adding => {
            if let Some(position) = app.sel.items.iter().position(|selected| *selected == id) {
                app.sel.items.remove(position);
            } else {
                app.sel.items.push(id);
            }
        }
        Some(id) => app.sel.set(id),
        None => app.sel.clear(),
    }
}

fn begin_drag(app: &mut FrankApp, world: V2) {
    if let Some(id) = hit(app, world).filter(|id| !app.sel.items.contains(id)) {
        app.sel.set(id);
    }
    let nodes = edit::selected_nodes(app);
    if nodes.is_empty() {
        return;
    }
    app.motion_ui.playback = None;
    if app.motion_ui.tool == MotionTool::Rotate {
        let posed = &app.motion_ui.posed.doc;
        let centers: Vec<V2> = nodes.iter().filter_map(|id| posed.item(*id)).map(|item| item.transform.pos).collect();
        let center = centers.iter().fold(V2::ZERO, |sum, point| sum + *point) * (1.0 / centers.len().max(1) as f32);
        app.motion_ui.viewer.drag = Some(ViewerDrag::Rotate { nodes, start: world, center, angle: 0.0 });
        return;
    }
    let posed = &app.motion_ui.posed.doc;
    let moved_ids: HashSet<Id> = nodes.iter().flat_map(|id| inside_frame(posed, *id)).collect();
    let moved = posed.items.iter().enumerate().filter(|(_, item)| moved_ids.contains(&item.id)).map(|(index, _)| index);
    let moved = moved.collect();
    app.motion_ui.viewer.drag = Some(ViewerDrag::Move { nodes, moved, delta: V2::ZERO });
}

fn update_drag(app: &mut FrankApp, world: V2, step: Vec2) {
    let (modifiers, zoom) = (app.motion_ui.viewer.modifiers, app.motion_ui.viewer.cam.zoom);
    match &mut app.motion_ui.viewer.drag {
        Some(ViewerDrag::Move { delta, .. }) => *delta = *delta + v2(step.x, step.y),
        Some(ViewerDrag::Path(drag)) => drag.delta = drag.delta + v2(step.x, step.y),
        Some(ViewerDrag::Handle(drag)) => handles::update(drag, world, modifiers),
        Some(ViewerDrag::Anchor(drag)) => anchor_tool::update(drag, world, zoom, modifiers),
        Some(ViewerDrag::Line { end, .. }) => *end = world,
        Some(ViewerDrag::Rotate { start, center, angle, .. }) => {
            let from = *start - *center;
            let to = world - *center;
            *angle = to.y.atan2(to.x) - from.y.atan2(from.x);
        }
        Some(ViewerDrag::Pan) | None => {}
    }
}

fn end_drag(app: &mut FrankApp, response: &egui::Response) {
    let _ = response;
    let drag = app.motion_ui.viewer.drag.take();
    let zoom = app.motion_ui.viewer.cam.zoom;
    match drag {
        Some(ViewerDrag::Move { nodes, delta, .. }) if delta.length() * zoom >= DRAG_THRESHOLD => {
            let delta = view_aids::snapped_delta(app, &nodes, delta);
            move_nodes(app, &nodes, delta);
        }
        Some(ViewerDrag::Move { .. }) => {}
        Some(ViewerDrag::Rotate { nodes, angle, .. }) => rotate_nodes(app, &nodes, angle.to_degrees()),
        Some(ViewerDrag::Path(drag)) => path::finish(app, drag),
        Some(ViewerDrag::Handle(drag)) => handles::finish(app, drag),
        Some(ViewerDrag::Anchor(drag)) => anchor_tool::finish(app, drag),
        Some(ViewerDrag::Line { start, end }) => create_tools::finish_line(app, start, end),
        Some(ViewerDrag::Pan) | None => {}
    }
}

/// A drag of layers by `delta` (world units): position keys at the playhead when recording or animated, else a
/// design move (`edit::set_value` decides per axis; the gesture is one undo step).
pub fn move_nodes(app: &mut FrankApp, nodes: &[Id], delta: V2) {
    let Some(composition) = super::composition(app).cloned() else { return };
    let time_ms = app.motion_ui.playhead_ms;
    for &node in nodes {
        for (property, step) in [(Property::X, delta.x), (Property::Y, delta.y)] {
            if step == 0.0 {
                continue;
            }
            let KeyValue::Number(now) = edit::current_value(app, &composition, node, property, time_ms) else {
                continue;
            };
            let change = edit::Change { key: KeyValue::Number(now + step), design_step: Some(step) };
            edit::set_value(app, node, property, change);
        }
    }
}

fn rotate_nodes(app: &mut FrankApp, nodes: &[Id], degrees: f32) {
    let Some(composition) = super::composition(app).cloned() else { return };
    let time_ms = app.motion_ui.playhead_ms;
    for &node in nodes {
        let KeyValue::Number(now) = edit::current_value(app, &composition, node, Property::Rotation, time_ms) else {
            continue;
        };
        let change = edit::Change { key: KeyValue::Number(now + degrees), design_step: Some(degrees) };
        edit::set_value(app, node, Property::Rotation, change);
    }
}

/// Adds a rectangle, an ellipse, a polygon, a star or a text to the frame at `world` (MO2.2), showing from the
/// playhead on.
fn add_layer(app: &mut FrankApp, tool: CreateTool, world: V2) {
    let Some(kind) = create_tools::kind_of(tool) else { return };
    let size = match tool {
        CreateTool::Text => None,
        _ => Some(v2(NEW_LAYER_SIZE, NEW_LAYER_SIZE)),
    };
    let create = fc_core::command::ItemCreate {
        board: app.current,
        kind,
        pos: Some(world),
        size,
        name: None,
        wall: None,
        index: None,
    };
    let Ok(outcome) = app.dispatch(fc_core::Command::ItemCreate(create)) else { return };
    app.motion_ui.viewer.create_tool = CreateTool::None;
    let Some(&created) = outcome.items.first() else { return };
    start_at_playhead(app, created);
}

/// Selects a layer just made and, when the playhead isn't at 0, makes it appear there.
pub(super) fn start_at_playhead(app: &mut FrankApp, created: Id) {
    app.sel.set(created);
    let playhead_ms = app.motion_ui.playhead_ms;
    if playhead_ms > 0.0 && super::top_frame_of(app, created) == super::active_frame(app) {
        edit::trim_layers(app, &[created], edit::LayerEnd::In, Some(playhead_ms));
    }
}

/// Shows a move in progress on the posed copy, before it becomes a command on release.
fn preview_drag(app: &mut FrankApp) {
    match &app.motion_ui.viewer.drag {
        Some(ViewerDrag::Move { nodes, moved, delta }) => {
            let (moved, delta) = (moved.clone(), view_aids::snapped_delta(app, nodes, *delta));
            app.motion_ui.posed.nudge(&moved, delta);
        }
        Some(ViewerDrag::Handle(drag)) => {
            let drag = drag.clone();
            handles::preview(app, &drag);
        }
        _ => {}
    }
}

/// The selected layers' outlines, where they are at the playhead (moved by a drag in progress).
fn paint_selection(app: &FrankApp, painter: &egui::Painter, rect: Rect) {
    let cam = app.motion_ui.viewer.cam;
    let posed = &app.motion_ui.posed.doc;
    let stroke = Stroke::new(1.5, theme::selection_box());
    for id in &app.sel.items {
        let Some(item) = posed.item(*id) else { continue };
        let mut transform = item.transform;
        if let Some(ViewerDrag::Rotate { nodes, angle, .. }) = &app.motion_ui.viewer.drag
            && nodes.contains(id)
        {
            transform.rotation += *angle;
        }
        let geo = Geo::new(&cam, rect, &transform);
        let outline = egui::epaint::RectShape::stroke(geo.full(), 0.0, stroke, StrokeKind::Outside);
        painter.add(outline.with_angle(geo.rotation));
    }
}

/// M-01: no composition is open yet.
fn paint_empty(app: &FrankApp, painter: &egui::Painter, rect: Rect) {
    let has_frames = !super::top_frames(&app.doc).is_empty();
    let text = if has_frames {
        "Pick a frame in the browser on the left and click Animate"
    } else {
        "This design space has no frames yet. Draw one in Design, then come back to animate it"
    };
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, theme::regular(theme::UI_MD), theme::text_secondary());
}

/// M-05: the red border and the "Recording" pill (recording is a state, so it is red, not decoration).
fn paint_recording(painter: &egui::Painter, rect: Rect) {
    let red = theme::danger();
    painter.rect_stroke(rect.shrink(RECORDING_BORDER * 0.5), 0.0, Stroke::new(RECORDING_BORDER, red), StrokeKind::Middle);
    let font = theme::medium(theme::UI_SM);
    let galley = painter.layout_no_wrap("Recording".to_owned(), font, Color32::WHITE);
    let width = galley.size().x + 2.0 * PILL_PADDING + PILL_HEIGHT * 0.5;
    let top = rect.top() + 12.0 + theme::TOOL_BUTTON_SIZE + 24.0;
    let pill = Rect::from_center_size(pos2(rect.center().x, top + PILL_HEIGHT * 0.5), vec2(width, PILL_HEIGHT));
    painter.rect_filled(pill, PILL_HEIGHT * 0.5, red);
    let dot = Pos2::new(pill.left() + PILL_PADDING + 3.0, pill.center().y);
    painter.circle_filled(dot, 3.0, Color32::WHITE);
    let text_at = pos2(dot.x + 9.0, pill.center().y - galley.size().y * 0.5);
    painter.galley(text_at, galley, Color32::WHITE);
}

#[cfg(test)]
mod inherited_opacity_tests {
    use super::inherited_opacity;
    use fc_core::v2;
    use fc_core::{Document, Item, ItemKind, Transform};

    fn rect(id: u64, frame: Option<u64>, opacity: f32) -> Item {
        let mut item = Item::new(id, "Node".into(), ItemKind::Rect { radius: 0.0 }, Transform::new(v2(0.0, 0.0), v2(10.0, 10.0)));
        item.frame = frame;
        item.transform.opacity = opacity;
        item
    }

    #[test]
    fn a_faded_holder_fades_everything_inside_it_and_nothing_else() {
        let items = vec![rect(1, None, 0.5), rect(2, Some(1), 0.0), rect(3, Some(2), 1.0), rect(4, None, 1.0)];
        let doc = Document { items, ..Document::default() };
        let faded = inherited_opacity(&doc);
        assert_eq!(faded.get(&2), Some(&0.5));
        assert_eq!(faded.get(&3), Some(&0.0), "a node inside a hidden holder doesn't show");
        assert!(!faded.contains_key(&1) && !faded.contains_key(&4), "a node's own opacity isn't counted twice");
    }
}
