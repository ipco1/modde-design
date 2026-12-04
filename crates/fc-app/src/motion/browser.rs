//! The browser of pages and frames on the left (MO3, like DaVinci Resolve's Media Pool; pen M-01, M-08): a column
//! of pages (the pages of the project's design files, "Page 1", with how many frames each has; a file's name heads
//! its pages only when the project has more than one file) and a column of the open page's top-level
//! frames with a thumbnail, the name and the size, or the composition's length as a badge. A frame without a
//! composition offers "Animate" (MO3.4, `composition_create`). Right-click a frame: Send to Draft, Open in Design,
//! Delete animation, New composition. A frame with several compositions (MO1.3) lists them under its thumbnail
//! (`browser/compositions.rs`). Below the frames, the board's main components (`component.rs`): opening one edits
//! the animation every instance plays.
//!
//! The header holds the title and three icon buttons: search, thumbnails and list (kit `LeftPanel/Motion`). The
//! frames column has the two views (MO3.2.1): thumbnails, and a list of rows (icon, name, "2.0 s · 60 fps" or "Not
//! animated", M-08), sortable from the menu at the end of the column's label (`browser/list.rs`). Each page shows
//! how many frames it has; its tooltip says how many of them are compositions (MO3.1.1). The search filters the
//! pages and the frames by name.
//!
//! Thumbnails are the frame previews of `media::frame_preview` (same renderer, same budget): one still per frame,
//! asked for only while the tile is on screen; a composition plays in its thumbnail while hovered (MO3.2.2), never
//! under reduced motion.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::media::frame_preview::{PreviewFrame, PreviewKey, PreviewRequest};
use crate::theme;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{self, Align2, Rect, Sense, Ui, Vec2, pos2, vec2};
use fc_core::motion::MotionOp;
use fc_core::motion::apply::CompositionDelete;
use fc_core::{BoardId, Id};

mod compositions;
mod list;

pub use compositions::Renaming;
pub use list::{FrameRow, FramesSort, FramesView, PageRow, matches_search};

/// The browser's own view state: how the frames show, how they are sorted, and the lists it reads from the board
/// (rebuilt when the board changes, not every frame).
#[derive(Default)]
pub struct BrowserState {
    view: FramesView,
    sort: FramesSort,
    is_descending: bool,
    pages: Cached<Vec<PageRow>>,
    rows: Cached<Vec<FrameRow>>,
    /// What the search field holds, and whether the field is open (the magnifier toggles it).
    search: String,
    is_searching: bool,
    /// The field opened this frame, so it takes the keyboard focus once.
    wants_search_focus: bool,
}

#[cfg(test)]
impl BrowserState {
    pub fn view(&self) -> FramesView {
        self.view
    }

    /// Shows the frames as thumbnails or as the list.
    pub fn set_view(&mut self, view: FramesView) {
        self.view = view;
    }

    /// Sorts the list by `sort`, the other way round when `is_descending`.
    pub fn set_sort(&mut self, sort: FramesSort, is_descending: bool) {
        self.sort = sort;
        self.is_descending = is_descending;
    }

    /// The pages as last read.
    pub fn pages(&self) -> &[PageRow] {
        &self.pages.value
    }

    /// The list's rows as last read, in the order it shows them.
    pub fn rows(&self) -> &[FrameRow] {
        &self.rows.value
    }

    /// Whether the pages column heads each design file with its name.
    pub fn names_files(&self) -> bool {
        list::has_several_files(&self.pages.value)
    }

    /// The names of [`BrowserState::rows`].
    pub fn row_names(&self) -> Vec<String> {
        self.rows.value.iter().map(|row| row.name.clone()).collect()
    }
}

/// "5 frames · 2 animated": what a page's tooltip says.
pub fn page_summary(page: &PageRow) -> String {
    list::page_summary(page.frames, page.compositions)
}

/// A list and what it was read from.
#[derive(Default)]
struct Cached<T> {
    key: Option<CacheKey>,
    value: T,
}

/// What a cached list depends on: the open board and its revision, how many boards there are, the sort, and the
/// second it was read in (the other pages change without bumping the open board's revision).
#[derive(Clone, Copy, PartialEq)]
struct CacheKey {
    board: BoardId,
    revision: u64,
    boards: usize,
    sort: FramesSort,
    is_descending: bool,
    second: u64,
}

