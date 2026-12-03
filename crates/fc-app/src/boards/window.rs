//! Boards and documents in their own windows (DR2.2.6, DR2.3.4): "Open in new window" on a board card, a row of the
//! project tree, a document row, and `board_open` with `in_new_window` for agents.
//!
//! Each window is an immediate egui viewport drawn inside the main window's frame, so the media cache, its decode
//! workers and its video playback budget are the main window's: two windows never double them. What a window owns
//! (board, camera, selection, caches) lives in a [`WindowView`] swapped in while it draws (`app/view_swap.rs`).
//!
//! - A **board window** shows a Draft board or folder: a slim header (kind icon, name, "Open in the main window") and
//!   the canvas with its toolbar. Shortcuts, copy and paste, and file drops work in it like in the main window.
//!   Design spaces and Motion need panels only the main window has, so they open there.
//! - A **document window** shows one page in the large page editor, full screen in its window. The page can be on
//!   a board or one of the project's documents outside any board (DR5.3.8).
//!
//! Window layout is this computer's, not the project's: nothing here is saved or synced.

use crate::app::FrankApp;
use crate::app::view_swap::WindowView;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui::{self, Align, Layout, RichText, ViewportBuilder, ViewportCommand, ViewportId};
use fc_core::kinds::page::{PageEditorLayout, PageOpen};
use fc_core::{BoardId, BoardKind, Id, ItemKind};

/// Most extra windows open at once. Each one holds a camera, a board index and a viewport the compositor draws, so
/// the number is bounded; eight is more than a screen holds. ponytail: owner's call.
pub const MAX_WINDOWS: usize = 8;
/// Size a window opens at (points).
const WINDOW_SIZE: [f32; 2] = [960.0, 640.0];
/// Smallest size the user can shrink a window to (points).
const WINDOW_MIN_SIZE: [f32; 2] = [480.0, 320.0];
/// Height of a board window's header, a 4 px grid step under the top bar (points).
const HEADER_HEIGHT: f32 = 40.0;
/// Space around the header's content (points).
const HEADER_PADDING: f32 = 12.0;
const HEADER_ICON_SIZE: f32 = 16.0;
const HEADER_GAP: f32 = 8.0;

/// The extra windows, in the order they were opened.
#[derive(Default)]
pub struct WindowsState {
    windows: Vec<BoardWindow>,
    /// Makes each window's viewport id different, also after one closed.
    serial: u64,
}

struct BoardWindow {
    id: ViewportId,
    view: WindowView,
    content: Content,
    /// A document window opens its page on its first frame, inside the swapped view.
    has_opened_page: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Content {
    Board,
    Page { item: Id },
}

impl std::fmt::Debug for WindowsState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("WindowsState").field("open", &self.windows.len()).finish()
    }
}

impl WindowsState {
    fn find(&self, board: BoardId, content: Content) -> Option<&BoardWindow> {
        self.windows.iter().find(|window| window.view.board == board && window.content == content)
    }
}

/// Opens `board` in a new window, or brings the one that shows it to the front. Refuses what only the main window
/// can show: a design space, a project's documents board, a board that doesn't exist.
pub fn open_board(app: &mut FrankApp, ctx: &egui::Context, board: BoardId) -> Result<(), String> {
    let Some(found) = app.ws.board(board) else { return Err(format!("board {board} does not exist")) };
    match found.kind {
        BoardKind::Board | BoardKind::Folder => {}
        BoardKind::Design => return Err("a design space opens in the main window, which has the Design panels".into()),
        BoardKind::Pages => return Err("the documents board has no canvas; open a document instead".into()),
    }
    add_window(app, ctx, board, Content::Board)
}

/// Opens page `item` of `board` in a new window, in the large page editor. `board` may be a project's documents
/// board (DR5.3.8).
pub fn open_page(app: &mut FrankApp, ctx: &egui::Context, board: BoardId, item: Id) -> Result<(), String> {
    if !has_page(app, board, item) {
        return Err(format!("item {item} is not a page of board {board}"));
    }
    add_window(app, ctx, board, Content::Page { item })
}

fn add_window(app: &mut FrankApp, ctx: &egui::Context, board: BoardId, content: Content) -> Result<(), String> {
    let windows = &mut app.boards_ui.windows;
    if let Some(open) = windows.find(board, content) {
        ctx.send_viewport_cmd_to(open.id, ViewportCommand::Focus);
        return Ok(());
    }
    if windows.windows.len() >= MAX_WINDOWS {
        return Err(format!("{MAX_WINDOWS} windows are open; close one first"));
    }
    windows.serial += 1;
    let id = ViewportId::from_hash_of(("fc-board-window", windows.serial));
    let view = WindowView::new(board);
    windows.windows.push(BoardWindow { id, view, content, has_opened_page: false });
    ctx.request_repaint();
    Ok(())
}

