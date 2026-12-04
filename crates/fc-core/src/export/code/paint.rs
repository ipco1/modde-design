//! The style writer of the code export (K2.3): how a design node's paint becomes CSS.
//!
//! - Fills: the item's own fill is `background-color`; stacked fills are `background-image` layers, the top fill
//!   first (CSS paints the first layer on top). A solid fill is a one-colour gradient, a linear gradient keeps the
//!   panel's angle (0° there is left to right, CSS's 90°) and the box-wide gradient line, a radial one is
//!   `ellipse farthest-side` so the last stop sits on the box's edge, an image fill is `url()` with
//!   `cover` / `contain` / its scaled pixel size, and a tile repeats from the top-left corner.
//! - An angular gradient is `conic-gradient(from {angle + 90}deg, …)` (the panel's 0 is right, CSS starts at the top);
//!   a stop or shadow that follows a colour variable is `var(--name)`; a text with fills gets them as `background`
//!   clipped to its glyphs (`background-clip: text`, `color: transparent`).
//! - Stroke: a width per side is `border-style`, `border-color`, `border-width` (top right bottom left) and
//!   `box-sizing: border-box`. An inside stroke is an inset `box-shadow` ring, an outside one a plain ring and a centred one half of
//!   each, so none of them takes room from the layout, as in Design. A dashed stroke is an `outline` (`dashed`, or
//!   `dotted` when the dash is no longer than the line is wide) moved by `outline-offset` to the same place; CSS
//!   can't set the dash lengths, so a note says the browser picks them.
//! - An image fill's opacity: a rectangle or ellipse whose only paint is that one image gets it as the element's
//!   `opacity`; on anything else a background can't be translucent, and a note says so.
//! - Effects: drop and inner shadows join the same `box-shadow` list (text takes `text-shadow`, other nodes
//!   `filter: drop-shadow()`), layer blur is `filter: blur()` and background blur `backdrop-filter: blur()`. Blur
//!   radii are doubled standard deviations as in the SVG export (CSS blur takes the deviation, so half the radius).
//! - Blend mode is `mix-blend-mode`, the 16 modes being CSS's 16 (`BlendMode::css_name`).
//! - Image adjustments (brightness, contrast, saturation) are `filter: saturate() contrast() brightness()`.
//!
//! Polygons and paths are written as inline SVG by `export::svg`, which carries their fills, shadows, blur and blend
//! itself, so they are not styled here.

use super::{Builder, Element, css_color, number, px};
use crate::assets::{MediaKind, is_asset_id};
use crate::kinds::image::Adjust;
use crate::math::V2;
use crate::model::{Item, ItemKind, Rgba};
use crate::paint::{BlendMode, EffectKind, Fill, FillKind, GradientStop, ImageFit, Paint, Shadow, StrokeAlign, StrokeLayer};

/// CSS blur takes a standard deviation; the model's radius is twice that (as the SVG export reads it).
const DEVIATION_PER_RADIUS: f32 = 0.5;

/// One `background-image` layer with the three properties that go with it.
struct Layer {
    image: String,
    size: String,
    position: &'static str,
    repeat: &'static str,
}

/// Where a shadow can be written for a kind of node.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ShadowForm {
    /// `box-shadow`: rectangles, ellipses, frames and media cards.
    Box,
    /// `text-shadow`: text.
    Text,
    /// `filter: drop-shadow()`: groups and anything else.
    Filter,
}

impl<'a> Builder<'a> {
    /// The fills and the stroke of a frame, rectangle or ellipse.
    pub(super) fn box_paint(&mut self, element: &mut Element, item: &Item) {
        let tokens = item.tokens.clone().unwrap_or_default();
        let base = (item.style.fill.0[3] > 0).then(|| self.color(item.style.fill, tokens.fill.as_deref()));
        let layers = item.paint.as_ref().map(|paint| self.fill_layers(item, paint)).unwrap_or_default();
        if layers.is_empty() {
            if let Some(fill) = base {
                element.styles.push(("background", fill));
            }
        } else {
            write_layers(element, &layers);
            if let Some(fill) = base {
                element.styles.push(("background-color", fill));
            }
        }
        self.stroke(element, item);
    }