// Sizes from the kit's `LeftPanel/Motion`, `Navigator/Bin` and `Navigator/FrameThumb` (points).
const PAGES_WIDTH: f32 = 136.0;
const HEADER_HEIGHT: f32 = 40.0;
const COLUMN_PADDING: f32 = 8.0;
/// A column's label row: the label sits 8 below the top and is 14 high.
const SECTION_LABEL_HEIGHT: f32 = 24.0;
const PAGE_ROW_HEIGHT: f32 = 28.0;
/// The row naming a design file above its pages.
const FILE_HEADER_HEIGHT: f32 = 24.0;
const ROW_GAP: f32 = 2.0;
const TILE_WIDTH: f32 = 144.0;
const TILE_INSET: f32 = 4.0;
const THUMB_WIDTH: f32 = TILE_WIDTH - 2.0 * TILE_INSET;
/// Between a thumbnail and its name row.
const THUMB_TO_INFO: f32 = 6.0;
const INFO_HEIGHT: f32 = 14.0;
/// A frame nobody animated has the "Animate" button in its name row.
const INFO_BUTTON_HEIGHT: f32 = 24.0;
const TILE_GAP: f32 = 8.0;
const BADGE_HEIGHT: f32 = 18.0;
const MENU_WIDTH: f32 = 200.0;
const LIST_ROW_HEIGHT: f32 = 40.0;
const VIEW_BUTTON_SIZE: f32 = 24.0;
const SEARCH_ROW_HEIGHT: f32 = 40.0;

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let rect = ui.max_rect();
    let header = Rect::from_min_size(rect.min, vec2(rect.width(), HEADER_HEIGHT));
    header_row(app, ui, header);
    let mut top = header.bottom();
    ui.painter().hline(rect.x_range(), top, egui::Stroke::new(1.0, theme::border_subtle()));
    if app.motion_ui.browser.is_searching {
        let row = Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), SEARCH_ROW_HEIGHT));
        search_row(app, ui, row);
        top = row.bottom();
    }
    let body = Rect::from_min_max(pos2(rect.left(), top), rect.max);
    let pages_rect = Rect::from_min_max(body.min, pos2(body.left() + PAGES_WIDTH, body.bottom()));
    let frames_rect = Rect::from_min_max(pos2(pages_rect.right(), body.top()), body.max);
    ui.painter().vline(pages_rect.right(), body.y_range(), egui::Stroke::new(1.0, theme::border_subtle()));
    let mut pages_ui = ui.new_child(egui::UiBuilder::new().max_rect(pages_rect.shrink2(vec2(COLUMN_PADDING, 0.0))));
    pages(app, &mut pages_ui);
    let mut frames_ui = ui.new_child(egui::UiBuilder::new().max_rect(frames_rect.shrink2(vec2(COLUMN_PADDING, 0.0))));
    frames(app, &mut frames_ui);
}

/// "Browser" and the three buttons at the right end: search, thumbnails, list (the active view is orange).
fn header_row(app: &mut FrankApp, ui: &mut Ui, header: Rect) {
    ui.painter().text(
        pos2(header.left() + 16.0, header.center().y),
        Align2::LEFT_CENTER,
        "Browser",
        theme::semibold(theme::UI_SM),
        theme::text_primary(),
    );
    let buttons_width = 3.0 * VIEW_BUTTON_SIZE + 2.0 * BUTTON_GAP;
    let buttons = Rect::from_min_size(
        pos2(header.right() - COLUMN_PADDING - buttons_width, header.center().y - VIEW_BUTTON_SIZE * 0.5),
        vec2(buttons_width, VIEW_BUTTON_SIZE),
    );
    let mut buttons_ui =
        ui.new_child(egui::UiBuilder::new().max_rect(buttons).layout(egui::Layout::left_to_right(egui::Align::Center)));
    buttons_ui.spacing_mut().item_spacing = vec2(BUTTON_GAP, 0.0);
    let small = widgets::IconButtonSize::Small;
    let browser = &mut app.motion_ui.browser;
    if widgets::icon_button(&mut buttons_ui, Icon::MagnifyingGlass, small, false, "Search pages and frames").clicked() {
        browser.is_searching = !browser.is_searching;
        browser.wants_search_focus = browser.is_searching;
        if !browser.is_searching {
            browser.search.clear();
        }
    }
    let views = [(FramesView::Thumbnails, Icon::HashStraight, "Thumbnails"), (FramesView::List, Icon::List, "List")];
    for (view, icon, tooltip) in views {
        let is_active = browser.view == view;
        if widgets::icon_button(&mut buttons_ui, icon, small, is_active, tooltip).clicked() {
            browser.view = view;
        }
    }
}

const BUTTON_GAP: f32 = 4.0;

