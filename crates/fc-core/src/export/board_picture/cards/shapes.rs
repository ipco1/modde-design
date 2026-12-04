//! Shapes and strokes: rectangles, ellipses, paths, polygons and stars, freehand drawings, and icons.

use super::line;
use crate::export::board_picture::Context;
use crate::export::board_picture::look::{BORDER, INK_MUTED, SMALL, WHITE};
use crate::export::board_picture::svg::{Anchor, Area, Font, Look, Svg, number};
use crate::export::board_picture::text::MEDIUM;
use crate::kinds::drawing::StrokeTool;
use crate::kinds::{Drawing, Polygon};
use crate::math::V2;
use crate::model::{Item, PathPoint, Rgba};

/// Opacity of a highlighter stroke, which is drawn under the pencil and lets what is below show.
const HIGHLIGHTER_ALPHA: u8 = 110;

/// How a shape is painted: its fill, and its stroke when it has a width.
fn look_of(item: &Item) -> Look {
    let style = &item.style;
    let look = if style.fill.0[3] == 0 {
        Look::default()
    } else {
        Look::fill(style.fill)
    };
    // ponytail: a board picture draws one stroke per shape, the top one; Design exports (SVG) draw the whole stack.
    match crate::paint::strokes(item).last() {
        Some(stroke) => look.stroked(stroke.color, stroke.width),
        None => look,
    }
}

pub(super) fn rectangle(svg: &mut Svg, item: &Item, radius: f32, area: Area) {
    svg.rect(area, radius, look_of(item));
}

pub(super) fn ellipse(svg: &mut Svg, item: &Item, area: Area) {
    svg.ellipse(area, look_of(item));
}

/// A pen path: its points are in the item's space, relative to its centre.
pub(super) fn path(svg: &mut Svg, item: &Item, points: &[PathPoint], is_closed: bool, area: Area) {
    if points.len() < 2 {
        return;
    }
    let center = area.center();
    svg.open(&format!(
        r#"transform="translate({} {})""#,
        number(center.x),
        number(center.y)
    ));
    svg.path(&crate::export::svg::path_data(points, is_closed), look_of(item));
    svg.close();
}

/// A polygon or star: its outline is in the item's space, relative to its centre.
pub(super) fn polygon(svg: &mut Svg, item: &Item, polygon: &Polygon, area: Area) {
    let center = area.center();
    let outline: Vec<V2> = polygon
        .outline(item.transform.size)
        .into_iter()
        .map(|point| point + center)
        .collect();
    svg.polyline(&outline, true, look_of(item));
}

/// Freehand strokes: their points are in the item's space, relative to its centre. The highlighter goes under the
/// pencil. A sketch card has its white frame.
pub(super) fn drawing(svg: &mut Svg, drawing: &Drawing, area: Area) {
    if drawing.has_frame {
        svg.rect(
            area,
            super::super::look::CARD_RADIUS,
            Look::fill(WHITE).stroked(BORDER, 1.0),
        );
    }
    let center = area.center();
    for tool in [StrokeTool::Highlighter, StrokeTool::Pencil] {
        for stroke in drawing.strokes.iter().filter(|stroke| stroke.tool == tool) {
            let points: Vec<V2> = stroke.points.iter().map(|point| point.pos() + center).collect();
            let color = if tool == StrokeTool::Highlighter {
                Rgba([
                    stroke.color.0[0],
                    stroke.color.0[1],
                    stroke.color.0[2],
                    HIGHLIGHTER_ALPHA.min(stroke.color.0[3]),
                ])
            } else {
                stroke.color
            };
            if let [only] = points.as_slice() {
                let radius = stroke.width * 0.5;
                svg.ellipse(
                    Area::new(only.x - radius, only.y - radius, stroke.width, stroke.width),
                    Look::fill(color),
                );
            } else {
                svg.polyline(&points, false, Look::outline(color, stroke.width));
            }
        }
    }
}

/// A Design icon: only its name, in a dotted box. The icon's drawing is a Phosphor glyph the picture doesn't carry.
pub(super) fn icon(context: &Context<'_>, svg: &mut Svg, item: &Item, name: &str, area: Area) {
    let color = if item.style.fill.0[3] == 0 {
        INK_MUTED
    } else {
        item.style.fill
    };
    svg.rect(area, 4.0, Look::outline(color, 1.0).dashed(2.0));
    let font = Font::new(SMALL, MEDIUM, color).anchored(Anchor::Middle);
    let center = area.center();
    line(
        context,
        svg,
        (center.x, center.y - SMALL * 0.7),
        area.w.max(SMALL * 6.0),
        name,
        &font,
    );
}