    /// The fills of a text label painted over its glyphs: the visible fills as `background` layers clipped to the
    /// text, with the text colour transparent so they show (E1.5). An image fill has no text form and is left out.
    pub(super) fn text_fills(&mut self, element: &mut Element, item: &Item) {
        let Some(paint) = item.paint.as_ref().filter(|paint| paint.fills.iter().any(|fill| fill.is_visible)) else {
            return;
        };
        let mut layers = Vec::new();
        for fill in paint.fills.iter().rev().filter(|fill| fill.is_visible) {
            if matches!(fill.kind, FillKind::Image { .. }) {
                self.note(item.id, "an image fill has no form on text; it is left out");
            } else if let Some(layer) = self.fill_layer(item, fill) {
                layers.push(layer);
            }
        }
        if layers.is_empty() {
            return;
        }
        let images: Vec<&str> = layers.iter().map(|layer| layer.image.as_str()).collect();
        element.styles.retain(|(name, _)| *name != "color");
        element.styles.push(("background", images.join(", ")));
        element.styles.push(("-webkit-background-clip", "text".into()));
        element.styles.push(("background-clip", "text".into()));
        element.styles.push(("color", "transparent".into()));
    }

    /// The visible fills over the item's own fill, top first.
    fn fill_layers(&mut self, item: &Item, paint: &Paint) -> Vec<Layer> {
        let mut layers = Vec::new();
        for fill in paint.fills.iter().rev().filter(|fill| fill.is_visible) {
            if let Some(layer) = self.fill_layer(item, fill) {
                layers.push(layer);
            }
        }
        layers
    }

    fn fill_layer(&mut self, item: &Item, fill: &Fill) -> Option<Layer> {
        let tint = |color: Rgba| css_color(with_opacity(color, fill.opacity));
        let image = match &fill.kind {
            FillKind::Solid { color } => {
                let color = tint(*color);
                format!("linear-gradient({color}, {color})")
            }
            FillKind::Linear { angle_degrees, stops } => {
                // The panel's angle runs clockwise from left to right; CSS's from up.
                let css_angle = (angle_degrees + 90.0).rem_euclid(360.0);
                format!("linear-gradient({}deg, {})", number(css_angle), self.stop_list(stops, fill.opacity))
            }
            FillKind::Radial { stops } => {
                format!("radial-gradient(ellipse farthest-side at 50% 50%, {})", self.stop_list(stops, fill.opacity))
            }
            FillKind::Angular { angle_degrees, stops } => {
                // Angular 0 points right and runs clockwise; `conic-gradient(from)` starts at the top.
                let from = (angle_degrees + 90.0).rem_euclid(360.0);
                format!("conic-gradient(from {}deg, {})", number(from), self.stop_list(stops, fill.opacity))
            }
            FillKind::Image { asset, fit, scale } => {
                return self.image_layer(item, asset, *fit, *scale, fill.opacity);
            }
        };
        Some(Layer { image, size: "auto".into(), position: "0 0", repeat: "no-repeat" })
    }

