//! The file card (DR5.7): any file as a card with its type icon, name and size, that opens in the system's app
//! on a double-click and saves a copy from its menu. A PDF shows one of its pages above the name (DR5.7.1). An
//! empty file card is a placeholder (DR5.7.3): a dashed drop zone that takes the next file dropped on it, or the
//! one picked with a double-click.
//!
//! The height follows what the card shows; the user sets the width.
// The look follows `Card/File` in `04 · Componentes Draft` (icon tile, name, "PDF · 2.4 MB"); the dashed placeholder
// is not in the pen. ponytail: the pen's download icon on the row is left out until it does something on click.

use super::web;
use super::{Card, CardPaint, CardView, DoubleClick};
use crate::app::FrankApp;
use crate::canvas::menu::AddEntry;
use crate::canvas::paint::{
    Anchor, CARD_RADIUS, Geo, Line, card, card_surface, on_scrim, radius, radius_top, scrim, skeleton,
};
use crate::icons::Icon;
use crate::media::pdf::PdfPage;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Color32, Stroke, Vec2, epaint, vec2};
use fc_core::kinds::file::{Attachment, FILE_ROW_HEIGHT, FileType, FileUpdate, PDF_PAGE_RATIO};
use fc_core::kinds::FileCommand;
use fc_core::{BoardId, Command, Id, Item, ItemKind, V2, v2};
use crate::i18n::tr;

/// The canvas menu's one upload entry (the toolbar's Upload button opens the same picker): any files, which land
/// at the point as media, audio or file cards.
pub const ADD: &[AddEntry] = &[AddEntry {
    label: "Upload…",
    icon: Icon::UploadSimple,
    add: crate::import::open_upload_dialog,
}];

/// Height of the row with the icon, the name and the size (world units).
const ROW_HEIGHT: f32 = FILE_ROW_HEIGHT;
const PAD: f32 = 12.0;
/// The tile behind the type icon, and the icon (world units).
const ICON_TILE: f32 = 32.0;
const ICON_SIZE: f32 = 18.0;
const TILE_RADIUS: f32 = theme::RADIUS_MD as f32;
/// Opacity of the danger red behind a PDF's icon (the pen's pink PDF tile).
const PDF_TILE_TINT: f32 = 0.14;
/// Space between the icon tile and the text (world units).
const TEXT_GAP: f32 = 12.0;
const NAME_FONT: f32 = 13.0;
const META_FONT: f32 = 12.0;
/// Distance between the name's and the size's centre lines (world units).
const LINE_SPACING: f32 = 18.0;
/// Height / width of a page while its size is unknown (A4 portrait).
const DEFAULT_PAGE_RATIO: f32 = PDF_PAGE_RATIO;
/// A page area stays between a wide slide and a tall poster, whatever the page is.
const MIN_PAGE_RATIO: f32 = 0.4;
const MAX_PAGE_RATIO: f32 = 1.6;
/// The "2 / 12" page badge in the preview's top-right corner (world units).
const BADGE_INSET: f32 = 8.0;
const BADGE_HEIGHT: f32 = 20.0;
const BADGE_PAD: f32 = 6.0;
const BADGE_FONT: f32 = 11.0;
const BADGE_MAX_WIDTH: f32 = 80.0;
/// The placeholder's dashed outline: dash and gap lengths, and stroke width (screen points).
const DASH: f32 = 6.0;
const DASH_GAP: f32 = 4.0;
const DASH_WIDTH: f32 = 1.5;

pub struct FileCard;

