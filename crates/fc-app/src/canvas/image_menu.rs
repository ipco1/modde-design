//! The rows of the item menu's Image › and Video › submenus (DR5.5, DR5.6, pen X-02): view large, crop, caption,
//! replace, download and copy the path of one image or video card; open or unstack one image stack; stack several
//! images. `menu::kind_submenu` draws them inside the submenu named after the kind.

use super::cards::media::CAPTION_PART;
use super::menu::entry;
use super::{Field, emit};
use crate::app::FrankApp;
use crate::image_viewer;
use eframe::egui;
use fc_core::kinds::{ImageStackCreate, ImageStackSplit};
use fc_core::{Command, Id, ItemKind, MediaKind};
use std::collections::HashSet;
use std::ops::ControlFlow;

/// The rows for the selection; none when it holds no image, video or stack.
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
    if can_stack(app) && entry(ui, "Stack images", "") {
        stack_selection(app);
        ui.close();
    }
    ControlFlow::Continue(())
}

/// Stacks the selected images into one image stack and selects it (MCP `image_stack_create`).
pub fn stack_selection(app: &mut FrankApp) {
    let items = app.sel.items.clone();
    if let Ok(outcome) = app.dispatch(Command::ImageStackCreate(ImageStackCreate { board: app.current, items })) {
        app.sel.items = outcome.items;
    }
}

fn media_entries(app: &mut FrankApp, ui: &mut egui::Ui, id: Id, media: MediaKind, has_no_caption: bool) {
    if entry(ui, "View large", "") {
        image_viewer::open(app, id);
        ui.close();
    }
    if crate::design::import_layers::is_svg_card(app, id) && entry(ui, "Convert to layers", "") {
        crate::design::import_layers::convert_card(app, id);
        ui.close();
    }
    if media != MediaKind::Video && entry(ui, "Crop…", "") {
        image_viewer::open_crop(app, id);
        ui.close();
    }
    if has_no_caption && entry(ui, "Add caption", "") {
        app.canvas.start_editing(id, Field::Part(CAPTION_PART));
        ui.close();
    }
    // Works when the picture's edges are one flat colour (`fc_core::cutout`), which the menu doesn't promise: it
    // says why when a picture can't be cut.
    if media == MediaKind::Image && entry(ui, "Remove background", "") {
        crate::import::cutout::start(app, id);
        ui.close();
    }
    if entry(ui, "Replace…", "") {
        ui.close();
        image_viewer::replace(app, id);
    }
    if entry(ui, "Download original…", "") {
        ui.close();
        image_viewer::download(app, id);
    }
    if entry(ui, "Copy file path", "") {
        image_viewer::copy_path(app, ui.ctx(), id);
        ui.close();
    }
}

fn stack_entries(app: &mut FrankApp, ui: &mut egui::Ui, id: Id) {
    if entry(ui, "Open gallery", "") {
        image_viewer::open(app, id);
        ui.close();
    }
    if entry(ui, "Unstack", "") {
        let board = app.current;
        emit(app, Command::ImageStackSplit(ImageStackSplit { board, item: id }));
        ui.close();
    }
}

/// Two or more selected items, all images, GIFs or stacks. One pass over the board's items.
pub fn can_stack(app: &FrankApp) -> bool {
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
