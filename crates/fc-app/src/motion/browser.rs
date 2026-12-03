//! The browser of pages and frames on the left (MO3, like DaVinci Resolve's Media Pool; pen M-01, M-08): a column
//! of pages (the project's design spaces, with how many frames each has) and a column of the open page's top-level
//! frames with a thumbnail, the name and the size, or the composition's length as a badge. A frame without a
//! composition offers "Animate" (MO3.4, `composition_create`). Right-click a frame: Send to Draft, Open in Design,
//! Delete animation, New composition. A frame with several compositions (MO1.3) lists them under its thumbnail
//! (`browser/compositions.rs`). Below the frames, the board's main components (`component.rs`): opening one edits
//! the animation every instance plays.
//!
//! The frames column has two views (MO3.2.1): thumbnails, and a list with the duration, fps and change date of
//! each frame, sortable by clicking a column title (`browser/list.rs`). Each page says how many frames it has and
//! how many of them are compositions (MO3.1.1).
//!
//! Thumbnails are the frame previews of `media::frame_preview` (same renderer, same budget); a composition plays
//! in its thumbnail while hovered (MO3.2.2), never under reduced motion.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::media::frame_preview::{PreviewFrame, PreviewKey, PreviewRequest};
use crate::theme;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{self, Align2, Rect, Sense, Ui, Vec2, pos2, vec2};
use fc_core::motion::MotionOp;
use fc_core::motion::apply::CompositionDelete;
use fc_core::{BoardId, BoardKind, Id};

mod compositions;
mod list;

pub use compositions::Renaming;
pub use list::{FrameRow, FramesSort, FramesView, PageRow};

/// The browser's own view state: how the frames show, how they are sorted, and the lists it reads from the board
/// (rebuilt when the board changes, not every frame).
#[derive(Default)]
pub struct BrowserState {
    view: FramesView,
    sort: FramesSort,
    is_descending: bool,
    pages: Cached<Vec<PageRow>>,
    rows: Cached<Vec<FrameRow>>,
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

const PAGES_WIDTH: f32 = 128.0;
const HEADER_HEIGHT: f32 = 40.0;
const SECTION_LABEL_HEIGHT: f32 = 28.0;
const THUMB_WIDTH: f32 = 136.0;
const THUMB_GAP: f32 = 12.0;
const CAPTION_HEIGHT: f32 = 22.0;
const BADGE_HEIGHT: f32 = 18.0;
const MENU_WIDTH: f32 = 200.0;
const INSET: f32 = 8.0;
/// A page's row holds its name over its counts (MO3.1.1).
const PAGE_ROW_HEIGHT: f32 = 40.0;
const LIST_ROW_HEIGHT: f32 = 28.0;
const LIST_HEADER_HEIGHT: f32 = 24.0;
/// The list's columns from the right (points): the change date, the fps and the duration; the name takes the rest.
// ponytail: four columns in the 156 pt the frames column has are tight; names, dates and "Animate" clip. A wider,
// resizable browser is the real fix (the pen's M-01 has one width).
const CHANGED_WIDTH: f32 = 44.0;
const FPS_WIDTH: f32 = 28.0;
const DURATION_WIDTH: f32 = 44.0;
const VIEW_BUTTON_SIZE: f32 = 24.0;

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let rect = ui.max_rect();
    let painter = ui.painter();
    painter.text(
        pos2(rect.left() + 16.0, rect.top() + HEADER_HEIGHT * 0.5),
        Align2::LEFT_CENTER,
        "Browser",
        theme::semibold(theme::UI_MD),
        theme::text_primary(),
    );
    let body = Rect::from_min_max(pos2(rect.left(), rect.top() + HEADER_HEIGHT), rect.max);
    painter.hline(rect.x_range(), body.top(), egui::Stroke::new(1.0, theme::border()));
    let pages_rect = Rect::from_min_max(body.min, pos2(body.left() + PAGES_WIDTH, body.bottom()));
    let frames_rect = Rect::from_min_max(pos2(pages_rect.right(), body.top()), body.max);
    painter.vline(pages_rect.right(), body.y_range(), egui::Stroke::new(1.0, theme::border()));
    let mut pages_ui = ui.new_child(egui::UiBuilder::new().max_rect(pages_rect.shrink(INSET)));
    pages(app, &mut pages_ui);
    let mut frames_ui = ui.new_child(egui::UiBuilder::new().max_rect(frames_rect.shrink(INSET)));
    frames(app, &mut frames_ui);
}

