//! The selection menu's image section (DR5.5, DR5.6): view large, crop, caption, replace, download and copy the
//! path of one image card; open or unstack one image stack; stack several images.

use super::cards::media::CAPTION_PART;
use super::{Field, emit};
use crate::app::FrankApp;
use crate::image_viewer;
use eframe::egui;
use fc_core::kinds::{ImageStackCreate, ImageStackSplit};
use fc_core::{Command, Id, ItemKind, MediaKind};
use std::collections::HashSet;
use std::ops::ControlFlow;

/// The menu section (listed in `menu::SELECTION_SECTIONS`).
pub fn section(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    if let Some(id) = app.sel.single() {
        match app.doc.item(id).map(|item| (&item.kind, item.caption.is_empty())) {
            Some((ItemKind::Media { media, .. }, has_no_caption)) => {
                let media = *media;
                media_entries(app, ui, id, media, has_no_caption);
            }
            Some((ItemKind::ImageStack(_), _)) => stack_entries(app, ui, id),
            _ => {}
        }
    }
    if can_stack(app) && ui.button("Stack images").clicked() {
        let items = app.sel.items.clone();
        if let Ok(outcome) = app.dispatch(Command::ImageStackCreate(ImageStackCreate { board: app.current, items })) {
            app.sel.items = outcome.items;
        }
        ui.close();
    }
    ControlFlow::Continue(())
}

fn media_entries(app: &mut FrankApp, ui: &mut egui::Ui, id: Id, media: MediaKind, has_no_caption: bool) {
    if ui.button("View large").clicked() {
        image_viewer::open(app, id);
        ui.close();
    }
    if media != MediaKind::Video && ui.button("Crop…").clicked() {
        image_viewer::open_crop(app, id);
        ui.close();
    }
    if has_no_caption && ui.button("Add caption").clicked() {
        app.canvas.start_editing(id, Field::Part(CAPTION_PART));
        ui.close();
    }
    if ui.button("Replace…").clicked() {
        ui.close();
        image_viewer::replace(app, id);
    }
    if ui.button("Download original…").clicked() {
        ui.close();
        image_viewer::download(app, id);
    }
    if ui.button("Copy file path").clicked() {
        image_viewer::copy_path(app, ui.ctx(), id);
        ui.close();
    }
}

fn stack_entries(app: &mut FrankApp, ui: &mut egui::Ui, id: Id) {
    if ui.button("Open gallery").clicked() {
        image_viewer::open(app, id);
        ui.close();
    }
    if ui.button("Unstack").clicked() {
        let board = app.current;
        emit(app, Command::ImageStackSplit(ImageStackSplit { board, item: id }));
        ui.close();
    }
}

/// Two or more selected items, all images, GIFs or stacks. One pass over the board's items.
fn can_stack(app: &FrankApp) -> bool {
    if app.sel.items.len() < 2 {
        return false;
    }
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let is_stackable = |kind: &ItemKind| {
        matches!(kind, ItemKind::Media { media: MediaKind::Image | MediaKind::Gif, .. } | ItemKind::ImageStack(_))
    };
    let mut found = 0;
    for item in app.doc.items.iter().filter(|item| selected.contains(&item.id)) {
        if !is_stackable(&item.kind) {
            return false;
        }
        found += 1;
    }
    found == selected.len()
}
