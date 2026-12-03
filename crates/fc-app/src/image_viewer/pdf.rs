//! The large PDF viewer (DR5.7.1): one page at a time over the board, with paging, zoom and pan, opened by
//! double-clicking a PDF card (or the card bar's "Open viewer").
//!
//! Pages render off the UI thread: `media::pdf::page_png` (poppler's `pdftoppm`) on a short-lived thread per page,
//! at most [`MAX_IN_FLIGHT`] at once across every viewer (a render outlives the viewer that asked for it), and the
//! finished picture is uploaded when the frame loop picks it up. The page on show renders at the size it covers
//! (a bucket of [`SIDE_STEP`] px, up to [`MAX_SIDE`]) and again sharper when the zoom asks for more; its two
//! neighbours render at [`PREFETCH_SIDE`] so a page turn is instant.
//!
//! **Budget.** At most [`MAX_CACHED_PAGES`] pages stay as textures, the least recently shown going first and the
//! page on show and its neighbours never. A page at 2048 px is about 12 MB, so the worst case (eight pages all
//! zoomed in) is about 95 MB; paging through a document at fit size keeps about 4 MB per page. Closing the viewer
//! drops every texture.
//!
//! Viewing only: nothing here changes the board. "Show on card" is the one action, and it sends `file_update`
//! (`preview_page`), the same command the card's page arrows send.

use super::{BACKDROP_OPACITY, BAR_GAP, BAR_HEIGHT, MARGIN, ZOOM_STEP, arrow_button, button, fit, zoom_and_pan_view};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::media::pdf::{page_count, page_png};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, TooltipExt};
use eframe::egui::{self, Color32, Key, Pos2, Rect, Sense, Vec2, pos2, vec2};
use fc_core::kinds::file::{FileType, FileUpdate, PDF_PAGE_RATIO};
use fc_core::kinds::FileCommand;
use fc_core::{AssetId, BoardId, Command, Id, ItemKind};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

/// Most zoom a page takes, from the fitted size.
// ponytail: the whole page renders at up to `MAX_SIDE` px, so a page fitted to a tall stage (about 1300 px on a 1440p
// screen) stays sharp up to ~1.5x and is upscaled, a little soft, beyond it. Rendering only the visible region
// (`pdftoppm -x -y -W -H`) would keep it sharp up to this limit; do it if people read small print in the viewer.
const MAX_PDF_ZOOM: f32 = 4.0;
/// Rendered sides are multiples of this (px), so a small zoom change doesn't render again.
const SIDE_STEP: u32 = 512;
const MIN_SIDE: u32 = 1024;
/// Longest side a page renders at (px). An A4 page at 2048 px is a 12 MB texture.
const MAX_SIDE: u32 = 2048;
/// Longest side of the pages next to the one on show (px): 3 MB each for A4.
const PREFETCH_SIDE: u32 = 1024;
/// `pdftoppm` renders running at once, for all viewers together.
const MAX_IN_FLIGHT: usize = 2;
/// Pages kept as textures.
const MAX_CACHED_PAGES: usize = 8;
/// A page still rendering after this long says so, instead of staying a blank sheet.
const SLOW_RENDER_AFTER: Duration = Duration::from_secs(3);
/// How soon a viewer asks again for a render slot when all of them were taken.
const SLOT_RETRY_AFTER: Duration = Duration::from_millis(100);

/// Shown on the grey sheet of a page that is taking long.
const SLOW_RENDER_LABEL: &str = "Still rendering\u{2026}";

/// Renders running now, from every viewer. A thread holds a [`RenderSlot`] until its render ends, even when the
/// viewer that asked for it has closed, so closing and reopening the viewer can't pile up `pdftoppm` processes.
static RENDERS_RUNNING: AtomicUsize = AtomicUsize::new(0);

