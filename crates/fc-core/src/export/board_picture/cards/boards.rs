//! Cards that hold or open boards: board cards and shortcuts, free walls, zones, design frames and previews.

use super::{line, plate};
use crate::export::board_picture::Context;
use crate::export::board_picture::look::{
    BODY, BODY_LINE, BORDER, CANVAS, CARD_RADIUS, GAP, INK, INK_MUTED, PADDING, PLACEHOLDER, SMALL, SMALL_LINE,
    TILE_RADIUS, WHITE,
};
use crate::export::board_picture::svg::{Anchor, Area, Font, Look, Svg};
use crate::export::board_picture::text::{MEDIUM, REGULAR, SEMIBOLD};
use crate::kinds::Zone;
use crate::kinds::free_wall::{FreeWall, HeaderStyle};
use crate::math::v2;
use crate::model::{Item, Rgba};
use crate::workspace::{BoardId, BoardKind};

/// Height under a board card's tile for its name and its summary (world units).
const BOARD_ROW: f32 = 44.0;
/// Inset of the tile from the card's edges (world units).
const TILE_INSET: f32 = 8.0;
/// The mini cards drawn on a tile, as shares of the tile's smaller side, and how far the back one is shifted.
const TILE_GLYPH_SHARE: f32 = 0.45;
const TILE_GLYPH_STEP: f32 = 0.18;
/// Height of a free wall's header (world units) and the bar before its title.
const FREE_WALL_HEADER: f32 = 36.0;
const HEADER_BAR: f32 = 4.0;
// ponytail: a tile grey of my own (#EBEBEB, the app's bg/section) with three mini cards; the app draws the board's
// icon on its colour, or a thumbnail of its cards.
const TILE_GREY: Rgba = Rgba::rgb(0xEB, 0xEB, 0xEB);

/// A board card: a tile, then the board's name and what it holds, centred under it.
pub(super) fn board(context: &Context<'_>, svg: &mut Svg, board: BoardId, area: Area) {
    board_tile(context, svg, board, area, false);
}

/// A shortcut to a board that lives elsewhere: the same card with a link mark on its tile.
pub(super) fn board_shortcut(context: &Context<'_>, svg: &mut Svg, board: BoardId, area: Area) {
    board_tile(context, svg, board, area, true);
}

fn board_tile(context: &Context<'_>, svg: &mut Svg, board: BoardId, area: Area, is_shortcut: bool) {
    let fact = context.plan.facts.boards.get(&board);
    let tile = Area::new(
        TILE_INSET,
        TILE_INSET,
        area.w - TILE_INSET * 2.0,
        (area.h - BOARD_ROW - TILE_INSET).max(0.0),
    );
    svg.rect(
        tile,
        TILE_RADIUS,
        Look::fill(if fact.is_some() { TILE_GREY } else { PLACEHOLDER }),
    );
    let side = tile.w.min(tile.h) * TILE_GLYPH_SHARE;
    let center = tile.center();
    for offset in [side * TILE_GLYPH_STEP, 0.0] {
        let card = Area::new(
            center.x - side * 0.5 + offset,
            center.y - side * 0.4 - offset,
            side,
            side * 0.8,
        );
        svg.rect(card, 3.0, Look::fill(WHITE).stroked(BORDER, 1.0));
    }
    if is_shortcut {
        let badge = Area::new(tile.x + GAP, tile.y + GAP, 20.0, 20.0);
        svg.ellipse(badge, Look::fill(WHITE).stroked(BORDER, 1.0));
        let arrow = [v2(badge.x + 6.0, badge.y + 14.0), v2(badge.x + 14.0, badge.y + 6.0)];
        svg.polyline(&arrow, false, Look::outline(INK_MUTED, 1.5));
        svg.polyline(
            &[
                v2(badge.x + 8.0, badge.y + 6.0),
                v2(badge.x + 14.0, badge.y + 6.0),
                v2(badge.x + 14.0, badge.y + 12.0),
            ],
            false,
            Look::outline(INK_MUTED, 1.5),
        );
    }
    let middle = area.w * 0.5;
    let width = area.w - TILE_INSET * 2.0;
    let (name, summary, name_color) = match fact {
        Some(fact) => (fact.name.as_str(), summary_of(fact), INK),
        None => ("Board not found", String::new(), INK_MUTED),
    };
    let row_top = area.h - BOARD_ROW;
    let name_font = Font::new(BODY, SEMIBOLD, name_color).anchored(Anchor::Middle);
    line(
        context,
        svg,
        (middle, row_top + (BOARD_ROW * 0.5 - BODY_LINE) * 0.5 + GAP * 0.25),
        width,
        name,
        &name_font,
    );
    let summary_font = Font::new(SMALL, REGULAR, INK_MUTED).anchored(Anchor::Middle);
    line(
        context,
        svg,
        (middle, row_top + BOARD_ROW * 0.5 + GAP * 0.1),
        width,
        &summary,
        &summary_font,
    );
}

