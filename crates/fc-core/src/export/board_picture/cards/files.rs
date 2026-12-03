//! Cards for files and sounds, and for several images in one card: files, image stacks and audio.

use super::media::host_of;
use super::{BADGE_INSET, badge, bytes_text, line, placeholder, plate, play_disc};
use crate::color::palette;
use crate::export::board_picture::look::{
    BODY, BODY_LINE, BORDER, CARD_RADIUS, GAP, INK, INK_MUTED, PADDING, PLACEHOLDER, SMALL, SMALL_LINE, WHITE,
};
use crate::export::board_picture::svg::{Anchor, Area, Font, Look, Svg};
use crate::export::board_picture::text::{REGULAR, SEMIBOLD};
use crate::export::board_picture::{Context, PictureKind};
use crate::kinds::file::FileType;
use crate::kinds::{Attachment, Audio, ImageStack};
use crate::math::v2;
use crate::model::Rgba;

/// How much of an image stack's top image is left uncovered by the plates behind it, and the step of each plate
/// (world units).
const STACK_STEP: f32 = 6.0;
const STACK_PLATES: f32 = 2.0;
/// A file card taller than this many rows has a page preview above its row.
const TALL_FILE_ROWS: f32 = 1.5;
/// Side of a file's type tile and the room around it (world units).
const FILE_TILE: f32 = 40.0;
/// How strongly a file type's colour tints its tile.
const FILE_TILE_TINT: f32 = 0.14;
// ponytail: the colour of each file type is my pick; the app draws a Phosphor icon on a grey tile.

/// A file: a tile with its type, its name and its size. A tall card (a PDF) keeps a page above that row.
pub(super) fn file(context: &Context<'_>, svg: &mut Svg, file: &Attachment, area: Area) {
    plate(svg, area, WHITE);
    let kind = file.file_type();
    let color = type_color(kind);
    let row_height = crate::kinds::file::FILE_ROW_HEIGHT;
    let mut row = Area::new(0.0, 0.0, area.w, area.h.min(row_height));
    if area.h > row_height * TALL_FILE_ROWS {
        let page = Area::new(PADDING, PADDING, area.w - PADDING * 2.0, area.h - row_height - PADDING);
        svg.rect(
            page,
            CARD_RADIUS * 0.5,
            Look::fill(palette::mix(WHITE, color, FILE_TILE_TINT)).stroked(BORDER, 1.0),
        );
        let font = Font::new(BODY * 2.0, SEMIBOLD, color).anchored(Anchor::Middle);
        let center = page.center();
        line(
            context,
            svg,
            (center.x, center.y - BODY),
            page.w,
            &tile_text(file, kind),
            &font,
        );
        row = Area::new(0.0, area.h - row_height, area.w, row_height);
    }
    let tile = Area::new(PADDING, row.y + (row.h - FILE_TILE) * 0.5, FILE_TILE, FILE_TILE);
    svg.rect(
        tile,
        CARD_RADIUS,
        Look::fill(palette::mix(WHITE, color, FILE_TILE_TINT)),
    );
    let tile_font = Font::new(SMALL, SEMIBOLD, color).anchored(Anchor::Middle);
    line(
        context,
        svg,
        (tile.center().x, tile.y + (tile.h - SMALL_LINE) * 0.5),
        tile.w,
        &tile_text(file, kind),
        &tile_font,
    );
    let left = tile.right() + PADDING;
    let width = area.right() - left - PADDING;
    let name = if file.file_name.is_empty() {
        "Empty file card"
    } else {
        file.file_name.as_str()
    };
    let name_top = row.y + row.h * 0.5 - BODY_LINE;
    line(
        context,
        svg,
        (left, name_top),
        width,
        name,
        &Font::new(BODY, SEMIBOLD, INK),
    );
    let meta = match (&file.asset, file.size_bytes) {
        (None, _) => "No file yet".to_owned(),
        (Some(_), 0) => type_label(kind).to_owned(),
        (Some(_), bytes) => format!("{} · {}", type_label(kind), bytes_text(bytes)),
    };
    line(
        context,
        svg,
        (left, name_top + BODY_LINE),
        width,
        &meta,
        &Font::new(SMALL, REGULAR, INK_MUTED),
    );
}

/// The few letters on a file's tile: its extension, or its type's name when it has none.
fn tile_text(file: &Attachment, kind: FileType) -> String {
    let extension = file.extension();
    if extension.is_empty() || extension.chars().count() > MAX_EXTENSION {
        return type_label(kind)
            .chars()
            .take(MAX_EXTENSION)
            .collect::<String>()
            .to_uppercase();
    }
    extension.to_uppercase()
}

