//! The image bank window (DR15.4): search free images on Openverse and click one to put it on the board with its
//! credit (author, source, licence). Opened from the toolbar's More menu or the canvas menu ("Image bank…").
//!
//! Searches, thumbnails and downloads run on the web worker (`net.rs`); the window only sends jobs and shows what
//! came back. A placed image is the same two commands as an image URL (`item_create`, then `item_update` with the
//! credit as `origin`), placed by `web::place_media` when the download lands. MCP parity: `image_bank_search` and
//! `image_bank_add`.
//!
//! Budget: one page of [`fc_net::image_bank::PAGE_SIZE`] results; their thumbnails are textures of at most 256 px
//! (about 5 MB), dropped when the window closes or the page changes.

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::net::Job;
use crate::theme;
use crate::toast::{self, Toast};
use crate::widgets::{self, ButtonKind, ButtonSize, Segment, SegmentContent, TooltipExt};
use eframe::egui::{self, Color32, Key, RichText, Sense, Stroke, StrokeKind, vec2};
use fc_core::{BoardId, V2, v2};
use fc_net::image_bank::{BankFilters, BankImage, BankPage, MAX_PAGE, Orientation};
use std::collections::HashMap;
use crate::i18n::trf;

/// Width of the window's content (points): four tiles and their gaps.
const WINDOW_WIDTH: f32 = COLUMNS as f32 * TILE_WIDTH + (COLUMNS - 1) as f32 * TILE_GAP;
const COLUMNS: usize = 4;
/// A result tile: its picture and one credit line under it (points, on the 4 px grid).
const TILE_WIDTH: f32 = 144.0;
const TILE_PICTURE_HEIGHT: f32 = 108.0;
const TILE_GAP: f32 = 8.0;
/// Rows shown before the grid scrolls.
const ROWS_SHOWN: f32 = 3.0;
/// Space between the search row, the hint, the grid and the pager.
const SECTION_GAP: f32 = 12.0;
/// Each next image from the same window lands this far from the last one, so they don't pile up (world units).
const PLACE_STEP: f32 = 24.0;
/// The search field's width; the Search button sits right of it.
const SEARCH_FIELD_WIDTH: f32 = WINDOW_WIDTH - 88.0;
/// What the "Commercial use" filter does and doesn't promise.
const COMMERCIAL_USE_HINT: &str = "Hides licences marked non-commercial. The licence is what the source says; check \
                                   it on the picture's page. No-derivatives (ND) licences don't allow changes.";

/// The image bank's UI state, kept in `WebState`.
#[derive(Default)]
pub struct ImageBankState {
    window: Option<BankWindow>,
}

/// A search as it was sent: the words, the filters and the page. An answer is shown only for the search last sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Search {
    pub query: String,
    pub filters: BankFilters,
    pub page: u32,
}

struct BankWindow {
    /// The board and point the first image goes to (world units).
    board: BoardId,
    at: V2,
    placed: usize,
    query: String,
    /// Licence and shape filters, sent with every search (DR15.4).
    filters: BankFilters,
    is_new: bool,
    /// The search sent last; answers for any other search are stale and dropped.
    asked: Option<Search>,
    page: Option<BankPage>,
    error: Option<String>,
    thumbnails: HashMap<String, Thumbnail>,
}

