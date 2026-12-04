//! The large page editor (DR5.3.3): one page's title and whole text, edited with `richtext::editor::RichEditor`,
//! docked on the right of the canvas or full screen. Beside the text, three tabs: the outline from the headings
//! (DR5.3.4, click to jump), the page's side notes (DR5.3.5) and the writing analysis (DR5.3.6). The header copies
//! the page's link (`fc://item/<board>/<item>`), exports it (DR5.3.7), picks a cover from the board's images and
//! switches the layout.
//!
//! Opening: `open` (the "New page" entry, the menu, a followed `fc://item` link to a page), `request_open` (cards
//! and the inspector, which can't reach the app: the request waits in egui's memory and [`show`] picks it up the
//! same frame), and `apply_view` (`page_open` over MCP live mode).
//!
//! [`show`] is called once per frame after the canvas and panels, so the editor draws over the board. The editor
//! edits buffers and sends one `PageUpdate` per change (MCP parity). A buffer whose widget doesn't have the
//! keyboard is reloaded from the page when they differ, so an agent's or an undo's change shows up.

mod video;

use crate::app::FrankApp;
use crate::canvas::cards::word_label;
use crate::i18n::numbers::{count_label, number_label};
use crate::canvas::menu::{entry, submenu};
use crate::canvas::{self, BarFrame, ProjectChoices};
use crate::icons::{self, Icon};
use crate::media::{MediaCache, MediaFrame};
use crate::richtext::editor::RichEditor;
use crate::richtext::popup;
use crate::richtext::layout::{LayoutParams, Mode, layout};
use crate::richtext::look::RichLook;
use crate::theme;
use crate::widgets::{self, IconButtonSize, MenuRowKind, Tab as KitTab};
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{self, Align, Layout, Rect, RichText, Vec2, vec2};
use fc_core::kinds::page::analysis::{self, WarningLevel, WritingAnalysis};
use fc_core::kinds::page::export::{self, ExportFormat};
use fc_core::kinds::page::{self, OutlineEntry, Page, PageCommand, PageEditorLayout, PageOpen, PageUpdate};
use fc_core::richtext::LinkTarget;
use fc_core::{BoardId, Command, Document, Id, ItemKind, MediaKind, Workspace};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::thread::JoinHandle;
use crate::i18n::tr;

/// Width of the docked editor (points). It takes at most `DOCKED_MAX_SHARE` of the canvas.
const DOCKED_WIDTH: f32 = 640.0;
const DOCKED_MAX_SHARE: f32 = 0.7;
/// Space between the editor and the window or canvas edges (points).
const EDGE_MARGIN: f32 = 8.0;
/// Inner padding of the editor (points).
const PADDING: f32 = 24.0;
const FRAME_STROKE: f32 = 1.0;
const TITLE_SIZE: f32 = 22.0;
/// Body text size in the editor (points at 100 %): larger than a card's, for reading long text.
const BODY_SIZE: f32 = 16.0;
const SIDE_WIDTH: f32 = 220.0;
/// Space between the text and the side tabs (points).
const COLUMN_GAP: f32 = 24.0;
/// Full screen keeps the text to a readable line length (points).
const TEXT_MAX_WIDTH: f32 = 720.0;
const COVER_HEIGHT: f32 = 120.0;
/// A jump leaves this much room above the heading (points).
const JUMP_MARGIN: f32 = 24.0;
/// Gap between the side panel's tabs and its content.
const SIDE_TABS_GAP: f32 = 12.0;
/// Height of the text toolbar before it has been drawn once (one row of buttons and its padding, points).
const FORMAT_BAR_FALLBACK_HEIGHT: f32 = 36.0;
/// The cover menu scrolls past this height (points).
const COVER_MENU_MAX_HEIGHT: f32 = 240.0;
const UNTITLED: &str = "Untitled page";

/// What the page editor remembers between frames.
#[derive(Debug, Default)]
pub struct PageEditorState {
    open: Option<OpenPage>,
    layout: PageEditorLayout,
    tab: SideTab,
    is_side_hidden: bool,
    buffers: Buffers,
    /// Byte offset in the text to scroll to and put the caret at, on the next frame.
    jump_to: Option<usize>,
    /// The analysis of the text it was computed from (by hash), so it reruns only when the text changes.
    analysis: Option<(u64, WritingAnalysis)>,
    outline: Option<(u64, Vec<OutlineEntry>)>,
    /// A file being written by an export (off the UI thread).
    export_job: Option<JoinHandle<Result<ExportDone, String>>>,
    /// Videos in the text: the one playing, and a file being added.
    video: video::VideoState,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct OpenPage {
    board: BoardId,
    item: Id,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SideTab {
    #[default]
    Outline,
    Notes,
    Analysis,
}

/// The texts being edited, and which page they were loaded from.
#[derive(Debug, Default)]
struct Buffers {
    page: Option<OpenPage>,
    title: String,
    content: String,
    side_notes: String,
}

/// What the editor's widgets ask for this frame, done after drawing.
#[derive(Default)]
struct Changes {
    commands: Vec<Command>,
    status: Option<String>,
    is_closed: bool,
    /// "Add a video from a file" was picked in the page options.
    wants_video_upload: bool,
}

/// Draws the open page, if any. Called once per frame.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    if let Some(requested) = take_request(ctx) {
        open(app, requested.board, requested.item);
    }
    poll_export(app);
    video::poll(app);
    let Some(open_page) = app.page_editor_ui.open else { return };
    let mut state = std::mem::take(&mut app.page_editor_ui);
    let mut changes = Changes::default();
    let rect = editor_rect(ctx, app.canvas.rect, state.layout);
    let doc = board_doc(&app.ws, &app.doc, app.current, open_page.board);
    match doc.and_then(|doc| Some((doc, page_in(doc, open_page.item)?))) {
        Some((doc, page)) => {
            let shown = Shown { page, doc, ws: &app.ws, open: open_page };
            draw(ctx, &mut state, &mut app.media, &shown, rect, &mut changes);
        }
        None => changes.is_closed = true,
    }
    if changes.is_closed {
        state.open = None;
        state.buffers = Buffers::default();
    }
    app.page_editor_ui = state;
    if let Some(status) = changes.status {
        app.status = status;
    }
    if changes.wants_video_upload {
        video::start_upload(app, ctx, open_page);
    }
    for cmd in changes.commands {
        // A refusal goes to the status line (`FrankApp::dispatch`); the editor keeps its buffer.
        let _ = app.dispatch(cmd);
    }
}