/// One of the [`MAX_IN_FLIGHT`] places to render in. Given back when dropped, also if the thread panics.
struct RenderSlot(&'static AtomicUsize);

impl RenderSlot {
    /// A free slot, or `None` when [`MAX_IN_FLIGHT`] renders are running.
    fn take() -> Option<RenderSlot> {
        RenderSlot::take_from(&RENDERS_RUNNING)
    }

    fn take_from(running: &'static AtomicUsize) -> Option<RenderSlot> {
        let mut count = running.load(Ordering::Acquire);
        loop {
            if count >= MAX_IN_FLIGHT {
                return None;
            }
            match running.compare_exchange_weak(count, count + 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return Some(RenderSlot(running)),
                Err(actual) => count = actual,
            }
        }
    }
}

impl Drop for RenderSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// What the page-turn buttons and the page badge say while the page count is still being read.
const COUNTING_LABEL: &str = "Page";

/// The PDF on show, and everything the viewer keeps about it.
pub(super) struct PdfViewer {
    board: BoardId,
    item: Id,
    asset: AssetId,
    /// The file's own name, for the top bar.
    name: String,
    path: PathBuf,
    nav: Nav,
    pages: PageCache,
    /// Whether the page count has been asked for (on the first frame, when there is a context to wake).
    has_asked_count: bool,
}

/// Where the viewer is in the document and in the page.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Nav {
    /// The page on show, from 0.
    page: u32,
    /// How many pages the PDF has, once known.
    count: Option<u32>,
    /// 1 = the page fits the stage.
    zoom: f32,
    /// Offset of the page's centre from the stage's centre (points).
    pan: Vec2,
}

impl Nav {
    fn last_page(&self) -> u32 {
        self.count.map_or(self.page, |count| count.saturating_sub(1))
    }

    /// Shows `page`, kept inside the document. A new page starts fitted.
    fn go_to(&mut self, page: u32) {
        let page = page.min(self.last_page());
        if page != self.page {
            self.page = page;
            self.reset_zoom();
        }
    }

    /// The next page (`delta` 1) or the previous one (`delta` -1); the first and last stay put.
    fn step(&mut self, delta: i32) {
        self.go_to(self.page.saturating_add_signed(delta));
    }

    /// Records the page count, and pulls the page on show inside it.
    fn set_count(&mut self, count: Option<u32>) {
        // A PDF `pdfinfo` can't read counts as one page.
        let count = count.filter(|count| *count > 0).unwrap_or(1);
        self.count = Some(count);
        self.go_to(self.page);
    }

    fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(1.0, MAX_PDF_ZOOM);
        if self.zoom <= 1.0 {
            self.pan = Vec2::ZERO;
        }
    }

    fn reset_zoom(&mut self) {
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
    }

    fn has_previous(&self) -> bool {
        self.page > 0
    }

    fn has_next(&self) -> bool {
        self.page < self.last_page()
    }
}

/// What a worker thread sends back.
enum Arrival {
    Page { page: u32, side: u32, image: Result<egui::ColorImage, String> },
    Count(Option<u32>),
}

struct CachedPage {
    texture: egui::TextureHandle,
    /// Longest side it was rendered at (px).
    side: u32,
    /// Counts up each time the page is drawn, so the least recently shown goes first.
    last_shown: u64,
}

/// The rendered pages and the renders on their way.
struct PageCache {
    pages: HashMap<u32, CachedPage>,
    /// Page and the side it is rendering at, for the renders this viewer started.
    in_flight: HashMap<u32, u32>,
    /// When each page without a picture was first asked for, to say so when it takes long.
    asked_at: HashMap<u32, Instant>,
    /// Pages that couldn't be drawn, with why (no poppler, a damaged file).
    failed: HashMap<u32, String>,
    arrivals: Receiver<Arrival>,
    sender: Sender<Arrival>,
    shown_count: u64,
}

impl PageCache {
    fn new() -> Self {
        let (sender, arrivals) = mpsc::channel();
        PageCache {
            pages: HashMap::new(),
            in_flight: HashMap::new(),
            asked_at: HashMap::new(),
            failed: HashMap::new(),
            arrivals,
            sender,
            shown_count: 0,
        }
    }

    /// Starts rendering `page` at `side` px unless a picture that sharp is cached or on its way, or every render
    /// slot is busy (the call is made again soon).
    fn want(&mut self, ctx: &egui::Context, path: &Path, page: u32, side: u32) {
        let is_sharp_enough = self.pages.get(&page).is_some_and(|cached| cached.side >= side);
        let is_coming = self.in_flight.get(&page).is_some_and(|rendering| *rendering >= side);
        if is_sharp_enough || is_coming || self.failed.contains_key(&page) {
            return;
        }
        self.asked_at.entry(page).or_insert_with(Instant::now);
        let Some(slot) = RenderSlot::take() else {
            // The slots may be held by renders of a viewer that closed, which wake nobody.
            ctx.request_repaint_after(SLOT_RETRY_AFTER);
            return;
        };
        self.in_flight.insert(page, side);
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        let path = path.to_owned();
        let spawned = std::thread::Builder::new().name("fc-pdf-viewer".to_owned()).spawn(move || {
            let _slot = slot;
            let image = render(&path, page, side);
            // The viewer may have closed meanwhile; then nobody is listening and there is nothing to wake.
            if sender.send(Arrival::Page { page, side, image }).is_ok() {
                ctx.request_repaint();
            }
        });
        if let Err(error) = spawned {
            self.in_flight.remove(&page);
            self.failed.insert(page, format!("couldn't start a render: {error}"));
        }
    }