/// The line under a board's name: what it holds, or that it opens in Design.
fn summary_of(fact: &crate::export::board_picture::BoardFact) -> String {
    if fact.kind == BoardKind::Design {
        "Open in Design".to_owned()
    } else {
        fact.summary.clone()
    }
}

/// A Design artboard: its fill and edge, with its name above it. What is inside is drawn by its own cards.
pub(super) fn frame(context: &Context<'_>, svg: &mut Svg, item: &Item, area: Area) {
    let style = &item.style;
    let fill = if style.fill.0[3] == 0 { WHITE } else { style.fill };
    let look = if style.stroke_width > 0.0 {
        Look::fill(fill).stroked(style.stroke, style.stroke_width)
    } else {
        Look::fill(fill)
    };
    svg.rect(area, 0.0, look);
    if !item.name.is_empty() {
        line(
            context,
            svg,
            (0.0, -SMALL_LINE - 2.0),
            area.w,
            &item.name,
            &Font::new(SMALL, MEDIUM, INK_MUTED),
        );
    }
}

/// A free wall: its body, and its title in the header style the wall has. The cards inside are drawn by themselves.
pub(super) fn free_wall(context: &Context<'_>, svg: &mut Svg, item: &Item, wall: &FreeWall, area: Area) {
    let style = &item.style;
    let outline = if style.stroke_width > 0.0 {
        Look::fill(style.fill).stroked(style.stroke, style.stroke_width.min(2.0))
    } else {
        Look::fill(style.fill).stroked(BORDER, 1.0)
    };
    svg.rect(area, CARD_RADIUS, outline);
    let header = Area::new(0.0, 0.0, area.w, FREE_WALL_HEADER.min(area.h));
    let accent = wall.header_color.unwrap_or(INK_MUTED);
    let mut title_left = PADDING;
    match wall.header {
        HeaderStyle::Bar => {
            svg.rect(
                Area::new(PADDING, (header.h - BODY_LINE) * 0.5, HEADER_BAR, BODY_LINE),
                HEADER_BAR * 0.5,
                Look::fill(accent),
            );
            title_left += HEADER_BAR + GAP;
        }
        HeaderStyle::Underline => svg.line(v2(0.0, header.h), v2(area.w, header.h), accent, 2.0, None),
        HeaderStyle::Filled => svg.rect(header, CARD_RADIUS, Look::fill(wall.header_color.unwrap_or(CANVAS))),
        HeaderStyle::Plain => {}
    }
    let title = if wall.title.trim().is_empty() {
        "Untitled wall"
    } else {
        wall.title.as_str()
    };
    let color = if wall.title.trim().is_empty() { INK_MUTED } else { INK };
    line(
        context,
        svg,
        (title_left, (header.h - BODY_LINE) * 0.5),
        area.w - title_left - PADDING,
        title,
        &Font::new(BODY, SEMIBOLD, color),
    );
}

/// A zone: a dashed outline round an area, with its name in the corner (the slide it makes when presenting).
pub(super) fn zone(context: &Context<'_>, svg: &mut Svg, zone: &Zone, area: Area) {
    svg.rect(area, CARD_RADIUS, Look::outline(INK_MUTED, 1.5).dashed(3.0));
    let title = if zone.title.trim().is_empty() {
        "Zone"
    } else {
        zone.title.as_str()
    };
    line(
        context,
        svg,
        (PADDING, GAP),
        area.w - PADDING * 2.0,
        title,
        &Font::new(SMALL, MEDIUM, INK_MUTED),
    );
}

/// A design frame's preview on a Draft board: a framed box with the frame's name. Its picture lives in the design
/// space, which `design_render` draws.
pub(super) fn frame_preview(context: &Context<'_>, svg: &mut Svg, item: &Item, area: Area) {
    plate(svg, area, WHITE);
    let picture = Area::new(
        TILE_INSET,
        TILE_INSET,
        area.w - TILE_INSET * 2.0,
        (area.h - BOARD_ROW).max(0.0),
    );
    svg.rect(picture, CARD_RADIUS * 0.5, Look::fill(CANVAS));
    let frame = picture.inset(picture.w.min(picture.h) * 0.25);
    svg.rect(frame, 2.0, Look::outline(INK_MUTED, 1.5));
    let middle = area.w * 0.5;
    let name = if item.name.is_empty() {
        "Frame"
    } else {
        item.name.as_str()
    };
    let font = Font::new(BODY, SEMIBOLD, INK).anchored(Anchor::Middle);
    line(
        context,
        svg,
        (middle, area.h - BOARD_ROW + GAP * 0.5),
        area.w - TILE_INSET * 2.0,
        name,
        &font,
    );
    let meta = Font::new(SMALL, REGULAR, INK_MUTED).anchored(Anchor::Middle);
    line(
        context,
        svg,
        (middle, area.h - BOARD_ROW * 0.5 + GAP * 0.25),
        area.w - TILE_INSET * 2.0,
        "Design frame",
        &meta,
    );
}