impl Card for FileCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::File(attachment) = &view.item.kind else { return None };
        let geo = view.geo;
        let size = view.transform.size;
        let Some(asset) = &attachment.asset else {
            paint_placeholder(paint, geo);
            return resized(size, ROW_HEIGHT);
        };
        card(paint.painter, geo, card_surface());
        let preview_height = if attachment.file_type() == FileType::Pdf {
            paint_pdf_page(paint, geo, asset, attachment.preview_page)
        } else {
            0.0
        };
        if geo.shows_text(META_FONT) {
            paint_row(paint, geo, attachment, preview_height);
        }
        resized(size, preview_height + ROW_HEIGHT)
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, _item: &Item, _local: V2, _size: V2) -> DoubleClick {
        DoubleClick::Act
    }

    /// An empty card asks for a file; a PDF opens in the page-by-page viewer when poppler is installed, else in the
    /// system's app like any other file.
    fn act(&self, app: &mut FrankApp, item: Id) {
        let Some(ItemKind::File(attachment)) = app.doc.item(item).map(|found| &found.kind) else { return };
        let is_pdf = attachment.file_type() == FileType::Pdf;
        match attachment.asset.clone() {
            Some(_) if is_pdf && can_render_pdf(app) => crate::image_viewer::open_pdf(app, item),
            Some(asset) => crate::import::open_in_system(app, &asset),
            None => crate::import::choose_file_for(app, item),
        }
    }

    fn is_size_editable(&self) -> bool {
        false
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::File(attachment) = &item.kind else { return };
        let update = || FileUpdate { board, item: item.id, ..Default::default() };
        let mut push = |update: FileUpdate| edits.push(Command::File(FileCommand::Update(update)));
        if attachment.is_placeholder() {
            ui.label(tr("Drop a file on the card, or double-click it to choose one."));
            return;
        }
        let mut file_name = attachment.file_name.clone();
        let name_field =
            egui::TextEdit::singleline(&mut file_name).hint_text(tr("File name")).desired_width(f32::INFINITY);
        if ui.add(name_field).changed() && !file_name.contains(['/', '\\']) {
            push(FileUpdate { file_name: Some(file_name), ..update() });
        }
        ui.label(egui::RichText::new(meta_line(attachment)).color(theme::text_secondary()));
        if attachment.file_type() == FileType::Pdf {
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Open viewer").clicked() {
                let target = crate::image_viewer::Target { board, item: item.id, index: 0 };
                crate::image_viewer::request(ui.ctx(), crate::image_viewer::ViewerRequest::OpenPdf(target));
            }
            let mut page = attachment.preview_page + 1;
            ui.horizontal(|ui| {
                ui.label(tr("Page shown"));
                let page_field = egui::DragValue::new(&mut page).range(1..=u32::MAX);
                if crate::widgets::drag_value(ui, page_field, 56.0).changed() {
                    push(FileUpdate { preview_page: Some(page.saturating_sub(1)), ..update() });
                }
            });
        }
    }
}

/// The card's height when the content asks for another one.
fn resized(size: V2, content_height: f32) -> Option<V2> {
    let height = web::snapped(content_height);
    if (height - size.y).abs() > 0.5 { Some(v2(size.x, height)) } else { None }
}

/// The dashed drop zone of an empty card, with its icon and the two lines that say what to do.
fn paint_placeholder(paint: &CardPaint<'_>, geo: &Geo) {
    let painter = paint.painter;
    geo.fill(painter, Vec2::ZERO, vec2(geo.size.x, ROW_HEIGHT), radius(CARD_RADIUS * geo.scale), theme::bg_wall());
    // ponytail: square dashed corners; egui has no dashed rounded rect.
    let width = geo.size.x;
    let corners = [v2(0.0, 0.0), v2(width, 0.0), v2(width, ROW_HEIGHT), v2(0.0, ROW_HEIGHT), v2(0.0, 0.0)];
    let outline: Vec<egui::Pos2> = corners.iter().map(|corner| geo.at(theme::vec(*corner))).collect();
    let stroke = Stroke::new(DASH_WIDTH, theme::border_strong().gamma_multiply(geo.opacity));
    painter.extend(egui::Shape::dashed_line(&outline, stroke, DASH, DASH_GAP));
    let tile_center = vec2(PAD + ICON_TILE * 0.5, ROW_HEIGHT * 0.5);
    geo.icon(painter, Icon::FileDashed, tile_center, ICON_SIZE, theme::text_secondary());
    if !geo.shows_text(META_FONT) {
        return;
    }
    let text_left = PAD + ICON_TILE + TEXT_GAP;
    let text_width = width - text_left - PAD;
    let middle = ROW_HEIGHT * 0.5;
    let title = Line { text: "Drop a file here", font: paint.fonts.strong(NAME_FONT), color: theme::text_primary() };
    geo.line_mid(painter, title, vec2(text_left, middle - LINE_SPACING * 0.5), text_width, Anchor::Start);
    let hint = Line {
        text: "or double-click to choose one",
        font: paint.fonts.regular(META_FONT),
        color: theme::text_secondary(),
    };
    geo.line_mid(painter, hint, vec2(text_left, middle + LINE_SPACING * 0.5), text_width, Anchor::Start);
}

