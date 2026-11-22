//! The canvas context menu (right-click). With a selection, it starts with the selection's entries (DR4.16: open,
//! cut, copy, paste style, duplicate, synced copy, move to board, lock, order, delete, and who made the item);
//! then the paste entries and the entries that add something at the clicked point.
//!
//! To add entries for the selection: write a [`SelectionSection`] and list it in [`SELECTION_SECTIONS`].
//! To add something the menu creates: add an [`AddEntry`] to a section of [`ADD_SECTIONS`], or a new section
//! (sections are separated by a line). An item kind lists its entries in its own card file (`cards/<kind>.rs`,
//! `ADD`); they show together in a last section.

use super::cards;
use super::create::{TextItem, add_board, add_wall, create_text_item};
use crate::app::FrankApp;
use crate::clipboard;
use crate::icons::Icon;
use eframe::egui::{self, RichText};
use fc_core::board::{BoardCommand, BoardMoveItems};
use fc_core::command::Order;
use fc_core::{BoardId, BoardKind, Command, Id, ItemKind, V2};
use std::ops::ControlFlow;

/// Height of the "Move to board" list before it scrolls (points).
const BOARD_LIST_MAX_HEIGHT: f32 = 320.0;
/// Indent per level in the "Move to board" list (points, on the 4 px grid).
const BOARD_LIST_INDENT: f32 = 12.0;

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
    super::selection_menu::create_next,
    move_to_board,
    lock,
    order,
    crate::web::menu_section,
    super::draw_mode::stick_section,
    super::image_menu::section,
    crate::swatch_font::palette::menu_section,
    super::selection_menu::select,
    super::selection_menu::same_size,
    super::media_controls::menu_section,
    super::arrange_menu::section,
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
        AddEntry {
            label: "Upload media…",
            icon: Icon::UploadSimple,
            add: |app, _| crate::import::open_file_dialog(app),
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
    response.context_menu(|ui| {
        if !app.sel.items.is_empty() {
            for section in SELECTION_SECTIONS {
                if section(app, ui).is_break() {
                    return;
                }
            }
            ui.separator();
        }
        let point = app.canvas.menu_world;
        for (index, section) in ADD_SECTIONS.iter().enumerate() {
            if index > 0 {
                ui.separator();
            }
            add_buttons(app, ui, section.iter(), point);
            if index == 0 && clipboard::has_copy(app) && ui.button("Paste synced copy").clicked() {
                ui.close();
                clipboard::paste_synced_copy(app, point);
            }
        }
        let mut kind_entries = cards::ADD_ENTRIES.iter().flat_map(|entries| entries.iter()).peekable();
        if kind_entries.peek().is_some() {
            ui.separator();
            add_buttons(app, ui, kind_entries, point);
        }
        super::view_menu::show(app, ui);
    });
}

/// One button per entry; a click closes the menu and adds at `point` (world units).
fn add_buttons<'a>(app: &mut FrankApp, ui: &mut egui::Ui, entries: impl Iterator<Item = &'a AddEntry>, point: V2) {
    for entry in entries {
        if ui.button(entry.label).clicked() {
            ui.close();
            (entry.add)(app, point);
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
    if !ui.button("Open").clicked() {
        return ControlFlow::Continue(());
    }
    app.open_board(board);
    ui.close();
    ControlFlow::Break(())
}

/// Cut, Copy, Paste style, Duplicate, Synced copy and Break sync.
fn clipboard_entries(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let ctx = ui.ctx().clone();
    if ui.button("Cut").clicked() {
        ui.close();
        clipboard::cut_selection(app, &ctx);
    }
    if ui.button("Copy").clicked() {
        ui.close();
        clipboard::copy_selection(app, &ctx);
    }
    if clipboard::has_copy(app) && ui.button("Paste style").clicked() {
        ui.close();
        clipboard::paste_style(app);
    }
    if ui.button("Duplicate").clicked() {
        ui.close();
        clipboard::duplicate_selection(app);
    }
    if ui.button("Synced copy").clicked() {
        ui.close();
        clipboard::synced_copy_selection(app);
    }
    let has_synced = app.sel.items.iter().any(|id| clipboard::is_synced(app, *id));
    if has_synced && ui.button("Break sync").clicked() {
        ui.close();
        clipboard::unsync_selection(app);
    }
    ControlFlow::Continue(())
}

/// "Move to board ▸" with the boards of this project (DR4.3.5). Locked items stay.
// ponytail: a submenu of the project's boards; a searchable picker across projects can replace it.
fn move_to_board(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let movable: Vec<Id> = app.sel.items.iter().copied().filter(|id| !clipboard::is_locked(app, *id)).collect();
    let mut target = None;
    ui.add_enabled_ui(!movable.is_empty(), |ui| {
        ui.menu_button("Move to board", |ui| {
            egui::ScrollArea::vertical().max_height(BOARD_LIST_MAX_HEIGHT).show(ui, |ui| {
                let project = app.ws.project_of(app.current);
                board_list(app, ui, project, 0, &mut target);
            });
        });
    });
    let Some(to) = target else { return ControlFlow::Continue(()) };
    ui.close();
    let from = app.current;
    let name = app.ws.board(to).map(|board| board.name.clone()).unwrap_or_default();
    let move_items = BoardMoveItems { from, items: movable, to, at: None };
    if app.dispatch(Command::Board(BoardCommand::MoveItems(move_items))).is_ok() {
        app.sel.clear();
        app.status = format!("Moved to {name}");
    }
    ControlFlow::Continue(())
}

/// One button per board under `board` (itself included), indented by depth. The board on screen can't be picked.
fn board_list(app: &FrankApp, ui: &mut egui::Ui, board: BoardId, depth: usize, target: &mut Option<BoardId>) {
    let Some(found) = app.ws.board(board) else { return };
    ui.horizontal(|ui| {
        ui.add_space(BOARD_LIST_INDENT * depth as f32);
        let is_current = board == app.current;
        if ui.add_enabled(!is_current, egui::Button::new(&found.name)).clicked() {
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

/// "Lock" or "Unlock" (Ctrl+Shift+L).
fn lock(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let is_all_locked = app.sel.items.iter().all(|id| clipboard::is_locked(app, *id));
    let label = if is_all_locked { "Unlock" } else { "Lock" };
    if ui.button(label).clicked() {
        ui.close();
        clipboard::toggle_lock(app);
    }
    ControlFlow::Continue(())
}

/// "Order ▸": bring to front, forward, backward, send to back (DR4.9).
fn order(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let entries = [
        ("Bring to front", Order::Front),
        ("Bring forward", Order::Forward),
        ("Send backward", Order::Backward),
        ("Send to back", Order::Back),
    ];
    let mut picked = None;
    ui.menu_button("Order", |ui| {
        for (label, to) in entries {
            if ui.button(label).clicked() {
                picked = Some(to);
            }
        }
    });
    if let Some(to) = picked {
        ui.close();
        clipboard::reorder(app, to);
    }
    ControlFlow::Continue(())
}

fn delete(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    ui.separator();
    if ui.button("Delete").clicked() {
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
    ui.separator();
    for line in lines {
        ui.label(RichText::new(line).small().color(crate::theme::TEXT_2));
    }
    ControlFlow::Continue(())
}