/// Opens page `item` of `board` in the editor. Does nothing if it isn't a page, so a followed internal link calls it
/// for any item: a link to a page opens the page (its own address, DR5.3.3).
pub fn open(app: &mut FrankApp, board: BoardId, item: Id) {
    let open_page = OpenPage { board, item };
    let doc = board_doc(&app.ws, &app.doc, app.current, board);
    if doc.and_then(|doc| page_in(doc, item)).is_none() {
        return;
    }
    let state = &mut app.page_editor_ui;
    if state.open != Some(open_page) {
        state.buffers = Buffers::default();
        state.jump_to = None;
    }
    state.open = Some(open_page);
    crate::resume::note_document_opened(app, board, item);
}

/// Whether a page is open in the editor (canvas keys then don't act on the board under it).
pub fn is_open(app: &FrankApp) -> bool {
    app.page_editor_ui.open.is_some()
}
/// Asks [`show`] to open a page this frame, from code that can't reach the app (a card, the inspector).
pub fn request_open(ctx: &egui::Context, board: BoardId, item: Id) {
    ctx.data_mut(|data| data.insert_temp(request_id(), OpenPage { board, item }));
}

/// `page_open` over MCP live mode: opens a page (opening its board first) or closes the editor.
pub fn apply_view(app: &mut FrankApp, request: PageOpen) -> Result<(), String> {
    if app.ws.board(request.board).is_none() {
        return Err(format!("board {} does not exist", request.board));
    }
    if let Some(layout) = request.layout {
        app.page_editor_ui.layout = layout;
    }
    let Some(item) = request.item else {
        app.page_editor_ui.open = None;
        return Ok(());
    };
    app.open_board(request.board);
    match app.doc.item(item).map(|found| &found.kind) {
        Some(ItemKind::Page(_)) => {
            open(app, request.board, item);
            Ok(())
        }
        Some(other) => Err(format!("item {item} is a {}, not a page", other.label())),
        None => Err(format!("item {item} does not exist on board {}", request.board)),
    }
}

/// The selection menu's page entries: "Open page" for one selected page card, and "Export pages" (one zip with a file
/// per page) when two or more pages are selected.
pub fn selection_section(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let is_page = |id: &Id| matches!(app.doc.item(*id).map(|item| &item.kind), Some(ItemKind::Page(_)));
    let pages: Vec<Id> = app.sel.items.iter().copied().filter(is_page).collect();
    if let [id] = pages[..]
        && app.sel.items.len() == 1
        && widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::FileText), "Open page", "").clicked()
    {
        open(app, app.current, id);
        ui.close();
    }
    if pages.len() >= 2 {
        let mut picked = None;
        submenu(ui, "Export pages", true, |ui| {
            for (format, name) in EXPORT_CHOICES {
                if entry(ui, name, "") {
                    picked = Some(format);
                }
            }
        });
        if let Some(format) = picked {
            ui.close();
            start_pages_export(app, &pages, format);
        }
    }
    ControlFlow::Continue(())
}
fn request_id() -> egui::Id {
    egui::Id::unique("fc-page-editor-request")
}

fn take_request(ctx: &egui::Context) -> Option<OpenPage> {
    ctx.data_mut(|data| data.remove_temp::<OpenPage>(request_id()))
}

/// The board's document: the open one when it is the current board (`ws` holds a stale copy of that one).
fn board_doc<'a>(ws: &'a Workspace, doc: &'a Document, current: BoardId, board: BoardId) -> Option<&'a Document> {
    if board == current { Some(doc) } else { ws.board(board).map(|found| &found.doc) }
}

fn page_in(doc: &Document, item: Id) -> Option<&Page> {
    match &doc.item(item)?.kind {
        ItemKind::Page(page) => Some(page),
        _ => None,
    }
}

/// The page on screen, the board it is on, and where it is.
struct Shown<'a> {
    page: &'a Page,
    /// The page's board (its newest document).
    doc: &'a Document,
    /// For the `@`, `/` and link lists, and the project's colours in the text toolbar.
    ws: &'a Workspace,
    open: OpenPage,
}

/// A finished export: the file, and the characters its format could not set.
struct ExportDone {
    path: PathBuf,
    missing_characters: Vec<char>,
}

fn poll_export(app: &mut FrankApp) {
    let state = &mut app.page_editor_ui;
    if !state.export_job.as_ref().is_some_and(JoinHandle::is_finished) {
        return;
    }
    let Some(job) = state.export_job.take() else { return };
    app.status = match job.join() {
        Ok(Ok(done)) => {
            let note = export::missing_characters_note(&done.missing_characters);
            let note = note.map_or(String::new(), |note| format!(". {note}"));
            format!("Exported to {}{note}", done.path.display())
        }
        Ok(Err(error)) => format!("Export failed: {error}"),
        Err(_) => "Export failed".to_owned(),
    };
}

/// Where the editor goes: the right of the canvas, or the whole window.
fn editor_rect(ctx: &egui::Context, canvas: Rect, layout: PageEditorLayout) -> Rect {
    match layout {
        PageEditorLayout::FullScreen => ctx.content_rect().shrink(EDGE_MARGIN),
        PageEditorLayout::Docked => {
            let width = DOCKED_WIDTH.min(canvas.width() * DOCKED_MAX_SHARE);
            let min = egui::pos2(canvas.max.x - width - EDGE_MARGIN, canvas.min.y + EDGE_MARGIN);
            Rect::from_min_max(min, canvas.max - Vec2::splat(EDGE_MARGIN))
        }
    }
}