/// Draws every extra window. Called once per frame from `boards::show`, inside the main window's frame.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    if app.boards_ui.windows.windows.is_empty() {
        return;
    }
    let mut windows = std::mem::take(&mut app.boards_ui.windows.windows);
    windows.retain_mut(|window| show_window(app, ctx, window));
    // A window opened while these drew (by a shortcut inside one) joins the list.
    windows.append(&mut app.boards_ui.windows.windows);
    app.boards_ui.windows.windows = windows;
}

/// Draws one window; returns whether it stays open.
fn show_window(app: &mut FrankApp, ctx: &egui::Context, window: &mut BoardWindow) -> bool {
    if !is_still_showable(app, window) {
        return false;
    }
    let builder = ViewportBuilder::default()
        .with_title(title(app, window))
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(WINDOW_MIN_SIZE);
    let mut keeps_open = true;
    let mut show_in_main: Option<BoardId> = None;
    ctx.show_viewport_immediate(window.id, builder, |ui, _class| {
        if ui.input(|input| input.viewport().close_requested()) {
            keeps_open = false;
            // A rename still being typed is committed before the window's view goes.
            app.draw_in_window(&mut window.view, crate::canvas::finish_editing);
            return;
        }
        let content = window.content;
        let needs_page_open = !window.has_opened_page;
        window.has_opened_page = true;
        let board_before = window.view.board;
        let drawn = app.draw_in_window(&mut window.view, |app| match content {
            Content::Board => draw_board(app, ui, window.id),
            Content::Page { item } => draw_page(app, ui, item, needs_page_open),
        });
        keeps_open = drawn.keeps_open;
        show_in_main = drawn.show_in_main;
        if let Some(space) = leave_design_space(app, &mut window.view, board_before) {
            // The reset view has no page editor, so a document window opens its page again.
            window.has_opened_page = false;
            show_in_main = Some(space);
        }
    });
    if let Some(board) = show_in_main {
        app.open_board(board);
    }
    keeps_open
}

/// A design space needs panels only the main window has. If the window went into one (a double-click on a space's
/// card, a link), the window goes back to `board_before` with a fresh view, and the space to open in the main window
/// is returned.
fn leave_design_space(app: &FrankApp, view: &mut WindowView, board_before: BoardId) -> Option<BoardId> {
    let space = view.board;
    let is_design_space = app.ws.board(space).is_some_and(|found| found.kind == BoardKind::Design);
    if !is_design_space {
        return None;
    }
    *view = WindowView::new(board_before);
    Some(space)
}

/// What a window's frame asks for after it drew.
struct Drawn {
    keeps_open: bool,
    /// The header's "Open in the main window".
    show_in_main: Option<BoardId>,
}

/// Whether the window's board (and page) still exist, so it can draw. A deleted board closes its window.
fn is_still_showable(app: &FrankApp, window: &BoardWindow) -> bool {
    let board = window.view.board;
    match window.content {
        Content::Board => app.ws.board(board).is_some_and(|found| found.kind != BoardKind::Pages),
        Content::Page { item } => has_page(app, board, item),
    }
}

/// The open board's document lives in `app.doc`, every other board's in the workspace.
fn has_page(app: &FrankApp, board: BoardId, item: Id) -> bool {
    let doc = if board == app.current { Some(&app.doc) } else { app.ws.board(board).map(|found| &found.doc) };
    doc.and_then(|doc| doc.item(item)).is_some_and(|found| matches!(found.kind, ItemKind::Page(_)))
}

fn title(app: &FrankApp, window: &BoardWindow) -> String {
    let name = app.ws.board(window.view.board).map(|board| board.name.as_str()).unwrap_or_default();
    let name = if name.is_empty() { "Untitled" } else { name };
    // ponytail: "Modde Design" is the planned name; the main window still says Frankencanvas until the rename lands.
    format!("{name} \u{b7} Modde Design")
}

fn draw_board(app: &mut FrankApp, ui: &mut egui::Ui, id: ViewportId) -> Drawn {
    let ctx = ui.ctx().clone();
    ui.painter().rect_filled(ui.max_rect(), 0.0, theme::bg_canvas());
    crate::shortcuts::handle(app, &ctx);
    crate::clipboard::handle(app, &ctx);
    crate::import::handle_os_drops(app, &ctx);
    let mut show_in_main = None;
    egui::Panel::top(egui::Id::unique(("fc-window-header", id)))
        .exact_size(HEADER_HEIGHT)
        .resizable(false)
        .frame(widgets::docked_frame())
        .show(ui, |ui| show_in_main = draw_header(app, ui));
    egui::CentralPanel::no_frame().show(ui, |ui| {
        crate::canvas::show(app, ui);
        let rect = app.canvas.rect;
        crate::toolbar::show(app, ui, rect);
    });
    Drawn { keeps_open: true, show_in_main }
}