    /// Asks `pdfinfo` for the page count on a worker.
    fn ask_count(&self, ctx: &egui::Context, path: &Path) {
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        let path = path.to_owned();
        let spawned = std::thread::Builder::new().name("fc-pdf-count".to_owned()).spawn(move || {
            if sender.send(Arrival::Count(page_count(&path))).is_ok() {
                ctx.request_repaint();
            }
        });
        // Without a count the viewer shows one page, which is what a PDF `pdfinfo` can't read gets anyway.
        drop(spawned);
    }

    /// Takes the finished work: uploads pages as textures and returns the page count if it arrived.
    fn receive(&mut self, ctx: &egui::Context) -> Option<Option<u32>> {
        let mut count = None;
        while let Ok(arrival) = self.arrivals.try_recv() {
            match arrival {
                Arrival::Count(found) => count = Some(found),
                Arrival::Page { page, side, image } => self.store(ctx, page, side, image),
            }
        }
        count
    }

    fn store(&mut self, ctx: &egui::Context, page: u32, side: u32, image: Result<egui::ColorImage, String>) {
        if self.in_flight.get(&page).is_some_and(|rendering| *rendering == side) {
            self.in_flight.remove(&page);
        }
        self.asked_at.remove(&page);
        match image {
            Ok(image) => {
                let is_sharper = self.pages.get(&page).is_none_or(|cached| side >= cached.side);
                if is_sharper {
                    let name = format!("fc-pdf-viewer-{page}");
                    let texture = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
                    self.pages.insert(page, CachedPage { texture, side, last_shown: self.shown_count });
                }
            }
            Err(message) => {
                self.failed.insert(page, message);
            }
        }
    }

    /// How long `page` has been asked for without a picture, when it has.
    fn waiting_for(&self, page: u32) -> Option<Duration> {
        self.asked_at.get(&page).map(Instant::elapsed)
    }

    /// The page, marked as shown just now.
    fn show(&mut self, page: u32) -> Option<&CachedPage> {
        self.shown_count += 1;
        let tick = self.shown_count;
        let cached = self.pages.get_mut(&page)?;
        cached.last_shown = tick;
        Some(cached)
    }

    /// Drops the least recently shown pages while there are more than [`MAX_CACHED_PAGES`]. The page on show and
    /// its neighbours stay.
    fn evict(&mut self, current: u32) {
        let candidates: Vec<(u32, u64)> = self.pages.iter().map(|(page, cached)| (*page, cached.last_shown)).collect();
        for page in eviction_order(&candidates, current, MAX_CACHED_PAGES) {
            self.pages.remove(&page);
        }
    }
}

/// Which pages to drop so that at most `limit` are left: the least recently shown first, never `current` or the
/// pages next to it. `pages` holds (page, tick of the last time it was shown).
fn eviction_order(pages: &[(u32, u64)], current: u32, limit: usize) -> Vec<u32> {
    let is_near = |page: u32| page.abs_diff(current) <= 1;
    let mut droppable: Vec<(u32, u64)> = pages.iter().copied().filter(|(page, _)| !is_near(*page)).collect();
    droppable.sort_by_key(|(_, last_shown)| *last_shown);
    let excess = pages.len().saturating_sub(limit);
    droppable.into_iter().take(excess).map(|(page, _)| page).collect()
}

/// The side to render a page at for a stage that shows it at `display_px` physical pixels: a multiple of
/// [`SIDE_STEP`], between [`MIN_SIDE`] and [`MAX_SIDE`].
fn side_for(display_px: f32) -> u32 {
    let steps = (display_px.max(0.0) / SIDE_STEP as f32).ceil() as u32;
    steps.saturating_mul(SIDE_STEP).clamp(MIN_SIDE, MAX_SIDE)
}

/// Page `page` (from 0) as pixels. Blocking: runs on a worker.
fn render(path: &Path, page: u32, side: u32) -> Result<egui::ColorImage, String> {
    let png = page_png(path, page, side)?;
    let decoded = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .map_err(|error| format!("pdftoppm's PNG: {error}"))?
        .to_rgba8();
    let size = [decoded.width() as usize, decoded.height() as usize];
    Ok(egui::ColorImage::from_rgba_unmultiplied(size, decoded.as_raw()))
}

