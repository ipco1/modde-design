//! Boards as a whole (DR2): the board settings window and icon picker, back and forward between boards, board
//! actions from the item menu and the project tree (settings, icon, shortcut, duplicate, copy link), dropping cards
//! on a board card, and deep links that open a board.
//!
//! [`show`] is called once per frame after the canvas and panels, so its windows draw on top. Every change goes
//! through a `Command` (`Command::Board` in `fc_core::board`, `ItemCreate` for shortcuts); navigation goes through
//! `app.open_board`. Code that has no `&mut FrankApp` (the inspector, the project tree) asks with [`request`].

mod history;
pub mod icon;
mod library;
mod picker;
mod settings;
pub mod space_card;
pub mod tabs;

pub use icon::{IconStyle, paint as paint_icon, paint_library};

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::shortcuts::{Binding, Group, Keys, Scope};
use crate::widgets::{self, MenuRowKind, TooltipExt};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, PointerButton};
use fc_core::board::{BoardCommand, BoardDuplicate, BoardMoveItems};
use fc_core::board_info::{LinkOpen, board_link};
use fc_core::command::ItemCreate;
use fc_core::{BoardId, Command, Id, ItemKind, V2, v2};
use history::NavHistory;
use std::collections::HashSet;
use std::ops::ControlFlow;
use std::sync::mpsc::Receiver;

/// Alt+← goes back, Alt+→ goes forward (DR2.3.3), like a browser.
pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "boards.back",
        name: "Back",
        group: Group::Boards,
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::ALT, Key::ArrowLeft)]),
        scope: Scope::Canvas,
        run: go_back,
    },
    Binding {
        id: "boards.forward",
        name: "Forward",
        group: Group::Boards,
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::ALT, Key::ArrowRight)]),
        scope: Scope::Canvas,
        run: go_forward,
    },
];

/// Gap between a board card and a shortcut made from it (world units), on the 4 px grid.
pub(crate) const SHORTCUT_GAP: f32 = 24.0;
const REQUESTS_KEY: &str = "fc-board-requests";

/// What the board screens remember between frames.
#[derive(Debug, Default)]
pub struct BoardsState {
    history: NavHistory,
    document_tabs: Vec<BoardId>,
    /// The board whose settings window is open.
    settings: Option<BoardId>,
    /// The board whose icon picker is open, and what the user typed in its search field.
    picker: Option<picker::PickerState>,
    /// Boards opened at least once this session, so a board's start zoom applies on its first visit only.
    visited: HashSet<BoardId>,
    /// An image being copied into the project for a board's icon or background (one at a time).
    import: Option<PendingImport>,
    /// A design space's last card was deleted: the question whether to trash the space too (DR5.21.9).
    last_card: Option<space_card::LastCardQuestion>,
}

/// Something a part of the UI without `&mut FrankApp` asks the boards area to do this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardRequest {
    OpenSettings(BoardId),
    OpenIconPicker(BoardId),
    Duplicate(BoardId),
    CopyLink(BoardId),
}

/// What a copied image becomes once it is in the project's assets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImageUse {
    Icon,
    Background,
}

#[derive(Debug)]
struct PendingImport {
    board: BoardId,
    image_use: ImageUse,
    done: Receiver<Result<String, String>>,
}

/// Asks [`show`] to run `request` this frame.
pub fn request(ctx: &egui::Context, request: BoardRequest) {
    let key = egui::Id::unique(REQUESTS_KEY);
    ctx.data_mut(|data| data.get_temp_mut_or_default::<Vec<BoardRequest>>(key).push(request));
}

/// Runs this frame's requests, records navigation, applies a first visit's start zoom and draws the open windows.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    for board_request in take_requests(ctx) {
        run_request(app, ctx, board_request);
    }
    // The mouse's back and forward buttons.
    if ctx.input(|i| i.pointer.button_pressed(PointerButton::Extra1)) {
        go_back(app);
    }
    if ctx.input(|i| i.pointer.button_pressed(PointerButton::Extra2)) {
        go_forward(app);
    }
    app.boards_ui.history.observe(app.current);
    apply_start_zoom(app);
    poll_import(app);
    settings::show(app, ctx);
    picker::show(app, ctx);
    space_card::show_last_card_question(app, ctx);
}