fn section_label(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), SECTION_LABEL_HEIGHT), Sense::hover());
    ui.painter().text(
        pos2(rect.left() + 4.0, rect.center().y),
        Align2::LEFT_CENTER,
        text.to_uppercase(),
        theme::medium(theme::UI_XS),
        theme::text_secondary(),
    );
}

/// The project's design spaces, with how many frames each has and how many of them are compositions; clicking one
/// opens it in Motion.
fn pages(app: &mut FrankApp, ui: &mut Ui) {
    section_label(ui, "Pages");
    refresh_pages(app, ui.ctx());
    let mut picked = None;
    for page in &app.motion_ui.browser.pages.value {
        let is_open = page.board == app.current;
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), PAGE_ROW_HEIGHT), Sense::click());
        let painter = ui.painter();
        if is_open {
            painter.rect_filled(rect, theme::RADIUS_MD, theme::accent_subtle());
        } else if response.hovered() {
            painter.rect_filled(rect, theme::RADIUS_MD, theme::palette().bg_hover);
        }
        let icon = Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), Vec2::splat(theme::ICON_SIZE));
        icons::paint(painter, icon, Icon::FolderSimple, theme::icon_default());
        let text_color = if is_open { theme::accent_text() } else { theme::text_primary() };
        let text_left = rect.left() + 28.0;
        let clip = Rect::from_min_max(pos2(text_left, rect.top()), pos2(rect.right() - 2.0, rect.bottom()));
        let name_at = pos2(text_left, rect.center().y - 6.0);
        painter.with_clip_rect(clip).text(
            name_at,
            Align2::LEFT_CENTER,
            &page.name,
            theme::regular(theme::UI_SM),
            text_color,
        );
        page_counts(painter, pos2(text_left, rect.center().y + 9.0), page);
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

/// "▣ 5  ▶ 2": the page's frames and how many are compositions, small, under its name.
// ponytail: the second line of a page's row, its two small icons and the tooltip with the words are my layout for
// the 112 pt column (the pen file wasn't opened for this; check it against the kit's page row, M-01 and M-08).
fn page_counts(painter: &egui::Painter, left_center: egui::Pos2, page: &PageRow) {
    const SMALL_ICON: f32 = 12.0;
    const GAP: f32 = 4.0;
    const BETWEEN: f32 = 10.0;
    let font = theme::regular(theme::UI_XS);
    let mut x = left_center.x;
    for (icon, count) in [(Icon::FrameCorners, page.frames), (Icon::FilmStrip, page.compositions)] {
        let icon_rect = Rect::from_center_size(pos2(x + SMALL_ICON / 2.0, left_center.y), Vec2::splat(SMALL_ICON));
        icons::paint(painter, icon_rect, icon, theme::icon_secondary());
        let galley = painter.layout_no_wrap(count.to_string(), font.clone(), theme::text_secondary());
        let text_at = pos2(icon_rect.right() + GAP, left_center.y - galley.size().y / 2.0);
        let width = galley.size().x;
        painter.galley(text_at, galley, theme::text_secondary());
        x = icon_rect.right() + GAP + width + BETWEEN;
    }
}