// ponytail: the kit draws the search as a button only; the field that opens under the header is mine (the kit's
// `Input/search`, full width). Esc or the magnifier again closes it and clears the text.
fn search_row(app: &mut FrankApp, ui: &mut Ui, row: Rect) {
    let field = row.shrink2(vec2(COLUMN_PADDING, (SEARCH_ROW_HEIGHT - theme::FIELD_HEIGHT) * 0.5));
    let mut field_ui = ui.new_child(egui::UiBuilder::new().max_rect(field));
    let browser = &mut app.motion_ui.browser;
    let response = widgets::Input::search(&mut browser.search)
        .hint("Search pages and frames")
        .width(field.width())
        .id_salt("motion-browser-search")
        .show(&mut field_ui);
    if std::mem::take(&mut browser.wants_search_focus) {
        response.request_focus();
    }
    if response.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        browser.is_searching = false;
        browser.search.clear();
    }
}

/// A column's label ("PAGES"): 11 px medium capitals, 8 below the column's top.
fn section_label(ui: &mut Ui, text: &str, width: f32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), SECTION_LABEL_HEIGHT), Sense::hover());
    let clip = Rect::from_min_max(rect.min, pos2(rect.min.x + width, rect.bottom()));
    ui.painter().with_clip_rect(clip).text(
        pos2(rect.left(), rect.top() + 15.0),
        Align2::LEFT_CENTER,
        text.to_uppercase(),
        theme::medium(theme::UI_XS),
        theme::text_secondary(),
    );
    rect
}

/// The pages of the project's design files (the search filters them by name), each with how many frames it has;
/// clicking one opens it in Motion. The tooltip says how many of the frames are compositions. With several design
/// files, each file's name heads its pages.
// ponytail: the kit's pages column (`Navigator/Bin`) has no file header; with a single file the column looks as the
// kit draws it, and a header row (the file's name, small and grey) only appears when there are two or more files.
fn pages(app: &mut FrankApp, ui: &mut Ui) {
    let width = ui.available_width();
    section_label(ui, "Pages", width);
    refresh_pages(app, ui.ctx());
    ui.spacing_mut().item_spacing.y = ROW_GAP;
    let search = app.motion_ui.browser.search.clone();
    let names_files = list::has_several_files(&app.motion_ui.browser.pages.value);
    let mut picked = None;
    let mut last_file = None;
    for page in app.motion_ui.browser.pages.value.iter().filter(|page| list::matches_search(&search, &page.name)) {
        if names_files && last_file != Some(page.file) {
            file_header(ui, &page.file_name);
        }
        last_file = Some(page.file);
        let is_open = page.board == app.current;
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), PAGE_ROW_HEIGHT), Sense::click());
        if ui.is_rect_visible(rect) {
            paint_page_row(ui, rect, &response, page, is_open);
        }
        let tooltip = page_summary(page);
        if response.on_hover_text(tooltip).clicked() && !is_open {
            picked = Some(page.board);
        }
    }
    if let Some(board) = picked {
        app.open_board(board);
        super::enter(app);
    }
}

/// The name of a design file above its pages.
fn file_header(ui: &mut Ui, name: &str) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), FILE_HEADER_HEIGHT), Sense::hover());
    ui.painter().with_clip_rect(rect).text(
        pos2(rect.left() + 4.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        theme::medium(theme::UI_XS),
        theme::text_secondary(),
    );
    response.on_hover_text(name);
}

/// One `Navigator/Bin`: the folder icon, the name, and the number of frames at the right.
fn paint_page_row(ui: &Ui, rect: Rect, response: &egui::Response, page: &PageRow, is_open: bool) {
    let painter = ui.painter();
    if is_open {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::accent_subtle());
    } else if response.hovered() {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    let icon_color = if is_open { theme::accent() } else { theme::icon_secondary() };
    let icon = Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), Vec2::splat(theme::ICON_SIZE));
    icons::paint(painter, icon, Icon::FolderSimple, icon_color);
    let count = painter.layout_no_wrap(page.frames.to_string(), theme::regular(theme::UI_XS), theme::text_secondary());
    let count_left = rect.right() - 8.0 - count.size().x;
    painter.galley(pos2(count_left, rect.center().y - count.size().y * 0.5), count, theme::text_secondary());
    let font = if is_open { theme::medium(theme::UI_SM) } else { theme::regular(theme::UI_SM) };
    let name_clip = Rect::from_min_max(pos2(rect.left() + 32.0, rect.top()), pos2(count_left - 4.0, rect.bottom()));
    painter.with_clip_rect(name_clip).text(
        pos2(name_clip.left(), rect.center().y),
        Align2::LEFT_CENTER,
        &page.name,
        font,
        theme::text_primary(),
    );
}

