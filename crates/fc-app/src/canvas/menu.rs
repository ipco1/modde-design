//! The canvas context menu (right-click), drawn with the kit's menu rows (`ContextMenu`, `MenuItem`). With a
//! selection, it starts with the selection's entries (DR4.16: open, cut, copy, paste, duplicate, synced copy, order,
//! lock, move to board, ..., delete, and who made the item); then the paste entries and the entries that add
//! something at the clicked point.
//!
//! To add entries for the selection: write a [`SelectionSection`] and list it in [`SELECTION_SECTIONS`].
//! To add something the menu creates: add an [`AddEntry`] to a section of [`ADD_SECTIONS`], or a new section
//! (sections are separated by a line). An item kind lists its entries in its own card file (`cards/<kind>.rs`,
//! `ADD`); they show together in a last section.
//!
//! The row helpers ([`entry`], [`submenu`], [`divider`], ...) are shared by every file that adds a section, so a
//! section looks like the rest of the menu. Every entry emits the same Command as before; nothing here changes the
//! model directly.

use super::cards;
use super::create::{TextItem, add_board, add_wall, create_text_item};
use crate::app::FrankApp;
use crate::clipboard;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, MenuRowKind, TooltipExt};
use eframe::egui::{self, containers::menu::SubMenu};
use fc_core::board::{BoardCommand, BoardMoveItems};
use fc_core::command::Order;
use fc_core::{BoardId, BoardKind, Command, Id, ItemKind, V2};
use std::ops::ControlFlow;
use crate::i18n::trf;

/// Width of the context menu and its submenus (`ContextMenu` in the kit), outer edge to outer edge.
pub const MENU_WIDTH: f32 = 240.0;
/// Inner padding of `widgets::menu_frame`, left plus right.
const MENU_FRAME_PADDING: f32 = 8.0;
/// Inner padding of a dark menu (`widgets::overlay::menu_frame`), left plus right.
const DARK_MENU_FRAME_PADDING: f32 = 16.0;
/// Space above and below a divider line, so groups read apart (4 px grid).
const DIVIDER_MARGIN: f32 = 4.0;
/// Height of the "Move to board" list before it scrolls (points).
const BOARD_LIST_MAX_HEIGHT: f32 = 320.0;
/// Indent per level in the "Move to board" list (points, on the 4 px grid).
const BOARD_LIST_INDENT: f32 = 12.0;
/// Left inset of small text in a menu, so it lines up with the rows' labels.
const NOTE_INSET: f32 = 8.0;

/// One block of entries for the selection. Returns `Break` when an entry left the board, so the rest of the menu
/// must not show this frame.
pub type SelectionSection = fn(&mut FrankApp, &mut egui::Ui) -> ControlFlow<()>;

/// Shown when something is selected, in this order. A section that starts a new group draws its own line.
// One section per line, so features built in parallel add lines without touching each other's.
const SELECTION_SECTIONS: &[SelectionSection] = &[
    open_board,
    crate::boards::menu_section,
    crate::page_editor::selection_section,
    cards::comment_selection_section,
    clipboard_entries,
    order,
    lock_and_move,
    super::selection_menu::create_next,
    crate::web::menu_section,
    super::draw_mode::stick_section,
    super::image_menu::section,
    crate::search::menu_section,
    crate::swatch_font::palette::menu_section,
    super::selection_menu::select,
    super::selection_menu::same_size,
    super::media_controls::menu_section,
    super::arrange_menu::section,
    crate::organise::menu_section,
    crate::design::groups::frame_menu_section,
    crate::design::export::menu_section,
    cards::free_wall_menu_section,
    crate::present::selection_section,
    crate::board_export::selection_section,
    delete,
    authorship,
];

/// An entry that adds something at a point (world units): the clicked point in the context menu, the middle of
/// the view in the toolbar's More menu (kinds' entries only, `cards::ADD_ENTRIES`).
pub struct AddEntry {
    pub label: &'static str,
    /// Shown in the toolbar's More menu. The context menu shows labels only.
    pub icon: Icon,
    pub add: fn(&mut FrankApp, V2),
}