fn take_requests(ctx: &egui::Context) -> Vec<BoardRequest> {
    let key = egui::Id::unique(REQUESTS_KEY);
    ctx.data_mut(|data| data.remove_temp::<Vec<BoardRequest>>(key)).unwrap_or_default()
}

fn run_request(app: &mut FrankApp, ctx: &egui::Context, board_request: BoardRequest) {
    match board_request {
        BoardRequest::OpenSettings(board) => app.boards_ui.settings = Some(board),
        BoardRequest::OpenIconPicker(board) => open_icon_picker(app, board),
        BoardRequest::Duplicate(board) => duplicate_board(app, board),
        BoardRequest::CopyLink(board) => copy_link(app, ctx, board),
    }
}

/// Opens the board before the open one in this session's history (Alt+←, the mouse's back button).
pub fn go_back(app: &mut FrankApp) {
    if let Some(board) = app.boards_ui.history.back(&app.ws) {
        app.open_board(board);
    }
}

/// Opens the board left by going back (Alt+→, the mouse's forward button).
pub fn go_forward(app: &mut FrankApp) {
    if let Some(board) = app.boards_ui.history.forward(&app.ws) {
        app.open_board(board);
    }
}

pub fn can_go_back(app: &FrankApp) -> bool {
    app.boards_ui.history.can_go_back(&app.ws)
}

pub fn can_go_forward(app: &FrankApp) -> bool {
    app.boards_ui.history.can_go_forward(&app.ws)
}

/// Opens the settings window of `board` (the canvas background menu does it for the open board).
pub fn open_settings(app: &mut FrankApp, board: BoardId) {
    app.boards_ui.settings = Some(board);
}

pub fn open_icon_picker(app: &mut FrankApp, board: BoardId) {
    app.boards_ui.picker = Some(picker::PickerState::new(board));
}

/// The first time a board opens this session, a start zoom set in its settings (DR2.6.4) replaces the fit.
fn apply_start_zoom(app: &mut FrankApp) {
    if !app.boards_ui.visited.insert(app.current) {
        return;
    }
    if app.canvas.cameras.contains_key(&app.current) {
        return;
    }
    let Some(zoom) = app.ws.board(app.current).and_then(|board| board.settings.start_zoom) else { return };
    let content = app.doc.items.iter().map(|item| item.transform.aabb()).reduce(|a, b| fc_core::Aabb {
        min: a.min.min(b.min),
        max: a.max.max(b.max),
    });
    let center = content.map_or(V2::ZERO, |bounds| (bounds.min + bounds.max) * 0.5);
    app.canvas.fit_requested = false;
    app.canvas.startup_frames = 0;
    app.canvas.cam.zoom = zoom;
    let rect = app.canvas.rect;
    app.canvas.cam.center_on(rect, center);
}

/// "Duplicate" in the project tree and the board card's menu: the copy's card lands next to the original's.
pub fn duplicate_board(app: &mut FrankApp, board: BoardId) {
    let duplicate = BoardDuplicate { board, at: None };
    if let Ok(outcome) = app.dispatch(Command::Board(BoardCommand::Duplicate(duplicate)))
        && let Some(copy) = outcome.boards.first()
    {
        let name = app.ws.board(*copy).map(|copy| copy.name.clone()).unwrap_or_default();
        app.status = format!("Made {name}");
    }
}

/// Puts the board's stable link (`fc://board/<id>/<slug>`) on the clipboard.
pub fn copy_link(app: &mut FrankApp, ctx: &egui::Context, board: BoardId) {
    let Some(found) = app.ws.board(board) else { return };
    let link = board_link(board, &found.name);
    ctx.copy_text(link.clone());
    app.status = format!("Copied {link}");
}