/// Reads the pages again when the board, the number of boards or the second changed.
fn refresh_pages(app: &mut FrankApp, ctx: &egui::Context) {
    let key = cache_key(app, ctx);
    if app.motion_ui.browser.pages.key == Some(key) {
        return;
    }
    let pages = list::page_rows(&app.ws, app.current, &app.doc);
    app.motion_ui.browser.pages = Cached { key: Some(key), value: pages };
}

/// What the cached lists are read for now.
fn cache_key(app: &FrankApp, ctx: &egui::Context) -> CacheKey {
    let browser = &app.motion_ui.browser;
    CacheKey {
        board: app.current,
        revision: app.doc_revision,
        boards: app.ws.boards.len(),
        sort: browser.sort,
        is_descending: browser.is_descending,
        second: (ctx.input(|input| input.time) / list::COUNTS_MAX_AGE_SECONDS).max(0.0) as u64,
    }
}

/// A composition's thumbnail being dragged from the browser, to nest it where it is dropped on the timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NestDrag(pub Id);

/// What a click in the frames column asks for.
enum FrameAction {
    Open(Id),
    /// A single click on a frame that has a composition: its default one in the provisional tab (MO7.1.1).
    Preview(Id),
    /// A single click on a composition's row: it in the provisional tab.
    PreviewComposition(Id),
    SendToDraft(Id),
    OpenInDesign(Id),
    /// Nest the frame's composition into the open one, at the playhead.
    Nest(Id),
    DeleteAnimation(Id),
    /// Another composition of the frame ("New composition", MO1.3).
    AddComposition(Id),
    /// A composition's row (`Composition::id`): open, rename, duplicate, make it the default, queue or delete it.
    OpenComposition(Id),
    BeginRename(Id, String),
    RenameComposition(Id, String),
    DuplicateComposition(Id),
    MakeDefault(Id),
    QueueComposition(Id),
    DeleteComposition(Id),
    // ponytail: picking several compositions with Ctrl or Shift+click, their accent outline and the "Add N to the
    // render queue" menu row are not in the pen (the browser has no multi-select); after Finder and DaVinci's pool.
    /// Ctrl or Shift+click: picks or unpicks the frame's composition for "Add to the render queue" (MO23.1.1).
    TogglePick(Id),
    /// Queues the compositions picked in the browser, or this frame's when it isn't one of them.
    QueueFrames(Id),
}

/// The open page's name ("Page 1"), which the frames column's label carries: the page's, not its design file's.
pub fn open_page_name(app: &FrankApp) -> String {
    fc_core::design_pages::page_name(&app.ws, app.current).unwrap_or_default().to_owned()
}

