//! The large image viewer (DR5.5.3), the crop tool (DR5.5.5), the image stack's gallery view (DR5.6), the
//! project gallery panel (DR5.5.2), the file actions on a picture (DR5.5.7) and the page-by-page PDF viewer (DR5.7.1,
//! pdf.rs).
//!
//! The viewer covers the window over a dark backdrop. Scroll or pinch zooms at the pointer, a drag pans, a
//! double-click toggles 2×, Escape or a click on the backdrop closes it. A stack opens as a grid of its images;
//! the arrows step through them. Crop shows the whole picture with a frame to drag, fixed ratios and Apply.
//!
//! What the viewer changes goes through commands (`image_crop`, `image_replace`, `image_stack_reorder`,
//! `image_stack_pull`), so an agent can do the same over MCP. Opening, zooming and panning are viewing only and
//! change nothing (UI-only, like hover-to-play).
//!
//! Other areas ask the viewer for something with [`request`] (the inspector can't reach the app), or call
//! [`open`] directly. The frame loop calls [`take_keys`] before the shortcuts, so keys pressed while the viewer
//! is open don't reach the canvas, and [`show`] once per frame.

mod crop;
mod files;
mod gallery;
mod pdf;

use crate::app::FrankApp;
use crate::canvas::cards::media::{Picture, Playback};
use crate::icons::Icon;
use crate::media::MediaFrame;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, Segment, SegmentContent, TooltipExt};
use crop::{Grab, PRESET_RATIOS};
use eframe::egui::{self, Color32, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};
use fc_core::kinds::image::ImageCrop;
use fc_core::kinds::image_stack::{ImageStackPull, ImageStackReorder};
use fc_core::kinds::{Crop, ImageCommand, ImageEdits, ImageStackCommand, Ratio};
use fc_core::{AssetId, BoardId, Command, Id, ItemKind, MediaKind, V2};
use crate::i18n::trf;

// ponytail: the viewer's dark backdrop, its sizes and the crop overlay are my choice (no Pencil frame for the
// viewer yet). The backdrop is the dark theme's canvas in both themes, because it frames a picture (content), like
// a lightbox; the bars on it are the theme's popovers.
/// How opaque the backdrop is over the board.
const BACKDROP_OPACITY: f32 = 0.94;
/// Space around the picture and between the bars and the window edge (points).
const MARGIN: f32 = 24.0;
/// Height of the top and bottom bars (points): a popover's 12 pt padding around a 32 pt row.
const BAR_HEIGHT: f32 = 56.0;
/// The previous and next buttons of a stack (points).
const ARROW_SIDE: f32 = 40.0;
/// Gap between the bars' controls.
const BAR_GAP: f32 = 8.0;
/// The rule-of-thirds lines inside the crop frame, as a share of the frame's white.
const THIRDS_OPACITY: f32 = 0.35;
/// How far the viewer zooms in, from the fitted size.
const MAX_ZOOM: f32 = 16.0;
/// One zoom step of the buttons and the + and - keys.
const ZOOM_STEP: f32 = 1.25;
/// Scroll points per doubling of the zoom.
const SCROLL_PER_DOUBLING: f32 = 400.0;
/// Grab distance of a crop corner (points).
const HANDLE_REACH: f32 = 14.0;
const HANDLE_SIDE: f32 = 10.0;
/// Thumbnails of a stack's grid view (points).
const GRID_CELL: f32 = 160.0;
const GRID_GAP: f32 = 12.0;

#[derive(Default)]
pub struct ImageViewerState {
    viewer: Option<Viewer>,
    gallery: Option<gallery::GalleryPanel>,
    jobs: Vec<files::FileJob>,
    /// The PDF viewer, when it is open (DR5.7.1). Never open together with `viewer`.
    pdf: Option<pdf::PdfViewer>,
    /// Keys pressed this frame while the viewer was open, taken from the input before the shortcuts saw them.
    keys: Vec<Key>,
}

/// A picture the viewer shows: a media card, or one image of a stack (`index`, 0 = top).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub board: BoardId,
    pub item: Id,
    pub index: usize,
}

/// Something another area asks the viewer to do on the next frame.
#[derive(Clone, Debug)]
pub enum ViewerRequest {
    Open(Target),
    Crop(Target),
    Replace(Target),
    Download(Target),
    CopyPath(Target),
    /// A PDF card (index is unused).
    OpenPdf(Target),
}

struct Viewer {
    target: Target,
    mode: Mode,
    /// 1 = the picture fits the window.
    zoom: f32,
    /// Offset of the picture's centre from the stage's centre (points).
    pan: Vec2,
    crop: Option<CropDraft>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// One picture.
    Single,
    /// A stack's images as a grid.
    Grid,
}

/// The crop being edited, before Apply.
struct CropDraft {
    crop: Crop,
    ratio: Option<Ratio>,
    /// The drag in progress: what it holds, the crop and the pointer when it started.
    drag: Option<(Grab, Crop, Pos2)>,
}