enum Thumbnail {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

/// Opens the window, adding to the open board at world point `at` (the toolbar's More menu passes the middle of
/// the view).
pub fn open(app: &mut FrankApp, at: V2) {
    let window = BankWindow {
        board: app.current,
        at,
        placed: 0,
        query: String::new(),
        filters: BankFilters::default(),
        is_new: true,
        asked: None,
        page: None,
        error: None,
        thumbnails: HashMap::new(),
    };
    app.web.bank.window = Some(window);
}

/// A page of results came back from the worker.
pub fn receive_page(app: &mut FrankApp, search: Search, result: Result<BankPage, String>) {
    let Some(window) = &mut app.web.bank.window else { return };
    if window.asked.as_ref() != Some(&search) {
        return;
    }
    window.thumbnails.clear();
    match result {
        Ok(found) => {
            window.error = None;
            let jobs: Vec<Job> = found.images.iter().map(|image| Job::BankThumbnail { image: image.clone() }).collect();
            for image in &found.images {
                window.thumbnails.insert(image.id.clone(), Thumbnail::Loading);
            }
            window.page = Some(found);
            for job in jobs {
                super::submit(app, job);
            }
        }
        Err(reason) => {
            window.page = None;
            window.error = Some(reason);
        }
    }
}

/// A thumbnail came back from the worker; it is kept only if its result is still shown.
pub fn receive_thumbnail(app: &mut FrankApp, ctx: &egui::Context, id: String, thumbnail: Option<egui::ColorImage>) {
    let Some(window) = &mut app.web.bank.window else { return };
    let Some(slot) = window.thumbnails.get_mut(&id) else { return };
    *slot = match thumbnail {
        Some(pixels) => Thumbnail::Ready(ctx.load_texture(format!("fc-bank-{id}"), pixels, Default::default())),
        None => Thumbnail::Failed,
    };
}

/// Shows the window, once per frame.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut window) = app.web.bank.window.take() else { return };
    if window.board != app.current {
        // The board changed under the window: it adds to the board it was opened on, so it closes.
        return;
    }
    let mut is_open = true;
    let mut search: Option<u32> = None;
    let mut picked: Option<BankImage> = None;
    egui::Window::new("Image bank")
        .id(egui::Id::unique("fc-image-bank"))
        .title_bar(false)
        .frame(widgets::modal_frame())
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(app.canvas.rect.center())
        .constrain_to(app.canvas.rect)
        .show(ctx, |ui| {
            ui.set_width(WINDOW_WIDTH);
            if widgets::modal_title_bar(ui, "Image bank").clicked() {
                is_open = false;
            }
            if search_row(ui, &mut window) {
                search = Some(1);
            }
            ui.add_space(SECTION_GAP);
            if filter_row(ui, &mut window) && window.asked.is_some() {
                // A filter changed after a search: look again, from the first page.
                search = Some(1);
            }
            ui.add_space(SECTION_GAP);
            let hint = "Free images from Openverse (Creative Commons and public domain). Each keeps its credit.";
            ui.label(RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
            ui.add_space(SECTION_GAP);
            picked = results(ui, &window);
            if let Some(page) = pager(ui, &window) {
                search = Some(page);
            }
        });
    if ui_pressed_escape(ctx) {
        is_open = false;
    }
    if let Some(page) = search {
        start_search(app, &mut window, page);
    }
    if let Some(image) = picked {
        add(app, &mut window, image);
    }
    if is_open {
        app.web.bank.window = Some(window);
    }
}

/// The search field and button. True when a new search was asked for.
fn search_row(ui: &mut egui::Ui, window: &mut BankWindow) -> bool {
    ui.horizontal(|ui| {
        let field = widgets::Input::new(&mut window.query).hint("Search free images").width(SEARCH_FIELD_WIDTH);
        let response = field.id_salt("fc-image-bank-query").show(ui);
        if window.is_new {
            response.request_focus();
            window.is_new = false;
        }
        let pressed_enter = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        let can_search = !window.query.trim().is_empty();
        let button = ui.add_enabled_ui(can_search, |ui| {
            widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, Some(Icon::MagnifyingGlass), "Search")
        });
        (button.inner.clicked() || pressed_enter) && can_search
    })
    .inner
}

// ponytail: the kit has no frame for the bank's filters yet; a checkbox and a segmented control from the kit's widgets,
// under the search field.
/// The licence and shape filters. True when one changed.
fn filter_row(ui: &mut egui::Ui, window: &mut BankWindow) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SECTION_GAP;
        let commercial = widgets::checkbox(ui, &mut window.filters.commercial_use, "Commercial use");
        let commercial = commercial.tooltip(COMMERCIAL_USE_HINT);
        let any_shape = Segment::new(None, SegmentContent::Text("Any shape"));
        let landscape = Segment::new(Some(Orientation::Landscape), SegmentContent::Text("Landscape"));
        let portrait = Segment::new(Some(Orientation::Portrait), SegmentContent::Text("Portrait"));
        let square = Segment::new(Some(Orientation::Square), SegmentContent::Text("Square"));
        let shape = widgets::segmented(ui, &mut window.filters.orientation, &[any_shape, landscape, portrait, square]);
        commercial.changed() || shape.changed()
    })
    .inner
}