fn draw(
    ctx: &egui::Context,
    state: &mut PageEditorState,
    media: &mut MediaCache,
    shown: &Shown<'_>,
    rect: Rect,
    changes: &mut Changes,
) {
    let ids = EditorIds::new(shown.open);
    sync_buffers(ctx, &mut state.buffers, shown.page, shown.open, &ids);
    let frame = egui::Frame::new()
        .fill(theme::bg_panel())
        .corner_radius(theme::RADIUS_XL)
        .stroke(egui::Stroke::new(FRAME_STROKE, theme::border()))
        .shadow(theme::shadow_lg())
        .inner_margin(egui::Margin::same(PADDING as i8));
    // Egui sizes a new area in a first pass without a width limit and keeps that size, so the widgets inside take
    // their widths from `inner_size`, never from `ui.available_width()`. The frame's stroke is part of its size.
    let inner_size = rect.size() - Vec2::splat((PADDING + FRAME_STROKE) * 2.0);
    let layer = egui::LayerId::new(egui::Order::Foreground, area_id());
    egui::Area::new(layer.id)
        .order(layer.order)
        .fixed_pos(rect.min)
        .default_size(rect.size())
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_min_size(inner_size);
                ui.set_max_size(inner_size);
                header(ui, state, shown, &ids, changes);
                if let Some(cover) = &shown.page.cover {
                    paint_cover(ui, media, cover);
                }
                ui.add_space(SIDE_TABS_GAP);
                body(ui, state, media, shown, &ids, inner_size.x, changes);
            });
        });
    stack_above_the_board_islands(ctx, layer, &ids);
}

fn area_id() -> egui::Id {
    egui::Id::unique("fc-page-editor")
}

/// Keeps the editor above the islands that float over the board (toolbar, breadcrumb, zoom, minimap, all
/// `Foreground`), with its own text toolbar and `@` `/` `:` popups above it.
fn stack_above_the_board_islands(ctx: &egui::Context, editor: egui::LayerId, ids: &EditorIds) {
    ctx.move_to_top(editor);
    let own_layers = [canvas::format_bar_layer(ids.content), popup::layer(ids.content), popup::layer(ids.side_notes)];
    for layer in own_layers {
        ctx.set_sublayer(editor, layer);
    }
}

/// The ids of the editor's text widgets, per page (focus and caret live in egui's memory under them).
struct EditorIds {
    title: egui::Id,
    content: egui::Id,
    side_notes: egui::Id,
    scroll: egui::Id,
}

impl EditorIds {
    fn new(open: OpenPage) -> Self {
        let base = egui::Id::unique(("fc-page-editor", open.board, open.item));
        EditorIds {
            title: base.with("title"),
            content: base.with("content"),
            side_notes: base.with("notes"),
            scroll: base.with("scroll"),
        }
    }
}

/// Loads the buffers from the page when another page opens, and reloads a buffer whose widget doesn't have the
/// keyboard when the page changed under it.
fn sync_buffers(ctx: &egui::Context, buffers: &mut Buffers, page: &Page, open: OpenPage, ids: &EditorIds) {
    let is_new_page = buffers.page != Some(open);
    let has_focus = |id: egui::Id| ctx.memory(|memory| memory.has_focus(id));
    let pairs = [
        (&mut buffers.title, &page.title, ids.title),
        (&mut buffers.content, &page.content, ids.content),
        (&mut buffers.side_notes, &page.side_notes, ids.side_notes),
    ];
    for (buffer, current, id) in pairs {
        if is_new_page || (!has_focus(id) && buffer != current) {
            buffer.clone_from(current);
        }
    }
    buffers.page = Some(open);
}

fn update(open: OpenPage) -> PageUpdate {
    PageUpdate { board: open.board, item: open.item, ..Default::default() }
}

fn page_command(update: PageUpdate) -> Command {
    Command::Page(PageCommand::Update(update))
}

/// Icon, title, and the buttons: copy link, page options, export, side panel, layout, close. Escape closes the
/// editor when no text field has the keyboard (the first Escape leaves the text).
fn header(ui: &mut egui::Ui, state: &mut PageEditorState, shown: &Shown<'_>, ids: &EditorIds, changes: &mut Changes) {
    let open = shown.open;
    // Any focused widget counts (an inspector field too): Escape first leaves it.
    let is_typing = ui.ctx().memory(|memory| memory.focused().is_some());
    if !is_typing && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        changes.is_closed = true;
    }
    ui.horizontal(|ui| {
        icons::icon(ui, Icon::FileText, theme::ICON_SIZE, theme::icon_secondary());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Close (Esc)").clicked() {
                changes.is_closed = true;
            }
            layout_button(ui, state);
            side_panel_button(ui, state);
            export_button(ui, state, shown, changes);
            options_button(ui, shown, changes);
            let link = widgets::icon_button(ui, Icon::Link, IconButtonSize::Small, false, "Copy the page's link");
            if link.clicked() {
                ui.ctx().copy_text(page::page_link(open.board, open.item));
                changes.status = Some("Copied the page's link; paste it in any text to link here".to_owned());
            }
            let title = egui::TextEdit::singleline(&mut state.buffers.title)
                .id(ids.title)
                .frame(egui::Frame::NONE)
                .font(theme::semibold(TITLE_SIZE))
                .text_color(theme::text_primary())
                .hint_text(UNTITLED)
                .desired_width(ui.available_width());
            let response = ui.add(title);
            if response.changed() && !state.buffers.title.contains('\n') {
                let title = Some(state.buffers.title.clone());
                changes.commands.push(page_command(PageUpdate { title, ..update(open) }));
            }
            if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                ui.memory_mut(|memory| memory.request_focus(ids.content));
            }
        });
    });
}

fn layout_button(ui: &mut egui::Ui, state: &mut PageEditorState) {
    let (icon, hint, next) = match state.layout {
        PageEditorLayout::Docked => (Icon::ArrowsOut, "Full screen", PageEditorLayout::FullScreen),
        PageEditorLayout::FullScreen => (Icon::ArrowsIn, "Dock beside the board", PageEditorLayout::Docked),
    };
    if widgets::icon_button(ui, icon, IconButtonSize::Small, false, hint).clicked() {
        state.layout = next;
    }
}

/// Shows or hides the Outline, Notes and Analysis tabs beside the text.
fn side_panel_button(ui: &mut egui::Ui, state: &mut PageEditorState) {
    let hint = if state.is_side_hidden { "Show outline, notes and analysis" } else { "Hide the side panel" };
    // A panel toggle isn't drawn active (pen D-02): the open panel says so.
    let button = widgets::icon_button(ui, Icon::SidebarSimple, IconButtonSize::Small, false, hint);
    if button.clicked() {
        state.is_side_hidden = !state.is_side_hidden;
    }
}

