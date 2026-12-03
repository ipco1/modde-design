//! The Assets tab of a design space's left panel (kit G-02, H simple): the project's colours, its fonts as text
//! styles and its images, with a search box.
//!
//! - A **colour** click fills the selection (`item_style` `fill`; a text label's `text_color`); dragged onto the
//!   canvas it makes a rectangle of that colour.
//! - A **font** click sets the selected text labels' family (`item_style` `font_family`); dragged onto the canvas
//!   it makes a text label in that font.
//! - An **image** dragged onto the canvas (or clicked) places it (`item_create` with the file's asset).
//!
//! The drop is picked up by [`accept_drop`], which the canvas calls each frame. The project's image list is built
//! once per board revision, not per frame.

use crate::app::FrankApp;
use crate::canvas;
use crate::canvas::cards::media::{Picture, Playback, crop_uv};
use crate::media::MediaFrame;
use crate::theme;
use crate::widgets;
use eframe::egui::{self, Color32, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use fc_core::command::{ItemCreate, ItemStyle};
use fc_core::gallery::{self, GalleryImage};
use fc_core::kinds::Crop;
use fc_core::typeface::Typeface;
use fc_core::{BoardId, Command, Document, ItemKind, Rgba, V2, v2};

/// Side of a colour chip and of an image thumbnail (screen points), and the gap between them.
const CHIP_SIDE: f32 = 32.0;
const THUMB_SIDE: f32 = 64.0;
const GRID_GAP: f32 = 8.0;
/// Size of what a drop makes (world units).
// ponytail: the kit doesn't size dropped assets; 100 × 100 shapes, 240-wide images and 32 px labels are my call.
const DROPPED_RECT: V2 = v2(100.0, 100.0);
const DROPPED_IMAGE_WIDTH: f32 = 240.0;
const DROPPED_LABEL_SIZE: f32 = 32.0;
/// Height over width of an image whose size isn't known yet.
const UNKNOWN_ASPECT: f32 = 0.75;
/// Size of a font's preview text (screen points).
const FONT_PREVIEW_SIZE: f32 = 16.0;

/// What is dragged out of the tab.
#[derive(Clone, Debug)]
enum AssetDrag {
    Color(Rgba),
    Font(String),
    Image(GalleryImage),
}

/// The tab's UI state (`DesignState::assets`).
#[derive(Default)]
pub struct AssetsState {
    search: String,
    images_key: Option<(BoardId, u64)>,
    images: Vec<GalleryImage>,
    library_key: Option<(BoardId, u64)>,
    library_pages: Vec<(BoardId, String, usize)>,
}

/// The tab's content, under the panel's tab bar.
pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    refresh_images(app);
    refresh_library_pages(app);
    egui::Frame::new().inner_margin(egui::Margin::same(8)).show(ui, |ui| {
        let search = egui::TextEdit::singleline(&mut app.design_ui.assets.search)
            .hint_text("Search assets")
            .desired_width(f32::INFINITY);
        ui.add(search);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let query = app.design_ui.assets.search.trim().to_lowercase();
            local_library(app, ui, &query);
            super::components::assets_section(app, ui, &query);
            super::missing_fonts::assets_section(app, ui, &query);
            super::styles::assets_section(app, ui, &query);
            colors(app, ui, &query);
            fonts(app, ui, &query);
            images(app, ui, &query);
        });
    });
}

fn refresh_library_pages(app: &mut FrankApp) {
    let key = (app.current, app.doc_revision);
    if app.design_ui.assets.library_key == Some(key) {
        return;
    }
    let pages = fc_core::design_pages::read(&app.ws, app.current).into_iter().flatten();
    app.design_ui.assets.library_pages = pages
        .filter(|page| page.board != app.current)
        .filter_map(|page| {
            let doc = &app.ws.board(page.board)?.doc;
            let count = doc.items.iter().filter(|item| fc_core::components::is_main(item)).count();
            (count > 0).then_some((page.board, page.name, count))
        }).collect();
    app.design_ui.assets.library_key = Some(key);
}

fn local_library(app: &mut FrankApp, ui: &mut Ui, query: &str) {
    widgets::section_header(ui, "Libraries", None);
    // ponytail: instances are board-local. The library links to their source page instead of implying cross-page insertion.
    let mut open = None;
    for (board, name, count) in &app.design_ui.assets.library_pages {
        if (query.is_empty() || name.to_lowercase().contains(query))
            && ui.button(format!("{name} · {count} local")).on_hover_text("Open source page").clicked()
        {
            open = Some(*board);
        }
    }
    if let Some(board) = open {
        super::open_design_space(app, board);
    }
}

