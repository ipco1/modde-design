//! The project gallery panel (DR5.5.2): every image and GIF of the project, once per file. Clicking one places a
//! new card that points at the same asset, so nothing is uploaded or copied again.
//!
//! The list (`fc_core::gallery`) is built when the panel opens and after each placement, not every frame. Only the
//! rows on screen ask the media cache for thumbnails, decoded at the thumbnail's size.

use crate::app::FrankApp;
use crate::canvas::cards::media::{Picture, Playback, crop_uv};
use crate::media::MediaFrame;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, TooltipExt};
use eframe::egui::{self, Color32, RichText, Sense, Stroke, StrokeKind};
use fc_core::command::ItemCreate;
use fc_core::gallery::{self, GalleryImage};
use fc_core::kinds::Crop;
use fc_core::{BoardId, Command, Document, ItemKind, V2, v2};

/// Thumbnail side (points), on the 4 px grid.
const THUMB_SIDE: f32 = 96.0;
const THUMB_GAP: f32 = 8.0;
/// Thumbnails per row.
const COLUMNS: usize = 3;
/// Width of a placed card (world units), the same as an imported file's.
const CARD_WIDTH: f32 = 280.0;
/// Each next card from the same panel lands this far from the last one, so they don't pile up (world units).
const PLACE_STEP: f32 = 24.0;
/// Card height ÷ width while the file's size is unknown (4:3, as the import does).
const UNKNOWN_ASPECT: f32 = 0.75;
/// Rows the grid shows before it scrolls.
const ROWS_SHOWN: f32 = 4.0;
/// Gap between the hint line and the grid.
const HINT_GAP: f32 = 12.0;

pub struct GalleryPanel {
    /// Where the first card goes (world units on the current board).
    at: V2,
    board: BoardId,
    images: Vec<GalleryImage>,
    placed: usize,
}

impl GalleryPanel {
    pub fn new(app: &FrankApp, at: V2) -> GalleryPanel {
        GalleryPanel { at, board: app.current, images: list(app), placed: 0 }
    }
}

/// The project's images, with the open board read from `app.doc` (its copy in the workspace is stale).
fn list(app: &FrankApp) -> Vec<GalleryImage> {
    let boards = gallery::project_boards(&app.ws, app.current);
    let docs = boards.iter().filter_map(|board| -> Option<(BoardId, &Document)> {
        if *board == app.current {
            return Some((*board, &app.doc));
        }
        app.ws.board(*board).map(|found| (*board, &found.doc))
    });
    gallery::collect(docs)
}

/// The panel, while it is open. Closing it or leaving the board drops it.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut panel) = app.image_viewer_ui.gallery.take() else { return };
    if panel.board != app.current {
        return;
    }
    let mut is_open = true;
    let mut picked: Option<GalleryImage> = None;
    let row_height = THUMB_SIDE + THUMB_GAP;
    let width = COLUMNS as f32 * row_height;
    egui::Window::new("Project images")
        .id(egui::Id::unique("fc-project-gallery"))
        .title_bar(false)
        .frame(widgets::modal_frame())
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(app.canvas.rect.center())
        .constrain_to(app.canvas.rect)
        .show(ctx, |ui| {
            ui.set_width(width);
            if widgets::modal_title_bar(ui, "Project images").clicked() {
                is_open = false;
            }
            if panel.images.is_empty() {
                let text = "Drop images or GIFs on a board; each file shows here once.";
                widgets::empty_state(ui, Icon::Images, "No images in this project yet", text, "");
                return;
            }
            let hint = format!("{} images. Click one to place it again.", panel.images.len());
            ui.label(RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
            ui.add_space(HINT_GAP);
            let rows = panel.images.len().div_ceil(COLUMNS);
            let scroll = egui::ScrollArea::vertical().max_height(row_height * ROWS_SHOWN);
            scroll.show_rows(ui, row_height, rows, |ui, range| {
                for row in range {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = THUMB_GAP;
                        let start = row * COLUMNS;
                        let end = (start + COLUMNS).min(panel.images.len());
                        for image in &panel.images[start..end] {
                            if thumbnail(app, ui, image).clicked() {
                                picked = Some(image.clone());
                            }
                        }
                    });
                }
            });
        });
    if let Some(image) = picked {
        place(app, &mut panel, &image);
        panel.images = list(app);
    }
    if is_open {
        app.image_viewer_ui.gallery = Some(panel);
    }
}

fn thumbnail(app: &mut FrankApp, ui: &mut egui::Ui, image: &GalleryImage) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(THUMB_SIDE), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter();
    let picture = Picture { asset: &image.asset, media: image.media, edits: None };
    let display_px = THUMB_SIDE * ui.ctx().pixels_per_point();
    match picture.frame(&mut app.media, ui.ctx(), Playback::default(), display_px) {
        MediaFrame::Ready { texture, size } => {
            // White is the texture's tint (the picture as it is), not a chrome colour.
            painter.image(texture, rect, crop_uv(size, Crop::FULL, rect.size()), Color32::WHITE);
        }
        MediaFrame::Loading => {
            widgets::paint_skeleton(painter, rect, theme::RADIUS_SM);
            ui.ctx().request_repaint();
        }
        MediaFrame::Failed(_) => {
            widgets::paint_skeleton(painter, rect, theme::RADIUS_SM);
        }
    }
    if response.hovered() {
        painter.rect_stroke(rect, theme::RADIUS_SM, Stroke::new(2.0, theme::accent()), StrokeKind::Inside);
    }
    let uses = if image.uses == 1 { "Used once".to_owned() } else { format!("Used {} times", image.uses) };
    response.tooltip(&uses)
}

/// Places a new card showing `image`'s file, at the panel's point and then a step further for each next one.
fn place(app: &mut FrankApp, panel: &mut GalleryPanel, image: &GalleryImage) {
    let natural = app.media.natural_size(&image.asset, image.media);
    let aspect = natural.filter(|size| size.x > 0.0).map_or(UNKNOWN_ASPECT, |size| size.y / size.x);
    let offset = PLACE_STEP * panel.placed as f32;
    let create = ItemCreate {
        board: app.current,
        kind: ItemKind::Media { asset: image.asset.clone(), media: image.media },
        pos: Some(panel.at + v2(offset, offset)),
        size: Some(v2(CARD_WIDTH, CARD_WIDTH * aspect)),
        name: None,
        wall: None,
        index: None,
    };
    if let Ok(outcome) = app.dispatch(Command::ItemCreate(create)) {
        panel.placed += 1;
        app.sel.items = outcome.items;
    }
}
