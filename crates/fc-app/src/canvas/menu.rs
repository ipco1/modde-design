//! The canvas context menu (right-click). With a selection, it starts with the selection's entries; then the
//! entries that add something at the clicked point.
//!
//! To add entries for the selection: write a [`SelectionSection`] and list it in [`SELECTION_SECTIONS`].
//! To add something the menu creates: add an [`AddEntry`] to a section of [`ADD_SECTIONS`], or a new section
//! (sections are separated by a line).

use super::create::{TextItem, add_board, add_wall, create_text_item};
use super::emit;
use crate::app::FrankApp;
use eframe::egui;
use fc_core::{BoardKind, Command, ItemKind, V2, command};
use std::ops::ControlFlow;

/// One block of entries for the selection. Returns `Break` when an entry left the board, so the rest of the menu
/// must not show this frame.
pub type SelectionSection = fn(&mut FrankApp, &mut egui::Ui) -> ControlFlow<()>;

/// Shown when something is selected, in this order, with no line between them.
const SELECTION_SECTIONS: &[SelectionSection] = &[open_board, duplicate, reorder, delete];

/// An entry that adds something at the clicked point (world units).
pub struct AddEntry {
    pub label: &'static str,
    pub add: fn(&mut FrankApp, V2),
}

/// Always shown, after the selection's entries. A line separates the sections.
const ADD_SECTIONS: &[&[AddEntry]] = &[
    &[
        AddEntry { label: "New note", add: |app, point| create_text_item(app, TextItem::Note, point) },
        AddEntry { label: "New wall", add: add_wall },
        AddEntry { label: "New board", add: |app, point| add_board(app, point, BoardKind::Board) },
        AddEntry { label: "New folder", add: |app, point| add_board(app, point, BoardKind::Folder) },
        AddEntry { label: "Upload media…", add: |app, _| crate::import::open_file_dialog(app) },
    ],
    &[
        AddEntry { label: "Add scene", add: |app, point| create_text_item(app, TextItem::Scene, point) },
        AddEntry { label: "Add text", add: |app, point| create_text_item(app, TextItem::Label, point) },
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
            for entry in *section {
                if ui.button(entry.label).clicked() {
                    ui.close();
                    (entry.add)(app, point);
                }
            }
        }
    });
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