/// The result grid, its skeleton while a search runs, or why there is nothing. Returns the clicked image.
fn results(ui: &mut egui::Ui, window: &BankWindow) -> Option<BankImage> {
    let tile_height = TILE_PICTURE_HEIGHT + TILE_GAP + theme::UI_SM + TILE_GAP;
    if let Some(reason) = &window.error {
        ui.label(RichText::new(reason).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
        return None;
    }
    let Some(page) = &window.page else {
        if window.asked.is_some() {
            skeleton_grid(ui);
        }
        return None;
    };
    if page.images.is_empty() {
        let text = empty_page_message(page, window.asked.as_ref().map(|search| &search.filters));
        ui.label(RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
        return None;
    }
    let mut picked = None;
    let rows = page.images.len().div_ceil(COLUMNS);
    let scroll = egui::ScrollArea::vertical().max_height(tile_height * ROWS_SHOWN);
    scroll.show_rows(ui, tile_height, rows, |ui, range| {
        for row in range {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = TILE_GAP;
                let start = row * COLUMNS;
                let end = (start + COLUMNS).min(page.images.len());
                for image in &page.images[start..end] {
                    if tile(ui, image, window.thumbnails.get(&image.id)).clicked() {
                        picked = Some(image.clone());
                    }
                }
            });
        }
    });
    picked
}

/// What an empty page says. Openverse's counts are for the whole search, so with a local filter on (licence, shape)
/// a page can come back empty while later pages still have results: then it isn't "nothing found".
fn empty_page_message(page: &BankPage, filters: Option<&BankFilters>) -> String {
    let has_filters = filters.is_some_and(BankFilters::is_active);
    if has_filters && page.result_count > 0 {
        return "Nothing on this page with these filters. Try the next page or loosen them.".to_owned();
    }
    format!("Nothing found for “{}”. Try other words.", page.query)
}

fn skeleton_grid(ui: &mut egui::Ui) {
    for _ in 0..2 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = TILE_GAP;
            for _ in 0..COLUMNS {
                widgets::skeleton_block(ui, vec2(TILE_WIDTH, TILE_PICTURE_HEIGHT));
            }
        });
        ui.add_space(TILE_GAP);
    }
}

/// One result: the thumbnail, cropped to fill, and "author · licence" under it.
fn tile(ui: &mut egui::Ui, image: &BankImage, thumbnail: Option<&Thumbnail>) -> egui::Response {
    let response = ui
        .vertical(|ui| {
            ui.set_width(TILE_WIDTH);
            let size = vec2(TILE_WIDTH, TILE_PICTURE_HEIGHT);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            let painter = ui.painter();
            match thumbnail {
                Some(Thumbnail::Ready(texture)) => {
                    let uv = fill_uv(texture.size_vec2(), size);
                    // White is the texture's tint (the picture as it is), not a chrome colour.
                    painter.image(texture.id(), rect, uv, Color32::WHITE);
                }
                Some(Thumbnail::Loading) | Some(Thumbnail::Failed) | None => {
                    widgets::paint_skeleton(painter, rect, theme::RADIUS_SM);
                }
            }
            if response.hovered() {
                painter.rect_stroke(rect, theme::RADIUS_SM, Stroke::new(2.0, theme::accent()), StrokeKind::Inside);
            }
            ui.add_space(TILE_GAP);
            let credit = credit_line(image);
            let label = RichText::new(credit).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
            ui.add(egui::Label::new(label).truncate());
            response
        })
        .inner;
    let title = if image.title.is_empty() { "Untitled" } else { image.title.as_str() };
    response.tooltip(&format!("{title}\n{}\nClick to add it to the board", image.origin().attribution()))
}

/// "Ana · CC BY 2.0", or the source when the author is unknown.
fn credit_line(image: &BankImage) -> String {
    let who = if image.author.is_empty() { image.source.as_str() } else { image.author.as_str() };
    format!("{who} · {}", image.license)
}