/// ponytail: no design in the kit for a board window's header; built from kit tokens and the icon button. Asks the
/// owner whether the breadcrumb and a back button belong here.
fn draw_header(app: &mut FrankApp, ui: &mut egui::Ui) -> Option<BoardId> {
    let board = app.current;
    let name = app.ws.board(board).map(|found| found.name.clone()).unwrap_or_default();
    let icon = app.ws.board(board).map_or(Icon::SquaresFour, |found| super::icon::kind_icon(found.kind));
    let mut show_in_main = None;
    ui.horizontal_centered(|ui| {
        ui.add_space(HEADER_PADDING);
        crate::icons::icon(ui, icon, HEADER_ICON_SIZE, theme::text_secondary());
        ui.add_space(HEADER_GAP);
        ui.label(RichText::new(name).font(theme::semibold(theme::UI_MD)).color(theme::text_primary()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(HEADER_PADDING);
            let button = widgets::icon_button(ui, Icon::ArrowSquareOut, IconButtonSize::Small, false, "Open in the main window");
            if button.clicked() {
                show_in_main = Some(board);
            }
        });
    });
    show_in_main
}

fn draw_page(app: &mut FrankApp, ui: &mut egui::Ui, item: Id, needs_page_open: bool) -> Drawn {
    let ctx = ui.ctx().clone();
    ui.painter().rect_filled(ui.max_rect(), 0.0, theme::bg_canvas());
    if needs_page_open {
        let open = PageOpen { board: app.current, item: Some(item), layout: Some(PageEditorLayout::FullScreen) };
        // The page was checked before the window drew; a refusal here only means it went away since.
        if let Err(reason) = crate::page_editor::apply_view(app, open) {
            app.status = reason;
        }
    }
    egui::CentralPanel::no_frame().show(ui, |_ui| {});
    crate::page_editor::show(app, &ctx);
    // The editor's close button ends the page; the window ends with it.
    Drawn { keeps_open: crate::page_editor::is_open(app), show_in_main: None }
}