/// The open page's top-level frames, as thumbnails or as the list; the search filters them by name.
fn frames(app: &mut FrankApp, ui: &mut Ui) {
    let page = open_page_name(app);
    frames_header(app, ui, &page);
    ui.spacing_mut().item_spacing.y = ROW_GAP;
    let mut action = None;
    let mut component_action = None;
    match app.motion_ui.browser.view {
        FramesView::Thumbnails => {
            let search = app.motion_ui.browser.search.clone();
            let frames: Vec<Id> = super::top_frames(&app.doc)
                .into_iter()
                .filter(|frame| app.doc.item(*frame).is_some_and(|item| list::matches_search(&search, &item.name)))
                .collect();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for frame in frames {
                    if let Some(picked) = frame_tile(app, ui, frame) {
                        action = Some(picked);
                    }
                    if let Some(picked) = compositions::rows(app, ui, frame) {
                        action = Some(picked);
                    }
                    ui.add_space(TILE_GAP - ROW_GAP);
                }
                component_action = super::component::browser_section(app, ui);
            });
        }
        FramesView::List => {
            refresh_rows(app, ui.ctx());
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                action = frames_list(app, ui);
                component_action = super::component::browser_section(app, ui);
            });
        }
    }
    match component_action {
        Some(super::component::ComponentAction::Open(main)) => super::open_composition(app, main),
        Some(super::component::ComponentAction::Transition { main, target }) => {
            // The transition makes the main's composition (named after its stages) when it has none.
            if super::transition::write_one_step(app, main, target) {
                super::open_composition(app, main);
            }
        }
        None => {}
    }
    let ctx = ui.ctx().clone();
    match action {
        Some(FrameAction::Open(frame)) => super::open_composition(app, frame),
        Some(FrameAction::SendToDraft(frame)) => super::edit::send_to_draft(app, &ctx, frame),
        Some(FrameAction::OpenInDesign(frame)) => {
            super::leave(app);
            app.sel.set(frame);
            app.canvas.view.fit_selection_requested = true;
        }
        Some(FrameAction::Nest(frame)) => {
            let start_ms = app.motion_ui.playhead_ms;
            super::edit::nest_composition(app, frame, start_ms);
        }
        Some(FrameAction::DeleteAnimation(frame)) => {
            // Every composition of the frame goes, as one undo step.
            let ids: Vec<Id> = app.doc.timeline.compositions_of(frame).map(|composition| composition.id()).collect();
            let ops = ids
                .into_iter()
                .map(|id| {
                    MotionOp::CompositionDelete(CompositionDelete {
                        composition: fc_core::design_tree::NodeRef::Id(id),
                    })
                })
                .collect();
            super::edit::run(app, ops);
        }
        Some(FrameAction::AddComposition(frame)) => {
            super::edit::add_composition(app, frame);
        }
        Some(FrameAction::Preview(frame)) => {
            if let Some(default) = app.doc.timeline.composition(frame).map(fc_core::motion::Composition::id) {
                super::preview_tab(app, default);
            }
        }
        Some(FrameAction::PreviewComposition(composition)) => super::preview_tab(app, composition),
        Some(FrameAction::OpenComposition(composition)) => super::open_tab(app, composition),
        Some(FrameAction::BeginRename(composition, name)) => {
            // A double-click keeps the tab the first click opened (MO7.1.1).
            super::open_tab(app, composition);
            app.motion_ui.renaming = Some(Renaming { composition, name });
        }
        Some(FrameAction::RenameComposition(composition, name)) => {
            super::edit::rename_composition(app, composition, &name);
        }
        Some(FrameAction::DuplicateComposition(composition)) => super::edit::duplicate_composition(app, composition),
        Some(FrameAction::MakeDefault(composition)) => super::edit::make_default(app, composition),
        Some(FrameAction::QueueComposition(composition)) => {
            let add = fc_core::motion::apply::RenderQueueAdd {
                composition: Some(fc_core::design_tree::NodeRef::Id(composition)),
                ..Default::default()
            };
            super::edit::run(app, vec![MotionOp::RenderQueueAdd(add)]);
        }
        Some(FrameAction::DeleteComposition(composition)) => super::edit::delete_composition(app, composition),
        Some(FrameAction::TogglePick(frame)) => {
            let picks = &mut app.motion_ui.queue.picks;
            match picks.iter().position(|picked| *picked == frame) {
                Some(at) => {
                    picks.remove(at);
                }
                None => picks.push(frame),
            }
        }
        Some(FrameAction::QueueFrames(frame)) => {
            if !app.motion_ui.queue.picks.contains(&frame) {
                app.motion_ui.queue.picks = vec![frame];
            }
            super::render::add_to_queue(app);
        }
        None => {}
    }
}

/// "FRAMES · PAGE", and in the list view the sort menu at its right end. The label never runs under the button.
fn frames_header(app: &mut FrankApp, ui: &mut Ui, page: &str) {
    let is_list = app.motion_ui.browser.view == FramesView::List;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), SECTION_LABEL_HEIGHT), Sense::hover());
    let button_room = if is_list { VIEW_BUTTON_SIZE + BUTTON_GAP } else { 0.0 };
    let label = format!("Frames · {page}");
    let clip = Rect::from_min_max(rect.min, pos2(rect.right() - button_room, rect.bottom()));
    ui.painter().with_clip_rect(clip).text(
        pos2(rect.left(), rect.top() + 15.0),
        Align2::LEFT_CENTER,
        label.to_uppercase(),
        theme::medium(theme::UI_XS),
        theme::text_secondary(),
    );
    if is_list {
        let button = Rect::from_min_size(pos2(rect.right() - VIEW_BUTTON_SIZE, rect.top()), Vec2::splat(VIEW_BUTTON_SIZE));
        let mut button_ui = ui.new_child(egui::UiBuilder::new().max_rect(button));
        sort_menu(app, &mut button_ui);
    }
}