impl PdfViewer {
    /// A viewer for the PDF card `item` on the open board, starting at the page the card shows. `None` when the
    /// item is not a PDF card with a file.
    pub(super) fn open(app: &FrankApp, item: Id) -> Option<PdfViewer> {
        let ItemKind::File(attachment) = &app.doc.item(item)?.kind else { return None };
        let asset = attachment.asset.clone()?;
        if attachment.file_type() != FileType::Pdf {
            return None;
        }
        let path = fc_core::assets::asset_path(&app.media.assets_dir, &asset);
        let count = app.media.pdf.page_count(&asset);
        let mut nav = Nav { page: attachment.preview_page, count: None, zoom: 1.0, pan: Vec2::ZERO };
        if count.is_some() {
            nav.set_count(count);
        }
        Some(PdfViewer {
            board: app.current,
            item,
            asset,
            name: attachment.file_name.clone(),
            path,
            nav,
            pages: PageCache::new(),
            has_asked_count: count.is_some(),
        })
    }
}

/// One frame of the viewer. Returns whether it stays open.
pub(super) fn show(app: &mut FrankApp, ctx: &egui::Context, viewer: &mut PdfViewer, keys: &[Key]) -> bool {
    if !is_still_on_board(app, viewer) {
        return false;
    }
    if !viewer.has_asked_count {
        viewer.has_asked_count = true;
        viewer.pages.ask_count(ctx, &viewer.path);
    }
    if let Some(count) = viewer.pages.receive(ctx) {
        viewer.nav.set_count(count);
    }
    let mut is_open = handle_keys(&mut viewer.nav, keys);
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("fc-pdf-viewer"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            // Above the toolbar and the breadcrumb, which live in the same order.
            ui.ctx().move_to_top(ui.layer_id());
            let (rect, backdrop) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            ui.painter().rect_filled(rect, 0.0, theme::DARK.bg_canvas.gamma_multiply(BACKDROP_OPACITY));
            let (stays_open, top) = top_bar(app, ui, rect, viewer);
            is_open &= stays_open;
            let bottom = bottom_bar(ui, rect, &mut viewer.nav).map_or(rect.max.y - MARGIN, |bar| bar.top());
            let stage = Rect::from_min_max(
                pos2(rect.min.x + MARGIN, top.bottom() + MARGIN * 0.5),
                pos2(rect.max.x - MARGIN, bottom - MARGIN * 0.5),
            );
            request_pages(ui.ctx(), viewer, stage);
            let page_rect = page_stage(ui, stage, &backdrop, viewer);
            side_arrows(ui, stage, &mut viewer.nav);
            let clicked_backdrop = backdrop.clicked()
                && backdrop.interact_pointer_pos().is_some_and(|pos| page_rect.is_none_or(|r| !r.contains(pos)));
            is_open &= !clicked_backdrop;
        });
    viewer.pages.evict(viewer.nav.page);
    is_open
}

/// The card is still there, on the board that is open, with the same file (the viewer closes otherwise).
fn is_still_on_board(app: &FrankApp, viewer: &PdfViewer) -> bool {
    if viewer.board != app.current {
        return false;
    }
    let Some(item) = app.doc.item(viewer.item) else { return false };
    matches!(&item.kind, ItemKind::File(attachment) if attachment.asset.as_deref() == Some(viewer.asset.as_str()))
}

/// Escape, the paging keys and + / - / 0. Returns whether the viewer stays open.
fn handle_keys(nav: &mut Nav, keys: &[Key]) -> bool {
    for key in keys {
        match key {
            Key::Escape => return false,
            Key::ArrowRight | Key::ArrowDown | Key::PageDown | Key::Space => nav.step(1),
            Key::ArrowLeft | Key::ArrowUp | Key::PageUp => nav.step(-1),
            Key::Home => nav.go_to(0),
            Key::End => nav.go_to(nav.last_page()),
            Key::Plus | Key::Equals => nav.zoom_by(ZOOM_STEP),
            Key::Minus => nav.zoom_by(1.0 / ZOOM_STEP),
            Key::Num0 => nav.reset_zoom(),
            _ => {}
        }
    }
    true
}

/// Asks for the page on show at the size the stage and zoom need, then its neighbours at a smaller one.
fn request_pages(ctx: &egui::Context, viewer: &mut PdfViewer, stage: Rect) {
    let display_px = stage.size().max_elem() * viewer.nav.zoom * ctx.pixels_per_point();
    let page = viewer.nav.page;
    viewer.pages.want(ctx, &viewer.path, page, side_for(display_px));
    let neighbours = [page.checked_sub(1), page.checked_add(1).filter(|next| *next <= viewer.nav.last_page())];
    for neighbour in neighbours.into_iter().flatten() {
        viewer.pages.want(ctx, &viewer.path, neighbour, PREFETCH_SIDE);
    }
}