/// Longest extension written on a tile.
const MAX_EXTENSION: usize = 4;

fn type_label(kind: FileType) -> &'static str {
    match kind {
        FileType::Pdf => "PDF",
        FileType::Image => "Image",
        FileType::Video => "Video",
        FileType::Audio => "Audio",
        FileType::Archive => "Archive",
        FileType::Document => "Document",
        FileType::Spreadsheet => "Spreadsheet",
        FileType::Text => "Text",
        FileType::Other => "File",
    }
}

fn type_color(kind: FileType) -> Rgba {
    match kind {
        FileType::Pdf => Rgba::rgb(0xD9, 0x3F, 0x3F),
        FileType::Image => Rgba::rgb(0x2E, 0x9E, 0x5B),
        FileType::Video => Rgba::rgb(0x7C, 0x4D, 0xDB),
        FileType::Audio => Rgba::rgb(0x0F, 0x8F, 0x9B),
        FileType::Archive => Rgba::rgb(0xB3, 0x56, 0x00),
        FileType::Document => Rgba::rgb(0x25, 0x63, 0xEB),
        FileType::Spreadsheet => Rgba::rgb(0x1F, 0x8A, 0x4C),
        FileType::Text | FileType::Other => Rgba::rgb(0x52, 0x52, 0x5B),
    }
}

/// Several images in one card: the top image with two plates behind it, and how many there are.
pub(super) fn image_stack(context: &Context<'_>, svg: &mut Svg, stack: &ImageStack, area: Area) {
    let reach = STACK_STEP * STACK_PLATES;
    let top = Area::new(0.0, 0.0, (area.w - reach).max(1.0), (area.h - reach).max(1.0));
    for plate_number in (1..=STACK_PLATES as usize).rev() {
        let shift = STACK_STEP * plate_number as f32;
        let behind = Area::new(shift, shift, top.w, top.h);
        svg.rect(behind, CARD_RADIUS, Look::fill(WHITE).stroked(BORDER, 1.0));
    }
    let picture = stack
        .images
        .first()
        .and_then(|image| context.picture(&image.asset, PictureKind::Still));
    match picture {
        Some(uri) => svg.picture(top, CARD_RADIUS, uri),
        None => placeholder(context, svg, top, CARD_RADIUS, "Image not available"),
    }
    if stack.images.len() > 1 {
        badge(
            svg,
            (BADGE_INSET, BADGE_INSET),
            &format!("{} images", stack.images.len()),
        );
    }
}

/// A sound: its cover or a play disc, its title and what it is, with the thin line a player scrubs along.
pub(super) fn audio(context: &Context<'_>, svg: &mut Svg, audio: &Audio, area: Area) {
    plate(svg, area, WHITE);
    let side = (area.h - PADDING * 2.0).clamp(0.0, FILE_TILE + GAP);
    let tile = Area::new(PADDING, (area.h - side) * 0.5, side, side);
    match audio
        .cover
        .as_ref()
        .and_then(|asset| context.picture(asset, PictureKind::Still))
    {
        Some(uri) => svg.picture(tile, CARD_RADIUS, uri),
        None => {
            svg.rect(tile, CARD_RADIUS, Look::fill(PLACEHOLDER));
            play_disc(svg, tile);
        }
    }
    let left = tile.right() + PADDING;
    let width = area.right() - left - PADDING;
    let title = if audio.title.trim().is_empty() {
        "Audio"
    } else {
        audio.title.as_str()
    };
    let title_top = area.h * 0.5 - BODY_LINE;
    line(
        context,
        svg,
        (left, title_top),
        width,
        title,
        &Font::new(BODY, SEMIBOLD, INK),
    );
    let source = match (&audio.asset, &audio.url) {
        (Some(_), _) => "Sound file".to_owned(),
        (None, Some(url)) => host_of(url),
        (None, None) => "No sound yet".to_owned(),
    };
    line(
        context,
        svg,
        (left, title_top + BODY_LINE),
        width,
        &source,
        &Font::new(SMALL, REGULAR, INK_MUTED),
    );
    let track_y = area.bottom() - PADDING * 0.75;
    if width > 0.0 {
        svg.line(v2(left, track_y), v2(left + width, track_y), BORDER, 3.0, None);
        svg.ellipse(Area::new(left - 4.0, track_y - 4.0, 8.0, 8.0), Look::fill(INK_MUTED));
    }
}