// ponytail: the kit's list (M-08) has no column titles to sort by; the sort stays reachable from this small button
// at the end of the label row, a menu of the same columns (Name, Duration, FPS, Edited).
/// The list's sort: a button that opens the columns; picking one again flips it, a third time goes back to the
/// layer order (`list::next_sort`).
fn sort_menu(app: &mut FrankApp, ui: &mut Ui) {
    let browser = &mut app.motion_ui.browser;
    let is_sorted = browser.sort != FramesSort::LayerOrder;
    let button = widgets::icon_button(ui, Icon::SortAscending, widgets::IconButtonSize::Small, is_sorted, "Sort the list");
    egui::Popup::menu(&button).frame(widgets::menu_frame()).width(SORT_MENU_WIDTH).show(|ui| {
        ui.set_min_width(SORT_MENU_WIDTH);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let columns = [
            (FramesSort::Name, "Name"),
            (FramesSort::Duration, "Duration"),
            (FramesSort::Fps, "FPS"),
            (FramesSort::Changed, "Edited"),
        ];
        for (sort, title) in columns {
            let is_current = browser.sort == sort;
            let kind = if is_current { MenuRowKind::Checked } else { MenuRowKind::Default };
            let direction = match (is_current, browser.is_descending) {
                (true, true) => "Descending",
                (true, false) => "Ascending",
                (false, _) => "",
            };
            if widgets::menu_row(ui, kind, None, title, direction).clicked() {
                (browser.sort, browser.is_descending) = list::next_sort((browser.sort, browser.is_descending), sort);
            }
        }
    });
}

const SORT_MENU_WIDTH: f32 = 176.0;

/// Reads the list's rows again when the board, the sort or the second changed.
fn refresh_rows(app: &mut FrankApp, ctx: &egui::Context) {
    let key = cache_key(app, ctx);
    if app.motion_ui.browser.rows.key == Some(key) {
        return;
    }
    let frames = super::top_frames(&app.doc);
    let now_ms = fc_core::author::unix_ms_now();
    let mut rows = list::frame_rows(&app.doc, &frames, now_ms);
    list::sort_rows(&mut rows, app.motion_ui.browser.sort, app.motion_ui.browser.is_descending);
    app.motion_ui.browser.rows = Cached { key: Some(key), value: rows };
}

/// The frames as the kit's rows (M-08): icon, name, and "2.0 s · 60 fps" or "Not animated" under it. Click opens the
/// composition; a frame nobody animated opens (and becomes one) on a double-click or from its menu.
fn frames_list(app: &mut FrankApp, ui: &mut Ui) -> Option<FrameAction> {
    let active = super::active_frame(app);
    let open_name = super::composition(app).map(|open| open.name.clone());
    let queue_picks = app.motion_ui.queue.picks.clone();
    let mut action = None;
    for row in app.motion_ui.browser.rows.value.iter().filter(|row| list::matches_search(&app.motion_ui.browser.search, &row.name)) {
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), LIST_ROW_HEIGHT), Sense::click());
        let is_open = active == Some(row.frame);
        if ui.is_rect_visible(rect) {
            paint_list_row(ui, rect, &response, row, is_open);
        }
        let has_composition = row.composition.is_some();
        let tooltip = if has_composition {
            format!("Click to open · edited {}", row.labels.changed)
        } else {
            "Double-click to open · Animate to convert".to_owned()
        };
        let response = response.on_hover_text(tooltip);
        if response.double_clicked() {
            action = Some(FrameAction::Open(row.frame));
        } else if has_composition && response.clicked() {
            action = Some(FrameAction::Preview(row.frame));
        }
        let nest_into = open_name.as_deref().filter(|_| has_composition && !is_open);
        response.context_menu(|ui| {
            if let Some(picked) = frame_menu(ui, row.frame, has_composition, nest_into, &queue_picks) {
                action = Some(picked);
            }
        });
    }
    action
}

/// One row of the list: the film slate (orange when open) or the frame mark, the name, and its meta line.
fn paint_list_row(ui: &Ui, rect: Rect, response: &egui::Response, row: &FrameRow, is_open: bool) {
    let painter = ui.painter();
    if is_open {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::accent_subtle());
    } else if response.hovered() {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    let (icon, icon_color) = match (row.composition.is_some(), is_open) {
        (_, true) => (Icon::FilmSlate, theme::accent()),
        (true, false) => (Icon::FilmSlate, theme::icon_secondary()),
        (false, false) => (Icon::Hash, theme::icon_secondary()),
    };
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), Vec2::splat(theme::ICON_SIZE));
    icons::paint(painter, icon_rect, icon, icon_color);
    let text_left = rect.left() + 30.0;
    let clip = Rect::from_min_max(pos2(text_left, rect.top()), pos2(rect.right() - 4.0, rect.bottom()));
    let name_font = if is_open { theme::medium(theme::UI_SM) } else { theme::regular(theme::UI_SM) };
    let painter = painter.with_clip_rect(clip);
    painter.text(pos2(text_left, rect.top() + 13.0), Align2::LEFT_CENTER, &row.name, name_font, theme::text_primary());
    painter.text(
        pos2(text_left, rect.top() + 28.0),
        Align2::LEFT_CENTER,
        &row.labels.meta,
        theme::regular(theme::UI_XS),
        theme::text_secondary(),
    );
}

