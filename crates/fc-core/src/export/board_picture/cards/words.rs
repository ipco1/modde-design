//! Cards made of words: notes, text labels, scenes, pages, walls and guide steps.

use super::{line, paragraph, plate, rich, style_on};
use crate::color::palette;
use crate::export::board_picture::PictureKind;
use crate::export::board_picture::look::{
    BODY, BODY_LINE, BORDER, CANVAS, CARD_RADIUS, DONE_GREEN, GAP, INK, INK_MUTED, PADDING, SMALL, SMALL_LINE, WALL_BODY,
    WHITE,
};
use crate::export::board_picture::svg::{Anchor, Area, Font, Look, Svg};
use crate::export::board_picture::text::{self, MEDIUM, REGULAR, SEMIBOLD};
use crate::export::board_picture::{Context, fit};
use crate::kinds::{GuideStep, Page};
use crate::model::{Item, WALL_DEFAULT_FILL};
use crate::richtext;
use crate::wall;

/// A note's words, on its colour (or on nothing when the note is transparent). The note was sized to its words
/// before the picture was planned, so the footer of label chips has its room under them.
pub(super) fn note(context: &Context<'_>, svg: &mut Svg, item: &Item, source: &str, area: Area) {
    let style = &item.style;
    let is_transparent = style.fill.0[3] == 0;
    if !is_transparent {
        plate(svg, area, style.fill);
    }
    let footer = fit::footer_height(item);
    let inner = area.inset(PADDING);
    let inner = Area {
        h: (inner.h - footer).max(0.0),
        ..inner
    };
    let surface = if is_transparent { CANVAS } else { style.fill };
    rich(context, svg, source, inner, &style_on(BODY, style.text_color, surface));
}

/// A heading or free text: its words on nothing, in the label's own size, weight and family. It hugs its words, so
/// its lines are only the ones the text breaks itself.
pub(super) fn text_label(context: &Context<'_>, svg: &mut Svg, item: &Item, source: &str, size: f32, area: Area) {
    if !context.shows_text(size) {
        return;
    }
    let typeface = item.typeface.as_ref();
    let family = typeface.and_then(|typeface| typeface.family.as_deref());
    let weight = typeface.map_or(SEMIBOLD, |typeface| typeface.weight);
    let font = Font::new(size, weight, item.style.text_color).family(family);
    let line_height = size * 1.43;
    let words = richtext::plain_text(text::capped(source));
    for (index, written) in words.lines().take(MAX_LABEL_LINES).enumerate() {
        let top = area.y + line_height * index as f32;
        svg.text(area.x, text::baseline(top, line_height, size), written, &font);
    }
}

/// Most lines of a text label the picture writes.
const MAX_LABEL_LINES: usize = 50;

/// A Storyflow scene: a title over its body, on the card's own colours.
pub(super) fn scene(context: &Context<'_>, svg: &mut Svg, item: &Item, words: (&str, &str), area: Area) {
    let (title, body) = words;
    let style = &item.style;
    let outline = if style.stroke_width > 0.0 {
        Look::fill(style.fill).stroked(style.stroke, style.stroke_width)
    } else {
        Look::fill(style.fill)
    };
    svg.rect(area, CARD_RADIUS, outline);
    let inner = area.inset(PADDING);
    let font = Font::new(BODY, SEMIBOLD, style.text_color);
    line(context, svg, (inner.x, inner.y), inner.w, title, &font);
    let rest = Area::new(
        inner.x,
        inner.y + BODY_LINE + GAP * 0.5,
        inner.w,
        inner.h - BODY_LINE - GAP * 0.5,
    );
    let muted = palette::mix(style.text_color, style.fill, 0.2);
    paragraph(
        context,
        svg,
        rest,
        &richtext::plain_text(text::capped(body)),
        &Font::new(SMALL, REGULAR, muted),
        SMALL_LINE,
    );
}

/// A page: its cover, its title and the start of its text, with the word count under it.
pub(super) fn page(context: &Context<'_>, svg: &mut Svg, item: &Item, page: &Page, area: Area) {
    let fill = if item.style.fill.0[3] == 0 {
        WHITE
    } else {
        item.style.fill
    };
    plate(svg, area, fill);
    let mut top = 0.0;
    if let Some(cover) = &page.cover
        && let Some(uri) = context.picture(cover, PictureKind::Still)
    {
        let height = (area.h * 0.4).min(PAGE_COVER_MAX);
        svg.picture(Area::new(0.0, 0.0, area.w, height), CARD_RADIUS, uri);
        top = height;
    }
    let inner = Area::new(
        PADDING,
        top + PADDING,
        area.w - PADDING * 2.0,
        area.h - top - PADDING * 2.0,
    );
    let title = if page.title.trim().is_empty() {
        "Untitled page"
    } else {
        page.title.as_str()
    };
    let color = if page.title.trim().is_empty() {
        INK_MUTED
    } else {
        item.style.text_color
    };
    line(
        context,
        svg,
        (inner.x, inner.y),
        inner.w,
        title,
        &Font::new(BODY, SEMIBOLD, color),
    );
    let footer = SMALL_LINE;
    let preview = Area::new(
        inner.x,
        inner.y + BODY_LINE + GAP * 0.5,
        inner.w,
        inner.h - BODY_LINE - GAP * 0.5 - footer,
    );
    rich(
        context,
        svg,
        &page.content,
        preview,
        &style_on(SMALL, item.style.text_color, fill),
    );
    // A page of megabytes is not parsed whole for a count the card shows in small print.
    let words = if page.content.len() <= WORD_COUNT_LIMIT {
        page.word_count()
    } else {
        0
    };
    if words > 0 && inner.h > BODY_LINE + footer * 2.0 {
        let count = format!("{words} {}", if words == 1 { "word" } else { "words" });
        line(
            context,
            svg,
            (inner.x, inner.bottom() - footer),
            inner.w,
            &count,
            &Font::new(SMALL, REGULAR, INK_MUTED),
        );
    }
}