/// What the viewer shows for its target this frame.
struct Shown {
    asset: AssetId,
    media: MediaKind,
    edits: Option<ImageEdits>,
    /// Where the picture came from (`Item::origin`, or the stacked image's).
    origin: Option<fc_core::origin::Origin>,
    name: String,
    caption: String,
    /// Images in the stack (1 for a single card).
    count: usize,
    is_stack: bool,
}

fn requests_id() -> egui::Id {
    egui::Id::unique("fc-image-viewer-requests")
}

/// Asks the viewer to do something on the next frame (from code that has no `FrankApp`, such as the inspector).
pub fn request(ctx: &egui::Context, request: ViewerRequest) {
    ctx.data_mut(|data| data.get_temp_mut_or_default::<Vec<ViewerRequest>>(requests_id()).push(request));
}

/// Opens an image card in the viewer, or a stack as its grid.
pub fn open(app: &mut FrankApp, item: Id) {
    let target = Target { board: app.current, item, index: 0 };
    let is_stack = matches!(app.doc.item(item).map(|found| &found.kind), Some(ItemKind::ImageStack(_)));
    let mode = if is_stack { Mode::Grid } else { Mode::Single };
    app.image_viewer_ui.pdf = None;
    app.image_viewer_ui.viewer = Some(Viewer { target, mode, zoom: 1.0, pan: Vec2::ZERO, crop: None });
}

/// Opens a PDF card in the page-by-page viewer.
pub fn open_pdf(app: &mut FrankApp, item: Id) {
    if let Some(viewer) = pdf::PdfViewer::open(app, item) {
        app.image_viewer_ui.viewer = None;
        app.image_viewer_ui.pdf = Some(viewer);
    }
}

/// Opens the crop tool on an image, GIF or video card.
pub fn open_crop(app: &mut FrankApp, item: Id) {
    let Some(draft) = crop_draft(app, item) else { return };
    let target = Target { board: app.current, item, index: 0 };
    let viewer = Viewer { target, mode: Mode::Single, zoom: 1.0, pan: Vec2::ZERO, crop: Some(draft) };
    app.image_viewer_ui.pdf = None;
    app.image_viewer_ui.viewer = Some(viewer);
}

/// A crop draft starting from the card's current crop and ratio. `None` for anything but a media card.
fn crop_draft(app: &FrankApp, item: Id) -> Option<CropDraft> {
    let found = app.doc.item(item)?;
    if !matches!(found.kind, ItemKind::Media { .. }) {
        return None;
    }
    let edits = found.image.clone().unwrap_or_default();
    Some(CropDraft { crop: edits.crop.unwrap_or(Crop::FULL), ratio: edits.ratio, drag: None })
}

/// Replace…, Download original… and Copy file path, for the selection menu.
pub fn replace(app: &mut FrankApp, item: Id) {
    files::replace(app, Target { board: app.current, item, index: 0 });
}

pub fn download(app: &mut FrankApp, item: Id) {
    files::download(app, Target { board: app.current, item, index: 0 });
}

pub fn copy_path(app: &mut FrankApp, ctx: &egui::Context, item: Id) {
    files::copy_path(app, ctx, Target { board: app.current, item, index: 0 });
}

/// Opens the project gallery; picked images land at `at` (world units on the current board).
pub fn open_gallery(app: &mut FrankApp, at: V2) {
    app.image_viewer_ui.gallery = Some(gallery::GalleryPanel::new(app, at));
}

/// While the viewer is open, takes this frame's key presses (without the command key) out of the input, so the
/// canvas shortcuts and the tool keys don't see them. Command-key shortcuts stay for the app's own scopes: Ctrl+S
/// and Ctrl+Z still work, and `shortcuts` keeps canvas ones (Ctrl+D, Ctrl+A) off the board while it is open.
pub fn take_keys(app: &mut FrankApp, ctx: &egui::Context) {
    if !is_open(app) {
        return;
    }
    let keys = &mut app.image_viewer_ui.keys;
    ctx.input_mut(|input| {
        input.events.retain(|event| match event {
            egui::Event::Key { key, pressed, modifiers, .. } if !modifiers.command => {
                if *pressed {
                    keys.push(*key);
                }
                false
            }
            egui::Event::Text(_) => false,
            _ => true,
        });
    });
}

/// Whether the large viewer, or the PDF viewer, is open.
pub fn is_open(app: &FrankApp) -> bool {
    app.image_viewer_ui.viewer.is_some() || app.image_viewer_ui.pdf.is_some()
}

/// Runs the requests, picks up finished file copies, and shows the gallery panel and the viewer.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let requests = ctx.data_mut(|data| data.remove_temp::<Vec<ViewerRequest>>(requests_id())).unwrap_or_default();
    for request in requests {
        run_request(app, ctx, request);
    }
    files::poll(app);
    gallery::show(app, ctx);
    let keys = std::mem::take(&mut app.image_viewer_ui.keys);
    if let Some(mut viewer) = app.image_viewer_ui.pdf.take() {
        if pdf::show(app, ctx, &mut viewer, &keys) {
            app.image_viewer_ui.pdf = Some(viewer);
        }
        return;
    }
    let Some(mut viewer) = app.image_viewer_ui.viewer.take() else { return };
    let Some(shown) = shown(app, viewer.target) else { return };
    let is_open = draw(app, ctx, &mut viewer, &shown, &keys);
    if is_open {
        app.image_viewer_ui.viewer = Some(viewer);
    }
}