    fn image_layer(&mut self, item: &Item, asset: &str, fit: ImageFit, scale: f32, opacity: f32) -> Option<Layer> {
        if !is_asset_id(asset) {
            self.note(item.id, format!("image fill `{asset}` is not an asset id"));
            return None;
        }
        if opacity < 1.0 && image_fill_opacity(item).is_none() {
            self.note(
                item.id,
                format!(
                    "an image fill's opacity ({} %) has no CSS form on a background next to other paint, a stroke or \
                     children; it is drawn opaque (put the picture in its own rectangle, which takes the opacity)",
                    number(opacity * 100.0)
                ),
            );
        }
        self.assets.insert(asset.to_owned());
        let image = format!("url({}assets/{asset})", self.url_root);
        let scaled = |builder: &mut Builder<'_>| match (builder.image_size)(asset) {
            Some(natural) => format!("{} {}", px(natural.x * scale), px(natural.y * scale)),
            None => {
                if (scale - 1.0).abs() > f32::EPSILON {
                    builder.note(item.id, format!("size of `{asset}` unknown, so its fill's scale is left at 100 %"));
                }
                "auto".into()
            }
        };
        Some(match fit {
            ImageFit::Fill => Layer { image, size: "cover".into(), position: "center", repeat: "no-repeat" },
            ImageFit::Fit => Layer { image, size: "contain".into(), position: "center", repeat: "no-repeat" },
            ImageFit::Crop => Layer { image, size: scaled(self), position: "center", repeat: "no-repeat" },
            ImageFit::Tile => Layer { image, size: scaled(self), position: "0 0", repeat: "repeat" },
        })
    }

    /// The strokes as `box-shadow` rings, on top of any shadow an effect adds after it. The first shadow of a list
    /// is the one on top, so the strokes go top first: a wider stroke under a narrower one shows its excess.
    fn stroke(&mut self, element: &mut Element, item: &Item) {
        let mut painted: Vec<StrokeLayer> = crate::paint::strokes(item).collect();
        let Some(first) = painted.first().copied() else { return };
        let tokens = item.tokens.clone().unwrap_or_default();
        let stroke = item.paint.as_ref().map(|paint| paint.stroke.clone()).unwrap_or_default();
        if let Some(sides) = stroke.sides {
            // A different width per side is a real border, drawn inside the box like the app does.
            let color = self.color(first.color, tokens.stroke.as_deref());
            let widths = [sides.top, sides.right, sides.bottom, sides.left].map(px).join(" ");
            element.styles.push(("border-style", "solid".into()));
            element.styles.push(("border-color", color));
            element.styles.push(("border-width", widths));
            element.styles.push(("box-sizing", "border-box".into()));
            if painted.len() > 1 {
                self.note(item.id, "strokes over the first one are left out of a border with a width per side");
            }
            return;
        }
        let default_align = match item.kind {
            ItemKind::Rect { .. } | ItemKind::Frame(_) => StrokeAlign::Inside,
            _ => StrokeAlign::Center,
        };
        let align = stroke.align.unwrap_or(default_align);
        if let Some(dash) = stroke.dashes.first() {
            // An outline takes no room and can be dashed; its offset puts it where the rings would be.
            let width = first.width;
            let color = self.color(first.color, tokens.stroke.as_deref());
            let line = if *dash <= width { "dotted" } else { "dashed" };
            let offset = match align {
                StrokeAlign::Inside => -width,
                StrokeAlign::Outside => 0.0,
                StrokeAlign::Center => -width * 0.5,
            };
            element.styles.push(("outline", format!("{} {line} {color}", px(width))));
            element.styles.push(("outline-offset", px(offset)));
            self.note(item.id, "a dashed stroke is written as a dashed outline; its dash lengths are the browser's own");
            if painted.len() > 1 {
                self.note(item.id, "only the first stroke of a dashed stack is written");
            }
            return;
        }
        painted.reverse();
        let mut rings = Vec::new();
        for (index, stroke) in painted.iter().enumerate() {
            // Only the item's own stroke (the last of the reversed list) can follow a colour variable.
            let is_own = index + 1 == painted.len() && crate::paint::first_stroke(item).is_some();
            let variable = if is_own { tokens.stroke.as_deref() } else { None };
            let color = self.color(stroke.color, variable);
            let width = stroke.width;
            match align {
                StrokeAlign::Inside => rings.push(format!("inset 0 0 0 {} {color}", px(width))),
                StrokeAlign::Outside => rings.push(format!("0 0 0 {} {color}", px(width))),
                StrokeAlign::Center => {
                    let half = px(width * 0.5);
                    rings.push(format!("inset 0 0 0 {half} {color}, 0 0 0 {half} {color}"));
                }
            }
        }
        element.styles.push(("box-shadow", rings.join(", ")));
    }

    /// `[inset] x y blur [spread] color`; the same words `box-shadow`, `text-shadow` and `drop-shadow()` take (the
    /// last two have no inset and no spread). A shadow that follows a colour variable writes `var(--name)`.
    fn shadow_value(&self, shadow: &Shadow, is_inset: bool) -> String {
        let mut value = String::new();
        if is_inset {
            value.push_str("inset ");
        }
        value.push_str(&format!("{} {} {}", px(shadow.offset.x), px(shadow.offset.y), px(shadow.blur)));
        if shadow.spread != 0.0 {
            value.push_str(&format!(" {}", px(shadow.spread)));
        }
        value.push(' ');
        value.push_str(&self.color(shadow.color, shadow.variable.as_deref()));
        value
    }

    /// Effects, blend mode and image adjustments of any node but a vector (its SVG carries them).
    pub(super) fn effects(&mut self, element: &mut Element, item: &Item) {
        if matches!(item.kind, ItemKind::Polygon(_) | ItemKind::Path { .. }) {
            if item.paint.as_ref().is_some_and(|paint| paint.visible_effects().any(is_background_blur)) {
                self.note(item.id, "background blur on a vector shape has no CSS form (it would blur its whole box)");
            }
            return;
        }
        let mut filters = Vec::new();
        if let ItemKind::Media { media: MediaKind::Image | MediaKind::Gif, .. } = &item.kind
            && let Some(edits) = &item.image
        {
            filters.extend(adjustment_filters(edits.adjust));
        }
        let Some(paint) = &item.paint else {
            write_filter(element, &filters);
            return;
        };
        let form = match item.kind {
            ItemKind::Text { .. } => ShadowForm::Text,
            ItemKind::Frame(_) | ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Media { .. } => ShadowForm::Box,
            _ => ShadowForm::Filter,
        };
        let mut shadows = Vec::new();
        let mut backdrop = Vec::new();
        for effect in paint.visible_effects() {
            match effect {
                EffectKind::DropShadow(shadow) => match form {
                    ShadowForm::Box | ShadowForm::Text => shadows.push(self.shadow_value(shadow, false)),
                    ShadowForm::Filter => {
                        if shadow.spread != 0.0 {
                            self.note(item.id, "a shadow's spread has no CSS form on this node; it is left out");
                        }
                        filters.push(format!("drop-shadow({})", self.shadow_value(shadow, false)));
                    }
                },
                EffectKind::InnerShadow(shadow) => match form {
                    ShadowForm::Box => shadows.push(self.shadow_value(shadow, true)),
                    ShadowForm::Text => self.note(
                        item.id,
                        "an inner shadow has no CSS form on text; it is left out (a drop shadow or an SVG export keeps one)",
                    ),
                    ShadowForm::Filter => self.note(item.id, "an inner shadow has no CSS form on a group; it is left out"),
                },
                EffectKind::LayerBlur { radius } => filters.push(format!("blur({})", blur(*radius))),
                EffectKind::BackgroundBlur { radius } => backdrop.push(format!("blur({})", blur(*radius))),
            }
        }
        if !shadows.is_empty() {
            let property = if form == ShadowForm::Text { "text-shadow" } else { "box-shadow" };
            add_shadows(element, property, shadows);
        }
        write_filter(element, &filters);
        if !backdrop.is_empty() {
            let value = backdrop.join(" ");
            element.styles.push(("backdrop-filter", value.clone()));
            // Safari still reads the prefixed name.
            element.styles.push(("-webkit-backdrop-filter", value));
        }
        if paint.blend != BlendMode::Normal {
            element.styles.push(("mix-blend-mode", paint.blend.css_name().into()));
        }
    }
}

