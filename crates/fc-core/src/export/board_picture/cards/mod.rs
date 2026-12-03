//! One look per card kind, in the card's own space: its top-left corner is (0, 0) and its size is the item's. Each
//! group of kinds has a file: `words` (notes, text, pages, walls, guide steps), `media` (images, videos, links,
//! maps), `files` (files, image stacks, audio), `lists` (to-dos, tables, kanban boards, tickets), `data` (swatches,
//! font samples, comments), `boards` (board cards, free walls, zones, frames) and `shapes` (rectangles, paths,
//! strokes).
//!
//! The match in [`draw_item`] lists every kind, so a new `ItemKind` doesn't compile until it has a look here.

mod boards;
mod data;
mod files;
mod lists;
mod media;
mod shapes;
mod words;

use super::Context;
use super::look::{BODY_LINE, BORDER, DARK, INK, INK_MUTED, SCRIM, SMALL, WHITE};
use super::svg::{Anchor, Area, Font, Look, Svg, number};
use super::rich::{self, RichStyle};
use super::text::{self, MEDIUM};
use crate::color::palette::{self, Theme};
use crate::math::v2;
use crate::model::{Item, ItemKind, Rgba, Transform};
use std::fmt::Write;

pub(super) use media::pictures_of;

/// Size of the id tag a picture of "show ids" writes on a card (pixels), and its padding.
const ID_TAG_PX: f32 = 11.0;
const ID_TAG_PADDING_PX: f32 = 3.0;
/// Inset of a badge from the picture's corner (world units).
const BADGE_INSET: f32 = 8.0;
/// Label chips, as the app's footer draws them: size, text size, padding, gap, inset from the card's edges, and
/// the most chips written before "+N".
const CHIP_HEIGHT: f32 = 20.0;
const CHIP_TEXT: f32 = 11.0;
const CHIP_PADDING: f32 = 6.0;
const CHIP_GAP: f32 = 4.0;
const CHIP_INSET: f32 = 12.0;
const MAX_CHIPS: usize = 3;
/// How much of a label's colour tints its chip.
const CHIP_TINT: f32 = 0.25;

/// Draws one item where it is on the board, in its own group so rotation, scale and opacity apply to all of it.
pub(super) fn draw_item(context: &Context<'_>, svg: &mut Svg, item: &Item) {
    let size = item.transform.size;
    let area = Area::new(0.0, 0.0, size.x, size.y);
    svg.open(&group_attributes(&item.transform));
    match &item.kind {
        ItemKind::Note { text } => words::note(context, svg, item, text, area),
        ItemKind::Scene { title, body } => words::scene(context, svg, item, (title, body), area),
        ItemKind::Text { text, font_size } => words::text_label(context, svg, item, text, *font_size, area),
        ItemKind::Rect { radius } => shapes::rectangle(svg, item, *radius, area),
        ItemKind::Ellipse => shapes::ellipse(svg, item, area),
        ItemKind::Path { points, closed } => shapes::path(svg, item, points, *closed, area),
        ItemKind::Media { asset, media } => media::media(context, svg, item, (asset, *media), area),
        ItemKind::Wall { title } => words::wall(context, svg, item, title, area),
        ItemKind::BoardRef { board } => boards::board(context, svg, *board, area),
        ItemKind::BoardShortcut { board } => boards::board_shortcut(context, svg, *board, area),
        ItemKind::Page(page) => words::page(context, svg, item, page, area),
        ItemKind::Bookmark(bookmark) => media::bookmark(context, svg, item, bookmark, area),
        ItemKind::Map(place) => media::map(context, svg, place, area),
        ItemKind::File(file) => files::file(context, svg, file, area),
        ItemKind::ImageStack(stack) => files::image_stack(context, svg, stack, area),
        ItemKind::Swatch(swatch) => data::swatch(context, svg, swatch, area),
        ItemKind::Font(sample) => data::font(context, svg, sample, area),
        ItemKind::Todo(list) => lists::todo(context, svg, list, area),
        ItemKind::Table(table) => lists::table(context, svg, table, area),
        ItemKind::Kanban(kanban) => lists::kanban(context, svg, kanban, area),
        ItemKind::Ticket(ticket) => lists::ticket(context, svg, ticket, area),
        ItemKind::Drawing(drawing) => shapes::drawing(svg, drawing, area),
        ItemKind::Comment(thread) => data::comment(context, svg, thread, area),
        ItemKind::Audio(audio) => files::audio(context, svg, audio, area),
        ItemKind::GuideStep(step) => words::guide_step(context, svg, step, area),
        ItemKind::Frame(_) => boards::frame(context, svg, item, area),
        ItemKind::FreeWall(wall) => boards::free_wall(context, svg, item, wall, area),
        ItemKind::Zone(zone) => boards::zone(context, svg, zone, area),
        ItemKind::Polygon(polygon) => shapes::polygon(svg, item, polygon, area),
        ItemKind::Group(_) => {}
        ItemKind::Icon(icon) => shapes::icon(context, svg, item, &icon.name, area),
        ItemKind::FramePreview(_) => boards::frame_preview(context, svg, item, area),
    }
    label_chips(context, svg, item, area);
    svg.close();
}