fn run_request(app: &mut FrankApp, ctx: &egui::Context, request: ViewerRequest) {
    match request {
        ViewerRequest::Open(target) if target.board == app.current => open(app, target.item),
        ViewerRequest::OpenPdf(target) if target.board == app.current => open_pdf(app, target.item),
        ViewerRequest::Crop(target) if target.board == app.current => open_crop(app, target.item),
        ViewerRequest::Replace(target) if target.board == app.current => files::replace(app, target),
        ViewerRequest::Download(target) if target.board == app.current => files::download(app, target),
        ViewerRequest::CopyPath(target) if target.board == app.current => files::copy_path(app, ctx, target),
        // A request for a board that is no longer open is dropped.
        ViewerRequest::Open(_)
        | ViewerRequest::OpenPdf(_)
        | ViewerRequest::Crop(_)
        | ViewerRequest::Replace(_)
        | ViewerRequest::Download(_)
        | ViewerRequest::CopyPath(_) => {}
    }
}

/// The picture behind a target, or `None` when the card is gone, the board changed or the index is out of the
/// stack (the viewer closes then).
fn shown(app: &FrankApp, target: Target) -> Option<Shown> {
    if target.board != app.current {
        return None;
    }
    let item = app.doc.item(target.item)?;
    match &item.kind {
        ItemKind::Media { asset, media } => Some(Shown {
            asset: asset.clone(),
            media: *media,
            edits: item.image.clone(),
            origin: item.origin.clone(),
            name: item.name.clone(),
            caption: item.caption.clone(),
            count: 1,
            is_stack: false,
        }),
        ItemKind::ImageStack(stack) => {
            let image = stack.images.get(target.index)?;
            Some(Shown {
                asset: image.asset.clone(),
                media: image.media,
                edits: image.image.clone(),
                origin: image.origin.clone(),
                name: image.name.clone(),
                caption: image.caption.clone(),
                count: stack.images.len(),
                is_stack: true,
            })
        }
        _ => None,
    }
}

/// One frame of the viewer. Returns whether it stays open.
fn draw(app: &mut FrankApp, ctx: &egui::Context, viewer: &mut Viewer, shown: &Shown, keys: &[Key]) -> bool {
    let mut is_open = handle_keys(app, viewer, shown, keys);
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("fc-image-viewer"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            // Above the toolbar and the breadcrumb, which live in the same order.
            ui.ctx().move_to_top(ui.layer_id());
            let (rect, backdrop) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            ui.painter().rect_filled(rect, 0.0, theme::DARK.bg_canvas.gamma_multiply(BACKDROP_OPACITY));
            // The bars come first, so they take the clicks over the backdrop; the picture goes between them.
            let (stays_open, top) = top_bar(app, ui, rect, viewer, shown);
            is_open &= stays_open;
            let bottom = bottom_bar(app, ui, rect, viewer, shown).map_or(rect.max.y - MARGIN, |bar| bar.top());
            let stage = Rect::from_min_max(
                pos2(rect.min.x + MARGIN, top.bottom() + MARGIN * 0.5),
                pos2(rect.max.x - MARGIN, bottom - MARGIN * 0.5),
            );
            let picture_rect = match (viewer.mode, viewer.crop.is_some()) {
                (Mode::Grid, _) => {
                    grid(app, ui, stage, viewer);
                    None
                }
                (Mode::Single, true) => crop_stage(app, ui, stage, &backdrop, viewer, shown),
                (Mode::Single, false) => single(app, ui, stage, &backdrop, viewer, shown),
            };
            let clicked_backdrop = backdrop.clicked()
                && backdrop.interact_pointer_pos().is_some_and(|pos| picture_rect.is_none_or(|r| !r.contains(pos)));
            if clicked_backdrop && viewer.crop.is_none() && viewer.mode == Mode::Single {
                is_open = false;
            }
        });
    is_open
}

/// Escape, arrows, + / - / 0 and Enter. Returns whether the viewer stays open.
fn handle_keys(app: &mut FrankApp, viewer: &mut Viewer, shown: &Shown, keys: &[Key]) -> bool {
    for key in keys {
        match key {
            Key::Escape if viewer.crop.is_some() => viewer.crop = None,
            Key::Escape if viewer.mode == Mode::Single && shown.is_stack => viewer.mode = Mode::Grid,
            Key::Escape => return false,
            Key::Enter if viewer.crop.is_some() => apply_crop(app, viewer),
            Key::ArrowLeft | Key::ArrowRight if shown.is_stack && viewer.crop.is_none() => {
                let step = if *key == Key::ArrowLeft { shown.count - 1 } else { 1 };
                step_to(viewer, (viewer.target.index + step) % shown.count);
            }
            Key::Plus | Key::Equals => zoom_by(viewer, ZOOM_STEP),
            Key::Minus => zoom_by(viewer, 1.0 / ZOOM_STEP),
            Key::Num0 => reset_zoom(viewer),
            _ => {}
        }
    }
    true
}