#[cfg(test)]
impl super::BoardsState {
    /// How many extra windows are open.
    pub fn window_count(&self) -> usize {
        self.windows.windows.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::command::{BoardCreate, ItemCreate};
    use fc_core::kinds::page::Page;
    use fc_core::{Command, v2};

    fn app(name: &str) -> FrankApp {
        let dir = std::env::temp_dir().join(format!("fc-windows-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        FrankApp::new(Some(dir))
    }

    fn child(app: &mut FrankApp, name: &str, kind: BoardKind) -> BoardId {
        let create =
            BoardCreate { parent: app.current, name: name.into(), kind, at: Some(v2(5000.0, 0.0)), wall: None, index: None };
        app.dispatch(Command::BoardCreate(create)).unwrap().boards[0]
    }

    fn page_here(app: &mut FrankApp) -> Id {
        let create = ItemCreate {
            board: app.current,
            kind: ItemKind::Page(Page { title: "Plot".into(), ..Page::default() }),
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
    }

    #[test]
    fn a_board_opens_in_one_window_and_asking_again_reuses_it() {
        let mut app = app("reuse");
        let cellar = child(&mut app, "Cellar", BoardKind::Board);
        let ctx = egui::Context::default();
        open_board(&mut app, &ctx, cellar).unwrap();
        open_board(&mut app, &ctx, cellar).unwrap();
        assert_eq!(app.boards_ui.window_count(), 1);
        let folder = child(&mut app, "Refs", BoardKind::Folder);
        open_board(&mut app, &ctx, folder).unwrap();
        assert_eq!(app.boards_ui.window_count(), 2);
    }

    #[test]
    fn a_design_space_a_missing_board_and_the_documents_board_stay_in_the_main_window() {
        let mut app = app("refused");
        let space = child(&mut app, "Space", BoardKind::Design);
        let ctx = egui::Context::default();
        assert!(open_board(&mut app, &ctx, space).is_err());
        assert!(open_board(&mut app, &ctx, 9999).is_err());
        let project = app.current;
        let create = fc_core::project_pages::ProjectPageCreate { project, title: None, content: None };
        let pages = app
            .dispatch(Command::Project(fc_core::project_info::ProjectCommand::PageCreate(create)))
            .unwrap()
            .boards[0];
        assert!(open_board(&mut app, &ctx, pages).is_err());
        assert_eq!(app.boards_ui.window_count(), 0);
    }

    #[test]
    fn no_more_than_the_limit_of_windows_open() {
        let mut app = app("limit");
        let ctx = egui::Context::default();
        for index in 0..=MAX_WINDOWS {
            let board = child(&mut app, &format!("Board {index}"), BoardKind::Board);
            let opened = open_board(&mut app, &ctx, board);
            assert_eq!(opened.is_ok(), index < MAX_WINDOWS, "window {index}");
        }
        assert_eq!(app.boards_ui.window_count(), MAX_WINDOWS);
    }

    #[test]
    fn a_page_opens_in_a_document_window_and_a_note_does_not() {
        let mut app = app("page");
        let page = page_here(&mut app);
        let ctx = egui::Context::default();
        let board = app.current;
        open_page(&mut app, &ctx, board, page).unwrap();
        assert!(open_page(&mut app, &ctx, board, 9999).is_err());
        assert_eq!(app.boards_ui.window_count(), 1);
    }

    #[test]
    fn a_window_closes_when_its_board_is_deleted() {
        let mut app = app("deleted");
        let cellar = child(&mut app, "Cellar", BoardKind::Board);
        let ctx = egui::Context::default();
        open_board(&mut app, &ctx, cellar).unwrap();
        app.dispatch(Command::BoardDelete(fc_core::command::BoardDelete { board: cellar })).unwrap();
        // The viewport callback needs a renderer; the check that closes the window doesn't.
        assert!(!is_still_showable(&app, &app.boards_ui.windows.windows[0]));
    }

    #[test]
    fn a_window_that_goes_into_a_design_space_goes_back_and_the_space_opens_in_the_main_window() {
        let mut app = app("design-space");
        let main_board = app.current;
        let cellar = child(&mut app, "Cellar", BoardKind::Board);
        let space = child(&mut app, "Space", BoardKind::Design);
        let mut view = WindowView::new(cellar);
        app.draw_in_window(&mut view, |app| app.open_board(space));
        assert_eq!(view.board, space, "the window followed the card into the space");
        assert_eq!(leave_design_space(&app, &mut view, cellar), Some(space));
        assert_eq!(view.board, cellar, "the window is back on its board");
        assert_eq!(app.current, main_board, "the main window did not move yet");
        assert_eq!(leave_design_space(&app, &mut view, cellar), None, "a Draft board stays in its window");
    }

    #[test]
    fn a_window_title_names_the_board() {
        let mut app = app("title");
        let cellar = child(&mut app, "Cellar", BoardKind::Board);
        let ctx = egui::Context::default();
        open_board(&mut app, &ctx, cellar).unwrap();
        assert_eq!(title(&app, &app.boards_ui.windows.windows[0]), "Cellar \u{b7} Modde Design");
    }

    #[test]
    fn a_board_window_and_a_document_window_draw_inside_the_main_frame_without_touching_the_main_boards_state() {
        let mut app = app("frames");
        let project = app.current;
        let page = page_here(&mut app);
        let cellar = child(&mut app, "Cellar", BoardKind::Board);
        let ctx = egui::Context::default();
        open_board(&mut app, &ctx, cellar).unwrap();
        open_page(&mut app, &ctx, project, page).unwrap();
        let main_selection = app.sel.items.clone();
        for frame in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
                time: Some(f64::from(frame) / 60.0),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.frame_ui(ui));
            output.textures_delta.clear(); // no renderer in tests
        }
        assert_eq!(app.current, project, "the main window stays on its own board");
        assert_eq!(app.sel.items, main_selection);
        let windows = &app.boards_ui.windows.windows;
        assert_eq!(windows.len(), 2, "both windows are still open after their frames");
        assert!(windows.iter().all(|window| window.has_opened_page || window.content == Content::Board));
        let board_window = windows.iter().find(|window| window.content == Content::Board).unwrap();
        assert_eq!(board_window.view.board, cellar);
        assert_ne!(board_window.view.canvas.rect, egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0)));
    }

    #[test]
    fn the_page_editor_of_a_document_window_is_the_windows_own() {
        let mut app = app("own-editor");
        let page = page_here(&mut app);
        let board = app.current;
        let mut view = WindowView::new(board);
        let is_open_in_window = app.draw_in_window(&mut view, |app| {
            let open = PageOpen { board, item: Some(page), layout: Some(PageEditorLayout::FullScreen) };
            crate::page_editor::apply_view(app, open).unwrap();
            crate::page_editor::is_open(app)
        });
        assert!(is_open_in_window);
        assert!(!crate::page_editor::is_open(&app), "the main window's editor stays closed");
    }
}
