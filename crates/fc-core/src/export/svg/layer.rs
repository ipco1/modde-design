//! What the Design canvas needs to draw a layer whose look takes a pass over pixels: layer blur (D7.4) and the 16
//! blend modes (D9.2, D9.5). egui draws neither, so the app asks for a picture and draws that (`media/glass/layers.rs`),
//! made from the same SVG the export writes, so the canvas and `mix-blend-mode` / `filter: blur()` agree.
//!
//! - **Blur** ([`Pass::Blur`]): the layer alone, at rest and in its own space ([`super::item_picture`]); the app
//!   places the picture with the item's transform, so moving or rotating a blurred layer needs no new picture.
//! - **Blend** ([`Pass::Blend`]): a blend mixes the layer with what is under it, so the picture is made in world
//!   space from the items behind it ([`Blend`]): once without the layer and once with it. The app draws the
//!   difference between the two, which laid over the backdrop gives exactly the blended result.
//!
//! [`behind_indices`] and [`blend_area`] are cheap and read no files, so the app can call them on the UI thread;
//! [`Blend::pictures`] does the export (and reads the images behind).

use super::{Framing, effect_reach, export_inner, glass};
use crate::math::{Aabb, v2};
use crate::model::{Document, Id, Item};
use crate::paint::EffectKind;
use std::collections::HashMap;

/// Room around a blended layer's box for anything its stroke or effects draw past it (world units).
const AREA_MARGIN: f32 = 2.0;

/// Which pass a layer's look needs on the canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    /// A layer blur: the layer alone, blurred.
    Blur,
    /// A blend mode other than normal: the layer mixed with the items behind it. Wins over a blur.
    Blend,
}

/// The pass `item` needs, `None` when it draws plainly (or with the shapes egui can do: fills, strokes, shadows).
pub fn pass_of(item: &Item) -> Option<Pass> {
    let paint = item.paint.as_ref()?;
    if !paint.blend.is_normal() {
        return Some(Pass::Blend);
    }
    blur_radius(item).map(|_| Pass::Blur)
}

/// The radius (world units) of an item's layer blur: the last visible one, `None` without one.
pub fn blur_radius(item: &Item) -> Option<f32> {
    let paint = item.paint.as_ref()?;
    let radius = paint
        .visible_effects()
        .filter_map(|effect| match effect {
            EffectKind::LayerBlur { radius } => Some(*radius),
            EffectKind::DropShadow(_) | EffectKind::InnerShadow(_) | EffectKind::BackgroundBlur { .. } => None,
        })
        .last()?;
    (radius > 0.0).then_some(radius)
}

/// The world box a blend picture covers: the layer's box with room for its stroke, shadows and blur.
pub fn blend_area(item: &Item) -> Aabb {
    let reach = effect_reach(item) + crate::paint::widest_stroke(item) + AREA_MARGIN;
    let bounds = item.transform.aabb();
    Aabb { min: bounds.min - v2(reach, reach), max: bounds.max + v2(reach, reach) }
}

/// The indices in `doc.items` of what is behind a blended `item` and reaches [`blend_area`], back to front.
/// `parents` is the board's frame and group containment (`export::svg::drawing_parents`). `None` when `item` isn't
/// on the board.
pub fn behind_indices(doc: &Document, parents: &HashMap<Id, Id>, item: &Item) -> Option<Vec<usize>> {
    glass::reaching(doc, parents, item, blend_area(item), &|_| true)
}

/// A blended layer and what is behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct Blend {
    pub item: Item,
    /// The world box both pictures cover ([`blend_area`]).
    pub area: Aabb,
    /// The items behind the layer that reach `area`, back to front.
    pub behind: Document,
}

impl Blend {
    /// The layer with the items at `indices` of `doc` behind it (from [`behind_indices`]).
    pub fn new(doc: &Document, item: &Item, indices: &[usize]) -> Blend {
        let items = indices.iter().map(|index| doc.items[*index].clone()).collect();
        Blend { item: item.clone(), area: blend_area(item), behind: Document { items, ..Document::default() } }
    }

    /// The two pictures, as SVG of the whole `area`. `None` when the layer itself has no SVG form.
    pub fn pictures(&self, read_asset: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<BlendPictures> {
        let framing = || Framing { area: Some(self.area), ..Framing::default() };
        let behind_ids: Vec<Id> = self.behind.items.iter().map(|item| item.id).collect();
        // What is behind may have no SVG form (notes, videos): then the layer blends with nothing.
        let without = if behind_ids.is_empty() {
            None
        } else {
            export_inner(&self.behind, &behind_ids, read_asset, framing(), &HashMap::new(), false)
                .ok()
                .map(|export| export.svg)
        };
        let mut with_layer = self.behind.clone();
        with_layer.items.push(self.item.clone());
        let ids: Vec<Id> = with_layer.items.iter().map(|item| item.id).collect();
        let with = export_inner(&with_layer, &ids, read_asset, framing(), &HashMap::new(), false).ok()?.svg;
        Some(BlendPictures { bounds: self.area, without, with })
    }
}

/// The SVG of a blend's box without and with the layer.
#[derive(Clone, Debug, PartialEq)]
pub struct BlendPictures {
    /// The world box both cover.
    pub bounds: Aabb,
    /// The items behind the layer; `None` when nothing that SVG can draw is there.
    pub without: Option<String>,
    /// The same with the layer drawn over them, blended.
    pub with: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ItemKind, Rgba};
    use crate::paint::{BlendMode, Effect, Paint};