fn step_to(viewer: &mut Viewer, index: usize) {
    viewer.target.index = index;
    viewer.mode = Mode::Single;
    reset_zoom(viewer);
}

fn zoom_by(viewer: &mut Viewer, factor: f32) {
    viewer.zoom = (viewer.zoom * factor).clamp(1.0, MAX_ZOOM);
    if viewer.zoom <= 1.0 {
        viewer.pan = Vec2::ZERO;
    }
}

fn reset_zoom(viewer: &mut Viewer) {
    viewer.zoom = 1.0;
    viewer.pan = Vec2::ZERO;
}

/// The picture's frame for the viewer, decoded near `display_px`. Videos play while they are shown.
fn frame(app: &mut FrankApp, ctx: &egui::Context, shown: &Shown, display_px: f32) -> MediaFrame {
    let picture = Picture { asset: &shown.asset, media: shown.media, edits: shown.edits.as_ref() };
    let playback = Playback { wants_play: true, is_hovered: true };
    picture.frame(&mut app.media, ctx, playback, display_px)
}

/// The largest rect of `content` (points or pixels, only the shape counts) that fits `stage`, centred.
fn fit(stage: Rect, content: Vec2) -> Rect {
    let scale = (stage.width() / content.x.max(1.0)).min(stage.height() / content.y.max(1.0));
    Rect::from_center_size(stage.center(), content * scale)
}

/// One picture with zoom and pan. Returns where it is on screen.
fn single(
    app: &mut FrankApp,
    ui: &mut egui::Ui,
    stage: Rect,
    backdrop: &egui::Response,
    viewer: &mut Viewer,
    shown: &Shown,
) -> Option<Rect> {
    let crop = shown.edits.as_ref().and_then(|edits| edits.crop).unwrap_or(Crop::FULL);
    let ppp = ui.ctx().pixels_per_point();
    let display_px = stage.size().max_elem() * viewer.zoom * ppp / crop.width.min(crop.height);
    let (texture, natural) = match frame(app, ui.ctx(), shown, display_px) {
        MediaFrame::Ready { texture, size } => (texture, size),
        MediaFrame::Loading => {
            // E-02: the picture's place in grey until it decodes (the dark theme's skeleton, on the backdrop).
            ui.painter().rect_filled(fit(stage, vec2(4.0, 3.0)), theme::RADIUS_LG, theme::DARK.bg_pressed);
            ui.ctx().request_repaint();
            return None;
        }
        MediaFrame::Failed(message) => {
            let font = theme::regular(theme::UI_LG);
            let color = theme::DARK.text_primary;
            ui.painter().text(stage.center(), egui::Align2::CENTER_CENTER, message, font, color);
            return None;
        }
    };
    let content = vec2(natural.x * crop.width, natural.y * crop.height);
    let fitted = fit(stage, content);
    zoom_and_pan(ui, stage, backdrop, viewer, fitted.size());
    let picture = Rect::from_center_size(fitted.center() + viewer.pan, fitted.size() * viewer.zoom);
    let uv = Rect::from_min_size(pos2(crop.x, crop.y), vec2(crop.width, crop.height));
    // White is the texture's tint (the picture as it is), not a chrome colour; the same for every `image` below.
    ui.painter().with_clip_rect(stage).image(texture, picture, uv, Color32::WHITE);
    if shown.is_stack {
        stack_arrows(ui, stage, viewer, shown);
    }
    Some(picture.intersect(stage))
}

/// Scroll or pinch zooms at the pointer, a drag pans, a double-click toggles 2×.
fn zoom_and_pan(ui: &egui::Ui, stage: Rect, backdrop: &egui::Response, viewer: &mut Viewer, fitted: Vec2) {
    zoom_and_pan_view(ui, stage, backdrop, (&mut viewer.zoom, &mut viewer.pan), MAX_ZOOM, fitted);
}

/// [`zoom_and_pan`] on a bare zoom and pan, up to `max_zoom`; the PDF viewer shares it.
fn zoom_and_pan_view(
    ui: &egui::Ui,
    stage: Rect,
    backdrop: &egui::Response,
    (zoom, pan): (&mut f32, &mut Vec2),
    max_zoom: f32,
    fitted: Vec2,
) {
    if backdrop.hovered() {
        let (scroll, pinch, pointer) =
            ui.input(|input| (input.smooth_scroll_delta.y, input.zoom_delta(), input.pointer.hover_pos()));
        let factor = (scroll / SCROLL_PER_DOUBLING).exp2() * pinch;
        if (factor - 1.0).abs() > f32::EPSILON {
            let old_zoom = *zoom;
            *zoom = (*zoom * factor).clamp(1.0, max_zoom);
            // Keep the point under the pointer where it is.
            if let Some(pointer) = pointer {
                let from_center = pointer - stage.center();
                *pan = from_center + (*pan - from_center) * (*zoom / old_zoom);
            }
        }
    }
    if backdrop.double_clicked() {
        *zoom = if *zoom > 1.0 { 1.0 } else { 2.0 };
    }
    if backdrop.dragged() && *zoom > 1.0 {
        *pan += backdrop.drag_delta();
    }
    if *zoom <= 1.0 {
        *pan = Vec2::ZERO;
    }
    // The picture can't be dragged further than half its size off the stage's centre.
    let limit = fitted * *zoom * 0.5;
    *pan = vec2(pan.x.clamp(-limit.x, limit.x), pan.y.clamp(-limit.y, limit.y));
}