/// The opacity of an image fill that can be written as the element's own `opacity`: a rectangle or ellipse whose
/// one visible fill is that image, with no colour under it, no stroke and no effect that would fade with it.
pub(super) fn image_fill_opacity(item: &Item) -> Option<f32> {
    if !matches!(item.kind, ItemKind::Rect { .. } | ItemKind::Ellipse) {
        return None;
    }
    let paint = item.paint.as_ref()?;
    let mut visible = paint.fills.iter().filter(|fill| fill.is_visible);
    let fill = visible.next().filter(|fill| matches!(fill.kind, FillKind::Image { .. }) && fill.opacity < 1.0)?;
    let is_alone = visible.next().is_none();
    let has_stroke = crate::paint::has_stroke(item);
    let paints_only_the_image = item.style.fill.0[3] == 0 && !has_stroke && paint.visible_effects().next().is_none();
    (is_alone && paints_only_the_image).then_some(fill.opacity)
}

fn is_background_blur(effect: &EffectKind) -> bool {
    matches!(effect, EffectKind::BackgroundBlur { .. })
}

fn blur(radius: f32) -> String {
    px(radius * DEVIATION_PER_RADIUS)
}

/// `background-image` and the properties that size, place and repeat each layer.
fn write_layers(element: &mut Element, layers: &[Layer]) {
    let join = |part: &dyn Fn(&Layer) -> String| layers.iter().map(part).collect::<Vec<_>>().join(", ");
    element.styles.push(("background-image", join(&|layer| layer.image.clone())));
    // Gradients fill the box either way; the other three only matter once a picture is among the layers.
    if layers.iter().any(|layer| layer.image.starts_with("url(")) {
        element.styles.push(("background-size", join(&|layer| layer.size.clone())));
        element.styles.push(("background-position", join(&|layer| layer.position.to_owned())));
        element.styles.push(("background-repeat", join(&|layer| layer.repeat.to_owned())));
    }
}