/// Adds a shortcut to `board` next to the card at `card_pos` on the open board, selected, so the user can move it
/// where it should live ("Move to board"). Returns the shortcut's id.
pub fn create_shortcut(app: &mut FrankApp, board: BoardId, at: V2) -> Option<Id> {
    let create = ItemCreate {
        board: app.current,
        kind: ItemKind::BoardShortcut { board },
        pos: Some(at),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    let shortcut = app.dispatch(Command::ItemCreate(create)).ok()?.items.first().copied()?;
    app.sel.set(shortcut);
    Some(shortcut)
}

/// The board card or shortcut at `world` and the board it opens, for dropping cards on it (DR2.2.7). Cards in
/// `dragged` don't count (they are the ones moving), and neither does a shortcut to the open board or a deleted board.
pub fn board_card_at(app: &FrankApp, world: V2, dragged: &[Id]) -> Option<(Id, BoardId)> {
    let is_dragged: HashSet<Id> = dragged.iter().copied().collect();
    // Topmost first: the last item drawn wins.
    for item in app.doc.items.iter().rev() {
        if is_dragged.contains(&item.id) || !item.transform.aabb().contains(world) {
            continue;
        }
        let (ItemKind::BoardRef { board } | ItemKind::BoardShortcut { board }) = item.kind else { continue };
        if board != app.current && app.ws.board(board).is_some() {
            return Some((item.id, board));
        }
    }
    None
}

/// Moves `items` from the open board into `board` (cards dropped on a board card, DR2.2.7). They wait in that
/// board's Unsorted tray (DR7.3); board cards land on its canvas. Locked items stay. Returns whether anything moved.
pub fn drop_on_board(app: &mut FrankApp, items: &[Id], board: BoardId) -> bool {
    let movable: Vec<Id> = items.iter().copied().filter(|id| !crate::clipboard::is_locked(app, *id)).collect();
    if movable.is_empty() {
        return false;
    }
    let move_items = BoardMoveItems { from: app.current, items: movable, to: board, at: None };
    if app.dispatch(Command::Board(BoardCommand::MoveItems(move_items))).is_err() {
        return false;
    }
    app.sel.clear();
    let name = app.ws.board(board).map(|found| found.name.clone()).unwrap_or_default();
    app.status = format!("Moved to {name}'s Unsorted tray");
    true
}

/// The item menu's board entries for one selected board card or shortcut: open (a shortcut), board settings,
/// change icon, create shortcut, duplicate the board, copy its link. A broken shortcut says so.
pub fn menu_section(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let Some(item) = app.sel.single().and_then(|id| app.doc.item(id)) else { return ControlFlow::Continue(()) };
    let (board, is_shortcut) = match item.kind {
        ItemKind::BoardRef { board } => (board, false),
        ItemKind::BoardShortcut { board } => (board, true),
        _ => return ControlFlow::Continue(()),
    };
    let card_pos = item.transform.pos;
    let card_width = item.transform.size.x;
    if app.ws.board(board).is_none() {
        widgets::menu_header(ui, "This shortcut's board was deleted");
        widgets::menu_separator(ui);
        return ControlFlow::Continue(());
    }
    let row = |ui: &mut egui::Ui, icon: Icon, label: &str| {
        widgets::menu_row(ui, MenuRowKind::Default, Some(icon), label, "")
    };
    if is_shortcut && row(ui, Icon::ArrowSquareOut, "Open").clicked() {
        ui.close();
        app.open_board(board);
        return ControlFlow::Break(());
    }
    if row(ui, Icon::GearSix, "Board settings\u{2026}").clicked() {
        ui.close();
        app.boards_ui.settings = Some(board);
    }
    if row(ui, Icon::Smiley, "Change icon\u{2026}").clicked() {
        ui.close();
        open_icon_picker(app, board);
    }
    let is_space = app.ws.board(board).is_some_and(|found| found.kind == fc_core::BoardKind::Design);
    let (shortcut_label, duplicate_label) =
        if is_space {
            ("Another card of this space", "Duplicate space")
        } else {
            ("Create shortcut", "Duplicate board")
        };
    let shortcut = row(ui, Icon::ArrowBendUpRight, shortcut_label);
    if shortcut.tooltip("A card that opens this board; move it anywhere").clicked() {
        ui.close();
        create_shortcut(app, board, card_pos + v2(card_width + SHORTCUT_GAP, 0.0));
    }
    if !is_shortcut && row(ui, Icon::Copy, duplicate_label).clicked() {
        ui.close();
        duplicate_board(app, board);
    }
    if row(ui, Icon::Link, "Copy link").clicked() {
        ui.close();
        let ctx = ui.ctx().clone();
        copy_link(app, &ctx, board);
    }
    widgets::menu_separator(ui);
    ControlFlow::Continue(())
}

/// The project tree's board entries (settings, icon, duplicate, copy link), for the row of `board`.
/// They run through [`request`] because the tree draws without `&mut FrankApp`.
pub fn tree_menu(ui: &mut egui::Ui, board: BoardId, is_project: bool) {
    let entries = [
        (Icon::GearSix, "Board settings\u{2026}", BoardRequest::OpenSettings(board)),
        (Icon::Smiley, "Change icon\u{2026}", BoardRequest::OpenIconPicker(board)),
        (Icon::Link, "Copy link", BoardRequest::CopyLink(board)),
    ];
    for (icon, label, board_request) in entries {
        if widgets::menu_row(ui, MenuRowKind::Default, Some(icon), label, "").clicked() {
            request(ui.ctx(), board_request);
            ui.close();
        }
    }
    // Projects are duplicated with the project commands (DR1.5).
    let duplicate = |ui: &mut egui::Ui| widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Copy), "Duplicate", "");
    if !is_project && duplicate(ui).clicked() {
        request(ui.ctx(), BoardRequest::Duplicate(board));
        ui.close();
    }
}