/// The PDF page on top of the card (or a skeleton while it renders). Returns the height it takes (world units).
/// Whether the page viewer can draw PDFs: `pdftoppm` is on this computer. While the first look is still running the
/// answer is yes, and the viewer says what is missing.
fn can_render_pdf(app: &mut FrankApp) -> bool {
    app.media.tools.poll().is_none_or(|found| found.pdftoppm.is_some())
}

fn paint_pdf_page(paint: &mut CardPaint<'_>, geo: &Geo, asset: &str, page: u32) -> f32 {
    // Starts the look for poppler while a PDF is on screen, so a double-click already knows (`can_render_pdf`).
    paint.media.tools.poll();
    let painter = paint.painter;
    let width = geo.size.x;
    let display_px = width * DEFAULT_PAGE_RATIO * geo.scale * painter.ctx().pixels_per_point();
    let path = fc_core::assets::asset_path(&paint.media.assets_dir, asset);
    let shown = paint.media.pdf.page(painter.ctx(), &path, asset, page, display_px);
    let corners = radius_top(CARD_RADIUS * geo.scale);
    match shown {
        PdfPage::Ready { texture, size } => {
            let ratio = (size.y / size.x.max(1.0)).clamp(MIN_PAGE_RATIO, MAX_PAGE_RATIO);
            let area = vec2(width, width * ratio);
            let tint = Color32::WHITE.gamma_multiply(geo.opacity); // white tint = the page's own pixels
            let uv = crate::canvas::paint::cover_uv(size, area);
            let shape = epaint::RectShape::filled(geo.sub(Vec2::ZERO, area), corners, tint)
                .with_texture(texture, uv)
                .with_angle(geo.rotation);
            painter.add(shape);
            // A hairline under the page, so a white page doesn't melt into the white card.
            geo.fill(
                painter,
                vec2(0.0, area.y - 1.0 / geo.scale),
                vec2(width, 1.0 / geo.scale),
                radius(0.0),
                theme::border(),
            );
            paint_page_badge(paint, geo, asset, page);
            area.y
        }
        PdfPage::Loading => {
            let area = vec2(width, width * DEFAULT_PAGE_RATIO);
            geo.fill(painter, Vec2::ZERO, area, corners, skeleton());
            paint.is_loading = true;
            area.y
        }
        PdfPage::Unavailable => 0.0,
    }
}

/// "2 / 12" in the page's top-right corner, for a PDF with more than one page.
fn paint_page_badge(paint: &CardPaint<'_>, geo: &Geo, asset: &str, page: u32) {
    let Some(count) = paint.media.pdf.page_count(asset).filter(|count| *count > 1) else { return };
    if !geo.shows_text(BADGE_FONT) {
        return;
    }
    let painter = paint.painter;
    let text = format!("{} / {count}", page.min(count - 1) + 1);
    let font = paint.fonts.strong(BADGE_FONT);
    let galley = geo.galley(painter, &text, font.clone(), on_scrim(), BADGE_MAX_WIDTH);
    let badge_width = galley.size().x / geo.scale + BADGE_PAD * 2.0;
    let min = vec2(geo.size.x - BADGE_INSET - badge_width, BADGE_INSET);
    let corners = radius(f32::from(theme::RADIUS_SM) * geo.scale);
    geo.fill(painter, min, vec2(badge_width, BADGE_HEIGHT), corners, scrim());
    let line = Line { text: &text, font, color: on_scrim() };
    let at = vec2(min.x + BADGE_PAD, BADGE_INSET + BADGE_HEIGHT * 0.5);
    geo.line_mid(painter, line, at, BADGE_MAX_WIDTH, Anchor::Start);
}