/// The formats the Export menu offers, with their names in the menu.
const EXPORT_CHOICES: [(ExportFormat, &str); 4] = [
    (ExportFormat::Markdown, "Markdown"),
    (ExportFormat::PlainText, "plain text"),
    (ExportFormat::Word, "Word"),
    (ExportFormat::Pdf, "PDF"),
];

/// Export menu: save as a file (written off the UI thread) in Markdown, plain text, Word or PDF, or copy the text.
fn export_button(ui: &mut egui::Ui, state: &mut PageEditorState, shown: &Shown<'_>, changes: &mut Changes) {
    let button = widgets::icon_button(ui, Icon::Export, IconButtonSize::Small, false, "Export");
    egui::Popup::menu(&button).frame(widgets::menu_frame()).show(|ui| {
        for (format, name) in EXPORT_CHOICES {
            let save = format!("Save as {name}\u{2026}");
            if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::DownloadSimple), &save, "").clicked() {
                start_export(state, shown, format, changes);
                ui.close();
            }
            if !format.is_text() {
                continue;
            }
            let copy = format!("Copy as {name}");
            if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Copy), &copy, "").clicked() {
                ui.ctx().copy_text(export::export(shown.page, format));
                changes.status = Some(format!("Copied the page as {name}"));
                ui.close();
            }
        }
    });
}

fn start_export(state: &mut PageEditorState, shown: &Shown<'_>, format: ExportFormat, changes: &mut Changes) {
    if state.export_job.is_some() {
        changes.status = Some("An export is still being written".to_owned());
        return;
    }
    // ponytail: blocking dialog, like the media picker in import.rs; move both to rfd's async dialog together.
    let picked = rfd::FileDialog::new()
        .set_file_name(export::file_name(shown.page, format))
        .add_filter(format.extension(), &[format.extension()])
        .save_file();
    let Some(path) = picked else { return };
    let page = shown.page.clone();
    let colors = shown.ws.project_info(shown.open.board).colors.clone();
    // Word and PDF are typeset here, off the UI thread, from the page as it is now.
    state.export_job = Some(std::thread::spawn(move || {
        let file = export::export_file(&page, format, &colors);
        std::fs::write(&path, file.bytes).map_err(|error| error.to_string())?;
        Ok(ExportDone { path, missing_characters: file.missing_characters })
    }));
}

/// Saves the pages `items` of the open board as one zip of `format` files, on a thread (the selection menu's "Export
/// pages").
fn start_pages_export(app: &mut FrankApp, items: &[Id], format: ExportFormat) {
    if app.page_editor_ui.export_job.is_some() {
        app.status = "An export is still being written".to_owned();
        return;
    }
    let pages: Vec<Page> = app
        .doc
        .items
        .iter()
        .filter(|item| items.contains(&item.id))
        .filter_map(|item| if let ItemKind::Page(page) = &item.kind { Some(page.clone()) } else { None })
        .collect();
    let board_name = app.ws.board(app.current).map_or("Pages".to_owned(), |board| board.name.clone());
    let stem = export::file_stem(&board_name, "Pages");
    let picked = rfd::FileDialog::new().set_file_name(format!("{stem} pages.zip")).add_filter("zip", &["zip"]).save_file();
    let Some(path) = picked else { return };
    let colors = app.ws.project_info(app.current).colors.clone();
    app.page_editor_ui.export_job = Some(std::thread::spawn(move || {
        let refs: Vec<&Page> = pages.iter().collect();
        let zipped = export::export_zip(&refs, format, &colors).map_err(|error| error.to_string())?;
        std::fs::write(&path, zipped.bytes).map_err(|error| error.to_string())?;
        Ok(ExportDone { path, missing_characters: zipped.missing_characters })
    }));
}
/// Page options: the card's preview, and the cover from the images on the page's board.
fn options_button(ui: &mut egui::Ui, shown: &Shown<'_>, changes: &mut Changes) {
    let (page, open) = (shown.page, shown.open);
    let button = widgets::icon_button(ui, Icon::DotsThree, IconButtonSize::Small, false, "Page options");
    egui::Popup::menu(&button).frame(widgets::menu_frame()).show(|ui| {
        let shows_preview = page.shows_preview;
        let kind = if shows_preview { MenuRowKind::Checked } else { MenuRowKind::Default };
        if widgets::menu_row(ui, kind, None, "Show the start of the text on the card", "").clicked() {
            let update = PageUpdate { shows_preview: Some(!shows_preview), ..update(open) };
            changes.commands.push(page_command(update));
        }
        let add_video = widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::VideoCamera), "Add a video from a file\u{2026}", "");
        if add_video.clicked() {
            changes.wants_video_upload = true;
            ui.close();
        }
        widgets::menu_separator(ui);
        let has_cover = page.cover.is_some();
        if has_cover && widgets::menu_row(ui, MenuRowKind::Danger, Some(Icon::X), "Remove cover", "").clicked() {
            changes.commands.push(page_command(PageUpdate { cover: Some(None), ..update(open) }));
            ui.close();
        }
        widgets::menu_header(ui, "Cover from the board's images");
        cover_choices(ui, shown, changes);
    });
}

/// Covers to pick from: the images on the page's board, by caption or name. Listed only while the menu is open.
// ponytail: images only from the page's board; a project-wide asset gallery (DR5.5) would list every image.
fn cover_choices(ui: &mut egui::Ui, shown: &Shown<'_>, changes: &mut Changes) {
    let mut count = 0;
    egui::ScrollArea::vertical().max_height(COVER_MENU_MAX_HEIGHT).show(ui, |ui| {
        for item in &shown.doc.items {
            let ItemKind::Media { asset, media: MediaKind::Image } = &item.kind else { continue };
            count += 1;
            let label = cover_label(&item.caption, &item.name, count);
            let is_current = shown.page.cover.as_deref() == Some(asset.as_str());
            let kind = if is_current { MenuRowKind::Checked } else { MenuRowKind::Default };
            if widgets::menu_row(ui, kind, Some(Icon::Image), &label, "").clicked() {
                let cover = Some(Some(asset.clone()));
                changes.commands.push(page_command(PageUpdate { cover, ..update(shown.open) }));
                ui.close();
            }
        }
    });
    if count == 0 {
        hint(ui, "No images on this board");
    }
}