/// Always shown, after the selection's entries. A line separates the sections.
const ADD_SECTIONS: &[&[AddEntry]] = &[
    &[AddEntry { label: "Paste", icon: Icon::Plus, add: clipboard::paste_at }],
    &[
        AddEntry {
            label: "New note",
            icon: Icon::Note,
            add: |app, point| create_text_item(app, TextItem::Note, point),
        },
        AddEntry { label: "New wall", icon: Icon::Columns, add: add_wall },
        AddEntry {
            label: "New board",
            icon: Icon::SquaresFour,
            add: |app, point| add_board(app, point, BoardKind::Board),
        },
        AddEntry {
            label: "New folder",
            icon: Icon::FolderSimple,
            add: |app, point| add_board(app, point, BoardKind::Folder),
        },
    ],
    &[
        AddEntry {
            label: "Add scene",
            icon: Icon::FilmSlate,
            add: |app, point| create_text_item(app, TextItem::Scene, point),
        },
        AddEntry {
            label: "Add text",
            icon: Icon::TextT,
            add: |app, point| create_text_item(app, TextItem::Label, point),
        },
    ],
];

pub fn show(app: &mut FrankApp, response: &egui::Response) {
    let menu = egui::Popup::context_menu(response).frame(widgets::overlay::menu_frame());
    let menu = if !app.canvas.is_press_elsewhere
        && !app.canvas.view.is_space_panning
        && !crate::present::is_locked(app)
        && app.design_ui.vector_edit.is_none()
        && super::pointer::opens_context_menu_on_ctrl_click(app, response)
    {
        menu.open_memory(Some(egui::SetOpenCommand::Bool(true)))
    } else {
        menu
    };
    menu.style(widgets::overlay::menu_style()).width(MENU_WIDTH).show(|ui| {
        setup(ui);
        // A board locked for editing has a menu that changes nothing (DR13.4).
        if crate::present::is_locked(app) {
            crate::present::locked_menu(app, ui);
            return;
        }
        if !app.sel.items.is_empty() {
            for section in SELECTION_SECTIONS {
                if section(app, ui).is_break() {
                    return;
                }
            }
            divider(ui);
        } else if crate::design::is_design_board(app) {
            clipboard::design_menu(app, ui, app.canvas.menu_world);
            divider(ui);
        }
        let point = app.canvas.menu_world;
        add_entries(app, ui, point);
        super::view_menu::show(app, ui);
    });
}

/// Paste, Paste special › and Add › with every entry that creates something at `point` (pen rules: at most ~12
/// top-level rows, the rest in submenus named after what they hold).
fn add_entries(app: &mut FrankApp, ui: &mut egui::Ui, point: V2) {
    let [paste_section, create_sections @ ..] = ADD_SECTIONS else { return };
    let is_design = crate::design::is_design_board(app);
    if !is_design {
        add_buttons(app, ui, paste_section.iter(), point);
    }
    if clipboard::has_copy(app) {
        submenu(ui, "Paste special", true, |ui| {
            if entry(ui, "Paste synced copy", "") {
                ui.close();
                clipboard::paste_synced_copy(app, point);
            }
        });
    }
    divider(ui);
    submenu(ui, "Add", true, |ui| {
        for (index, section) in create_sections.iter().enumerate() {
            if index > 0 {
                divider(ui);
            }
            add_buttons(app, ui, section.iter(), point);
        }
        let mut kind_entries = cards::ADD_ENTRIES.iter().flat_map(|entries| entries.iter()).peekable();
        if kind_entries.peek().is_some() {
            divider(ui);
            add_buttons(app, ui, kind_entries, point);
        }
        divider(ui);
        if entry(ui, "Upload placeholder", "") {
            ui.close();
            super::view_menu::add_upload_placeholder(app, point);
        }
    });
}