/// The type icon on its tile, the file name and "PDF · 2.4 MB", in the row starting at local `top`.
fn paint_row(paint: &CardPaint<'_>, geo: &Geo, attachment: &Attachment, top: f32) {
    let painter = paint.painter;
    let middle = top + ROW_HEIGHT * 0.5;
    let tile_min = vec2(PAD, middle - ICON_TILE * 0.5);
    let file_type = attachment.file_type();
    let (tile, icon_color) = match file_type {
        FileType::Pdf => (theme::danger().gamma_multiply(PDF_TILE_TINT), theme::danger()),
        _ => (theme::bg_input(), theme::icon_secondary()),
    };
    geo.fill(painter, tile_min, Vec2::splat(ICON_TILE), radius(TILE_RADIUS * geo.scale), tile);
    geo.icon(painter, type_icon(file_type), tile_min + Vec2::splat(ICON_TILE * 0.5), ICON_SIZE, icon_color);
    let text_left = PAD + ICON_TILE + TEXT_GAP;
    let text_width = geo.size.x - text_left - PAD;
    let name = shown_name(attachment);
    let name_line = Line { text: name, font: paint.fonts.strong(NAME_FONT), color: theme::text_primary() };
    geo.content_line_mid(painter, name_line, vec2(text_left, middle - LINE_SPACING * 0.5), text_width, Anchor::Start);
    let meta = meta_line(attachment);
    let meta_line = Line { text: &meta, font: paint.fonts.regular(META_FONT), color: theme::text_secondary() };
    geo.line_mid(painter, meta_line, vec2(text_left, middle + LINE_SPACING * 0.5), text_width, Anchor::Start);
}

fn shown_name(attachment: &Attachment) -> &str {
    if attachment.file_name.trim().is_empty() { "Untitled file" } else { &attachment.file_name }
}

/// "PDF · 2.4 MB": the extension and the size.
fn meta_line(attachment: &Attachment) -> String {
    let extension = attachment.extension().to_uppercase();
    let kind = if extension.is_empty() { "File".to_owned() } else { extension };
    format!("{kind} · {}", readable_size(attachment.size_bytes))
}

/// A byte count as people read it: "512 B", "2.4 MB", "1.1 GB" (powers of 1024).
pub fn readable_size(size_bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if size_bytes < 1024 {
        return format!("{size_bytes} B");
    }
    let mut value = size_bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    let decimals = if value < 10.0 { 1 } else { 0 };
    format!("{} {}", crate::i18n::numbers::number_label(value, decimals), UNITS[unit])
}

fn type_icon(file_type: FileType) -> Icon {
    match file_type {
        FileType::Pdf => Icon::FilePdf,
        FileType::Image => Icon::FileImage,
        FileType::Video => Icon::FileVideo,
        FileType::Audio => Icon::FileAudio,
        FileType::Archive => Icon::FileZip,
        FileType::Document => Icon::FileDoc,
        FileType::Spreadsheet => Icon::FileXls,
        FileType::Text => Icon::FileText,
        FileType::Other => Icon::File,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_in_the_largest_unit_with_one_decimal_below_ten() {
        assert_eq!(readable_size(512), "512 B");
        assert_eq!(readable_size(2_516_582), "2.4 MB");
        assert_eq!(readable_size(50 * 1024 * 1024), "50 MB");
        assert_eq!(readable_size(5 * 1024 * 1024 * 1024), "5.0 GB");
    }

    #[test]
    fn the_meta_line_names_the_type_and_the_size() {
        let named = |file_name: &str| Attachment {
            file_name: file_name.into(),
            size_bytes: 2048,
            ..Default::default()
        };
        assert_eq!(meta_line(&named("pitch.pdf")), "PDF · 2.0 KB");
        assert_eq!(meta_line(&named("README")), "File · 2.0 KB");
    }
}
