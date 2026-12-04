//! Background blur (D7.5, CSS `backdrop-filter: blur()`): a shape that blurs what is behind it, for frosted glass.
//! SVG has no such filter, so the export draws the glass itself: a copy of the items behind the shape (the ones
//! earlier in `Document::items`, back to front, that reach it), blurred, and clipped to the shape's outline, written
//! right before the shape. The app draws the same layer as a picture under the shape (`media/glass.rs`).
//!
//! [`behind`] is cheap and does no file access, so the app can call it on the UI thread; [`Glass::layer`] does the
//! export of the items behind (and reads their images). A glass layer never has glass of its own inside it: a
//! frosted shape behind another is drawn sharp there.
//!
//! The copy is blurred past the shape's box by [`MARGIN_RADII`] times the radius, so the blur doesn't fade in at the
//! shape's edge. A frosted shape with an opacity below 1 blends its blur in the same way.

use super::{Framing, Shape, effect_reach, export_inner, is_hidden, num, opacity_attribute, transform_attribute};
use crate::kinds::frame;
use crate::math::{Aabb, v2};
use crate::model::{Document, Id, Item};
use crate::paint::EffectKind;
use std::collections::HashMap;
use std::fmt::Write;

/// How far past the shape's box the items behind are drawn, in blur radii: blur reaches about twice its `radius`
/// (a standard deviation of half the radius, as layer blur has).
pub const MARGIN_RADII: f32 = 2.0;
/// Most items one glass layer draws; the ones nearest the shape (the last behind it) are kept.
pub const MAX_BEHIND: usize = 500;

/// The radius (world units) of an item's background blur: the largest of its visible ones, `None` without one.
pub fn radius_of(item: &Item) -> Option<f32> {
    let paint = item.paint.as_ref()?;
    let radius = paint
        .visible_effects()
        .filter_map(|effect| match effect {
            EffectKind::BackgroundBlur { radius } => Some(*radius),
            EffectKind::DropShadow(_) | EffectKind::InnerShadow(_) | EffectKind::LayerBlur { .. } => None,
        })
        .fold(0.0, f32::max);
    (radius > 0.0).then_some(radius)
}

/// A frosted shape and what is behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct Glass {
    pub item: Item,
    pub radius: f32,
    /// The world box that is blurred: the shape's box plus room for the blur to fade in from outside it.
    pub area: Aabb,
    /// The items behind the shape that reach `area`, back to front.
    pub behind: Document,
}

/// What is behind `item` when it has a background blur. `parents` is the board's frame and group containment (as
/// the export builds it); `is_exported` says which items the picture may show (an export of one frame shows
/// only that frame's content).
pub fn behind(
    doc: &Document,
    parents: &HashMap<Id, Id>,
    item: &Item,
    is_exported: &dyn Fn(&Item) -> bool,
) -> Option<Glass> {
    let radius = radius_of(item)?;
    let bounds = item.transform.aabb();
    let margin = v2(radius * MARGIN_RADII, radius * MARGIN_RADII);
    let area = Aabb { min: bounds.min - margin, max: bounds.max + margin };
    let kept: Vec<Item> =
        reaching(doc, parents, item, area, is_exported)?.into_iter().map(|index| doc.items[index].clone()).collect();
    let behind = Document { items: kept, ..Document::default() };
    Some(Glass { item: item.clone(), radius, area, behind })
}

/// The indices in `doc.items` of the items behind `item` (earlier in draw order) that reach `area`, back to front,
/// at most [`MAX_BEHIND`] (the nearest ones are kept). Hidden items, the item's own content, and the ones
/// `is_exported` refuses are left out. `None` when `item` isn't on the board. Shared with `layer.rs` (blend modes).
pub(super) fn reaching(
    doc: &Document,
    parents: &HashMap<Id, Id>,
    item: &Item,
    area: Aabb,
    is_exported: &dyn Fn(&Item) -> bool,
) -> Option<Vec<usize>> {
    let index = doc.items.iter().position(|other| other.id == item.id)?;
    let mut kept: Vec<usize> = Vec::new();
    for (position, other) in doc.items[..index].iter().enumerate() {
        if !is_exported(other) || is_hidden(doc, parents, other) || frame::is_inside(parents, other.id, item.id) {
            continue;
        }
        let reach = effect_reach(other) + crate::paint::widest_stroke(other);
        let box_of_other = other.transform.aabb();
        let reaches = Aabb {
            min: box_of_other.min - v2(reach, reach),
            max: box_of_other.max + v2(reach, reach),
        };
        if reaches.intersects(&area) {
            kept.push(position);
        }
    }
    if kept.len() > MAX_BEHIND {
        kept.drain(..kept.len() - MAX_BEHIND);
    }
    Some(kept)
}

/// A glass layer drawn on its own: an SVG of the shape's box.
#[derive(Clone, Debug, PartialEq)]
pub struct GlassPicture {
    pub svg: String,
    /// The world box the picture covers: the frosted shape's box.
    pub bounds: Aabb,
}