    fn no_assets(_: &str) -> Option<Vec<u8>> {
        None
    }

    /// A red backdrop, then a blue rectangle over its right half in `Multiply`, then a shape above both.
    fn board() -> (Document, Id, Id, Id) {
        let mut doc = Document::default();
        let backdrop = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(200.0, 100.0));
        doc.item_mut(backdrop).unwrap().style.fill = Rgba::rgb(255, 0, 0);
        let layer = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(50.0, 0.0), v2(100.0, 60.0));
        doc.item_mut(layer).unwrap().style.fill = Rgba::rgb(0, 0, 255);
        doc.item_mut(layer).unwrap().style.stroke_width = 0.0;
        doc.item_mut(layer).unwrap().paint = Some(Paint { blend: BlendMode::Multiply, ..Paint::default() });
        let above = doc.add_item(ItemKind::Ellipse, v2(50.0, 0.0), v2(20.0, 20.0));
        (doc, backdrop, layer, above)
    }

    #[test]
    fn a_blend_wins_over_a_blur_and_a_blur_needs_a_visible_radius() {
        let (mut doc, _, layer, _) = board();
        assert_eq!(pass_of(doc.item(layer).unwrap()), Some(Pass::Blend));
        let blur = |radius: f32, is_visible: bool| Effect { kind: EffectKind::LayerBlur { radius }, is_visible };
        let paint = doc.item_mut(layer).unwrap().paint.as_mut().unwrap();
        paint.effects = vec![blur(6.0, true)];
        assert_eq!(pass_of(doc.item(layer).unwrap()), Some(Pass::Blend));
        let paint = doc.item_mut(layer).unwrap().paint.as_mut().unwrap();
        paint.blend = BlendMode::Normal;
        assert_eq!(pass_of(doc.item(layer).unwrap()), Some(Pass::Blur));
        assert_eq!(blur_radius(doc.item(layer).unwrap()), Some(6.0));
        doc.item_mut(layer).unwrap().paint.as_mut().unwrap().effects = vec![blur(6.0, false)];
        assert_eq!(pass_of(doc.item(layer).unwrap()), None, "a hidden blur is no blur");
        doc.item_mut(layer).unwrap().paint = None;
        assert_eq!(pass_of(doc.item(layer).unwrap()), None);
    }

    #[test]
    fn what_is_behind_is_what_is_earlier_and_reaches_the_area() {
        let (mut doc, backdrop, layer, above) = board();
        let far = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(5_000.0, 0.0), v2(10.0, 10.0));
        let order: Vec<Id> = vec![backdrop, far, layer, above];
        doc.items.sort_by_key(|item| order.iter().position(|id| *id == item.id));
        let item = doc.item(layer).unwrap().clone();
        let indices = behind_indices(&doc, &HashMap::new(), &item).expect("the layer is on the board");
        let ids: Vec<Id> = indices.iter().map(|index| doc.items[*index].id).collect();
        assert_eq!(ids, vec![backdrop], "the far rectangle doesn't reach it and the ellipse is above");
        let blend = Blend::new(&doc, &item, &indices);
        assert_eq!(blend.area, blend_area(&item));
        assert_eq!(blend.area.min, v2(-2.0, -32.0), "the layer's box grown by the margin");
    }

    #[test]
    fn the_pictures_differ_by_the_blended_layer() {
        let (doc, backdrop, layer, _) = board();
        let item = doc.item(layer).unwrap().clone();
        let indices = behind_indices(&doc, &HashMap::new(), &item).unwrap();
        let blend = Blend::new(&doc, &item, &indices);
        let pictures = blend.pictures(&no_assets).expect("both pictures");
        let without = pictures.without.expect("the backdrop is drawn");
        assert!(!without.contains("mix-blend-mode"), "{without}");
        assert!(pictures.with.contains("mix-blend-mode:multiply"), "{}", pictures.with);
        assert_eq!(pictures.bounds, blend.area);
        assert_eq!(blend.behind.items[0].id, backdrop);
    }

    #[test]
    fn a_layer_with_nothing_behind_has_no_backdrop_picture() {
        let (mut doc, _, layer, _) = board();
        doc.items.remove(0);
        let item = doc.item(layer).unwrap().clone();
        let blend = Blend::new(&doc, &item, &[]);
        let pictures = blend.pictures(&no_assets).expect("the layer alone");
        assert_eq!(pictures.without, None);
    }
}