/// Tallest a page's cover is drawn (world units).
const PAGE_COVER_MAX: f32 = 96.0;
/// Longest page content (bytes) the card counts the words of.
const WORD_COUNT_LIMIT: usize = 200_000;

/// A wall: its body, its title and how many cards it stacks, and a dashed slot while it is empty.
pub(super) fn wall(context: &Context<'_>, svg: &mut Svg, item: &Item, title: &str, area: Area) {
    let style = &item.style;
    let has_theme_look = style.fill == WALL_DEFAULT_FILL;
    let (body, edge) = if has_theme_look {
        (WALL_BODY, BORDER)
    } else {
        (style.fill, style.stroke)
    };
    svg.rect(area, CARD_RADIUS, Look::fill(body).stroked(edge, 1.0));
    let count = context.plan.wall_counts.get(&item.id).copied().unwrap_or(0);
    let ink = palette::readable(INK, body);
    let muted = palette::readable(INK_MUTED, body);
    let header_top = (wall::HEADER - BODY_LINE) * 0.5;
    let count_text = count.to_string();
    let count_width = text::width_of(&count_text, SMALL, REGULAR, None);
    let count_font = Font::new(SMALL, REGULAR, muted).anchored(Anchor::End);
    line(
        context,
        svg,
        (area.right() - PADDING, (wall::HEADER - SMALL_LINE) * 0.5),
        count_width + 1.0,
        &count_text,
        &count_font,
    );
    let room = area.w - PADDING * 2.0 - count_width - GAP;
    let (shown, color) = if title.trim().is_empty() {
        ("Untitled", muted)
    } else {
        (title, ink)
    };
    line(
        context,
        svg,
        (PADDING, header_top),
        room,
        shown,
        &Font::new(BODY, SEMIBOLD, color),
    );
    if count == 0 && area.h > wall::HEADER + EMPTY_SLOT_HEIGHT {
        let slot = Area::new(PADDING * 0.8, wall::HEADER, area.w - PADDING * 1.6, EMPTY_SLOT_HEIGHT);
        svg.rect(slot, CARD_RADIUS, Look::outline(muted, 1.0).dashed(3.0));
        let hint = Font::new(SMALL, REGULAR, muted).anchored(Anchor::Middle);
        line(
            context,
            svg,
            (slot.center().x, slot.y + (slot.h - SMALL_LINE) * 0.5),
            slot.w - GAP * 2.0,
            "Drag cards here",
            &hint,
        );
    }
}

/// Height of an empty wall's drop slot (world units).
const EMPTY_SLOT_HEIGHT: f32 = 32.0;

/// One step of a guide: its place in the guide, its title, subtitle and the start of the user's work, with a tick
/// once the step is done.
pub(super) fn guide_step(context: &Context<'_>, svg: &mut Svg, step: &GuideStep, area: Area) {
    plate(svg, area, WHITE);
    let inner = area.inset(PADDING);
    let place = if step.guide_name.is_empty() {
        format!("Step {}", step.number)
    } else {
        format!("Step {} · {}", step.number, step.guide_name)
    };
    let tick_room = if step.is_done { GUIDE_TICK + GAP } else { 0.0 };
    line(
        context,
        svg,
        (inner.x, inner.y),
        inner.w - tick_room,
        &place,
        &Font::new(SMALL, MEDIUM, INK_MUTED),
    );
    if step.is_done {
        let tick = Area::new(inner.right() - GUIDE_TICK, inner.y, GUIDE_TICK, GUIDE_TICK);
        svg.ellipse(tick, Look::fill(DONE_GREEN));
        let (left, middle) = (tick.x + 4.0, tick.y + GUIDE_TICK * 0.5);
        let points = [
            crate::math::v2(left, middle),
            crate::math::v2(left + 3.0, middle + 3.0),
            crate::math::v2(left + 8.0, middle - 3.0),
        ];
        svg.polyline(&points, false, Look::outline(WHITE, 1.5));
    }
    let title_top = inner.y + SMALL_LINE + GAP * 0.5;
    let title = if step.front.title.trim().is_empty() {
        "Untitled step"
    } else {
        step.front.title.as_str()
    };
    line(
        context,
        svg,
        (inner.x, title_top),
        inner.w,
        title,
        &Font::new(BODY, SEMIBOLD, INK),
    );
    let mut next = title_top + BODY_LINE;
    if !step.front.subtitle.trim().is_empty() {
        line(
            context,
            svg,
            (inner.x, next),
            inner.w,
            &step.front.subtitle,
            &Font::new(SMALL, REGULAR, INK_MUTED),
        );
        next += SMALL_LINE;
    }
    let work = Area::new(inner.x, next + GAP * 0.5, inner.w, inner.bottom() - next - GAP * 0.5);
    rich(context, svg, &step.front.content, work, &style_on(SMALL, INK, WHITE));
}

/// Side of a done step's tick disc (world units).
const GUIDE_TICK: f32 = 16.0;