/// Previous and next buttons at the stage's sides, for a stack.
fn stack_arrows(ui: &mut egui::Ui, stage: Rect, viewer: &mut Viewer, shown: &Shown) {
    let count = shown.count;
    for (icon, step, x) in [(Icon::CaretLeft, count - 1, stage.left()), (Icon::CaretRight, 1, stage.right())] {
        let tooltip = if step == 1 { "Next (\u{2192})" } else { "Previous (\u{2190})" };
        if arrow_button(ui, pos2(x, stage.center().y), icon, tooltip) {
            step_to(viewer, (viewer.target.index + step) % count);
        }
    }
}

/// A round arrow button centred on `center`, floating over the stage. Returns whether it was clicked.
fn arrow_button(ui: &mut egui::Ui, center: Pos2, icon: Icon, tooltip: &str) -> bool {
    let rect = Rect::from_center_size(center, Vec2::splat(ARROW_SIDE));
    let response = ui.put(rect, |ui: &mut egui::Ui| {
        let disc = egui::Frame::new()
            .fill(theme::bg_elevated())
            .corner_radius(ARROW_SIDE / 2.0)
            .shadow(theme::shadow_md())
            .inner_margin(egui::Margin::same(((ARROW_SIDE - theme::TOOL_BUTTON_SIZE) / 2.0) as i8));
        disc.show(ui, |ui| widgets::icon_button(ui, icon, IconButtonSize::Large, false, tooltip)).inner
    });
    response.clicked()
}

/// A stack's images as a grid of thumbnails. A click shows one.
fn grid(app: &mut FrankApp, ui: &mut egui::Ui, stage: Rect, viewer: &mut Viewer) {
    let Some(ItemKind::ImageStack(stack)) = app.doc.item(viewer.target.item).map(|item| item.kind.clone()) else {
        return;
    };
    let columns = ((stage.width() + GRID_GAP) / (GRID_CELL + GRID_GAP)).floor().max(1.0) as usize;
    let rows = stack.images.len().div_ceil(columns);
    let width = columns.min(stack.images.len()) as f32 * (GRID_CELL + GRID_GAP) - GRID_GAP;
    let area = Rect::from_center_size(pos2(stage.center().x, stage.center().y), vec2(width, stage.height()));
    let mut picked = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        egui::ScrollArea::vertical().show_rows(ui, GRID_CELL + GRID_GAP, rows, |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = GRID_GAP;
                    let first = row * columns;
                    for (index, image) in stack.images.iter().enumerate().skip(first).take(columns) {
                        let (rect, response) = ui.allocate_exact_size(Vec2::splat(GRID_CELL), Sense::click());
                        let picture = Picture { asset: &image.asset, media: image.media, edits: image.image.as_ref() };
                        let display_px = GRID_CELL * ui.ctx().pixels_per_point();
                        match picture.frame(&mut app.media, ui.ctx(), Playback::default(), display_px) {
                            MediaFrame::Ready { texture, size } => {
                                let crop = picture.crop().unwrap_or(Crop::FULL);
                                let uv = crate::canvas::cards::media::crop_uv(size, crop, rect.size());
                                ui.painter().image(texture, rect, uv, Color32::WHITE);
                            }
                            MediaFrame::Loading => {
                                ui.painter().rect_filled(rect, theme::RADIUS_LG, theme::DARK.bg_pressed);
                                ui.ctx().request_repaint();
                            }
                            MediaFrame::Failed(_) => {
                                ui.painter().rect_filled(rect, theme::RADIUS_LG, theme::DARK.bg_pressed);
                            }
                        }
                        if response.hovered() {
                            ui.painter().rect_stroke(rect, 0.0, Stroke::new(2.0, theme::accent()), StrokeKind::Inside);
                        }
                        if response.clicked() {
                            picked = Some(index);
                        }
                    }
                });
                ui.add_space(GRID_GAP);
            }
        });
    });
    if let Some(index) = picked {
        step_to(viewer, index);
    }
}