fn cover_label(caption: &str, name: &str, number: usize) -> String {
    if !caption.trim().is_empty() {
        return caption.to_owned();
    }
    if !name.trim().is_empty() {
        return name.to_owned();
    }
    format!("Image {number}")
}

/// The cover across the top of the editor, cropped to fill.
fn paint_cover(ui: &mut egui::Ui, media: &mut MediaCache, asset: &str) {
    ui.add_space(12.0);
    let size = vec2(ui.available_width(), COVER_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let display_px = rect.width() * ui.ctx().pixels_per_point();
    let frame = media.frame_sized(ui.ctx(), asset, MediaKind::Image, false, false, display_px);
    match frame {
        MediaFrame::Ready { texture, size } => {
            let uv = crate::canvas::cover_uv(size, rect.size());
            // White is the texture's tint (the picture as it is), not a chrome colour.
            let shape =
                egui::epaint::RectShape::filled(rect, theme::RADIUS_LG, egui::Color32::WHITE).with_texture(texture, uv);
            ui.painter().add(shape);
        }
        MediaFrame::Loading => {
            // E-02: a still grey block until the picture decodes.
            widgets::paint_skeleton(ui.painter(), rect, theme::RADIUS_LG);
            ui.ctx().request_repaint();
        }
        MediaFrame::Failed(_) => {
            widgets::paint_skeleton(ui.painter(), rect, theme::RADIUS_LG);
        }
    }
}

/// The text, and the side tabs next to it.
/// `total` is the width inside the editor's padding (points).
fn body(
    ui: &mut egui::Ui,
    state: &mut PageEditorState,
    media: &mut MediaCache,
    shown: &Shown<'_>,
    ids: &EditorIds,
    total: f32,
    changes: &mut Changes,
) {
    let side_width = if state.is_side_hidden { 0.0 } else { SIDE_WIDTH.min(total * 0.4) };
    let gap = if state.is_side_hidden { 0.0 } else { COLUMN_GAP };
    let column_width = (total - side_width - gap).max(1.0);
    let height = ui.available_height();
    let item_spacing = ui.spacing().item_spacing;
    ui.horizontal_top(|ui| {
        // The columns are `COLUMN_GAP` apart, with no item spacing on top of it; inside them it is back.
        ui.spacing_mut().item_spacing.x = 0.0;
        // Each column stacks its parts top to bottom (the row's horizontal layout would put them side by side).
        ui.allocate_ui_with_layout(vec2(column_width, height), Layout::top_down(Align::Min), |ui| {
            ui.set_width(column_width);
            ui.spacing_mut().item_spacing = item_spacing;
            text_column(ui, state, media, shown, ids, column_width, changes);
        });
        if !state.is_side_hidden {
            ui.add_space(COLUMN_GAP);
            ui.allocate_ui_with_layout(vec2(side_width, height), Layout::top_down(Align::Min), |ui| {
                ui.set_width(side_width);
                ui.spacing_mut().item_spacing = item_spacing;
                side_column(ui, state, shown, ids, changes);
            });
        }
    });
}

fn body_params(width: f32) -> LayoutParams {
    LayoutParams { width, scale: 1.0, look: RichLook { font_size: BODY_SIZE, is_document: true, ..RichLook::default() } }
}

fn text_column(
    ui: &mut egui::Ui,
    state: &mut PageEditorState,
    media: &mut MediaCache,
    shown: &Shown<'_>,
    ids: &EditorIds,
    column_width: f32,
    changes: &mut Changes,
) {
    let open = shown.open;
    let bar_layer = format_bar(ui, state, shown, ids, column_width, changes);
    let params = body_params(column_width.min(TEXT_MAX_WIDTH));
    let mut scroll = egui::ScrollArea::vertical().id_salt(ids.scroll).auto_shrink([false, false]);
    if let Some(byte) = state.jump_to.take() {
        let byte = state.buffers.content.floor_char_boundary(byte);
        let heading_top = offset_of(ui.ctx(), &state.buffers.content, &params, byte);
        scroll = scroll.vertical_scroll_offset((heading_top - JUMP_MARGIN).max(0.0));
        place_caret(ui.ctx(), ids.content, &state.buffers.content, byte);
    }
    let choices = ProjectChoices { ws: shown.ws, doc: shown.doc, board: open.board };
    scroll.show(ui, |ui| {
        let mut editor = RichEditor::new(ids.content, &mut state.buffers.content, params)
            .hint("Start writing…")
            .completions(&choices)
            .document(true);
        if let Some(layer) = bar_layer {
            editor = editor.keeps_focus_over(layer);
        }
        let output = editor.show(ui);
        if output.changed {
            let content = Some(state.buffers.content.clone());
            changes.commands.push(page_command(PageUpdate { content, ..update(open) }));
        }
        if let Some(drawn) = &output.drawn {
            // Internal links whose board or item is gone get a line through them, as on a card (DR6.8).
            let exists = |link: &LinkTarget| canvas::link_exists(shown.ws, open.board, shown.doc, link);
            canvas::strike_broken_links(ui.painter(), &drawn.layout, drawn.origin, exists);
            video::paint_posters(ui, &mut state.video, media, shown, drawn, ids.content);
        }
        // Clicking under the text puts the caret at its end.
        let rest = ui.available_rect_before_wrap();
        if rest.height() > 0.0 && ui.allocate_rect(rest, egui::Sense::click()).clicked() {
            output.response.request_focus();
        }
    });
}

/// The text toolbar (marks, blocks, colours, link, emoji) in a strip above the text, shown while the text has the
/// keyboard. The strip is kept when the bar hides, so the text doesn't move when the focus does. Returns the bar's
/// layer, so clicks on it don't take the focus from the text.
fn format_bar(
    ui: &mut egui::Ui,
    state: &mut PageEditorState,
    shown: &Shown<'_>,
    ids: &EditorIds,
    width: f32,
    changes: &mut Changes,
) -> Option<egui::LayerId> {
    let ctx = ui.ctx().clone();
    let layer = canvas::format_bar_layer(ids.content);
    let last_bar = ctx.memory(|memory| memory.area_rect(layer.id));
    let bar_height = last_bar.map_or(FORMAT_BAR_FALLBACK_HEIGHT, |rect| rect.height());
    let strip_size = vec2(width, bar_height + canvas::FORMAT_BAR_GAP);
    let (strip, _) = ui.allocate_exact_size(strip_size, egui::Sense::hover());
    if !ctx.memory(|memory| memory.has_focus(ids.content)) {
        return None;
    }
    // The bar sits `FORMAT_BAR_GAP` plus its height above the box it is given: give it the strip's bottom edge.
    let below_strip = Rect::from_min_size(strip.left_bottom(), vec2(strip.width(), 1.0));
    let frame = BarFrame {
        editor_id: ids.content,
        card: below_strip,
        project: shown.ws.project_info(shown.open.board),
        board: shown.open.board,
        note_words: None,
        // ponytail: a comment can't quote the words of a page yet; the page's card menu comments on the whole page.
        can_comment: false,
    };
    let bar = canvas::show_format_bar(&ctx, &frame, &mut state.buffers.content);
    if bar.is_changed {
        let content = Some(state.buffers.content.clone());
        changes.commands.push(page_command(PageUpdate { content, ..update(shown.open) }));
    }
    changes.commands.extend(bar.commands);
    Some(bar.layer)
}

/// Height of byte offset `byte` in the text, laid out as the editor shows it with the caret there.
fn offset_of(ctx: &egui::Context, text: &str, params: &LayoutParams, byte: usize) -> f32 {
    let laid_out = layout(ctx, text, params, Mode::Edit { caret: byte });
    let char_index = text[..byte].chars().count();
    laid_out.galley.pos_from_cursor(CCursor::new(char_index)).min.y
}

fn place_caret(ctx: &egui::Context, editor: egui::Id, text: &str, byte: usize) {
    let mut text_state = TextEditState::load(ctx, editor).unwrap_or_default();
    let cursor = CCursor::new(text[..byte].chars().count());
    text_state.cursor.set_char_range(Some(CCursorRange::one(cursor)));
    text_state.store(ctx, editor);
    ctx.memory_mut(|memory| memory.request_focus(editor));
}

fn side_column(
    ui: &mut egui::Ui,
    state: &mut PageEditorState,
    shown: &Shown<'_>,
    ids: &EditorIds,
    changes: &mut Changes,
) {
    ui.vertical(|ui| {
        let tabs = [
            KitTab { value: SideTab::Outline, label: "Outline", count: None, tooltip: "" },
            KitTab { value: SideTab::Notes, label: "Notes", count: None, tooltip: "" },
            KitTab { value: SideTab::Analysis, label: "Analysis", count: None, tooltip: "" },
        ];
        widgets::tabs(ui, &mut state.tab, &tabs);
        ui.add_space(SIDE_TABS_GAP);
        egui::ScrollArea::vertical().id_salt(ids.scroll.with("side")).auto_shrink([false, false]).show(ui, |ui| {
            match state.tab {
                SideTab::Outline => outline_tab(ui, state),
                SideTab::Notes => notes_tab(ui, state, shown, ids, changes),
                SideTab::Analysis => analysis_tab(ui, state),
            }
        });
    });
}

fn outline_tab(ui: &mut egui::Ui, state: &mut PageEditorState) {
    let hash = hash_of(&state.buffers.content);
    if state.outline.as_ref().is_none_or(|(cached, _)| *cached != hash) {
        state.outline = Some((hash, page::outline(&state.buffers.content)));
    }
    let Some((_, entries)) = &state.outline else { return };
    if entries.is_empty() {
        hint(ui, "Headings (#, ##, ###) show here, to jump to each section.");
    }
    let mut jump = None;
    for entry in entries {
        let indent = match entry.level {
            fc_core::richtext::HeadingLevel::One => 0.0,
            fc_core::richtext::HeadingLevel::Two => 12.0,
            fc_core::richtext::HeadingLevel::Three => 24.0,
        };
        ui.horizontal(|ui| {
            ui.add_space(indent);
            let text = RichText::new(&entry.text).font(theme::regular(theme::UI_MD)).color(theme::text_primary());
            let label = egui::Label::new(text).truncate().sense(egui::Sense::click());
            if ui.add(label).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                jump = Some(entry.start_byte);
            }
        });
    }
    if jump.is_some() {
        state.jump_to = jump;
    }
}