/// Reads the pages again when the board, the number of boards or the second changed.
fn refresh_pages(app: &mut FrankApp, ctx: &egui::Context) {
    let key = cache_key(app, ctx);
    if app.motion_ui.browser.pages.key == Some(key) {
        return;
    }
    let project = app.ws.path(app.current).first().copied();
    let mut pages: Vec<PageRow> = app
        .ws
        .boards
        .values()
        .filter(|board| board.kind == BoardKind::Design && app.ws.path(board.id).first().copied() == project)
        .map(|board| {
            let doc = if board.id == app.current { &app.doc } else { &board.doc };
            let frames = super::top_frames(doc);
            let compositions = list::count_compositions(doc, &frames);
            PageRow { board: board.id, name: board.name.clone(), frames: frames.len(), compositions }
        })
        .collect();
    pages.sort_by_key(|page| page.board);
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

/// The open page's top-level frames as thumbnails.
fn frames(app: &mut FrankApp, ui: &mut Ui) {
    let page = app.ws.board(app.current).map(|board| board.name.clone()).unwrap_or_default();
    frames_header(app, ui, &page);
    let mut action = None;
    let mut component_action = None;
    match app.motion_ui.browser.view {
        FramesView::Thumbnails => {
            let frames = super::top_frames(&app.doc);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for frame in frames {
                    if let Some(picked) = frame_tile(app, ui, frame) {
                        action = Some(picked);
                    }
                    if let Some(picked) = compositions::rows(app, ui, frame) {
                        action = Some(picked);
                    }
                    ui.add_space(THUMB_GAP);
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
        Some(FrameAction::OpenComposition(composition)) => super::open_tab(app, composition),
        Some(FrameAction::BeginRename(composition, name)) => {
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

/// "FRAMES · Page" with the two view buttons at its right end (MO3.2.1).
// ponytail: the view buttons are two `icon_button`s and the list's header row has grey titles over a hairline; both
// are my layout, not the kit's (the pen file wasn't opened for this).
fn frames_header(app: &mut FrankApp, ui: &mut Ui, page: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), SECTION_LABEL_HEIGHT), Sense::hover());
    let label_right = rect.right() - 2.0 * VIEW_BUTTON_SIZE;
    let clip = Rect::from_min_max(rect.min, pos2(label_right, rect.bottom()));
    let label = format!("Frames · {page}").to_uppercase();
    let font = theme::medium(theme::UI_XS);
    ui.painter().with_clip_rect(clip).text(
        pos2(rect.left() + 4.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        theme::text_secondary(),
    );
    let buttons = Rect::from_min_max(pos2(label_right, rect.top()), rect.max);
    let mut buttons_ui =
        ui.new_child(egui::UiBuilder::new().max_rect(buttons).layout(egui::Layout::left_to_right(egui::Align::Center)));
    buttons_ui.spacing_mut().item_spacing = Vec2::ZERO;
    let views = [(FramesView::Thumbnails, Icon::SquaresFour, "Thumbnails"), (FramesView::List, Icon::List, "List")];
    for (view, icon, tooltip) in views {
        let is_active = app.motion_ui.browser.view == view;
        if widgets::icon_button(&mut buttons_ui, icon, widgets::IconButtonSize::Small, is_active, tooltip).clicked() {
            app.motion_ui.browser.view = view;
        }
    }
}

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

/// The frames as a table: Name, Duration, FPS and Changed, each title sorting by it. A frame nobody animated shows
/// "Animate" where the duration goes (MO3.2.3). Click opens the composition; right-click is the thumbnail's menu.
fn frames_list(app: &mut FrankApp, ui: &mut Ui) -> Option<FrameAction> {
    list_header(app, ui);
    let active = super::active_frame(app);
    let open_name = super::composition(app).map(|open| open.name.clone());
    let mut action = None;
    for row in &app.motion_ui.browser.rows.value {
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), LIST_ROW_HEIGHT), Sense::click());
        if !ui.is_rect_visible(rect) {
            continue;
        }
        let is_open = active == Some(row.frame);
        let picked = list_row(ui, rect, &response, row, is_open);
        let can_nest = row.composition.is_some() && !is_open && open_name.is_some();
        let nest_into = open_name.as_deref().filter(|_| can_nest);
        let queue_picks = app.motion_ui.queue.picks.clone();
        response.context_menu(|ui| {
            if let Some(picked) = frame_menu(ui, row.frame, row.composition.is_some(), nest_into, &queue_picks) {
                action = Some(picked);
            }
        });
        action = action.or(picked);
    }
    action
}

/// The column titles; the sorted one has an arrow. A click sorts (`list::next_sort`).
fn list_header(app: &mut FrankApp, ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), LIST_HEADER_HEIGHT), Sense::hover());
    let changed = Rect::from_min_max(pos2(rect.right() - CHANGED_WIDTH, rect.top()), rect.max);
    let fps = Rect::from_min_max(pos2(changed.left() - FPS_WIDTH, rect.top()), pos2(changed.left(), rect.bottom()));
    let duration = Rect::from_min_max(pos2(fps.left() - DURATION_WIDTH, rect.top()), pos2(fps.left(), rect.bottom()));
    let name = Rect::from_min_max(rect.min, pos2(duration.left(), rect.bottom()));
    let columns = [
        (FramesSort::Name, "Name", "Sort by name", name),
        (FramesSort::Duration, "Time", "Sort by length", duration),
        (FramesSort::Fps, "FPS", "Sort by frames per second", fps),
        (FramesSort::Changed, "Edited", "Sort by the last change", changed),
    ];
    for (sort, title, tooltip, cell) in columns {
        let browser = &mut app.motion_ui.browser;
        let response = ui.interact(cell, ui.scope_id().with(("frames-sort", title)), Sense::click());
        let is_sorted = browser.sort == sort;
        let color = if is_sorted { theme::text_primary() } else { theme::text_secondary() };
        let painter = ui.painter();
        painter.text(
            pos2(cell.left() + 2.0, cell.center().y),
            Align2::LEFT_CENTER,
            title,
            theme::medium(theme::UI_XS),
            color,
        );
        if is_sorted {
            let arrow = if browser.is_descending { Icon::CaretDown } else { Icon::CaretUp };
            let at = pos2(cell.right() - 8.0, cell.center().y);
            icons::paint(painter, Rect::from_center_size(at, Vec2::splat(10.0)), arrow, color);
        }
        if response.on_hover_text(tooltip).clicked() {
            (browser.sort, browser.is_descending) = list::next_sort((browser.sort, browser.is_descending), sort);
        }
    }
    ui.painter().hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, theme::border()));
}