/// The whole picture with the crop frame over it. A drag moves the frame or a corner.
fn crop_stage(
    app: &mut FrankApp,
    ui: &mut egui::Ui,
    stage: Rect,
    backdrop: &egui::Response,
    viewer: &mut Viewer,
    shown: &Shown,
) -> Option<Rect> {
    let display_px = stage.size().max_elem() * ui.ctx().pixels_per_point();
    let MediaFrame::Ready { texture, size: natural } = frame(app, ui.ctx(), shown, display_px) else {
        ui.ctx().request_repaint();
        return None;
    };
    let draft = viewer.crop.as_mut()?;
    let picture = fit(stage, natural);
    let painter = ui.painter();
    painter.image(texture, picture, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    let to_screen = |crop: Crop| {
        Rect::from_min_size(
            picture.min + vec2(crop.x, crop.y) * picture.size(),
            vec2(crop.width, crop.height) * picture.size(),
        )
    };
    let frame_rect = to_screen(draft.crop);

    if backdrop.drag_started()
        && let Some(pointer) = backdrop.interact_pointer_pos()
        && let Some(grab) = grab_at(frame_rect, pointer)
    {
        draft.drag = Some((grab, draft.crop, pointer));
    }
    if let (Some((grab, start, origin)), Some(pointer)) = (draft.drag, backdrop.interact_pointer_pos()) {
        let delta = (pointer - origin) / picture.size();
        let ratio = draft.ratio.map(Ratio::value);
        draft.crop = crop::drag(start, grab, [delta.x, delta.y], [natural.x, natural.y], ratio);
    }
    if backdrop.drag_stopped() {
        draft.drag = None;
    }
    paint_crop_frame(painter, picture, to_screen(draft.crop));
    Some(picture)
}

/// What a press at `pointer` grabs: a corner of the frame, the frame itself, or nothing.
fn grab_at(frame: Rect, pointer: Pos2) -> Option<Grab> {
    for (corner, is_right, is_bottom) in [
        (frame.left_top(), false, false),
        (frame.right_top(), true, false),
        (frame.left_bottom(), false, true),
        (frame.right_bottom(), true, true),
    ] {
        if corner.distance(pointer) <= HANDLE_REACH {
            return Some(Grab::Corner { is_right, is_bottom });
        }
    }
    if frame.contains(pointer) { Some(Grab::Frame) } else { None }
}

/// Shade outside the frame, its outline, the rule-of-thirds lines and the corner handles.
fn paint_crop_frame(painter: &egui::Painter, picture: Rect, frame: Rect) {
    let shades = [
        Rect::from_min_max(picture.min, pos2(picture.max.x, frame.min.y)),
        Rect::from_min_max(pos2(picture.min.x, frame.max.y), picture.max),
        Rect::from_min_max(pos2(picture.min.x, frame.min.y), pos2(frame.min.x, frame.max.y)),
        Rect::from_min_max(pos2(frame.max.x, frame.min.y), pos2(picture.max.x, frame.max.y)),
    ];
    for shade in shades {
        painter.rect_filled(shade, 0.0, theme::DARK.overlay_scrim);
    }
    // The frame and its handles are white in both themes, like the canvas's selection knobs.
    let white = theme::LIGHT.bg_panel;
    let thin = Stroke::new(1.0, white.gamma_multiply(THIRDS_OPACITY));
    for third in [1.0 / 3.0, 2.0 / 3.0] {
        let x = frame.left() + frame.width() * third;
        let y = frame.top() + frame.height() * third;
        painter.line_segment([pos2(x, frame.top()), pos2(x, frame.bottom())], thin);
        painter.line_segment([pos2(frame.left(), y), pos2(frame.right(), y)], thin);
    }
    painter.rect_stroke(frame, 0.0, Stroke::new(1.5, white), StrokeKind::Middle);
    for corner in [frame.left_top(), frame.right_top(), frame.left_bottom(), frame.right_bottom()] {
        painter.rect_filled(Rect::from_center_size(corner, Vec2::splat(HANDLE_SIDE)), 2.0, white);
    }
}

/// Sends the draft as an `image_crop` and leaves the crop tool.
fn apply_crop(app: &mut FrankApp, viewer: &mut Viewer) {
    let Some(draft) = viewer.crop.take() else { return };
    let Some(shown) = shown(app, viewer.target) else { return };
    let natural = app.media.natural_size(&shown.asset, shown.media);
    let source_size = natural.map(|size| [size.x.round() as u32, size.y.round() as u32]);
    let crop = Some(draft.crop).filter(|crop| !crop.is_full());
    let command = ImageCrop { board: viewer.target.board, item: viewer.target.item, crop, ratio: draft.ratio, source_size };
    // A refusal reaches the status line through `dispatch`.
    let _ = app.dispatch(Command::Image(ImageCommand::Crop(command)));
}

/// Name, position in a stack, zoom, actions and Close. Returns `false` when Close was clicked, and where the bar
/// is.
fn top_bar(app: &mut FrankApp, ui: &mut egui::Ui, screen: Rect, viewer: &mut Viewer, shown: &Shown) -> (bool, Rect) {
    let bar_size = vec2(screen.width() - MARGIN * 2.0, BAR_HEIGHT);
    let bar = Rect::from_min_size(screen.min + vec2(MARGIN, MARGIN * 0.5), bar_size);
    let mut is_open = true;
    let placed = ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| {
        widgets::popover_frame().show(ui, |ui| {
            ui.set_height(theme::TOOL_BUTTON_SIZE);
            ui.spacing_mut().item_spacing.x = BAR_GAP;
            // The actions are laid out first, right to left, so the name gets what is left and is cut with "…".
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if button(ui, Icon::X, "Close (Esc)") {
                    is_open = false;
                }
                bar_actions(app, ui, viewer, shown);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    title_and_position(ui, viewer, shown);
                });
            });
        });
    });
    (is_open, placed.response.rect)
}