impl Glass {
    /// The layer in world coordinates: the items behind, blurred, clipped to the shape. `None` when the shape can't
    /// be an outline (text, images, open paths), nothing is behind it, or what is behind has no SVG form.
    pub fn layer(&self, read_asset: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<String> {
        let shape = Shape::of(&self.item, read_asset).ok()?;
        let geometry = shape.geometry().filter(|_| shape.is_closed())?;
        let ids: Vec<Id> = self.behind.items.iter().map(|item| item.id).collect();
        if ids.is_empty() {
            return None;
        }
        let framing = Framing { area: Some(self.area), ..Framing::default() };
        let behind = export_inner(&self.behind, &ids, read_asset, framing, &HashMap::new(), false).ok()?;
        let content = content_of(&behind.svg)?;
        let id = self.item.id;
        let size = self.area.max - self.area.min;
        let mut layer = String::new();
        let _ = write!(
            layer,
            concat!(
                r#"<defs><clipPath id="fc-glass-clip-{id}">{geometry}{transform}/></clipPath>"#,
                r#"<filter id="fc-glass-blur-{id}" filterUnits="userSpaceOnUse" x="{x}" y="{y}""#,
                r#" width="{width}" height="{height}"><feGaussianBlur stdDeviation="{deviation}"/></filter></defs>"#,
                r#"<g{opacity} clip-path="url(#fc-glass-clip-{id})"><g filter="url(#fc-glass-blur-{id})">"#,
                "{content}</g></g>"
            ),
            id = id,
            geometry = geometry,
            transform = transform_attribute(&self.item.transform),
            x = num(self.area.min.x),
            y = num(self.area.min.y),
            width = num(size.x),
            height = num(size.y),
            deviation = num(self.radius * 0.5),
            opacity = opacity_attribute(self.item.transform.opacity),
            content = content,
        );
        Some(layer)
    }

    /// The layer as a picture of the shape's box, for the app to draw under the shape.
    pub fn picture(&self, read_asset: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<GlassPicture> {
        let layer = self.layer(read_asset)?;
        let bounds = self.item.transform.aabb();
        let size = bounds.max - bounds.min;
        let svg = format!(
            concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink""#,
                r#" width="{}" height="{}" viewBox="{} {} {} {}">{}</svg>"#
            ),
            num(size.x),
            num(size.y),
            num(bounds.min.x),
            num(bounds.min.y),
            num(size.x),
            num(size.y),
            layer,
        );
        Some(GlassPicture { svg, bounds })
    }
}

/// What is inside an SVG's root element.
fn content_of(svg: &str) -> Option<&str> {
    let start = svg.find('>')? + 1;
    let end = svg.rfind("</svg>")?;
    svg.get(start..end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v2;
    use crate::model::{ItemKind, Rgba};
    use crate::paint::{Effect, Fill, Paint};

    fn no_assets(_: &str) -> Option<Vec<u8>> {
        None
    }

    /// A red backdrop rectangle, then a frosted frame over its right half, then a shape on top of the frame.
    fn board() -> (Document, Id, Id, Id) {
        let mut doc = Document::default();
        let backdrop = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(200.0, 100.0));
        doc.item_mut(backdrop).unwrap().style.fill = Rgba::rgb(255, 0, 0);
        let glass = doc.add_item(ItemKind::Rect { radius: 8.0 }, v2(50.0, 0.0), v2(100.0, 60.0));
        let blur = Effect { kind: EffectKind::BackgroundBlur { radius: 12.0 }, is_visible: true };
        let fill = Fill::solid(Rgba([255, 255, 255, 40]));
        doc.item_mut(glass).unwrap().paint = Some(Paint { fills: vec![fill], effects: vec![blur], ..Paint::default() });
        let above = doc.add_item(ItemKind::Ellipse, v2(50.0, 0.0), v2(20.0, 20.0));
        (doc, backdrop, glass, above)
    }

    #[test]
    fn the_glass_has_what_is_behind_it_and_nothing_above_or_unreachable() {
        let (mut doc, backdrop, glass, above) = board();
        let far = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(5_000.0, 0.0), v2(10.0, 10.0));
        let order: Vec<Id> = vec![backdrop, far, glass, above];
        doc.items.sort_by_key(|item| order.iter().position(|id| *id == item.id));
        let item = doc.item(glass).unwrap().clone();
        let layer = behind(&doc, &HashMap::new(), &item, &|_| true).expect("a frosted shape");
        let ids: Vec<Id> = layer.behind.items.iter().map(|item| item.id).collect();
        assert_eq!(ids, vec![backdrop], "the far rectangle doesn't reach it and the ellipse is above");
        assert_eq!(layer.radius, 12.0);
        assert_eq!(layer.area.min, v2(-24.0, -54.0), "the shape's box grown by two radii");
    }

    #[test]
    fn the_layer_is_the_blurred_backdrop_clipped_to_the_shape_and_export_writes_it_before_the_shape() {
        let (doc, _, glass, _) = board();
        let svg = crate::export::svg::export(&doc, &[glass], &no_assets);
        // Exporting only the frosted shape shows nothing behind it: the backdrop isn't part of the export.
        assert!(!svg.unwrap().svg.contains("fc-glass-clip"));
        let everything: Vec<Id> = doc.items.iter().map(|item| item.id).collect();
        let svg = crate::export::svg::export(&doc, &everything, &no_assets).unwrap().svg;
        let clip = svg.find(&format!(r#"<clipPath id="fc-glass-clip-{glass}">"#)).expect("the glass clip path");
        let own = svg.find(r##"fill="#ffffff" fill-opacity="0.16""##).expect("the shape's own fill");
        assert!(clip < own, "the blurred copy is under the shape: {svg}");
        assert!(svg.contains(r#"<feGaussianBlur stdDeviation="6"/>"#), "{svg}");
        assert!(svg.contains(&format!(r#"clip-path="url(#fc-glass-clip-{glass})""#)), "{svg}");
    }

    #[test]
    fn a_shape_with_no_backdrop_or_no_outline_has_no_layer() {
        let (doc, backdrop, glass, _) = board();
        let item = doc.item(glass).unwrap().clone();
        let mut empty = behind(&doc, &HashMap::new(), &item, &|_| false).unwrap();
        assert_eq!(empty.layer(&no_assets), None, "nothing behind");
        empty.behind = Document::default();
        assert_eq!(radius_of(doc.item(backdrop).unwrap()), None);
    }
}