// ---------------------------------------------------------------------------------------------------------------
// Row helpers, shared by every context-menu section and by the inspector's "…" menus
// ---------------------------------------------------------------------------------------------------------------

/// Sizes a menu's `Ui` like the kit: rows fill `MENU_WIDTH` and touch each other.
pub fn setup(ui: &mut egui::Ui) {
    let padding = if widgets::overlay::is_dark_menu(ui) { DARK_MENU_FRAME_PADDING } else { MENU_FRAME_PADDING };
    ui.set_width(MENU_WIDTH - padding);
    ui.spacing_mut().item_spacing.y = 0.0;
}

/// A plain entry with an optional shortcut hint on the right. Returns true when it was clicked; the caller runs the
/// action and closes the menu.
pub fn entry(ui: &mut egui::Ui, label: &str, shortcut: &str) -> bool {
    widgets::menu_row(ui, MenuRowKind::Default, None, label, shortcut).clicked()
}

/// An entry that is greyed out unless `is_enabled`. `why_disabled` is its tooltip while greyed out.
pub fn entry_if(ui: &mut egui::Ui, is_enabled: bool, label: &str, shortcut: &str, why_disabled: &str) -> bool {
    ui.add_enabled_ui(is_enabled, |ui| {
        let response = widgets::menu_row(ui, MenuRowKind::Default, None, label, shortcut);
        let response = if why_disabled.is_empty() { response } else { response.tooltip_when_disabled(why_disabled) };
        response.clicked()
    })
    .inner
}

/// What a greyed-out Delete says: every item it would act on is locked.
pub const DELETE_LOCKED_HINT: &str = "Locked items can't be deleted. Unlock them first (Ctrl+Shift+L).";

/// A red entry for destructive actions (Delete). `why_disabled` is its tooltip while greyed out; empty for none.
pub fn danger_entry(ui: &mut egui::Ui, is_enabled: bool, label: &str, shortcut: &str, why_disabled: &str) -> bool {
    ui.add_enabled_ui(is_enabled, |ui| {
        let response = widgets::menu_row(ui, MenuRowKind::Danger, None, label, shortcut);
        let response = if why_disabled.is_empty() { response } else { response.tooltip_when_disabled(why_disabled) };
        response.clicked()
    })
    .inner
}

/// An on/off entry: a check mark in the icon slot while `is_on`. Returns true when clicked.
pub fn toggle_entry(ui: &mut egui::Ui, is_on: bool, label: &str) -> bool {
    let kind = if is_on { MenuRowKind::Checked } else { MenuRowKind::Unchecked };
    widgets::menu_row(ui, kind, None, label, "").clicked()
}

/// A row with a caret that opens `content` as a submenu on hover (or click). Greyed out and closed unless
/// `is_enabled`. Returns what `content` returned while the submenu is open.
pub fn submenu<R>(
    ui: &mut egui::Ui,
    label: &str,
    is_enabled: bool,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let row = ui.add_enabled_ui(is_enabled, |ui| widgets::menu_row(ui, MenuRowKind::Submenu, None, label, "")).inner;
    let shown = SubMenu::new().show(ui, &row, |ui| {
        setup(ui);
        content(ui)
    });
    shown.map(|inner| inner.inner)
}

/// The line between two groups of entries.
pub fn divider(ui: &mut egui::Ui) {
    if widgets::overlay::is_dark_menu(ui) {
        widgets::menu_separator(ui);
        return;
    }
    ui.add_space(DIVIDER_MARGIN);
    widgets::separator(ui);
    ui.add_space(DIVIDER_MARGIN);
}

/// Small secondary text inside a menu (who made an item, a hint).
pub fn note(ui: &mut egui::Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(NOTE_INSET);
        let color = widgets::overlay::secondary_text(ui);
        let text = egui::RichText::new(text).font(theme::regular(theme::UI_XS)).color(color);
        ui.label(text);
    });
}

