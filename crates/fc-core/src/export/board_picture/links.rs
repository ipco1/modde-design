//! The board's links in the picture: lines and arrows between the cards' edges (or free points), routed as the app
//! routes them (`crate::link::route`), with their dash, width, colour, arrowheads and label. They go behind the
//! cards, as in the app.

use super::Context;
use super::look::{BODY_LINE, INK_MUTED, SMALL, WHITE};
use super::svg::{Anchor, Area, Font, Look, Svg};
use super::text::{self, MEDIUM};
use crate::color::palette::Theme;
use crate::link::route::{self, Place};
use crate::link::{Arrowhead, Endpoint, LineStyle, Link};
use crate::math::{V2, v2};
use crate::model::{Id, Item};
use std::collections::{HashMap, HashSet};

/// Arrowhead length per unit of line width, and its smallest length on screen (pixels).
const HEAD_PER_WIDTH: f32 = 4.0;
const MIN_HEAD_PX: f32 = 9.0;
/// A line is never thinner than this on screen (pixels), so it stays visible zoomed out.
const MIN_WIDTH_PX: f32 = 1.0;
/// Half the opening of an arrow's chevron, as a share of its length.
const CHEVRON_SPREAD: f32 = 0.55;
/// A label is cut at this width (world units).
const MAX_LABEL_WIDTH: f32 = 240.0;
/// Room around a label's words on its white backing (world units).
const LABEL_PADDING: f32 = 4.0;
/// Dash lengths in units of the line's width.
const DASH: f32 = 4.0;
const DOT: f32 = 1.0;

pub(super) fn draw(context: &Context<'_>, svg: &mut Svg) {
    let plan = context.plan;
    if plan.doc.links.is_empty() {
        return;
    }
    let items: HashMap<Id, &Item> = plan.doc.items.iter().map(|item| (item.id, item)).collect();
    let drawn: HashSet<Id> = plan.drawn.iter().map(|index| plan.doc.items[*index].id).collect();
    let is_limited = plan.options.items.is_some();
    let place = |end: &Endpoint| place_of(end, &items, &drawn, is_limited);
    for link in &plan.doc.links {
        let (Some(from), Some(to)) = (place(&link.from), place(&link.to)) else {
            continue;
        };
        let path = route::route(link, from, to);
        let Some(bounds) = route::bounds(&path) else { continue };
        if !plan.area.intersects(&bounds) {
            continue;
        }
        draw_link(context, svg, link, &path);
    }
}

/// Where a link end is: on its item, when that item is on the board (and in the picture, for a picture of some
/// items), or at its free point.
fn place_of(end: &Endpoint, items: &HashMap<Id, &Item>, drawn: &HashSet<Id>, is_limited: bool) -> Option<Place> {
    match end {
        Endpoint::Point { point } => (point.x.is_finite() && point.y.is_finite()).then_some(Place::Point(*point)),
        Endpoint::Item { item, anchor } => {
            let found = items.get(item)?;
            if found.is_hidden || (is_limited && !drawn.contains(item)) {
                return None;
            }
            Some(Place::Item {
                transform: found.transform,
                anchor: *anchor,
            })
        }
    }
}

fn draw_link(context: &Context<'_>, svg: &mut Svg, link: &Link, path: &[V2]) {
    let facts = &context.plan.facts;
    let color = link
        .color
        .map_or(INK_MUTED, |color| color.fill(Theme::Light, &facts.colors));
    let width = link.width.max(MIN_WIDTH_PX / context.scale);
    let dash = match link.style {
        LineStyle::Solid => None,
        LineStyle::Dashed => Some(DASH),
        LineStyle::Dotted => Some(DOT),
    };
    let look = Look::outline(color, width);
    let look = if let Some(dash) = dash { look.dashed(dash) } else { look };
    svg.polyline(path, false, look);
    let head = (width * HEAD_PER_WIDTH).max(MIN_HEAD_PX / context.scale);
    if let [first, second, ..] = path {
        draw_head(svg, link.start_head, *first, *first - *second, head, color, width);
    }
    if let [.., before, last] = path {
        draw_head(svg, link.end_head, *last, *last - *before, head, color, width);
    }
    if !link.label.trim().is_empty() && context.shows_text(SMALL) {
        draw_label(svg, route::halfway(path).0, &link.label);
    }
}

/// An arrowhead at `tip`, pointing along `direction`.
fn draw_head(
    svg: &mut Svg,
    head: Arrowhead,
    tip: V2,
    direction: V2,
    length: f32,
    color: crate::model::Rgba,
    width: f32,
) {
    let size = direction.length();
    if size <= f32::EPSILON {
        return;
    }
    let forward = direction * (1.0 / size);
    let side = v2(-forward.y, forward.x);
    let back = tip - forward * length;
    match head {
        Arrowhead::None => {}
        Arrowhead::Arrow => {
            let wing = side * (length * CHEVRON_SPREAD);
            svg.polyline(&[back + wing, tip, back - wing], false, Look::outline(color, width));
        }
        Arrowhead::Dot => {
            let radius = length * 0.4;
            let center = tip - forward * radius;
            svg.ellipse(
                Area::new(center.x - radius, center.y - radius, radius * 2.0, radius * 2.0),
                Look::fill(color),
            );
        }
        Arrowhead::Diamond => {
            let middle = tip - forward * (length * 0.5);
            let reach = side * (length * 0.35);
            svg.polyline(&[tip, middle + reach, back, middle - reach], true, Look::fill(color));
        }
    }
}

/// A link's label on a white backing, centred on `at`.
fn draw_label(svg: &mut Svg, at: V2, label: &str) {
    let shown = text::cut(label, SMALL, MEDIUM, None, MAX_LABEL_WIDTH);
    let width = text::width_of(&shown, SMALL, MEDIUM, None) + LABEL_PADDING * 2.0;
    let height = BODY_LINE;
    let backing = Area::new(at.x - width * 0.5, at.y - height * 0.5, width, height);
    svg.rect(
        backing,
        LABEL_PADDING,
        Look::fill(WHITE).stroked(super::look::BORDER, 1.0),
    );
    let font = Font::new(SMALL, MEDIUM, INK_MUTED).anchored(Anchor::Middle);
    svg.text(at.x, text::baseline(backing.y, height, SMALL), &shown, &font);
}