impl Builder<'_> {
    /// `color position%, …` with the stops in order along the line. A stop that follows a variable of the project is
    /// `var(--name)`, so a mode switch in the page recolours the gradient; with the fill's opacity under 100 % the
    /// stop is its plain colour, since a custom property can't be made translucent.
    fn stop_list(&self, stops: &[GradientStop], opacity: f32) -> String {
        let mut sorted = stops.to_vec();
        sorted.sort_by(|a, b| a.at.total_cmp(&b.at));
        let listed: Vec<String> = sorted
            .iter()
            .map(|stop| {
                let binding = stop.variable.as_deref().filter(|_| opacity >= 1.0);
                let color = self.color(with_opacity(stop.color, opacity), binding);
                format!("{color} {}%", number(stop.at * 100.0))
            })
            .collect();
        listed.join(", ")
    }
}

fn with_opacity(color: Rgba, opacity: f32) -> Rgba {
    let [red, green, blue, alpha] = color.0;
    Rgba([red, green, blue, (f32::from(alpha) * opacity.clamp(0.0, 1.0)).round() as u8])
}

/// Adds shadows after the ones the node already has (the stroke rings come first, so they stay on top).
fn add_shadows(element: &mut Element, property: &'static str, shadows: Vec<String>) {
    let joined = shadows.join(", ");
    match element.styles.iter_mut().find(|(name, _)| *name == property) {
        Some((_, existing)) => {
            existing.push_str(", ");
            existing.push_str(&joined);
        }
        None => element.styles.push((property, joined)),
    }
}

fn write_filter(element: &mut Element, filters: &[String]) {
    if !filters.is_empty() {
        element.styles.push(("filter", filters.join(" ")));
    }
}

/// An image card's adjustments as filter functions, in the order the app applies them: saturation, contrast,
/// then brightness. Saturation and contrast are CSS's own formulas.
// ponytail: positive brightness in the app blends toward white; CSS `brightness()` multiplies, so bright
// highlights clip a little sooner in the page. Negative brightness is identical.
fn adjustment_filters(adjust: Adjust) -> Vec<String> {
    let factor = |value: i8| number(1.0 + f32::from(value) / 100.0);
    let mut filters = Vec::new();
    if adjust.saturation != 0 {
        filters.push(format!("saturate({})", factor(adjust.saturation)));
    }
    if adjust.contrast != 0 {
        filters.push(format!("contrast({})", factor(adjust.contrast)));
    }
    if adjust.brightness != 0 {
        filters.push(format!("brightness({})", factor(adjust.brightness)));
    }
    filters
}

/// The size of the picture file `asset`, for the scaled size of an image fill; unused size is `None`.
pub(super) type ImageSize<'a> = &'a dyn Fn(&str) -> Option<V2>;

#[cfg(test)]
mod tests;