/// Activates a validated link in this workspace, never by opening a path from the URL.
pub fn open_link(app: &mut FrankApp, link: &LinkOpen) -> Result<(), String> {
    let (board, item) = app.read_workspace(|ws| link.resolve(ws))?;
    app.dashboard_ui.is_open = false;
    app.open_board(board);
    if let Some(item) = item {
        app.sel.set(item);
        // A subsequent startup fit must not undo the requested focus.
        app.canvas.startup_frames = 0;
        app.canvas.view.fit_selection_requested = true;
    }
    Ok(())
}

/// The registered Windows command accepts one URI only; no URI can name a system path.
pub fn startup_link(args: &[String]) -> Result<Option<LinkOpen>, String> {
    let activation = if args.first().is_some_and(|arg| arg == "--activate-link") {
        let [_, uri] = args else { return Err("Expected exactly one Modde link".into()) };
        Some(uri)
    } else {
        let mut links = args.iter().filter(|arg| starts_with_link_scheme(arg));
        let activation = links.next();
        if links.next().is_some() {
            return Err("Expected exactly one Modde link".into());
        }
        activation
    };
    activation.map(|url| {
        let link = LinkOpen { url: url.clone() };
        link.target()?;
        Ok(link)
    }).transpose()
}

/// The board a deep link on the command line opens: `fc://board/<id>/<slug>` or `--board <id>`. The other
/// arguments are left for the caller (the project folder).
pub fn board_from_args(args: &[String]) -> Option<BoardId> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--board" {
            return iter.next().and_then(|id| id.parse().ok());
        }
        if starts_with_link_scheme(arg) {
            let link = LinkOpen { url: arg.clone() };
            return link.target().ok().and_then(|(board, item)| item.is_none().then_some(board));
        }
    }
    None
}

/// The arguments that aren't a deep link (see [`board_from_args`]).
pub fn args_without_link(args: &[String]) -> Vec<String> {
    if args.first().is_some_and(|arg| arg == "--activate-link") {
        return Vec::new();
    }
    let mut kept = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--board" {
            iter.next();
            continue;
        }
        if !starts_with_link_scheme(arg) {
            kept.push(arg.clone());
        }
    }
    kept
}

fn starts_with_link_scheme(arg: &str) -> bool {
    arg.trim_start().get(..3).is_some_and(|prefix| prefix.eq_ignore_ascii_case("fc:"))
}

/// Copies a picked image into the project's assets on a worker thread; [`poll_import`] uses it when it is done.
fn start_import(app: &mut FrankApp, board: BoardId, image_use: ImageUse) {
    if let Some(error) = crate::present::local_edit_refusal(app, Some(board)) {
        app.status = error.to_string();
        return;
    }
    if app.boards_ui.import.is_some() {
        return;
    }
    // ponytail: blocking dialog, like the media picker in import.rs; move all three to rfd's async dialog together.
    let picked = rfd::FileDialog::new()
        .set_title("Choose an image")
        .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif", "PNG", "JPG", "JPEG", "WEBP", "GIF"])
        .pick_file();
    let Some(path) = picked else { return };
    let assets_dir = fc_core::project::assets_dir(&app.root);
    let (sender, done) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new().name("fc-board-image".into()).spawn(move || {
        let imported = fc_core::assets::import_file(&assets_dir, &path).map_err(|e| e.to_string());
        let result = imported.and_then(|asset| match asset.kind {
            fc_core::MediaKind::Video => Err("a video can't be a board icon or background".to_owned()),
            fc_core::MediaKind::Image | fc_core::MediaKind::Gif => Ok(asset.id),
        });
        // The receiver only goes away when the app closes; nothing is left to tell then.
        let _ = sender.send(result);
    });
    match spawned {
        Ok(_) => app.boards_ui.import = Some(PendingImport { board, image_use, done }),
        Err(e) => app.status = format!("Could not copy the image: {e}"),
    }
}