fn refresh_images(app: &mut FrankApp) {
    let key = (app.current, app.doc_revision);
    if app.design_ui.assets.images_key == Some(key) {
        return;
    }
    let boards = gallery::project_boards(&app.ws, app.current);
    let docs = boards.iter().filter_map(|board| -> Option<(BoardId, &Document)> {
        if *board == app.current {
            return Some((*board, &app.doc));
        }
        app.ws.board(*board).map(|found| (*board, &found.doc))
    });
    app.design_ui.assets.images = gallery::collect(docs);
    app.design_ui.assets.images_key = Some(key);
}

fn colors(app: &mut FrankApp, ui: &mut Ui, query: &str) {
    widgets::section_header(ui, "Colours", None);
    let colors: Vec<(String, Rgba)> = app
        .ws
        .project_info(app.current)
        .colors
        .iter()
        .filter(|color| query.is_empty() || color.name.to_lowercase().contains(query))
        .map(|color| (color.name.clone(), Rgba::from(color.value)))
        .collect();
    if colors.is_empty() {
        hint(ui, "No project colours yet. Add them from a swatch card in Draft.");
        return;
    }
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(GRID_GAP, GRID_GAP);
        for (name, color) in &colors {
            let (rect, response) = ui.allocate_exact_size(vec2(CHIP_SIDE, CHIP_SIDE), Sense::click_and_drag());
            ui.painter().rect_filled(rect, theme::RADIUS_SM, theme::color(*color, 1.0));
            ui.painter().rect_stroke(rect, theme::RADIUS_SM, Stroke::new(1.0, theme::border()), StrokeKind::Inside);
            let response = response.on_hover_text(format!("{name}: click fills the selection, drag adds a shape"));
            response.dnd_set_drag_payload(AssetDrag::Color(*color));
            if response.clicked() {
                picked = Some(*color);
            }
        }
    });
    if let Some(color) = picked {
        fill_selection(app, color);
    }
}

/// Fills the selected items with `color` (a text label's text colour).
fn fill_selection(app: &mut FrankApp, color: Rgba) {
    let board = app.current;
    let selected = app.sel.items.clone();
    for id in selected {
        let is_label = app.doc.item(id).is_some_and(|item| matches!(item.kind, ItemKind::Text { .. }));
        let style = match is_label {
            true => ItemStyle { board, item: id, text_color: Some(color), ..Default::default() },
            false => ItemStyle { board, item: id, fill: Some(color), ..Default::default() },
        };
        canvas::emit(app, Command::ItemStyle(style));
    }
}

fn fonts(app: &mut FrankApp, ui: &mut Ui, query: &str) {
    widgets::section_header(ui, "Fonts", None);
    let project_fonts = app.ws.project_info(app.current).fonts.clone();
    let bundled = super::font_picker::BUNDLED_FAMILIES.iter().map(|name| (*name).to_owned());
    let mut families: Vec<String> = bundled.collect();
    for font in &project_fonts {
        if !families.iter().any(|family| family.eq_ignore_ascii_case(&font.family)) {
            families.push(font.family.clone());
        }
    }
    let mut picked = None;
    for family in families.iter().filter(|family| query.is_empty() || family.to_lowercase().contains(query)) {
        let typeface = Typeface { family: Some(family.clone()), weight: 400, ..Default::default() };
        let faces = super::typefaces::resolve(ui.ctx(), &project_fonts, Some(&typeface));
        let font = match faces {
            Some(faces) => egui::FontId::new(FONT_PREVIEW_SIZE, faces.regular),
            None => theme::regular(FONT_PREVIEW_SIZE),
        };
        let label = RichText::new(format!("Aa  {family}")).font(font).color(theme::text_primary());
        let row = egui::Button::new(label).frame(false).sense(Sense::click_and_drag());
        let response = ui.add_sized([ui.available_width(), 32.0], row);
        let response = response.on_hover_text("Click sets the selected text's font, drag adds a text label");
        response.dnd_set_drag_payload(AssetDrag::Font(family.clone()));
        if response.clicked() {
            picked = Some(family.clone());
        }
    }
    if let Some(family) = picked {
        set_selection_font(app, &family);
    }
}

fn set_selection_font(app: &mut FrankApp, family: &str) {
    let board = app.current;
    let labels: Vec<_> = app
        .sel
        .items
        .iter()
        .copied()
        .filter(|id| app.doc.item(*id).is_some_and(|item| matches!(item.kind, ItemKind::Text { .. })))
        .collect();
    for id in labels {
        let style = ItemStyle { board, item: id, font_family: Some(family.to_owned()), ..Default::default() };
        canvas::emit(app, Command::ItemStyle(style));
    }
}