/// The page on the stage with zoom and pan, or its place in grey while it renders. Returns where it is on screen.
fn page_stage(ui: &mut egui::Ui, stage: Rect, backdrop: &egui::Response, viewer: &mut PdfViewer) -> Option<Rect> {
    let page = viewer.nav.page;
    let Some(cached) = viewer.pages.show(page) else {
        let message = viewer.pages.failed.get(&page).map(String::as_str);
        let waited = viewer.pages.waiting_for(page);
        if waited.is_some_and(|waited| waited < SLOW_RENDER_AFTER) {
            ui.ctx().request_repaint_after(SLOW_RENDER_AFTER);
        }
        paint_missing_page(ui, stage, message, waited.is_some_and(|waited| waited >= SLOW_RENDER_AFTER));
        return None;
    };
    let natural = cached.texture.size_vec2();
    let texture = cached.texture.id();
    let fitted = fit(stage, natural);
    let nav = &mut viewer.nav;
    zoom_and_pan_view(ui, stage, backdrop, (&mut nav.zoom, &mut nav.pan), MAX_PDF_ZOOM, fitted.size());
    let rect = Rect::from_center_size(fitted.center() + nav.pan, fitted.size() * nav.zoom);
    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    // White is the texture's tint (the page as it is), not a chrome colour.
    ui.painter().with_clip_rect(stage).image(texture, rect, uv, Color32::WHITE);
    Some(rect.intersect(stage))
}

/// A page that isn't there yet: a grey sheet while it renders (the dark theme's skeleton, like the image viewer's
/// E-02), or the reason it can't be drawn.
fn paint_missing_page(ui: &egui::Ui, stage: Rect, failure: Option<&str>, is_slow: bool) {
    let Some(message) = failure else {
        let sheet = fit(stage, vec2(1.0, PDF_PAGE_RATIO));
        ui.painter().rect_filled(sheet, theme::RADIUS_LG, theme::DARK.bg_pressed);
        if is_slow {
            let center = sheet.center();
            let font = theme::regular(theme::UI_MD);
            let color = theme::DARK.text_secondary;
            ui.painter().text(center, egui::Align2::CENTER_CENTER, SLOW_RENDER_LABEL, font, color);
        }
        return;
    };
    let font = theme::regular(theme::UI_LG);
    let text = format!("Can't show this page: {message}");
    ui.painter().text(stage.center(), egui::Align2::CENTER_CENTER, text, font, theme::DARK.text_primary);
}

/// Previous and next page buttons at the stage's sides.
fn side_arrows(ui: &mut egui::Ui, stage: Rect, nav: &mut Nav) {
    let left = pos2(stage.left(), stage.center().y);
    if nav.has_previous() && arrow_button(ui, left, Icon::CaretLeft, "Previous page (\u{2190})") {
        nav.step(-1);
    }
    let right = pos2(stage.right(), stage.center().y);
    if nav.has_next() && arrow_button(ui, right, Icon::CaretRight, "Next page (\u{2192})") {
        nav.step(1);
    }
}

/// The file's name, the page, zoom, actions and Close. Returns `false` when Close was clicked, and where the bar is.
fn top_bar(app: &mut FrankApp, ui: &mut egui::Ui, screen: Rect, viewer: &mut PdfViewer) -> (bool, Rect) {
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
                bar_actions(app, ui, viewer);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    title_and_position(ui, viewer);
                });
            });
        });
    });
    (is_open, placed.response.rect)
}

/// The file's name and "3 / 12", cut to the room left in the bar.
fn title_and_position(ui: &mut egui::Ui, viewer: &PdfViewer) {
    let position = position_label(&viewer.nav);
    let small = theme::regular(theme::UI_SM);
    let position_width = ui.painter().layout_no_wrap(position.clone(), small.clone(), theme::text_secondary()).size().x;
    let title = if viewer.name.is_empty() { "PDF" } else { viewer.name.as_str() };
    let title_width = (ui.available_width() - position_width - BAR_GAP).max(0.0);
    let font = theme::medium(theme::UI_LG);
    let title = crate::projects::truncated(ui, title, font, theme::text_primary(), title_width);
    ui.label(title);
    ui.label(egui::RichText::new(position).font(small).color(theme::text_secondary()));
}

/// "3 / 12", or "Page 3" while the count is being read.
fn position_label(nav: &Nav) -> String {
    match nav.count {
        Some(count) => format!("{} / {count}", nav.page + 1),
        None => format!("{COUNTING_LABEL} {}", nav.page + 1),
    }
}