fn poll_import(app: &mut FrankApp) {
    let Some(pending) = &app.boards_ui.import else { return };
    let result = match pending.done.try_recv() {
        Ok(result) => result,
        Err(std::sync::mpsc::TryRecvError::Empty) => return,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("the image copy stopped".to_owned()),
    };
    let (board, image_use) = (pending.board, pending.image_use);
    app.boards_ui.import = None;
    let asset = match result {
        Ok(asset) => asset,
        Err(message) => {
            app.status = message;
            return;
        }
    };
    let mut update = fc_core::board_settings::BoardUpdate { board, ..Default::default() };
    match image_use {
        ImageUse::Icon => update.icon = Some(fc_core::board_settings::CardIcon::Image { asset }),
        ImageUse::Background => update.background = Some(fc_core::board_settings::Background::Image { asset }),
    }
    // A refusal goes to the status line.
    let _ = app.dispatch(Command::Board(BoardCommand::Update(update)));
}

/// Applies one settings change to `board`. A refusal (a value out of range) goes to the status line.
fn update_board(app: &mut FrankApp, update: fc_core::board_settings::BoardUpdate) {
    let _ = app.dispatch(Command::Board(BoardCommand::Update(update)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::BoardKind;

    fn app(name: &str) -> FrankApp {
        let dir = std::env::temp_dir().join(format!("fc-boards-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        FrankApp::new(Some(dir))
    }

    fn child_board(app: &mut FrankApp, name: &str, at: V2) -> BoardId {
        let create = fc_core::command::BoardCreate {
            parent: app.current,
            name: name.into(),
            kind: BoardKind::Board,
            at: Some(at),
            wall: None,
            index: None,
        };
        app.dispatch(Command::BoardCreate(create)).unwrap().boards[0]
    }

    fn note(app: &mut FrankApp, at: V2) -> Id {
        let create = ItemCreate {
            board: app.current,
            kind: ItemKind::Note { text: "boo".into() },
            pos: Some(at),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
    }

    #[test]
    fn a_deep_link_or_board_flag_names_the_board_and_leaves_the_folder() {
        let args: Vec<String> = ["/tmp/fc", "fc://board/12/the-cellar"].map(String::from).to_vec();
        assert_eq!(board_from_args(&args), Some(12));
        assert_eq!(args_without_link(&args), vec!["/tmp/fc".to_owned()]);
        let flag: Vec<String> = ["--board", "7", "/tmp/fc"].map(String::from).to_vec();
        assert_eq!(board_from_args(&flag), Some(7));
        assert_eq!(args_without_link(&flag), vec!["/tmp/fc".to_owned()]);
        assert_eq!(board_from_args(&["/tmp/fc".to_owned()]), None);
    }

    #[test]
    fn invalid_activation_preserves_the_view_and_item_activation_replaces_startup_fit() {
        let mut app = app("activation");
        let board = app.current;
        let item = note(&mut app, v2(5000.0, 600.0));
        app.canvas.startup_frames = 2;
        app.sel.clear();
        let missing = LinkOpen { url: format!("fc://item/{board}/9999") };
        assert!(open_link(&mut app, &missing).is_err());
        assert_eq!(app.current, board);
        assert!(app.sel.items.is_empty());
        assert_eq!(app.canvas.startup_frames, 2);
        assert!(!app.canvas.view.fit_selection_requested);

        let link = LinkOpen { url: format!("fc://item/{board}/{item}") };
        open_link(&mut app, &link).unwrap();
        assert_eq!(app.sel.single(), Some(item));
        assert_eq!(app.canvas.startup_frames, 0);
        assert!(app.canvas.view.fit_selection_requested);
    }

    #[test]
    fn external_activation_accepts_exactly_one_uri_without_a_workspace_argument() {
        let args = ["--activate-link", "fc://item/12/45"].map(String::from);
        assert_eq!(startup_link(&args).unwrap().unwrap().target(), Ok((12, Some(45))));
        assert!(args_without_link(&args).is_empty());
        let injected = ["--activate-link", "fc://item/12/45", r"C:\elsewhere"].map(String::from);
        assert!(startup_link(&injected).is_err());
        let path = ["--activate-link", r"C:\elsewhere"].map(String::from);
        assert!(startup_link(&path).is_err());
    }

    #[test]
    fn dropping_cards_on_a_board_card_moves_them_inside() {
        let mut app = app("drop");
        let cellar = child_board(&mut app, "Cellar", v2(5000.0, 0.0));
        let ghost = note(&mut app, v2(5000.0, 600.0));
        assert_eq!(board_card_at(&app, v2(5000.0, 0.0), &[ghost]).map(|(_, board)| board), Some(cellar));
        assert_eq!(board_card_at(&app, v2(5000.0, 600.0), &[ghost]), None, "the dragged note isn't a target");
        assert!(drop_on_board(&mut app, &[ghost], cellar));
        assert!(app.doc.item(ghost).is_none());
        assert_eq!(app.ws.board(cellar).unwrap().doc.tray.count(), 1, "it waits in the board's tray");
    }

    #[test]
    fn a_shortcut_is_a_drop_target_for_its_board_but_not_for_the_open_one() {
        let mut app = app("shortcut");
        let cellar = child_board(&mut app, "Cellar", v2(5000.0, 0.0));
        let to_cellar = create_shortcut(&mut app, cellar, v2(6000.0, 0.0)).unwrap();
        let here = app.current;
        let to_here = create_shortcut(&mut app, here, v2(7000.0, 0.0)).unwrap();
        assert_eq!(app.sel.single(), Some(to_here), "the new shortcut is selected");
        assert_eq!(board_card_at(&app, v2(6000.0, 0.0), &[]).map(|(_, board)| board), Some(cellar));
        assert_eq!(board_card_at(&app, v2(7000.0, 0.0), &[]), None);
        assert!(matches!(app.doc.item(to_cellar).unwrap().kind, ItemKind::BoardShortcut { board } if board == cellar));
    }

    #[test]
    fn duplicating_from_the_menu_adds_the_copy_next_to_the_original() {
        let mut app = app("duplicate");
        let cellar = child_board(&mut app, "Cellar", v2(5000.0, 0.0));
        let board_cards = |app: &FrankApp| {
            app.doc.items.iter().filter(|item| matches!(item.kind, ItemKind::BoardRef { .. })).count()
        };
        let before = board_cards(&app);
        duplicate_board(&mut app, cellar);
        assert_eq!(board_cards(&app), before + 1);
        assert!(app.status.contains("Cellar copy"));
    }

    #[test]
    fn back_and_forward_reopen_the_boards_seen_this_session() {
        let mut app = app("history");
        let project = app.current;
        let cellar = child_board(&mut app, "Cellar", v2(5000.0, 0.0));
        app.boards_ui.history.observe(app.current);
        app.open_board(cellar);
        app.boards_ui.history.observe(app.current);
        go_back(&mut app);
        assert_eq!(app.current, project);
        app.boards_ui.history.observe(app.current);
        assert!(can_go_forward(&app));
        go_forward(&mut app);
        assert_eq!(app.current, cellar);
    }

    #[test]
    fn the_settings_window_and_icon_picker_draw_for_a_board() {
        let mut app = app("windows");
        let cellar = child_board(&mut app, "Haunted cellar 2", v2(5000.0, 0.0));
        open_settings(&mut app, cellar);
        open_icon_picker(&mut app, cellar);
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| show(&mut app, ui.ctx()));
            output.textures_delta.clear(); // no renderer in tests
        }
        assert_eq!(app.boards_ui.settings, Some(cellar), "both windows stay open until closed");
        assert!(app.boards_ui.picker.is_some());
    }

    #[test]
    fn a_start_zoom_replaces_the_fit_on_the_first_visit() {
        let mut app = app("start-zoom");
        let cellar = child_board(&mut app, "Cellar", v2(5000.0, 0.0));
        let update = fc_core::board_settings::BoardUpdate {
            board: cellar,
            start_zoom: Some(Some(0.5)),
            ..Default::default()
        };
        update_board(&mut app, update);
        app.open_board(cellar);
        apply_start_zoom(&mut app);
        assert_eq!(app.canvas.cam.zoom, 0.5);
        assert!(!app.canvas.fit_requested);
    }
}