// ---------------------------------------------------------------------------------------------------------------
// Sections
// ---------------------------------------------------------------------------------------------------------------

/// One row per entry; a click closes the menu and adds at `point` (world units).
fn add_buttons<'a>(app: &mut FrankApp, ui: &mut egui::Ui, entries: impl Iterator<Item = &'a AddEntry>, point: V2) {
    for add_entry in entries {
        if entry(ui, add_entry.label, "") {
            ui.close();
            (add_entry.add)(app, point);
        }
    }
}

/// "Open", for a single selected board card.
fn open_board(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let Some(id) = app.sel.single() else { return ControlFlow::Continue(()) };
    let Some(ItemKind::BoardRef { board }) = app.doc.item(id).map(|item| &item.kind) else {
        return ControlFlow::Continue(());
    };
    let board = *board;
    if !entry(ui, "Open", "") {
        return ControlFlow::Continue(());
    }
    app.open_board(board);
    ui.close();
    ControlFlow::Break(())
}

/// Cut, Copy, Paste, Paste style, Duplicate, Synced copy and Break sync.
fn clipboard_entries(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    if crate::design::is_design_board(app) {
        clipboard::design_menu(app, ui, app.canvas.menu_world);
        sync_clipboard_entries(app, ui);
        return ControlFlow::Continue(());
    }
    let ctx = ui.ctx().clone();
    if entry(ui, "Cut", "Ctrl+X") {
        ui.close();
        clipboard::cut_selection(app, &ctx);
    }
    if entry(ui, "Copy", "Ctrl+C") {
        ui.close();
        clipboard::copy_selection(app, &ctx);
    }
    let has_copy = clipboard::has_copy(app);
    if has_copy && entry(ui, "Paste style", "Ctrl+Alt+V") {
        ui.close();
        clipboard::paste_style(app);
    }
    if entry(ui, "Duplicate", "Ctrl+D") {
        ui.close();
        clipboard::duplicate_selection(app);
    }
    sync_clipboard_entries(app, ui);
    ControlFlow::Continue(())
}

fn sync_clipboard_entries(app: &mut FrankApp, ui: &mut egui::Ui) {
    if entry(ui, "Synced copy", "") {
        ui.close();
        clipboard::synced_copy_selection(app);
    }
    let has_synced = app.sel.items.iter().any(|id| clipboard::is_synced(app, *id));
    if has_synced && entry(ui, "Break sync", "") {
        ui.close();
        clipboard::unsync_selection(app);
    }
}

/// The layer order entries (DR4.9), in their own group.
fn order(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    divider(ui);
    let entries = [
        ("Bring to front", "", Order::Front),
        ("Bring forward", "Ctrl+Shift+↑", Order::Forward),
        ("Send backward", "Ctrl+Shift+↓", Order::Backward),
        ("Send to back", "", Order::Back),
    ];
    for (label, shortcut, to) in entries {
        if entry(ui, label, shortcut) {
            ui.close();
            clipboard::reorder(app, to);
        }
    }
    ControlFlow::Continue(())
}

/// "Lock" or "Unlock" (Ctrl+Shift+L), and "Move to board ▸".
fn lock_and_move(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    divider(ui);
    let is_all_locked = app.sel.items.iter().all(|id| clipboard::is_locked(app, *id));
    let label = if is_all_locked { "Unlock" } else { "Lock" };
    if entry(ui, label, "Ctrl+Shift+L") {
        ui.close();
        clipboard::toggle_lock(app);
    }
    move_to_board(app, ui);
    ControlFlow::Continue(())
}

/// "Move to board ▸" with the boards of this project (DR4.3.5). Locked items stay.
// ponytail: a submenu of the project's boards; a searchable picker across projects can replace it.
fn move_to_board(app: &mut FrankApp, ui: &mut egui::Ui) {
    let has_movable = app.sel.items.iter().any(|id| !clipboard::is_locked(app, *id));
    let target = submenu(ui, "Move to board", has_movable, |ui| board_picker(app, ui)).flatten();
    let Some(to) = target else { return };
    ui.close();
    move_selection_to(app, to);
}