/// One `Navigator/FrameThumb`: the picture (its own aspect, undistorted) with the length badge, and under it the
/// name with the size, or with the "Animate" button for a frame nobody animated.
fn frame_tile(app: &mut FrankApp, ui: &mut Ui, frame: Id) -> Option<FrameAction> {
    let item = app.doc.item(frame)?;
    let size = item.transform.size;
    let name = item.name.clone();
    let aspect = if size.x > 0.0 { size.y / size.x } else { 0.75 };
    let thumb_height = (THUMB_WIDTH * aspect).clamp(40.0, 2.0 * THUMB_WIDTH);
    let composition = app.doc.timeline.composition(frame).cloned();
    let info_height = if composition.is_some() { INFO_HEIGHT } else { INFO_BUTTON_HEIGHT };
    let tile_height = TILE_INSET + thumb_height + THUMB_TO_INFO + info_height + TILE_INSET;
    let (tile, response) = ui.allocate_exact_size(vec2(TILE_WIDTH, tile_height), Sense::click_and_drag());
    if !ui.is_rect_visible(tile) {
        // Off screen: no picture asked for (a page of a hundred frames renders the ones in view), no menu.
        return None;
    }
    let thumb = Rect::from_min_size(tile.min + vec2(TILE_INSET, TILE_INSET), vec2(THUMB_WIDTH, thumb_height));
    let is_open = super::active_frame(app) == Some(frame);
    // Another composition can go into the open one (MO3.6): by dragging it onto the timeline or from the menu.
    let open_composition = super::composition(app);
    let open_name = open_composition.map(|open| open.name.clone());
    let can_nest = composition.is_some() && !is_open && open_name.is_some();
    if can_nest {
        response.dnd_set_drag_payload(NestDrag(frame));
    } else if composition.is_some() {
        // Not nestable here (it is the open one): it can still go to the render queue (MO23.1).
        response.dnd_set_drag_payload(super::render::QueueDrag(frame));
    }
    let is_picked = app.motion_ui.queue.picks.contains(&frame);
    let is_selected = is_open || is_picked;
    let ctx = ui.ctx().clone();
    let request = PreviewRequest {
        key: PreviewKey { board: app.current, frame },
        source: &app.doc,
        display_px: THUMB_WIDTH * ctx.pixels_per_point(),
        wants_play: response.hovered() && !theme::prefers_reduced_motion(&ctx),
        is_hovered: response.hovered(),
    };
    let picture = app.media.frame_previews.frame(&ctx, &request);
    let painter = ui.painter();
    if is_selected {
        painter.rect_filled(tile, theme::RADIUS_MD, theme::accent_subtle());
    } else if response.hovered() {
        painter.rect_filled(tile, theme::RADIUS_MD, theme::bg_hover());
    }
    match picture {
        PreviewFrame::Ready { texture, .. } => {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.image(texture, thumb, uv, egui::Color32::WHITE);
        }
        PreviewFrame::Loading | PreviewFrame::Missing(_) => {
            painter.rect_filled(thumb, theme::RADIUS_SM, widgets::skeleton_color());
        }
    }
    let outline = if is_selected { theme::accent() } else { theme::border_subtle() };
    let width = if is_selected { 2.0 } else { 1.0 };
    painter.rect_stroke(thumb, theme::RADIUS_SM, egui::Stroke::new(width, outline), egui::StrokeKind::Inside);
    if let Some(composition) = &composition {
        duration_badge(painter, thumb, composition.duration_ms);
    }
    let info = Rect::from_min_size(pos2(thumb.left(), thumb.bottom() + THUMB_TO_INFO), vec2(THUMB_WIDTH, info_height));
    let name_font = if is_open { theme::medium(theme::UI_XS) } else { theme::regular(theme::UI_XS) };
    painter.with_clip_rect(info).text(
        pos2(info.left() + 2.0, info.center().y),
        Align2::LEFT_CENTER,
        &name,
        name_font,
        theme::text_primary(),
    );
    let mut action = None;
    if composition.is_some() {
        let size_text = format!("{} × {}", size.x.round(), size.y.round());
        painter.text(
            pos2(info.right() - 2.0, info.center().y),
            Align2::RIGHT_CENTER,
            size_text,
            theme::regular(theme::UI_XS),
            theme::text_secondary(),
        );
        let is_picking = ui.input(|input| input.modifiers.command || input.modifiers.shift);
        if response.double_clicked() && !is_picking {
            action = Some(FrameAction::Open(frame));
        } else if response.clicked() {
            action = Some(if is_picking { FrameAction::TogglePick(frame) } else { FrameAction::Preview(frame) });
        }
    } else {
        let mut animate_ui = ui.new_child(
            egui::UiBuilder::new().max_rect(info).layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        let animate = widgets::button(&mut animate_ui, widgets::ButtonKind::Ghost, widgets::ButtonSize::Small, None, "Animate");
        if animate.on_hover_text("Turn this frame into a composition and open it").clicked() || response.double_clicked() {
            action = Some(FrameAction::Open(frame));
        }
    }
    let nest_into = open_name.as_deref().filter(|_| can_nest);
    let queue_picks = app.motion_ui.queue.picks.clone();
    response.context_menu(|ui| {
        if let Some(picked) = frame_menu(ui, frame, composition.is_some(), nest_into, &queue_picks) {
            action = Some(picked);
        }
    });
    action
}

/// The right-click menu of a frame, in the thumbnails and in the list: another composition of it (an animated frame's
/// first row, pen `Motion · MOA8` section 3), Add to the render queue (every picked frame when this one is picked,
/// MO23.1.1), Send to Draft, Open in Design, Nest in the open composition, and Delete animation or Animate.
fn frame_menu(
    ui: &mut Ui,
    frame: Id,
    has_composition: bool,
    nest_into: Option<&str>,
    queue_picks: &[Id],
) -> Option<FrameAction> {
    ui.set_min_width(MENU_WIDTH);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let mut action = None;
    let new_keys = crate::shortcuts::hint("motion.new_composition");
    if has_composition
        && widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Plus), "New composition", &new_keys).clicked()
    {
        action = Some(FrameAction::AddComposition(frame));
        ui.close();
    }
    if has_composition {
        let picked = queue_picks.contains(&frame).then_some(queue_picks.len()).filter(|count| *count > 1);
        let label = match picked {
            Some(count) => format!("Add {count} to the render queue"),
            None => "Add to the render queue".to_owned(),
        };
        if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::ListPlus), &label, "").clicked() {
            action = Some(FrameAction::QueueFrames(frame));
            ui.close();
        }
        widgets::menu_separator(ui);
    }
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::PaperPlaneTilt), "Send to Draft", "").clicked() {
        action = Some(FrameAction::SendToDraft(frame));
        ui.close();
    }
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Open in Design", "").clicked() {
        action = Some(FrameAction::OpenInDesign(frame));
        ui.close();
    }
    if let Some(open_name) = nest_into {
        let label = format!("Nest in {open_name}");
        if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::FilmSlate), &label, "").clicked() {
            action = Some(FrameAction::Nest(frame));
            ui.close();
        }
    }
    widgets::menu_separator(ui);
    if has_composition {
        if widgets::menu_row(ui, MenuRowKind::Danger, None, "Delete animation", "").clicked() {
            action = Some(FrameAction::DeleteAnimation(frame));
            ui.close();
        }
    } else if widgets::menu_row(ui, MenuRowKind::Default, None, "Animate", &new_keys).clicked() {
        action = Some(FrameAction::Open(frame));
        ui.close();
    }
    action
}

/// The composition's length in the thumbnail's corner (kit: a dark chip, 6 from the corner, film slate and "2.0 s").
fn duration_badge(painter: &egui::Painter, thumb: Rect, duration_ms: f32) {
    let text = format!("{:.1} s", duration_ms / 1_000.0);
    let galley = painter.layout_no_wrap(text, theme::regular(theme::UI_XS), egui::Color32::WHITE);
    let width = 4.0 + BADGE_ICON + 2.0 + galley.size().x + 4.0;
    let badge = Rect::from_min_size(
        pos2(thumb.right() - width - 6.0, thumb.bottom() - BADGE_HEIGHT - 6.0),
        vec2(width, BADGE_HEIGHT),
    );
    painter.rect_filled(badge, theme::RADIUS_SM, theme::overlay_bg());
    let icon = Rect::from_center_size(pos2(badge.left() + 4.0 + BADGE_ICON * 0.5, badge.center().y), Vec2::splat(BADGE_ICON));
    icons::paint(painter, icon, Icon::FilmSlate, egui::Color32::WHITE);
    painter.galley(pos2(icon.right() + 2.0, badge.center().y - galley.size().y * 0.5), galley, egui::Color32::WHITE);
}

const BADGE_ICON: f32 = 12.0;