/// The picture's name and, in a stack, where it is ("2 / 5"), cut to the room left in the bar.
fn title_and_position(ui: &mut egui::Ui, viewer: &Viewer, shown: &Shown) {
    let position = match (shown.is_stack, viewer.mode) {
        (false, _) => String::new(),
        (true, Mode::Grid) => trf("{} images", &[&shown.count]),
        (true, Mode::Single) => format!("{} / {}", viewer.target.index + 1, shown.count),
    };
    let small = theme::regular(theme::UI_SM);
    let position_width = ui.painter().layout_no_wrap(position.clone(), small.clone(), theme::text_secondary()).size().x;
    let title = if shown.name.is_empty() { "Image" } else { shown.name.as_str() };
    let title_width = (ui.available_width() - position_width - BAR_GAP).max(0.0);
    let font = theme::medium(theme::UI_LG);
    let title = crate::projects::truncated(ui, title, font, theme::text_primary(), title_width);
    ui.label(title);
    if !position.is_empty() {
        ui.label(egui::RichText::new(position).font(small).color(theme::text_secondary()));
    }
}

/// The action buttons, right to left.
fn bar_actions(app: &mut FrankApp, ui: &mut egui::Ui, viewer: &mut Viewer, shown: &Shown) {
    let target = viewer.target;
    if button(ui, Icon::Copy, "Copy file path") {
        files::copy_path(app, ui.ctx(), target);
    }
    if button(ui, Icon::DownloadSimple, "Download original…") {
        files::download(app, target);
    }
    if !shown.is_stack && button(ui, Icon::Crop, "Crop") {
        viewer.crop = crop_draft(app, target.item);
        reset_zoom(viewer);
    }
    if shown.is_stack {
        let is_grid = viewer.mode == Mode::Grid;
        if widgets::icon_button(ui, Icon::Images, IconButtonSize::Small, is_grid, "All images").clicked() {
            viewer.mode = if is_grid { Mode::Single } else { Mode::Grid };
        }
        stack_actions(app, ui, viewer, shown);
    }
    if viewer.crop.is_none() && viewer.mode == Mode::Single {
        if button(ui, Icon::MagnifyingGlassPlus, "Zoom in (+)") {
            zoom_by(viewer, ZOOM_STEP);
        }
        let percent = format!("{:.0} %", viewer.zoom * 100.0);
        let fit = widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, &percent);
        if fit.tooltip_with_shortcut("Fit", "0").clicked() {
            reset_zoom(viewer);
        }
        if button(ui, Icon::MagnifyingGlassMinus, "Zoom out (−)") {
            zoom_by(viewer, 1.0 / ZOOM_STEP);
        }
    }
}

/// "Put on top" and "Take out" for the stack image on show.
fn stack_actions(app: &mut FrankApp, ui: &mut egui::Ui, viewer: &mut Viewer, shown: &Shown) {
    if viewer.mode != Mode::Single {
        return;
    }
    let Target { board, item, index } = viewer.target;
    let take_out = |ui: &mut egui::Ui| {
        let button = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Take out");
        button.tooltip("Place this image beside the stack").clicked()
    };
    let put_on_top = |ui: &mut egui::Ui| {
        let button = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Put on top");
        button.tooltip("The stack shows this image").clicked()
    };
    if shown.count > 1 && take_out(ui) {
        let pull = ImageStackPull { board, item, index, at: None };
        if app.dispatch(Command::ImageStack(ImageStackCommand::Pull(pull))).is_ok() {
            viewer.target.index = index.min(shown.count.saturating_sub(2));
        }
    }
    if index > 0 && put_on_top(ui) {
        let reorder = ImageStackReorder { board, item, from: index, to: 0 };
        if app.dispatch(Command::ImageStack(ImageStackCommand::Reorder(reorder))).is_ok() {
            viewer.target.index = 0;
        }
    }
}

fn button(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> bool {
    widgets::icon_button(ui, icon, IconButtonSize::Small, false, tooltip).clicked()
}

/// The caption and the credit, or the crop tool's ratios and buttons. Returns where the bar is, if it shows.
fn bottom_bar(app: &mut FrankApp, ui: &mut egui::Ui, screen: Rect, viewer: &mut Viewer, shown: &Shown) -> Option<Rect> {
    let credit = shown.origin.clone();
    let has_text = !shown.caption.is_empty() || credit.is_some();
    if viewer.crop.is_none() && !has_text {
        return None;
    }
    let bar = Rect::from_min_size(
        pos2(screen.min.x + MARGIN, screen.max.y - MARGIN * 0.5 - BAR_HEIGHT),
        vec2(screen.width() - MARGIN * 2.0, BAR_HEIGHT),
    );
    let placed = ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| {
        widgets::popover_frame().show(ui, |ui| {
            ui.set_height(theme::TOOL_BUTTON_SIZE);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = BAR_GAP;
                if viewer.crop.is_some() {
                    crop_controls(app, ui, viewer);
                    return;
                }
                if !shown.caption.is_empty() {
                    let caption = egui::RichText::new(&shown.caption).font(theme::regular(theme::UI_MD));
                    ui.add(egui::Label::new(caption.color(theme::text_primary())).truncate());
                }
                if let Some(origin) = credit {
                    let line = egui::RichText::new(origin.attribution()).font(theme::regular(theme::UI_SM));
                    let line = line.color(theme::text_secondary());
                    match origin.link() {
                        Some(link) => {
                            ui.hyperlink_to(line, link);
                        }
                        None => {
                            ui.label(line);
                        }
                    }
                }
            });
        });
    });
    Some(placed.response.rect)
}