/// The project's boards as a tree of rows, the board on screen greyed out. Returns the board clicked this frame.
/// Shared by the context menu and the inspector's Organise row.
pub fn board_picker(app: &FrankApp, ui: &mut egui::Ui) -> Option<BoardId> {
    let mut target = None;
    egui::ScrollArea::vertical().max_height(BOARD_LIST_MAX_HEIGHT).show(ui, |ui| {
        let project = app.ws.project_of(app.current);
        board_list(app, ui, project, 0, &mut target);
    });
    target
}

/// Moves the unlocked selected items to `to`'s Unsorted tray (MCP `board_move_items`) and says so.
pub fn move_selection_to(app: &mut FrankApp, to: BoardId) {
    let movable: Vec<Id> = app.sel.items.iter().copied().filter(|id| !clipboard::is_locked(app, *id)).collect();
    if movable.is_empty() {
        return;
    }
    let from = app.current;
    let name = app.ws.board(to).map(|board| board.name.clone()).unwrap_or_default();
    let move_items = BoardMoveItems { from, items: movable, to, at: None };
    if app.dispatch(Command::Board(BoardCommand::MoveItems(move_items))).is_ok() {
        app.sel.clear();
        app.status = trf("Moved to {}'s Unsorted tray", &[&name]);
    }
}

/// One row per board under `board` (itself included), indented by depth. The board on screen can't be picked.
fn board_list(app: &FrankApp, ui: &mut egui::Ui, board: BoardId, depth: usize, target: &mut Option<BoardId>) {
    let Some(found) = app.ws.board(board) else { return };
    let icon = match found.kind {
        BoardKind::Board => Icon::SquaresFour,
        BoardKind::Folder => Icon::FolderSimple,
        BoardKind::Design => Icon::PenNib,
        BoardKind::Pages => Icon::FileText,
    };
    let is_current = board == app.current;
    ui.horizontal(|ui| {
        ui.add_space(BOARD_LIST_INDENT * depth as f32);
        let row = ui.add_enabled_ui(!is_current, |ui| {
            widgets::menu_row(ui, MenuRowKind::Default, Some(icon), &found.name, "")
        });
        if row.inner.tooltip_when_disabled("This board is open").clicked() {
            *target = Some(board);
        }
    });
    for child in children(app, board) {
        board_list(app, ui, child, depth + 1, target);
    }
}

/// The boards whose cards are on `board`, in its order. The board on screen reads `app.doc` (its copy in `ws` is
/// stale while it is open).
fn children(app: &FrankApp, board: BoardId) -> Vec<BoardId> {
    if board != app.current {
        return app.ws.children(board);
    }
    let card_board = |item: &fc_core::Item| match item.kind {
        ItemKind::BoardRef { board } if app.ws.board(board).is_some() => Some(board),
        _ => None,
    };
    app.doc.items.iter().filter_map(card_board).collect()
}

fn delete(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    divider(ui);
    let has_unlocked = app.sel.items.iter().any(|id| !clipboard::is_locked(app, *id));
    if danger_entry(ui, has_unlocked, "Delete", "Del", DELETE_LOCKED_HINT) {
        clipboard::delete_selection(app);
        ui.close();
    }
    ControlFlow::Continue(())
}

/// Who created a single selected item and who changed it last, in small text at the bottom (DR4.16).
fn authorship(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let Some(item) = app.sel.single().and_then(|id| app.doc.item(id)) else { return ControlFlow::Continue(()) };
    let lines = crate::inspector::authorship_lines(app, item);
    if lines.is_empty() {
        return ControlFlow::Continue(());
    }
    divider(ui);
    for line in lines {
        note(ui, &line);
    }
    ControlFlow::Continue(())
}