/// Show on card, Open in the system's app and the zoom buttons, right to left.
fn bar_actions(app: &mut FrankApp, ui: &mut egui::Ui, viewer: &mut PdfViewer) {
    if button(ui, Icon::MagnifyingGlassPlus, "Zoom in (+)") {
        viewer.nav.zoom_by(ZOOM_STEP);
    }
    let percent = format!("{:.0} %", viewer.nav.zoom * 100.0);
    let fit_button = widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, &percent);
    if fit_button.tooltip_with_shortcut("Fit", "0").clicked() {
        viewer.nav.reset_zoom();
    }
    if button(ui, Icon::MagnifyingGlassMinus, "Zoom out (-)") {
        viewer.nav.zoom_by(1.0 / ZOOM_STEP);
    }
    if button(ui, Icon::Export, "Open in the system's app") {
        crate::import::open_in_system(app, &viewer.asset);
    }
    let shown_on_card = card_page(app, viewer) == Some(viewer.nav.page);
    if !shown_on_card {
        let show_on_card = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Show on card");
        if show_on_card.tooltip("The card shows this page").clicked() {
            set_card_page(app, viewer);
        }
    }
}

/// The page the PDF card shows now.
fn card_page(app: &FrankApp, viewer: &PdfViewer) -> Option<u32> {
    match &app.doc.item(viewer.item)?.kind {
        ItemKind::File(attachment) => Some(attachment.preview_page),
        _ => None,
    }
}

/// Makes the card show the page on show (`file_update`).
fn set_card_page(app: &mut FrankApp, viewer: &PdfViewer) {
    let update = FileUpdate {
        board: viewer.board,
        item: viewer.item,
        preview_page: Some(viewer.nav.page),
        ..Default::default()
    };
    // A refusal reaches the status line through `dispatch`.
    let _ = app.dispatch(Command::File(FileCommand::Update(update)));
}