/// One row of the list. Returns what a click on it asks for.
fn list_row(ui: &mut Ui, rect: Rect, response: &egui::Response, row: &FrameRow, is_open: bool) -> Option<FrameAction> {
    let painter = ui.painter();
    if is_open {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::accent_subtle());
    } else if response.hovered() {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::palette().bg_hover);
    }
    let changed = Rect::from_min_max(pos2(rect.right() - CHANGED_WIDTH, rect.top()), rect.max);
    let fps = Rect::from_min_max(pos2(changed.left() - FPS_WIDTH, rect.top()), pos2(changed.left(), rect.bottom()));
    let duration = Rect::from_min_max(pos2(fps.left() - DURATION_WIDTH, rect.top()), pos2(fps.left(), rect.bottom()));
    let name = Rect::from_min_max(rect.min, pos2(duration.left(), rect.bottom()));
    let name_color = if is_open { theme::accent_text() } else { theme::text_primary() };
    let font = theme::regular(theme::UI_SM);
    let small = theme::regular(theme::UI_XS);
    let secondary = theme::text_secondary();
    let paint_in = |cell: Rect, text: &str, font: egui::FontId, color: egui::Color32| {
        let clip = cell.shrink2(vec2(0.0, 0.0));
        painter.with_clip_rect(clip).text(
            pos2(cell.left() + 2.0, cell.center().y),
            Align2::LEFT_CENTER,
            text,
            font,
            color,
        );
    };
    paint_in(name, &row.name, font, name_color);
    let mut action = None;
    match row.composition {
        Some(_) => {
            paint_in(duration, &row.labels.duration, small.clone(), secondary);
            paint_in(fps, &row.labels.fps, small.clone(), secondary);
            if response.clicked() {
                action = Some(FrameAction::Open(row.frame));
            }
        }
        None => {
            let animate = ui.interact(duration, response.id.with("animate"), Sense::click());
            let color = if animate.hovered() { theme::accent_text() } else { secondary };
            ui.painter().text(
                pos2(duration.left() + 2.0, duration.center().y),
                Align2::LEFT_CENTER,
                "Animate",
                theme::semibold(theme::UI_XS),
                color,
            );
            paint_in(fps, &row.labels.fps, small.clone(), secondary);
            if animate.on_hover_text("Turn this frame into a composition and open it").clicked()
                || response.double_clicked()
            {
                action = Some(FrameAction::Open(row.frame));
            }
        }
    }
    paint_in(changed, &row.labels.changed, small, secondary);
    action
}

