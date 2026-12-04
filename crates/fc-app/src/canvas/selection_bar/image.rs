//! The image bar (X-04, pen `Bar/Image`): Crop, Replace, Caption, View large, Download | More (Open gallery,
//! Stack, Extract palette, Copy file path, Lock, Delete). The same actions as the image menu (`image_menu.rs`).

use super::BarTarget;
use super::locked::{self, lock_and_delete_rows, row, row_if};
use super::parts::{self, ButtonState};
use crate::app::FrankApp;
use crate::canvas::Field;
use crate::canvas::cards::media::CAPTION_PART;
use crate::icons::Icon;
use crate::image_viewer;
use eframe::egui::Ui;
use fc_core::v2;

/// Where "Open gallery" drops the picked images: this far right of the image (world units).
// ponytail: my call; the gallery from the toolbar places at the pointer, the bar has no pointer on the board.
const GALLERY_GAP: f32 = 40.0;

pub(super) fn contents(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget) {
    let Some(&id) = target.items.first() else { return };
    let Some(item) = app.doc.item(id) else { return };
    let gallery_at = item.transform.pos + v2(item.transform.size.x / 2.0 + GALLERY_GAP, 0.0);
    let rest = ButtonState::Rest;
    if parts::button(ui, Icon::Crop, "Crop", rest).clicked() {
        image_viewer::open_crop(app, id);
    }
    if parts::button(ui, Icon::ArrowSquareIn, "Replace", rest).clicked() {
        image_viewer::replace(app, id);
    }
    if parts::button(ui, Icon::ClosedCaptioning, "Caption", rest).clicked() {
        app.canvas.start_editing(id, Field::Part(CAPTION_PART));
    }
    if parts::button(ui, Icon::CornersOut, "View large", rest).clicked() {
        image_viewer::open(app, id);
    }
    if parts::button(ui, Icon::DownloadSimple, "Download", rest).clicked() {
        image_viewer::download(app, id);
    }
    parts::divider(ui);
    let ctx = ui.ctx().clone();
    locked::more(ui, target, "image_more", |ui| {
        if row(ui, "Open gallery", "") {
            image_viewer::open_gallery(app, gallery_at);
        }
        let can_stack = crate::canvas::image_menu::can_stack(app);
        if row_if(ui, can_stack, "Stack", "Select two or more images to stack them") {
            crate::canvas::image_menu::stack_selection(app);
        }
        if row(ui, "Extract palette", "") {
            crate::swatch_font::palette::start(app, id);
        }
        if row(ui, "Copy file path", "") {
            image_viewer::copy_path(app, &ctx, id);
        }
        lock_and_delete_rows(app, ui);
    });
}