/// Previous, "3 / 12" and next, for a PDF with more than one page. Returns where the bar is, if it shows.
fn bottom_bar(ui: &mut egui::Ui, screen: Rect, nav: &mut Nav) -> Option<Rect> {
    if nav.count.is_none_or(|count| count < 2) {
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
                // Centre the three controls: the label is as wide as its text, the buttons are one tool button.
                let label = position_label(nav);
                let font = theme::medium(theme::UI_MD);
                let label_width = ui.painter().layout_no_wrap(label.clone(), font, theme::text_primary()).size().x;
                let controls_width = theme::TOOL_BUTTON_SIZE * 2.0 + label_width + BAR_GAP * 2.0;
                ui.add_space(((ui.available_width() - controls_width) * 0.5).max(0.0));
                let previous = ui.add_enabled_ui(nav.has_previous(), |ui| {
                    widgets::icon_button(ui, Icon::CaretLeft, IconButtonSize::Small, false, "Previous page")
                });
                if previous.inner.clicked() {
                    nav.step(-1);
                }
                ui.label(egui::RichText::new(label).font(theme::medium(theme::UI_MD)).color(theme::text_primary()));
                let next = ui.add_enabled_ui(nav.has_next(), |ui| {
                    widgets::icon_button(ui, Icon::CaretRight, IconButtonSize::Small, false, "Next page")
                });
                if next.inner.clicked() {
                    nav.step(1);
                }
            });
        });
    });
    Some(placed.response.rect)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::kinds::file::Attachment;
    use fc_core::{V2, command};

    fn nav(page: u32, count: Option<u32>) -> Nav {
        Nav { page, count, zoom: 1.0, pan: Vec2::ZERO }
    }

    #[test]
    fn paging_stops_at_the_first_and_last_page() {
        let mut nav = nav(0, Some(3));
        nav.step(-1);
        assert_eq!(nav.page, 0);
        nav.step(1);
        nav.step(1);
        nav.step(1);
        assert_eq!(nav.page, 2, "the last page is the end");
        assert!(!nav.has_next() && nav.has_previous());
    }

    #[test]
    fn paging_waits_for_the_page_count() {
        let mut nav = nav(0, None);
        nav.step(1);
        assert_eq!(nav.page, 0, "an unknown length gives no next page");
        nav.set_count(Some(12));
        nav.step(1);
        assert_eq!(nav.page, 1);
    }

    #[test]
    fn a_card_page_past_the_end_opens_on_the_last_page_and_an_unreadable_count_is_one_page() {
        let mut past_end = nav(40, None);
        past_end.set_count(Some(5));
        assert_eq!(past_end.page, 4);
        let mut unreadable = nav(3, None);
        unreadable.set_count(None);
        assert_eq!((unreadable.page, unreadable.count), (0, Some(1)));
    }

    #[test]
    fn a_new_page_starts_fitted_and_zoom_stays_between_fit_and_the_maximum() {
        let mut nav = nav(0, Some(3));
        for _ in 0..40 {
            nav.zoom_by(ZOOM_STEP);
        }
        assert_eq!(nav.zoom, MAX_PDF_ZOOM);
        nav.pan = vec2(30.0, 30.0);
        nav.step(1);
        assert_eq!((nav.zoom, nav.pan), (1.0, Vec2::ZERO));
        nav.zoom_by(1.0 / ZOOM_STEP);
        assert_eq!(nav.zoom, 1.0, "fit is the smallest");
    }

    #[test]
    fn the_paging_keys_move_and_escape_closes() {
        let mut nav = nav(1, Some(5));
        assert!(handle_keys(&mut nav, &[Key::PageDown, Key::ArrowRight, Key::Space]));
        assert_eq!(nav.page, 4);
        assert!(handle_keys(&mut nav, &[Key::Home]));
        assert_eq!(nav.page, 0);
        assert!(handle_keys(&mut nav, &[Key::End]));
        assert_eq!(nav.page, 4);
        assert!(!handle_keys(&mut nav, &[Key::Escape]));
    }

    #[test]
    fn the_render_size_follows_the_zoom_in_steps_inside_the_budget() {
        assert_eq!(side_for(0.0), MIN_SIDE);
        assert_eq!(side_for(900.0), MIN_SIDE);
        assert_eq!(side_for(1100.0), 1536);
        assert_eq!(side_for(1537.0), MAX_SIDE);
        assert_eq!(side_for(50_000.0), MAX_SIDE, "a huge zoom never asks for more than the cap");
    }

    #[test]
    fn eviction_drops_the_least_recently_shown_and_keeps_the_current_page_and_its_neighbours() {
        let pages: Vec<(u32, u64)> = (0..10).map(|page| (page, u64::from(page))).collect();
        let dropped = eviction_order(&pages, 9, 8);
        assert_eq!(dropped, vec![0, 1], "oldest first");
        let near = eviction_order(&pages, 0, 8);
        assert_eq!(near, vec![2, 3], "pages 0 and 1 are the current page and its neighbour");
        assert!(eviction_order(&pages[..8], 3, 8).is_empty(), "within the budget nothing goes");
    }

    fn file_card(app: &mut FrankApp, file_name: &str) -> Id {
        let asset = Some("missing.pdf".into());
        let attachment = Attachment { asset, file_name: file_name.into(), ..Default::default() };
        let create = command::ItemCreate {
            board: app.current,
            kind: ItemKind::File(attachment),
            pos: Some(V2::ZERO),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
    }

    /// One frame with `key` pressed, run like the app does: the viewer takes its keys before the shortcuts.
    fn press(app: &mut FrankApp, ctx: &egui::Context, key: Key) {
        let modifiers = Default::default();
        let event = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        let input = egui::RawInput { events: vec![event], ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            super::super::take_keys(app, ui.ctx());
            crate::shortcuts::handle(app, ui.ctx());
            super::super::show(app, ui.ctx());
        });
        output.textures_delta.clear(); // no renderer in tests
    }

    #[test]
    fn only_a_pdf_card_with_a_file_opens_the_viewer() {
        let dir = std::env::temp_dir().join(format!("fc-pdf-viewer-open-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        let pdf = file_card(&mut app, "pitch.pdf");
        let text = file_card(&mut app, "notes.txt");
        assert!(PdfViewer::open(&app, pdf).is_some());
        assert!(PdfViewer::open(&app, text).is_none());
        assert!(PdfViewer::open(&app, 9_999).is_none(), "an item that isn't there");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn while_the_pdf_viewer_is_open_its_keys_skip_the_canvas_and_escape_closes_it() {
        let dir = std::env::temp_dir().join(format!("fc-pdf-viewer-keys-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        let pdf = file_card(&mut app, "pitch.pdf");
        let ctx = egui::Context::default();
        super::super::open_pdf(&mut app, pdf);
        assert!(super::super::is_open(&app));
        press(&mut app, &ctx, Key::N);
        assert_eq!(app.tool, crate::tool::Tool::Select, "N doesn't pick the Note tool under the viewer");
        assert!(app.image_viewer_ui.pdf.is_some());
        press(&mut app, &ctx, Key::Escape);
        assert!(app.image_viewer_ui.pdf.is_none(), "Escape closes the viewer");
        press(&mut app, &ctx, Key::N);
        assert_eq!(app.tool, crate::tool::Tool::Note, "with the viewer closed, keys reach the canvas again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleting_the_card_closes_the_viewer() {
        let dir = std::env::temp_dir().join(format!("fc-pdf-viewer-gone-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        let pdf = file_card(&mut app, "pitch.pdf");
        let ctx = egui::Context::default();
        super::super::open_pdf(&mut app, pdf);
        let delete = command::ItemsDelete { board: app.current, items: vec![pdf] };
        app.dispatch(Command::ItemsDelete(delete)).unwrap();
        press(&mut app, &ctx, Key::ArrowRight);
        assert!(app.image_viewer_ui.pdf.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A two-page PDF with no content; poppler rebuilds the missing cross-reference table.
    const TWO_PAGE_PDF: &[u8] = b"%PDF-1.1\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
2 0 obj<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2>>endobj\n\
3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 300]>>endobj\n\
4 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 200]>>endobj\n\
trailer<</Root 1 0 R/Size 5>>\n%%EOF\n";

    /// Runs frames until `done` holds for the open viewer, or ten seconds pass.
    fn run_until(app: &mut FrankApp, ctx: &egui::Context, done: impl Fn(&PdfViewer) -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| super::super::show(app, ui.ctx()));
            output.textures_delta.clear();
            if app.image_viewer_ui.pdf.as_ref().is_some_and(&done) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn a_pdf_renders_page_by_page_and_the_page_turn_shows_the_next_page() {
        if std::process::Command::new("pdftoppm").arg("-v").output().is_err() {
            println!("skipped: poppler isn't installed on this machine");
            return;
        }
        let dir = std::env::temp_dir().join(format!("fc-pdf-viewer-real-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        std::fs::create_dir_all(&app.media.assets_dir).unwrap();
        std::fs::write(app.media.assets_dir.join("two-pages.pdf"), TWO_PAGE_PDF).unwrap();
        let attachment = Attachment {
            asset: Some("two-pages.pdf".into()),
            file_name: "two-pages.pdf".into(),
            ..Default::default()
        };
        let create = command::ItemCreate {
            board: app.current,
            kind: ItemKind::File(attachment),
            pos: Some(V2::ZERO),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let card = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        let ctx = egui::Context::default();
        super::super::open_pdf(&mut app, card);
        run_until(&mut app, &ctx, |viewer| viewer.nav.count == Some(2) && viewer.pages.pages.contains_key(&0));
        let viewer = app.image_viewer_ui.pdf.as_ref().expect("still open");
        assert_eq!(viewer.nav.count, Some(2));
        assert!(viewer.pages.pages.contains_key(&0), "the first page rendered");
        press(&mut app, &ctx, Key::PageDown);
        run_until(&mut app, &ctx, |viewer| viewer.pages.pages.contains_key(&1));
        let viewer = app.image_viewer_ui.pdf.as_ref().expect("still open");
        assert_eq!(viewer.nav.page, 1);
        let second = viewer.pages.pages.get(&1).expect("the second page rendered");
        let size = second.texture.size_vec2();
        assert!(size.x > size.y, "the second page is landscape: {size:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn renders_are_capped_across_viewers_and_a_finished_render_frees_its_slot() {
        static RUNNING: AtomicUsize = AtomicUsize::new(0);
        let first = RenderSlot::take_from(&RUNNING).expect("the first slot is free");
        let second = RenderSlot::take_from(&RUNNING).expect("the second slot is free");
        assert!(RenderSlot::take_from(&RUNNING).is_none(), "a third render waits, whichever viewer asks");
        drop(first);
        let third = RenderSlot::take_from(&RUNNING).expect("a finished render gives its slot back");
        drop((second, third));
        assert_eq!(RUNNING.load(Ordering::Acquire), 0);
    }

    #[test]
    fn a_pdf_that_cannot_be_drawn_says_so_instead_of_waiting_forever() {
        let dir = std::env::temp_dir().join(format!("fc-pdf-viewer-broken-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        let pdf = file_card(&mut app, "missing.pdf");
        let ctx = egui::Context::default();
        super::super::open_pdf(&mut app, pdf);
        run_until(&mut app, &ctx, |viewer| viewer.pages.failed.contains_key(&0));
        let viewer = app.image_viewer_ui.pdf.as_ref().expect("still open");
        assert!(viewer.pages.failed.contains_key(&0), "the render of a missing file fails");
        assert!(viewer.pages.in_flight.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