/// The attributes that put an item's local space (top-left at 0, 0) where the item is: its position, rotation and
/// scale, and its opacity.
fn group_attributes(transform: &Transform) -> String {
    let size = transform.size;
    let is_plain = transform.rotation == 0.0 && transform.scale == 1.0;
    let mut attributes = String::new();
    if is_plain {
        let corner = transform.pos - size * 0.5;
        let _ = write!(
            attributes,
            r#"transform="translate({} {})""#,
            number(corner.x),
            number(corner.y)
        );
    } else {
        let _ = write!(
            attributes,
            r#"transform="translate({} {}) rotate({}) scale({}) translate({} {})""#,
            number(transform.pos.x),
            number(transform.pos.y),
            number(transform.rotation.to_degrees()),
            number(transform.scale),
            number(-size.x * 0.5),
            number(-size.y * 0.5),
        );
    }
    if transform.opacity < 1.0 {
        let _ = write!(
            attributes,
            r#" opacity="{}""#,
            number(transform.opacity.clamp(0.0, 1.0))
        );
    }
    attributes
}

/// The small tag with an item's id at its top-left corner, in the board's own space so it stays the same size on
/// screen however the picture is scaled.
pub(super) fn draw_id_tag(context: &Context<'_>, svg: &mut Svg, item: &Item) {
    let corner = item.transform.aabb().min;
    let unit = 1.0 / context.scale;
    let text = item.id.to_string();
    let size = ID_TAG_PX * unit;
    let padding = ID_TAG_PADDING_PX * unit;
    let width = text::width_of(&text, size, MEDIUM, None) + padding * 2.0;
    let height = size + padding * 2.0;
    let tag = Area::new(corner.x, corner.y, width, height);
    svg.rect(tag, height * 0.25, Look::fill(DARK));
    let font = Font::new(size, MEDIUM, WHITE);
    svg.text(corner.x + padding, text::baseline(corner.y, height, size), &text, &font);
}

/// The item's label chips along its bottom edge, as the app's footer draws them: the label's colour tinted onto
/// white, its name in that colour moved until it reads, and "+N" for labels past the third.
fn label_chips(context: &Context<'_>, svg: &mut Svg, item: &Item, area: Area) {
    if item.labels.is_empty() || !context.shows_text(CHIP_TEXT) {
        return;
    }
    let facts = &context.plan.facts;
    let top = area.bottom() - CHIP_INSET - CHIP_HEIGHT;
    let right = area.right() - CHIP_INSET;
    let mut left = area.x + CHIP_INSET;
    for id in item.labels.iter().take(MAX_CHIPS) {
        let Some(label) = facts.labels.iter().find(|label| label.id == *id) else {
            continue;
        };
        let ink = label.color.fill(Theme::Light, &facts.colors);
        let fill = palette::mix(WHITE, ink, CHIP_TINT);
        let room = right - left - CHIP_PADDING * 2.0;
        if room < CHIP_TEXT {
            break;
        }
        let words = text::cut(&label.name, CHIP_TEXT, MEDIUM, None, room);
        let width = text::width_of(&words, CHIP_TEXT, MEDIUM, None) + CHIP_PADDING * 2.0;
        svg.rect(
            Area::new(left, top, width, CHIP_HEIGHT),
            CHIP_HEIGHT * 0.25,
            Look::fill(fill),
        );
        let font = Font::new(CHIP_TEXT, MEDIUM, palette::readable(ink, fill));
        svg.text(
            left + CHIP_PADDING,
            text::baseline(top, CHIP_HEIGHT, CHIP_TEXT),
            &words,
            &font,
        );
        left += width + CHIP_GAP;
    }
    let hidden = item.labels.len().saturating_sub(MAX_CHIPS);
    if hidden > 0 && right - left >= CHIP_HEIGHT {
        let font = Font::new(CHIP_TEXT, MEDIUM, INK_MUTED);
        svg.text(
            left,
            text::baseline(top, CHIP_HEIGHT, CHIP_TEXT),
            &format!("+{hidden}"),
            &font,
        );
    }
}

// ----------------------------------------------------------------------------------------------- shared pieces

/// A card's white plate with its hairline.
fn plate(svg: &mut Svg, area: Area, fill: Rgba) {
    svg.rect(area, super::look::CARD_RADIUS, Look::fill(fill).stroked(BORDER, 1.0));
}

/// One line of words cut to `width`, in a line box whose top is `at_y`.
fn line(context: &Context<'_>, svg: &mut Svg, at: (f32, f32), width: f32, words: &str, font: &Font<'_>) {
    if !context.shows_text(font.size) || width <= 0.0 {
        return;
    }
    let (x, top) = at;
    let height = (font.size * 1.43).max(font.size + 4.0);
    let shown = text::cut(words, font.size, font.weight, font.family, width);
    svg.text(x, text::baseline(top, height, font.size), &shown, font);
}