fn images(app: &mut FrankApp, ui: &mut Ui, query: &str) {
    widgets::section_header(ui, "Images", None);
    if !query.is_empty() {
        hint(ui, "Images have no names to search; clear the search to see them.");
        return;
    }
    let images = app.design_ui.assets.images.clone();
    if images.is_empty() {
        hint(ui, "No images in this project yet.");
        return;
    }
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(GRID_GAP, GRID_GAP);
        for image in &images {
            let response = thumbnail(app, ui, image);
            response.dnd_set_drag_payload(AssetDrag::Image(image.clone()));
            if response.clicked() {
                picked = Some(image.clone());
            }
        }
    });
    if let Some(image) = picked {
        let view = app.canvas.rect;
        let at = app.canvas.cam.to_world(view, view.center());
        place(app, AssetDrag::Image(image), at);
    }
}

fn thumbnail(app: &mut FrankApp, ui: &mut Ui, image: &GalleryImage) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(THUMB_SIDE, THUMB_SIDE), Sense::click_and_drag());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let picture = Picture { asset: &image.asset, media: image.media, edits: None };
    let display_px = THUMB_SIDE * ui.ctx().pixels_per_point();
    let painter = ui.painter();
    match picture.frame(&mut app.media, ui.ctx(), Playback::default(), display_px) {
        MediaFrame::Ready { texture, size } => {
            // White is the texture's tint (the picture as it is), not a chrome colour.
            painter.image(texture, rect, crop_uv(size, Crop::FULL, rect.size()), Color32::WHITE);
        }
        MediaFrame::Loading | MediaFrame::Failed(_) => widgets::paint_skeleton(painter, rect, theme::RADIUS_SM),
    }
    if response.hovered() {
        painter.rect_stroke(rect, theme::RADIUS_SM, Stroke::new(2.0, theme::accent()), StrokeKind::Inside);
    }
    response.on_hover_text("Drag onto the canvas, or click to place it in the middle of the view")
}

fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
}

/// Makes what an asset dropped at `at` (world units) becomes, and selects it.
fn place(app: &mut FrankApp, dragged: AssetDrag, at: V2) {
    let board = app.current;
    let (kind, size, name) = match &dragged {
        AssetDrag::Color(_) => (ItemKind::Rect { radius: 0.0 }, Some(DROPPED_RECT), None),
        AssetDrag::Font(family) => {
            let kind = ItemKind::Text { text: family.clone(), font_size: DROPPED_LABEL_SIZE };
            (kind, None, Some(family.clone()))
        }
        AssetDrag::Image(image) => {
            let natural = app.media.natural_size(&image.asset, image.media);
            let aspect = natural.filter(|size| size.x > 0.0).map_or(UNKNOWN_ASPECT, |size| size.y / size.x);
            let kind = ItemKind::Media { asset: image.asset.clone(), media: image.media };
            (kind, Some(v2(DROPPED_IMAGE_WIDTH, DROPPED_IMAGE_WIDTH * aspect)), None)
        }
    };
    let create = ItemCreate { board, kind, pos: Some(at), size, name, wall: None, index: None };
    let Ok(outcome) = app.dispatch(Command::ItemCreate(create)) else { return };
    let Some(&id) = outcome.items.first() else { return };
    let style = match dragged {
        AssetDrag::Color(color) => Some(ItemStyle { board, item: id, fill: Some(color), ..Default::default() }),
        AssetDrag::Font(family) => {
            Some(ItemStyle { board, item: id, font_family: Some(family), ..Default::default() })
        }
        AssetDrag::Image(_) => None,
    };
    if let Some(style) = style {
        canvas::emit(app, Command::ItemStyle(style));
    }
    app.sel.set(id);
}

/// An asset released over the canvas this frame becomes an item there.
pub fn accept_drop(app: &mut FrankApp, ui: &Ui, rect: egui::Rect) {
    let ctx = ui.ctx();
    let Some(pointer) = ctx.pointer_hover_pos().filter(|pointer| rect.contains(*pointer)) else { return };
    if !ctx.input(|input| input.pointer.any_released()) {
        return;
    }
    let Some(dragged) = egui::DragAndDrop::take_payload::<AssetDrag>(ctx) else { return };
    let at = app.canvas.cam.to_world(rect, pointer);
    place(app, (*dragged).clone(), at);
}