/// The part of a texture of `texture_size` that fills `area` without stretching (centre crop).
fn fill_uv(texture_size: egui::Vec2, area: egui::Vec2) -> egui::Rect {
    let full = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    if texture_size.x <= 0.0 || texture_size.y <= 0.0 {
        return full;
    }
    let texture_aspect = texture_size.x / texture_size.y;
    let area_aspect = area.x / area.y;
    if texture_aspect > area_aspect {
        let shown = area_aspect / texture_aspect;
        let margin = (1.0 - shown) / 2.0;
        egui::Rect::from_min_max(egui::pos2(margin, 0.0), egui::pos2(1.0 - margin, 1.0))
    } else {
        let shown = texture_aspect / area_aspect;
        let margin = (1.0 - shown) / 2.0;
        egui::Rect::from_min_max(egui::pos2(0.0, margin), egui::pos2(1.0, 1.0 - margin))
    }
}

/// Previous / "Page 2 of 12" / Next under the grid. Returns the page asked for.
fn pager(ui: &mut egui::Ui, window: &BankWindow) -> Option<u32> {
    let page = window.page.as_ref()?;
    if page.page_count <= 1 {
        return None;
    }
    let mut asked = None;
    ui.add_space(SECTION_GAP);
    ui.horizontal(|ui| {
        let has_previous = page.page > 1;
        let has_next = page.page < page.page_count.min(MAX_PAGE);
        let previous = ui.add_enabled_ui(has_previous, |ui| {
            widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, Some(Icon::CaretLeft), "Previous")
        });
        if previous.inner.clicked() {
            asked = Some(page.page - 1);
        }
        let label = format!("Page {} of {}", page.page, page.page_count);
        ui.label(RichText::new(label).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
        let next = ui.add_enabled_ui(has_next, |ui| {
            widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, Some(Icon::CaretRight), "Next")
        });
        if next.inner.clicked() {
            asked = Some(page.page + 1);
        }
    });
    asked
}

fn ui_pressed_escape(ctx: &egui::Context) -> bool {
    ctx.input(|input| input.key_pressed(Key::Escape))
}

fn start_search(app: &mut FrankApp, window: &mut BankWindow, page: u32) {
    let query = window.query.trim().to_owned();
    let filters = window.filters;
    window.asked = Some(Search { query: query.clone(), filters, page });
    window.page = None;
    window.error = None;
    window.thumbnails.clear();
    super::submit(app, Job::BankSearch { query, filters, page });
}