fn notes_tab(
    ui: &mut egui::Ui,
    state: &mut PageEditorState,
    shown: &Shown<'_>,
    ids: &EditorIds,
    changes: &mut Changes,
) {
    let open = shown.open;
    hint(ui, "Notes for yourself. They aren't part of the page and stay out of exports.");
    ui.add_space(8.0);
    let params = LayoutParams { width: ui.available_width(), scale: 1.0, look: RichLook::default() };
    let choices = ProjectChoices { ws: shown.ws, doc: shown.doc, board: open.board };
    let output = RichEditor::new(ids.side_notes, &mut state.buffers.side_notes, params)
        .hint("Add a note…")
        .completions(&choices)
        .show(ui);
    if output.changed {
        let side_notes = Some(state.buffers.side_notes.clone());
        changes.commands.push(page_command(PageUpdate { side_notes, ..update(open) }));
    }
}

fn analysis_tab(ui: &mut egui::Ui, state: &mut PageEditorState) {
    let hash = hash_of(&state.buffers.content);
    if state.analysis.as_ref().is_none_or(|(cached, _)| *cached != hash) {
        state.analysis = Some((hash, analysis::analyze(&state.buffers.content)));
    }
    let Some((_, report)) = &state.analysis else { return };
    let readability = match report.readability {
        Some(readability) => format!("{} ({:.0} / 100)", readability.band.label(), readability.score),
        None => "No text yet".to_owned(),
    };
    egui::Grid::new("fc-page-analysis").num_columns(2).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
        for (label, value) in [
            ("Readability", readability),
            ("Words", word_label(report.words)),
            ("Sentences", count_label(report.sentences)),
            ("Paragraphs", count_label(report.paragraphs)),
            ("Characters", count_label(report.characters)),
            ("Words per sentence", number_label(f64::from(report.average_sentence_words), 1)),
            ("Reading time", format!("{} min", report.reading_minutes)),
        ] {
            ui.label(RichText::new(label).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
            ui.label(RichText::new(value).font(theme::regular(theme::UI_SM)).color(theme::text_primary()));
            ui.end_row();
        }
    });
    ui.add_space(12.0);
    if report.warnings.is_empty() {
        hint(ui, "No sentence is hard to read.");
        return;
    }
    ui.label(RichText::new(tr("Hard to read")).font(theme::semibold(theme::UI_SM)).color(theme::text_primary()));
    let mut jump = None;
    for warning in &report.warnings {
        let level = match warning.level {
            WarningLevel::Hard => "Long",
            WarningLevel::VeryHard => "Very long",
        };
        let text = format!("{level} ({} words): {}", warning.words, warning.quote);
        let text = RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_primary());
        let label = egui::Label::new(text).wrap().sense(egui::Sense::click());
        if ui.add(label).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            jump = Some(warning.start_byte);
        }
    }
    if jump.is_some() {
        state.jump_to = jump;
    }
}

