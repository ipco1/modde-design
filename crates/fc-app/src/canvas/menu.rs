//! The canvas context menu (right-click). With a selection, it starts with the selection's entries; then the
//! entries that add something at the clicked point.
//!
//! To add entries for the selection: write a [`SelectionSection`] and list it in [`SELECTION_SECTIONS`].
//! To add something the menu creates: add an [`AddEntry`] to a section of [`ADD_SECTIONS`], or a new section
//! (sections are separated by a line). An item kind lists its entries in its own card file (`cards/<kind>.rs`,
//! `ADD`); they show together in a last section.

use super::cards;
use super::create::{TextItem, add_board, add_wall, create_text_item};
use super::emit;
use crate::app::FrankApp;
use crate::icons::Icon;
use eframe::egui;
use fc_core::{BoardKind, Command, ItemKind, V2, command};
use std::ops::ControlFlow;

/// One block of entries for the selection. Returns `Break` when an entry left the board, so the rest of the menu
/// must not show this frame.
pub type SelectionSection = fn(&mut FrankApp, &mut egui::Ui) -> ControlFlow<()>;

/// Shown when something is selected, in this order, with no line between them.
// One section per line, so features built in parallel add lines without touching each other's.
const SELECTION_SECTIONS: &[SelectionSection] = &[
    open_board,
    crate::page_editor::selection_section,
    cards::comment_selection_section,
    duplicate,
    reorder,
    delete,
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
        }
        let mut kind_entries = cards::ADD_ENTRIES.iter().flat_map(|entries| entries.iter()).peekable();
        if kind_entries.peek().is_some() {
            ui.separator();
            add_buttons(app, ui, kind_entries, point);
        }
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

fn duplicate(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    if ui.button("Duplicate").clicked() {
        app.duplicate_selection();
        ui.close();
    }
    ControlFlow::Continue(())
}

/// "Bring forward" and "Send backward", for a single selected item.
fn reorder(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let Some(id) = app.sel.single() else { return ControlFlow::Continue(()) };
    let board = app.current;
    for (label, to) in [("Bring forward", command::Order::Forward), ("Send backward", command::Order::Backward)] {
        if ui.button(label).clicked() {
            emit(app, Command::ItemsReorder(command::ItemsReorder { board, items: vec![id], to }));
            ui.close();
        }
    }
    ControlFlow::Continue(())
}

fn delete(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    if ui.button("Delete").clicked() {
        app.delete_selection();
        ui.close();
    }
    ControlFlow::Continue(())
}