/// Wrapped words in `area`: as many lines as fit its height, the last one ending with "…" when more would follow.
/// Returns the y just under the last line written.
fn paragraph(context: &Context<'_>, svg: &mut Svg, area: Area, words: &str, font: &Font<'_>, line_height: f32) -> f32 {
    if !context.shows_text(font.size) || area.w <= 0.0 {
        return area.y;
    }
    let lines = text::wrap(words, font.size, font.weight, font.family, area.w);
    let fitting = (area.h / line_height).floor().max(0.0) as usize;
    let count = lines.len().min(fitting);
    for (index, written) in lines.iter().take(count).enumerate() {
        let is_cut = index + 1 == count && lines.len() > count;
        let shown = if is_cut {
            text::ending_in_ellipsis(written, font.size, font.weight, font.family, area.w)
        } else {
            written.clone()
        };
        let top = area.y + line_height * index as f32;
        svg.text(area.x, text::baseline(top, line_height, font.size), &shown, font);
    }
    area.y + line_height * count as f32
}

/// Rich text in `area`, cut at its bottom edge.
fn rich(context: &Context<'_>, svg: &mut Svg, source: &str, area: Area, style: &RichStyle) {
    if !context.shows_text(style.size) || area.w <= 0.0 || area.h <= 0.0 {
        return;
    }
    let rows = rich::layout(source, area.w, style);
    rich::draw_rows(
        svg,
        &rows,
        v2(area.x, area.y),
        area.w,
        area.bottom(),
        context.smallest_text(),
    );
}

/// The colour for secondary text on `fill`: the text colour moved toward the fill, as the app does for quotes and
/// ticked tasks.
fn muted_on(text_color: Rgba, fill: Rgba) -> Rgba {
    let faded = palette::mix(text_color, fill, 0.3);
    palette::readable(faded, fill)
}

/// A rich text style for `text_color` on `fill`: the default grey for the default ink, a faded text colour else.
fn style_on(size: f32, text_color: Rgba, fill: Rgba) -> RichStyle {
    let muted = if text_color == INK {
        INK_MUTED
    } else {
        muted_on(text_color, fill)
    };
    RichStyle {
        size,
        weight: text::REGULAR,
        color: text_color,
        muted,
    }
}

/// A grey box where a picture should be, with a short message in the middle.
fn placeholder(context: &Context<'_>, svg: &mut Svg, area: Area, radius: f32, message: &str) {
    svg.rect(area, radius, Look::fill(super::look::PLACEHOLDER));
    if area.h < BODY_LINE * 2.0 || !context.shows_text(SMALL) {
        return;
    }
    let font = Font::new(SMALL, MEDIUM, INK_MUTED).anchored(Anchor::Middle);
    let center = area.center();
    let shown = text::cut(message, SMALL, MEDIUM, None, area.w - 16.0);
    svg.text(
        center.x,
        text::baseline(center.y - BODY_LINE * 0.5, BODY_LINE, SMALL),
        &shown,
        &font,
    );
}

/// A small dark pill with white words over a picture ("GIF"), at `at`. Returns its width.
fn badge(svg: &mut Svg, at: (f32, f32), words: &str) -> f32 {
    const HEIGHT: f32 = 20.0;
    const PADDING: f32 = 6.0;
    const TEXT: f32 = 11.0;
    let width = text::width_of(words, TEXT, MEDIUM, None) + PADDING * 2.0;
    svg.rect(
        Area::new(at.0, at.1, width, HEIGHT),
        HEIGHT * 0.5,
        Look::fill(SCRIM),
    );
    svg.text(
        at.0 + PADDING,
        text::baseline(at.1, HEIGHT, TEXT),
        words,
        &Font::new(TEXT, MEDIUM, WHITE),
    );
    width
}

/// A play triangle in a dark disc, centred in `area`: what a video's card shows while it isn't playing.
fn play_disc(svg: &mut Svg, area: Area) {
    let center = area.center();
    let radius = (area.w.min(area.h) * 0.2).clamp(8.0, 20.0);
    svg.ellipse(
        Area::new(center.x - radius, center.y - radius, radius * 2.0, radius * 2.0),
        Look::fill(SCRIM),
    );
    let half = radius * 0.45;
    let triangle = [
        v2(center.x - half * 0.6, center.y - half),
        v2(center.x - half * 0.6, center.y + half),
        v2(center.x + half, center.y),
    ];
    svg.polyline(&triangle, true, Look::fill(WHITE));
}

/// How a file's size reads: "812 B", "4.2 KB", "1.3 MB".
fn bytes_text(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let size = bytes as f64;
    if size < KB {
        return format!("{bytes} B");
    }
    if size < KB * KB {
        return format!("{:.1} KB", size / KB);
    }
    if size < KB * KB * KB {
        return format!("{:.1} MB", size / (KB * KB));
    }
    format!("{:.1} GB", size / (KB * KB * KB))
}