/// Free, Original, the preset ratios, then Reset, Cancel and Apply.
fn crop_controls(app: &mut FrankApp, ui: &mut egui::Ui, viewer: &mut Viewer) {
    let Some(shown) = shown(app, viewer.target) else { return };
    let natural = app.media.natural_size(&shown.asset, shown.media).unwrap_or(Vec2::splat(1.0));
    let source = [natural.x.round().max(1.0) as u32, natural.y.round().max(1.0) as u32];
    let mut apply = false;
    let mut cancel = false;
    if let Some(draft) = viewer.crop.as_mut() {
        let original = crop::original_ratio(source);
        let mut segments = vec![
            Segment::new(None, SegmentContent::Text("Free")),
            Segment::new(Some(original), SegmentContent::Text("Original")),
        ];
        let presets = PRESET_RATIOS
            .iter()
            .map(|(label, ratio)| Segment::new(Some(*ratio), SegmentContent::Text(label)));
        segments.extend(presets);
        let mut ratio = draft.ratio;
        if widgets::segmented(ui, &mut ratio, &segments).changed() {
            draft.ratio = ratio;
            if let Some(ratio) = ratio {
                draft.crop = Crop::FULL.fit_ratio(source, ratio.value());
            }
        }
        if widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, "Reset").clicked() {
            draft.crop = Crop::FULL;
            draft.ratio = None;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            apply = widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, None, "Apply").clicked();
            cancel = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Cancel").clicked();
        });
    }
    if apply {
        apply_crop(app, viewer);
    }
    if cancel {
        viewer.crop = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_near_a_corner_grabs_it_and_inside_grabs_the_frame() {
        let frame = Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 100.0));
        assert_eq!(grab_at(frame, pos2(298.0, 197.0)), Some(Grab::Corner { is_right: true, is_bottom: true }));
        assert_eq!(grab_at(frame, pos2(200.0, 150.0)), Some(Grab::Frame));
        assert_eq!(grab_at(frame, pos2(10.0, 10.0)), None);
    }

    #[test]
    fn zoom_steps_stay_between_fit_and_the_maximum() {
        let target = Target { board: 1, item: 1, index: 0 };
        let mut viewer = Viewer { target, mode: Mode::Single, zoom: 1.0, pan: vec2(5.0, 5.0), crop: None };
        zoom_by(&mut viewer, 1.0 / ZOOM_STEP);
        assert_eq!((viewer.zoom, viewer.pan), (1.0, Vec2::ZERO), "fit is the smallest, and it recentres");
        for _ in 0..40 {
            zoom_by(&mut viewer, ZOOM_STEP);
        }
        assert_eq!(viewer.zoom, MAX_ZOOM);
    }

    #[test]
    fn a_picture_fits_the_stage_keeping_its_shape() {
        let stage = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 400.0));
        assert_eq!(fit(stage, vec2(200.0, 100.0)), Rect::from_min_max(pos2(0.0, 100.0), pos2(400.0, 300.0)));
    }

    /// One frame with `key` pressed, run like the app does: the viewer takes its keys before the shortcuts.
    fn press(app: &mut FrankApp, ctx: &egui::Context, key: Key) {
        let event = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        let input = egui::RawInput { events: vec![event], ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            take_keys(app, ui.ctx());
            crate::shortcuts::handle(app, ui.ctx());
            show(app, ui.ctx());
        });
        output.textures_delta.clear(); // no renderer in tests
    }

    #[test]
    fn while_the_viewer_is_open_its_keys_skip_the_canvas_and_escape_closes_it() {
        let dir = std::env::temp_dir().join(format!("fc-image-viewer-test-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        let kind = ItemKind::Media { asset: "missing.png".into(), media: MediaKind::Image };
        let create = fc_core::command::ItemCreate {
            board: app.current,
            kind,
            pos: Some(V2::ZERO),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let image = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        let ctx = egui::Context::default();
        open(&mut app, image);
        press(&mut app, &ctx, Key::N);
        assert_eq!(app.tool, crate::tool::Tool::Select, "N doesn't pick the Note tool under the viewer");
        assert!(app.image_viewer_ui.viewer.is_some());
        press(&mut app, &ctx, Key::Escape);
        assert!(app.image_viewer_ui.viewer.is_none(), "Escape closes the viewer");
        press(&mut app, &ctx, Key::N);
        assert_eq!(app.tool, crate::tool::Tool::Note, "with the viewer closed, keys reach the canvas again");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