fn frame_tile(app: &mut FrankApp, ui: &mut Ui, frame: Id) -> Option<FrameAction> {
    let item = app.doc.item(frame)?;
    let size = item.transform.size;
    let name = item.name.clone();
    let aspect = if size.x > 0.0 { size.y / size.x } else { 0.75 };
    let thumb_height = (THUMB_WIDTH * aspect).clamp(40.0, 2.0 * THUMB_WIDTH);
    let tile_size = vec2(THUMB_WIDTH, thumb_height + CAPTION_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(tile_size, Sense::click_and_drag());
    let thumb = Rect::from_min_size(rect.min, vec2(THUMB_WIDTH, thumb_height));
    let composition = app.doc.timeline.composition(frame).cloned();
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
    match picture {
        PreviewFrame::Ready { texture, .. } => {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.image(texture, thumb, uv, egui::Color32::WHITE);
        }
        PreviewFrame::Loading | PreviewFrame::Missing(_) => {
            painter.rect_filled(thumb, theme::RADIUS_MD, widgets::skeleton_color());
        }
    }
    let outline = if is_open || is_picked { theme::accent() } else { theme::border() };
    let width = if is_open || is_picked { 2.0 } else { 1.0 };
    painter.rect_stroke(thumb, theme::RADIUS_MD, egui::Stroke::new(width, outline), egui::StrokeKind::Inside);
    if let Some(composition) = &composition {
        duration_badge(painter, thumb, composition.duration_ms);
    }
    let caption_y = thumb.bottom() + CAPTION_HEIGHT * 0.5;
    let name_color = if is_open { theme::accent_text() } else { theme::text_primary() };
    painter.text(
        pos2(rect.left() + 2.0, caption_y),
        Align2::LEFT_CENTER,
        &name,
        theme::regular(theme::UI_SM),
        name_color,
    );
    let mut action = None;
    if composition.is_some() {
        let size_text = format!("{} × {}", size.x.round(), size.y.round());
        painter.text(
            pos2(rect.right() - 2.0, caption_y),
            Align2::RIGHT_CENTER,
            size_text,
            theme::regular(theme::UI_XS),
            theme::text_secondary(),
        );
        let is_picking = ui.input(|input| input.modifiers.command || input.modifiers.shift);
        if response.clicked() {
            action = Some(if is_picking { FrameAction::TogglePick(frame) } else { FrameAction::Open(frame) });
        }
    } else {
        let animate = Rect::from_min_max(pos2(rect.right() - 60.0, thumb.bottom()), rect.max);
        let animate_response = ui.interact(animate, ui.scope_id().with(("animate", frame)), Sense::click());
        let color = if animate_response.hovered() { theme::accent_text() } else { theme::text_primary() };
        ui.painter().text(
            pos2(rect.right() - 2.0, caption_y),
            Align2::RIGHT_CENTER,
            "Animate",
            theme::semibold(theme::UI_SM),
            color,
        );
        if animate_response.on_hover_text("Turn this frame into a composition and open it").clicked()
            || response.double_clicked()
        {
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

/// The composition's length in the thumbnail's corner ("▣ 2.0 s").
fn duration_badge(painter: &egui::Painter, thumb: Rect, duration_ms: f32) {
    let text = format!("{:.1} s", duration_ms / 1_000.0);
    let font = theme::medium(theme::UI_XS);
    let galley = painter.layout_no_wrap(text, font, egui::Color32::WHITE);
    let width = galley.size().x + 12.0 + theme::ICON_SIZE * 0.75 + 4.0;
    let badge = Rect::from_min_size(
        pos2(thumb.right() - width - 6.0, thumb.bottom() - BADGE_HEIGHT - 6.0),
        vec2(width, BADGE_HEIGHT),
    );
    painter.rect_filled(badge, theme::RADIUS_SM, crate::canvas::paint::scrim());
    let icon = Rect::from_center_size(
        pos2(badge.left() + 6.0 + theme::ICON_SIZE * 0.375, badge.center().y),
        Vec2::splat(theme::ICON_SIZE * 0.75),
    );
    icons::paint(painter, icon, Icon::FilmStrip, egui::Color32::WHITE);
    painter.galley(pos2(icon.right() + 4.0, badge.center().y - galley.size().y * 0.5), galley, egui::Color32::WHITE);
}