fn hint(ui: &mut egui::Ui, text: &str) {
    let text = RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
    ui.add(egui::Label::new(text).wrap());
}

fn hash_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Pos2, Rect};
    use fc_core::command::{self, ItemCreate, ProjectCreate};

    fn app(name: &str) -> FrankApp {
        let dir = std::env::temp_dir().join(format!("fc-page-editor-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let outcome = app.dispatch(Command::ProjectCreate(ProjectCreate { name: "Pages".into() })).unwrap();
        app.open_board(outcome.boards[0]);
        app
    }

    fn create(app: &mut FrankApp, kind: ItemKind) -> Id {
        let create = ItemCreate {
            board: app.current,
            kind,
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
    }

    fn content_of(app: &FrankApp, item: Id) -> String {
        match &app.doc.item(item).unwrap().kind {
            ItemKind::Page(page) => page.content.clone(),
            other => panic!("not a page: {}", other.label()),
        }
    }

    fn frame(ctx: &egui::Context, app: &mut FrankApp, time_secs: f64, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            time: Some(time_secs),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| show(app, ui.ctx()));
        output.textures_delta.clear(); // no renderer in tests
    }

    #[test]
    fn page_open_opens_a_page_and_without_an_item_closes_the_editor() {
        let mut app = app("open-close");
        let page = create(&mut app, ItemKind::Page(Page::default()));
        let board = app.current;
        let open = PageOpen { board, item: Some(page), layout: Some(PageEditorLayout::FullScreen) };
        apply_view(&mut app, open).unwrap();
        assert_eq!(app.page_editor_ui.open, Some(OpenPage { board, item: page }));
        assert_eq!(app.page_editor_ui.layout, PageEditorLayout::FullScreen);
        apply_view(&mut app, PageOpen { board, item: None, layout: None }).unwrap();
        assert_eq!(app.page_editor_ui.open, None);
        assert_eq!(app.page_editor_ui.layout, PageEditorLayout::FullScreen, "the layout is kept for the next page");
    }

    #[test]
    fn page_open_refuses_an_item_that_is_not_a_page_and_opens_nothing() {
        let mut app = app("not-a-page");
        let note = create(&mut app, ItemKind::Note { text: "hi".into() });
        let board = app.current;
        let error = apply_view(&mut app, PageOpen { board, item: Some(note), layout: None }).unwrap_err();
        assert!(error.contains("not a page"), "{error}");
        assert_eq!(app.page_editor_ui.open, None);
        open(&mut app, board, note);
        assert_eq!(app.page_editor_ui.open, None, "open ignores items that aren't pages");
    }

    #[test]
    fn typing_in_the_editor_stores_the_text_with_a_page_update() {
        let mut app = app("typing");
        let page = create(&mut app, ItemKind::Page(Page::default()));
        let board = app.current;
        apply_view(&mut app, PageOpen { board, item: Some(page), layout: Some(PageEditorLayout::FullScreen) }).unwrap();
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        frame(&ctx, &mut app, 0.0, vec![]);
        let content = EditorIds::new(OpenPage { board, item: page }).content;
        ctx.memory_mut(|memory| memory.request_focus(content));
        frame(&ctx, &mut app, 0.1, vec![]);
        frame(&ctx, &mut app, 0.2, vec![egui::Event::Text("Dark hall".into())]);
        assert_eq!(content_of(&app, page), "Dark hall");
    }

    #[test]
    fn the_docked_editor_stays_inside_its_box_on_the_right_of_the_canvas() {
        let mut app = app("docked");
        let content = "# Act I\nThe hall was dark and nobody came for the lantern, and the stairs creaked.".repeat(20);
        let page = create(&mut app, ItemKind::Page(Page { title: "Short".into(), content, ..Page::default() }));
        let board = app.current;
        open(&mut app, board, page);
        app.canvas.rect = Rect::from_min_max(egui::pos2(240.0, 0.0), egui::pos2(1200.0, 800.0));
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        for step in 0..4 {
            frame(&ctx, &mut app, f64::from(step) * 0.1, vec![]);
        }
        let expected = editor_rect(&ctx, app.canvas.rect, PageEditorLayout::Docked);
        let drawn = ctx.memory(|memory| memory.area_rect(area_id())).unwrap();
        assert!(expected.expand(0.5).contains_rect(drawn), "drawn {drawn:?}, expected inside {expected:?}");
    }

    #[test]
    fn a_media_block_shows_the_file_of_its_card_with_its_kind_and_nothing_for_a_card_that_is_gone_or_not_media() {
        let mut app = app("video-assets");
        let video = create(&mut app, ItemKind::Media { asset: "ab12cd.mp4".into(), media: MediaKind::Video });
        let picture = create(&mut app, ItemKind::Media { asset: "ef56.png".into(), media: MediaKind::Image });
        let board = app.current;
        let page_id = create(&mut app, ItemKind::Page(Page::default()));
        let page = page_in(&app.doc, page_id).unwrap().clone();
        let shown = Shown { page: &page, doc: &app.doc, ws: &app.ws, open: OpenPage { board, item: page_id } };
        let card = |item| fc_core::richtext::VideoSource::Item { board, item };
        assert_eq!(video::media_of(&shown, &card(video)), Some(("ab12cd.mp4", MediaKind::Video)));
        assert_eq!(video::media_of(&shown, &card(picture)), Some(("ef56.png", MediaKind::Image)));
        assert_eq!(video::media_of(&shown, &card(page_id)), None, "a page is not media");
        assert_eq!(video::media_of(&shown, &card(9_999)), None, "a deleted card");
        let file = |name: &str| fc_core::richtext::VideoSource::Asset { asset: name.into() };
        assert_eq!(video::media_of(&shown, &file("cd34.webm")), Some(("cd34.webm", MediaKind::Video)));
        assert_eq!(video::media_of(&shown, &file("cd34.png")), Some(("cd34.png", MediaKind::Image)), "by extension");
        assert_eq!(video::media_of(&shown, &file("cd34.gif")), Some(("cd34.gif", MediaKind::Gif)));
    }

    #[test]
    fn a_page_with_videos_and_broken_links_draws_in_the_editor() {
        let mut app = app("video-page");
        let video = create(&mut app, ItemKind::Media { asset: "ab12cd.mp4".into(), media: MediaKind::Video });
        let board = app.current;
        let content = format!(
            "# Act I\n![Walk](fc://item/{board}/{video})\n![](fc://item/{board}/9999)\n\
             See [the gate](fc://item/{board}/9999) and [site](https://example.com)\n![](asset:cd34.webm)\nEnd"
        );
        let page = create(&mut app, ItemKind::Page(Page { content: content.clone(), ..Page::default() }));
        open(&mut app, board, page);
        app.page_editor_ui.layout = PageEditorLayout::FullScreen;
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        for step in 0..6 {
            frame(&ctx, &mut app, f64::from(step) * 0.1, vec![]);
        }
        assert_eq!(app.page_editor_ui.open, Some(OpenPage { board, item: page }), "the editor stays open");
        assert_eq!(content_of(&app, page), content, "drawing changes nothing in the page");
    }

    /// A left click at `pos`, over four frames from `time` on (it advances `time`).
    fn click_at(ctx: &egui::Context, app: &mut FrankApp, time: &mut f64, pos: Pos2) {
        let press = |is_pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: is_pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for events in [vec![egui::Event::PointerMoved(pos)], vec![press(true)], vec![press(false)], vec![]] {
            *time += 0.05;
            frame(ctx, app, *time, events);
        }
    }

    /// Every shape of a frame, flattened.
    fn flat_shapes(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::Shape> {
        fn push(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
            match shape {
                egui::Shape::Vec(inner) => inner.iter().for_each(|shape| push(shape, out)),
                other => out.push(other.clone()),
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|clipped| push(&clipped.shape, &mut out));
        out
    }

    #[test]
    fn a_link_to_a_deleted_item_is_struck_through_in_the_editor_and_a_live_one_is_not() {
        let danger_lines = |content: String| {
            let mut app = app("strike");
            let board = app.current;
            let page = create(&mut app, ItemKind::Page(Page { content, ..Page::default() }));
            open(&mut app, board, page);
            app.page_editor_ui.layout = PageEditorLayout::FullScreen;
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx);
            let mut count = 0;
            for step in 0..5 {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
                    time: Some(f64::from(step) * 0.1),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| show(&mut app, ui.ctx()));
                output.textures_delta.clear(); // no renderer in tests
                let lines = flat_shapes(&output.shapes).into_iter();
                count = lines
                    .filter(|shape| matches!(shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == theme::danger()))
                    .count();
            }
            count
        };
        assert_eq!(danger_lines("See [the gate](fc://item/1/9999) now".to_owned()), 1);
        assert_eq!(danger_lines("See [the site](https://example.com) now".to_owned()), 0);
    }

    #[test]
    fn clicking_a_poster_plays_that_video_and_clicking_again_stops_it() {
        let mut app = app("poster-click");
        let video = create(&mut app, ItemKind::Media { asset: "ab12cd.mp4".into(), media: MediaKind::Video });
        let board = app.current;
        let content = format!("Intro\n![Walk](fc://item/{board}/{video})\nEnd");
        let page = create(&mut app, ItemKind::Page(Page { content, ..Page::default() }));
        open(&mut app, board, page);
        app.page_editor_ui.layout = PageEditorLayout::FullScreen;
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        for step in 0..5 {
            frame(&ctx, &mut app, f64::from(step) * 0.1, vec![]);
        }
        let poster = EditorIds::new(OpenPage { board, item: page }).content.with(("video", 1usize));
        let center = ctx.read_response(poster).expect("the poster was laid out").rect.center();
        let mut time = 1.0;
        click_at(&ctx, &mut app, &mut time, center);
        let source = fc_core::richtext::VideoSource::Item { board, item: video };
        assert_eq!(app.page_editor_ui.video.playing(), Some(&source));
        time += 1.0;
        click_at(&ctx, &mut app, &mut time, center);
        assert_eq!(app.page_editor_ui.video.playing(), None);
    }

    #[test]
    fn a_picture_block_has_a_box_but_nothing_to_play_so_a_click_on_it_plays_nothing() {
        let mut app = app("picture-block");
        let board = app.current;
        let content = "Intro\n![Sunset](asset:ab12cd.png)\nEnd".to_owned();
        let page = create(&mut app, ItemKind::Page(Page { content, ..Page::default() }));
        open(&mut app, board, page);
        app.page_editor_ui.layout = PageEditorLayout::FullScreen;
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        for step in 0..5 {
            frame(&ctx, &mut app, f64::from(step) * 0.1, vec![]);
        }
        let poster = EditorIds::new(OpenPage { board, item: page }).content.with(("video", 1usize));
        let center = ctx.read_response(poster).expect("the picture's box was laid out").rect.center();
        let mut time = 1.0;
        click_at(&ctx, &mut app, &mut time, center);
        assert_eq!(app.page_editor_ui.video.playing(), None, "a picture has nothing to play");
    }

    #[test]
    fn a_page_deleted_while_open_closes_the_editor() {
        let mut app = app("deleted");
        let page = create(&mut app, ItemKind::Page(Page::default()));
        let board = app.current;
        open(&mut app, board, page);
        let delete = command::ItemsDelete { board, items: vec![page] };
        app.dispatch(Command::ItemsDelete(delete)).unwrap();
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, 0.0, vec![]);
        assert_eq!(app.page_editor_ui.open, None);
    }
}