/// Downloads `image` for a new card at the window's point, a step further for each next one. The card appears
/// when the download lands (`web::place_media`).
fn add(app: &mut FrankApp, window: &mut BankWindow, image: BankImage) {
    let offset = PLACE_STEP * window.placed as f32;
    let at = window.at + v2(offset, offset);
    window.placed += 1;
    let title = if image.title.is_empty() { "the image".to_owned() } else { format!("“{}”", image.title) };
    app.status = trf("Adding {} from the image bank…", &[&title]);
    if let Some(ctx) = app.web.ctx.clone() {
        toast::push(&ctx, Toast::info(trf("Adding {}…", &[&title])));
    }
    super::submit(app, Job::BankImage { board: window.board, image, at });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bank_image(id: &str) -> BankImage {
        BankImage {
            id: id.into(),
            title: "Fog".into(),
            url: "https://example.com/fog.jpg".into(),
            thumbnail: "https://example.com/fog-thumb.jpg".into(),
            page_url: "https://example.com/fog".into(),
            author: "Ana".into(),
            author_url: None,
            source: "Flickr".into(),
            license: "CC BY 2.0".into(),
            license_url: None,
            width: None,
            height: None,
        }
    }

    fn app() -> FrankApp {
        let dir = std::env::temp_dir().join(format!("fc-app-bank-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir));
        app.web.workers.held = Some(Vec::new());
        app
    }

    #[test]
    fn a_search_queues_one_job_and_its_answer_queues_the_thumbnails() {
        let mut app = app();
        open(&mut app, v2(0.0, 0.0));
        let mut window = app.web.bank.window.take().unwrap();
        window.query = " fog ".into();
        start_search(&mut app, &mut window, 1);
        app.web.bank.window = Some(window);
        assert!(matches!(app.web.workers.held.as_deref(), Some([Job::BankSearch { query, page: 1, .. }]) if query == "fog"));

        let found = BankPage {
            query: "fog".into(),
            page: 1,
            page_count: 3,
            result_count: 50,
            images: vec![bank_image("a1"), bank_image("b2")],
        };
        let fog = Search { query: "fog".into(), filters: BankFilters::default(), page: 1 };
        receive_page(&mut app, fog, Ok(found.clone()));
        assert_eq!(app.web.workers.held.as_ref().map(Vec::len), Some(3), "one thumbnail job per result");
        let old = Search { query: "old search".into(), filters: BankFilters::default(), page: 1 };
        receive_page(&mut app, old, Ok(found));
        assert_eq!(app.web.workers.held.as_ref().map(Vec::len), Some(3), "a stale answer is dropped");
    }

    #[test]
    fn the_filters_travel_with_the_search_and_an_answer_for_other_filters_is_dropped() {
        let mut app = app();
        open(&mut app, v2(0.0, 0.0));
        let mut window = app.web.bank.window.take().unwrap();
        window.query = "fog".into();
        window.filters = BankFilters { commercial_use: true, orientation: Some(Orientation::Portrait) };
        start_search(&mut app, &mut window, 1);
        app.web.bank.window = Some(window);
        let sent = BankFilters { commercial_use: true, orientation: Some(Orientation::Portrait) };
        assert!(matches!(app.web.workers.held.as_deref(), Some([Job::BankSearch { filters, .. }]) if *filters == sent));

        let found = BankPage {
            query: "fog".into(),
            page: 1,
            page_count: 1,
            result_count: 1,
            images: vec![bank_image("a1")],
        };
        let without_filters = Search { query: "fog".into(), filters: BankFilters::default(), page: 1 };
        receive_page(&mut app, without_filters, Ok(found.clone()));
        assert_eq!(app.web.workers.held.as_ref().map(Vec::len), Some(1), "an answer to the unfiltered search is stale");
        receive_page(&mut app, Search { query: "fog".into(), filters: sent, page: 1 }, Ok(found));
        assert_eq!(app.web.workers.held.as_ref().map(Vec::len), Some(2), "the filtered answer queues its thumbnail");
    }

    #[test]
    fn clicking_a_result_downloads_it_for_the_board_it_was_opened_on_a_step_apart() {
        let mut app = app();
        let board = app.current;
        open(&mut app, v2(100.0, 100.0));
        let mut window = app.web.bank.window.take().unwrap();
        add(&mut app, &mut window, bank_image("a1"));
        add(&mut app, &mut window, bank_image("b2"));
        let held = app.web.workers.held.as_deref().unwrap();
        let Job::BankImage { board: first_board, at: first, .. } = &held[0] else { panic!("not a bank job") };
        let Job::BankImage { at: second, .. } = &held[1] else { panic!("not a bank job") };
        assert_eq!(*first_board, board);
        assert_eq!(*first, v2(100.0, 100.0));
        assert_eq!(*second, v2(100.0 + PLACE_STEP, 100.0 + PLACE_STEP));
    }

    #[test]
    fn an_empty_page_with_filters_on_says_so_and_without_them_says_nothing_was_found() {
        let page = |result_count| BankPage {
            query: "fog".into(),
            page: 2,
            page_count: 5,
            result_count,
            images: Vec::new(),
        };
        let commercial = BankFilters { commercial_use: true, orientation: None };
        let filtered = empty_page_message(&page(100), Some(&commercial));
        assert!(filtered.starts_with("Nothing on this page with these filters"), "{filtered}");
        let unfiltered = empty_page_message(&page(100), Some(&BankFilters::default()));
        assert!(unfiltered.starts_with("Nothing found for"), "{unfiltered}");
        let nothing_at_all = empty_page_message(&page(0), Some(&commercial));
        assert!(nothing_at_all.starts_with("Nothing found for"), "no results anywhere: {nothing_at_all}");
    }

    #[test]
    fn a_thumbnail_fills_its_tile_without_stretching() {
        let wide = fill_uv(vec2(400.0, 100.0), vec2(144.0, 108.0));
        assert!((wide.width() - (144.0 / 108.0) / 4.0).abs() < 1e-4 && wide.height() == 1.0);
        let tall = fill_uv(vec2(100.0, 400.0), vec2(144.0, 108.0));
        assert!(tall.width() == 1.0 && tall.height() < 1.0);
        assert_eq!(fill_uv(vec2(0.0, 0.0), vec2(1.0, 1.0)).width(), 1.0);
    }
}
