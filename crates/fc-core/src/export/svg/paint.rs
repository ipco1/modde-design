//! SVG for Design paint (`crate::paint`): stacked fills as one element each (gradients and image patterns in
//! `<defs>`), the stroke on its own element (inside: doubled and clipped to the shape; outside: doubled and masked
//! off the shape), dashes, caps and joins, inner shadows as a filtered copy, and drop shadows and layer blur as one
//! filter on the item's group, with `mix-blend-mode` for the blend.
//!
//! An angular gradient has no SVG form either: it is [`crate::paint::ANGULAR_WEDGES`] flat wedges, clipped to the
//! shape (the canvas draws the same wedges).
//!
//! Background blur has no SVG form (it needs CSS `backdrop-filter`), so it is left out.
//! ponytail: shadow spread is left out too (SVG has no spread; Figma's export grows the shape with a morphology
//! filter); add `feMorphology` if exported shadows look too tight.

use super::{color_attribute, escape, num, transform_attribute};
use crate::math::{Aabb, V2};
use crate::model::{Item, Rgba};
use crate::paint::{
    ANGULAR_WEDGES, EffectKind, Fill, FillKind, GradientStop, ImageFit, Paint, StrokeAlign, StrokeCap, StrokeJoin,
    StrokeLayer, StrokeStyle, angular_edge_degrees, angular_wedge_color,
};
use std::fmt::Write;

/// The `<defs>` an item's paint needs, its fill elements, its inner shadows and its stroke, in the item's local
/// space. `geometry` is the shape's element without paint and without its closing `/>` (`<rect x=".." ..`).
pub(super) fn write_painted(
    out: &mut String,
    item: &Item,
    paint: &Paint,
    geometry: &str,
    is_closed: bool,
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
) {
    let id = item.id;
    let mut defs = String::new();
    let mut body = String::new();
    if is_closed {
        if item.style.fill.0[3] > 0 {
            let _ = write!(body, r#"{geometry}{} stroke="none"/>"#, color_attribute("fill", item.style.fill));
        }
        for (index, fill) in paint.fills.iter().enumerate().filter(|(_, fill)| fill.is_visible) {
            let name = format!("fc-fill-{id}-{index}");
            if let FillKind::Angular { angle_degrees, stops } = &fill.kind {
                let wedges = angular_wedges(item.transform.size, *angle_degrees, stops);
                let opacity =
                    if fill.opacity < 1.0 { format!(r#" opacity="{}""#, num(fill.opacity)) } else { String::new() };
                let _ = write!(defs, r#"<clipPath id="{name}">{geometry}/></clipPath>"#);
                let group = format!(r#"<g clip-path="url(#{name})"{opacity} shape-rendering="crispEdges">"#);
                let _ = write!(body, "{group}{wedges}</g>");
                continue;
            }
            let Some(fill_value) = fill_definition(&mut defs, &name, item, fill, read_asset) else { continue };
            let opacity = fill_opacity_attribute(fill);
            let _ = write!(body, r#"{geometry} fill="{fill_value}"{opacity} stroke="none"/>"#);
        }
        for (index, effect) in paint.visible_effects().enumerate() {
            let EffectKind::InnerShadow(shadow) = effect else { continue };
            let name = format!("fc-inner-{id}-{index}");
            let [red, green, blue, alpha] = shadow.color.0;
            let _ = write!(
                defs,
                concat!(
                    r#"<filter id="{name}" x="-50%" y="-50%" width="200%" height="200%">"#,
                    r#"<feOffset in="SourceAlpha" dx="{dx}" dy="{dy}" result="offset"/>"#,
                    r#"<feGaussianBlur in="offset" stdDeviation="{blur}" result="blur"/>"#,
                    r#"<feComposite in="SourceAlpha" in2="blur" operator="out" result="rim"/>"#,
                    r##"<feFlood flood-color="#{red:02x}{green:02x}{blue:02x}" flood-opacity="{alpha}"/>"##,
                    r#"<feComposite in2="rim" operator="in"/></filter>"#
                ),
                name = name,
                dx = num(shadow.offset.x),
                dy = num(shadow.offset.y),
                blur = num(shadow.blur * 0.5),
                red = red,
                green = green,
                blue = blue,
                alpha = num(f32::from(alpha) / 255.0),
            );
            let _ = write!(body, r##"{geometry} fill="#000" filter="url(#{name})"/>"##);
        }
    }
    write_stroke(&mut defs, &mut body, item, paint, geometry, is_closed);
    if !defs.is_empty() {
        let _ = write!(out, "<defs>{defs}</defs>");
    }
    out.push_str(&body);
}

/// ` fill-opacity="…"` for a fill: its own opacity times a solid colour's alpha; nothing when that is 1.
fn fill_opacity_attribute(fill: &Fill) -> String {
    let alpha = match &fill.kind {
        FillKind::Solid { color } => f32::from(color.0[3]) / 255.0,
        FillKind::Linear { .. } | FillKind::Radial { .. } | FillKind::Angular { .. } | FillKind::Image { .. } => 1.0,
    };
    let opacity = fill.opacity * alpha;
    if opacity < 1.0 { format!(r#" fill-opacity="{}""#, num(opacity)) } else { String::new() }
}

/// A text's extra fills (E1.5), each as the text drawn again over the label's own colour: a solid colour or a
/// gradient as the text's `fill`, an angular gradient as wedges clipped to the glyphs (SVG's `<text>` can't be
/// filled with one). `write_text` writes the text element with the `fill` attribute it is given. An image fill has
/// no text form and is left out.
pub(super) fn write_text_fills(out: &mut String, item: &Item, paint: &Paint, write_text: &dyn Fn(&mut String, &str)) {
    for (index, fill) in paint.fills.iter().enumerate().filter(|(_, fill)| fill.is_visible) {
        let name = format!("fc-fill-{}-{index}", item.id);
        let opacity = fill_opacity_attribute(fill);
        match &fill.kind {
            FillKind::Solid { color } => {
                let [red, green, blue, _] = color.0;
                write_text(out, &format!(r##" fill="#{red:02x}{green:02x}{blue:02x}"{opacity}"##));
            }
            FillKind::Linear { .. } | FillKind::Radial { .. } => {
                let mut defs = String::new();
                let Some(value) = fill_definition(&mut defs, &name, item, fill, &|_| None) else { continue };
                let _ = write!(out, "<defs>{defs}</defs>");
                write_text(out, &format!(r#" fill="{value}"{opacity}"#));
            }
            FillKind::Angular { angle_degrees, stops } => {
                let wedges = angular_wedges(item.transform.size, *angle_degrees, stops);
                let group_opacity =
                    if fill.opacity < 1.0 { format!(r#" opacity="{}""#, num(fill.opacity)) } else { String::new() };
                let _ = write!(out, r#"<clipPath id="{name}">"#);
                write_text(out, "");
                let group = format!(r#"<g clip-path="url(#{name})"{group_opacity} shape-rendering="crispEdges">"#);
                let _ = write!(out, "</clipPath>{group}{wedges}</g>");
            }
            FillKind::Image { .. } => {}
        }
    }
}

/// The value of a fill's `fill` attribute, writing its gradient or pattern into `defs`. `None` when its image is
/// missing or not a raster picture.
fn fill_definition(
    defs: &mut String,
    name: &str,
    item: &Item,
    fill: &Fill,
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<String> {
    let half = item.transform.size * 0.5;
    match &fill.kind {
        FillKind::Solid { color } => {
            let [red, green, blue, _] = color.0;
            Some(format!("#{red:02x}{green:02x}{blue:02x}"))
        }
        FillKind::Linear { angle_degrees, stops } => {
            let angle = angle_degrees.to_radians();
            let direction = V2 { x: angle.cos(), y: angle.sin() };
            let reach = (half.x * direction.x).abs() + (half.y * direction.y).abs();
            let start = direction * -reach;
            let end = direction * reach;
            let _ = write!(
                defs,
                concat!(
                    r#"<linearGradient id="{name}" gradientUnits="userSpaceOnUse""#,
                    r#" x1="{}" y1="{}" x2="{}" y2="{}">{}</linearGradient>"#
                ),
                num(start.x),
                num(start.y),
                num(end.x),
                num(end.y),
                stop_elements(stops),
                name = name,
            );
            Some(format!("url(#{name})"))
        }
        // Written by `write_painted` as wedges: an SVG fill can't be a conic gradient.
        FillKind::Angular { .. } => None,
        FillKind::Radial { stops } => {
            let _ = write!(
                defs,
                concat!(
                    r#"<radialGradient id="{name}" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1""#,
                    r#" gradientTransform="scale({sx} {sy})">{stops}</radialGradient>"#
                ),
                name = name,
                sx = num(half.x.max(0.01)),
                sy = num(half.y.max(0.01)),
                stops = stop_elements(stops),
            );
            Some(format!("url(#{name})"))
        }
        FillKind::Image { asset, fit, scale } => {
            let bytes = read_asset(asset)?;
            let super::Body::Image { href } = super::image_body(asset, &|_| Some(bytes.clone())).ok()? else {
                // ponytail: SVG files as image fills are left out; nest them like image cards if someone needs it.
                return None;
            };
            let natural =
                imagesize::blob_size(&bytes).ok().map(|size| V2 { x: size.width as f32, y: size.height as f32 });
            let natural = natural.unwrap_or(item.transform.size);
            let (pattern, image) = image_boxes(*fit, *scale, half, natural);
            let aspect = match fit {
                ImageFit::Fill => "xMidYMid slice",
                ImageFit::Fit => "xMidYMid meet",
                ImageFit::Crop | ImageFit::Tile => "none",
            };
            let _ = write!(
                defs,
                concat!(
                    r#"<pattern id="{name}" patternUnits="userSpaceOnUse""#,
                    r#" x="{px}" y="{py}" width="{pw}" height="{ph}">"#,
                    r#"<image x="{ix}" y="{iy}" width="{iw}" height="{ih}""#,
                    r#" preserveAspectRatio="{aspect}" href="{href}"/>"#,
                    r#"</pattern>"#
                ),
                name = name,
                px = num(pattern.min.x),
                py = num(pattern.min.y),
                pw = num(pattern.max.x - pattern.min.x),
                ph = num(pattern.max.y - pattern.min.y),
                ix = num(image.min.x - pattern.min.x),
                iy = num(image.min.y - pattern.min.y),
                iw = num(image.max.x - image.min.x),
                ih = num(image.max.y - image.min.y),
                aspect = aspect,
                href = href,
            );
            Some(format!("url(#{name})"))
        }
    }
}

/// The wedges of an angular gradient, from the shape's centre, long enough to cover its box.
fn angular_wedges(size: V2, start_degrees: f32, stops: &[GradientStop]) -> String {
    let half_step = std::f32::consts::PI / ANGULAR_WEDGES as f32;
    // The wedge's outer edge is a chord, so its radius is grown to keep the chord's middle outside the box.
    let reach = (size * 0.5).length().max(1.0) / half_step.cos();
    let point = |edge: usize| {
        let angle = angular_edge_degrees(start_degrees, edge).to_radians();
        format!("{} {}", num(reach * angle.cos()), num(reach * angle.sin()))
    };
    let mut wedges = String::new();
    for index in 0..ANGULAR_WEDGES {
        let [red, green, blue, alpha] = angular_wedge_color(stops, index).0;
        let (from, to) = (point(index), point(index + 1));
        let _ = write!(wedges, r##"<path d="M0 0L{from}L{to}Z" fill="#{red:02x}{green:02x}{blue:02x}""##);
        if alpha < 255 {
            let _ = write!(wedges, r#" fill-opacity="{}""#, num(f32::from(alpha) / 255.0));
        }
        wedges.push_str("/>");
    }
    wedges
}

/// The pattern tile and the image inside it, in the item's local space. Fill and fit fill the box (the image's
/// aspect is kept by `preserveAspectRatio`); crop is one tile as big as the box with the image centred at its scaled
/// size; tile repeats the scaled image from the box's top-left corner.
fn image_boxes(fit: ImageFit, scale: f32, half: V2, natural: V2) -> (Aabb, Aabb) {
    let whole = Aabb { min: half * -1.0, max: half };
    match fit {
        ImageFit::Fill | ImageFit::Fit => (whole, whole),
        ImageFit::Crop => {
            let size = natural * scale;
            (whole, Aabb { min: size * -0.5, max: size * 0.5 })
        }
        ImageFit::Tile => {
            let size = natural * scale;
            let tile = Aabb { min: whole.min, max: whole.min + size };
            (tile, tile)
        }
    }
}

fn stop_elements(stops: &[GradientStop]) -> String {
    let mut sorted = stops.to_vec();
    sorted.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut elements = String::new();
    for stop in sorted {
        let [red, green, blue, alpha] = stop.color.0;
        let _ = write!(elements, r##"<stop offset="{}" stop-color="#{red:02x}{green:02x}{blue:02x}""##, num(stop.at));
        if alpha < 255 {
            let _ = write!(elements, r#" stop-opacity="{}""#, num(f32::from(alpha) / 255.0));
        }
        elements.push_str("/>");
    }
    elements
}

/// The strokes bottom to top, one element each, so a later one covers the ones before it: a wider stroke under a
/// narrower one shows its excess. Each has its own weight; position, dashes, caps and joins are the item's.
fn write_stroke(defs: &mut String, body: &mut String, item: &Item, paint: &Paint, geometry: &str, is_closed: bool) {
    let style = &paint.stroke;
    if let Some(sides) = style.sides {
        let Some(first) = crate::paint::strokes(item).next() else { return };
        // ponytail: a border with a width per side is always inside the box and solid, as CSS borders are; dashes,
        // caps, joins and `align` are ignored for it, and the strokes over the first one are left out.
        let colour = color_attribute("fill", first.color);
        let radii = crate::corners::radii_of(item);
        body.push_str(&super::corners::border_element(item.transform.size, radii, sides, &colour));
        return;
    }
    for (index, stroke) in crate::paint::strokes(item).enumerate() {
        write_one_stroke(defs, body, (item, style), (index, stroke), (geometry, is_closed));
    }
}

fn write_one_stroke(
    defs: &mut String,
    body: &mut String,
    (item, style): (&Item, &StrokeStyle),
    (index, stroke): (usize, StrokeLayer),
    (geometry, is_closed): (&str, bool),
) {
    let width = stroke.width;
    let align = style.align.unwrap_or(crate::vector::default_align(&item.kind));
    let is_offset = is_closed && align != StrokeAlign::Center;
    let drawn_width = if is_offset { width * 2.0 } else { width };
    let mut attributes = color_attribute("stroke", stroke.color);
    let _ = write!(attributes, r#" stroke-width="{}" fill="none""#, num(drawn_width));
    if !style.dashes.is_empty() {
        let dashes: Vec<String> = style.dashes.iter().map(|dash| num(*dash)).collect();
        let _ = write!(attributes, r#" stroke-dasharray="{}""#, dashes.join(" "));
    }
    match style.cap {
        StrokeCap::Butt => {}
        StrokeCap::Round => attributes.push_str(r#" stroke-linecap="round""#),
        StrokeCap::Square => attributes.push_str(r#" stroke-linecap="square""#),
    }
    match style.join {
        StrokeJoin::Miter => {}
        StrokeJoin::Round => attributes.push_str(r#" stroke-linejoin="round""#),
        StrokeJoin::Bevel => attributes.push_str(r#" stroke-linejoin="bevel""#),
    }
    let id = item.id;
    match (is_offset, align) {
        (true, StrokeAlign::Inside) => {
            let _ = write!(defs, r#"<clipPath id="fc-stroke-{id}-{index}">{geometry}/></clipPath>"#);
            let _ = write!(body, r#"{geometry}{attributes} clip-path="url(#fc-stroke-{id}-{index})"/>"#);
        }
        (true, _) => {
            // The mask covers the widest stroke's reach, so every stroke outside the shape fits in it.
            let reach = crate::paint::widest_stroke(item);
            let half = item.transform.size * 0.5 + V2 { x: reach * 2.0, y: reach * 2.0 };
            let _ = write!(
                defs,
                concat!(
                    r#"<mask id="fc-stroke-{id}-{index}" maskUnits="userSpaceOnUse" x="{x}" y="{y}" width="{w}" height="{h}">"#,
                    r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="white"/>{geometry} fill="black"/></mask>"#
                ),
                x = num(-half.x),
                y = num(-half.y),
                w = num(half.x * 2.0),
                h = num(half.y * 2.0),
                id = id,
                index = index,
                geometry = geometry,
            );
            let _ = write!(body, r#"{geometry}{attributes} mask="url(#fc-stroke-{id}-{index})"/>"#);
        }
        (false, _) => {
            let _ = write!(body, r#"{geometry}{attributes}/>"#);
        }
    }
}

/// The `filter` (drop shadows, layer blur) and `mix-blend-mode` of an item's group, with the filter's definition.
/// Empty when the item has neither.
pub(super) fn group_effects(item: &Item) -> (String, String) {
    let Some(paint) = &item.paint else { return (String::new(), String::new()) };
    let mut attributes = String::new();
    let mut defs = String::new();
    let mut primitives = String::new();
    let mut shadows = Vec::new();
    let mut blur = 0.0;
    for (index, effect) in paint.visible_effects().enumerate() {
        match effect {
            EffectKind::DropShadow(shadow) => {
                let result = format!("shadow{index}");
                let _ = write!(
                    primitives,
                    concat!(
                        r#"<feGaussianBlur in="SourceAlpha" stdDeviation="{blur}" result="blur{index}"/>"#,
                        r#"<feOffset in="blur{index}" dx="{dx}" dy="{dy}" result="offset{index}"/>"#,
                        r#"<feFlood flood-color="{color}" flood-opacity="{alpha}" result="color{index}"/>"#,
                        r#"<feComposite in="color{index}" in2="offset{index}" operator="in" result="{result}"/>"#
                    ),
                    blur = num(shadow.blur * 0.5),
                    index = index,
                    dx = num(shadow.offset.x),
                    dy = num(shadow.offset.y),
                    color = hex(shadow.color),
                    alpha = num(f32::from(shadow.color.0[3]) / 255.0),
                    result = result,
                );
                shadows.push(result);
            }
            EffectKind::LayerBlur { radius } => blur = *radius,
            EffectKind::InnerShadow(_) | EffectKind::BackgroundBlur { .. } => {}
        }
    }
    if !shadows.is_empty() || blur > 0.0 {
        let id = item.id;
        let mut filter = primitives;
        if !shadows.is_empty() {
            filter.push_str("<feMerge>");
            for shadow in &shadows {
                let _ = write!(filter, r#"<feMergeNode in="{shadow}"/>"#);
            }
            filter.push_str(r#"<feMergeNode in="SourceGraphic"/></feMerge>"#);
        }
        if blur > 0.0 {
            let _ = write!(filter, r#"<feGaussianBlur stdDeviation="{}"/>"#, num(blur * 0.5));
        }
        let _ =
            write!(defs, r#"<filter id="fc-fx-{id}" x="-50%" y="-50%" width="200%" height="200%">{filter}</filter>"#);
        let _ = write!(attributes, r#" filter="url(#fc-fx-{id})""#);
    }
    if !paint.blend.is_normal() {
        let _ = write!(attributes, r#" style="mix-blend-mode:{}""#, escape(paint.blend.css_name()));
    }
    (attributes, defs)
}

fn hex(color: Rgba) -> String {
    let [red, green, blue, _] = color.0;
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// A mask group's clip path: the mask shape, placed with its own transform.
pub(super) fn mask_clip(out: &mut String, group: u64, mask: &Item, geometry: &str) {
    let _ = write!(
        out,
        r#"<clipPath id="fc-mask-{group}">{geometry}{}/></clipPath>"#,
        transform_attribute(&mask.transform)
    );
}

#[cfg(test)]
mod tests {
    use crate::kinds::{Group, Polygon};
    use crate::math::v2;
    use crate::model::{Document, ItemKind, Rgba};
    use crate::paint::{Effect, EffectKind, Fill, FillKind, GradientStop, Paint, Shadow, StrokeAlign, StrokeStyle};

    fn no_assets(_: &str) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn a_star_with_a_gradient_a_dashed_outside_stroke_and_a_shadow_exports_them_all() {
        let mut doc = Document::default();
        let star = doc.add_item(ItemKind::Polygon(Polygon::star()), v2(0.0, 0.0), v2(100.0, 100.0));
        let style = &mut doc.item_mut(star).unwrap().style;
        style.stroke = Rgba::rgb(24, 20, 32);
        style.stroke_width = 2.0;
        let stops = vec![
            GradientStop::new(0.0, Rgba::rgb(255, 0, 0)),
            GradientStop::new(1.0, Rgba::rgb(0, 0, 255)),
        ];
        let paint = Paint {
            fills: vec![Fill { kind: FillKind::Radial { stops }, opacity: 0.5, is_visible: true }],
            stroke: StrokeStyle { align: Some(StrokeAlign::Outside), dashes: vec![4.0, 2.0], ..Default::default() },
            effects: vec![
                Effect { kind: EffectKind::DropShadow(Shadow::new_drop()), is_visible: true },
                Effect { kind: EffectKind::InnerShadow(Shadow::new_drop()), is_visible: true },
            ],
            blend: crate::paint::BlendMode::Multiply,
            ..Paint::default()
        };
        doc.item_mut(star).unwrap().paint = Some(paint);
        let svg = crate::export::svg::export(&doc, &[star], &no_assets).unwrap().svg;
        for expected in [
            "<polygon points=",
            "radialGradient",
            r#"fill-opacity="0.5""#,
            r#"stroke-dasharray="4 2""#,
            "mask=\"url(#fc-stroke-",
            "fc-inner-",
            "<feMerge>",
            "mix-blend-mode:multiply",
        ] {
            assert!(svg.contains(expected), "{expected} in {svg}");
        }
    }

    #[test]
    fn an_angular_gradient_exports_as_clipped_wedges_that_follow_its_stops() {
        let mut doc = Document::default();
        let rect = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(100.0, 40.0));
        let stops = vec![GradientStop::new(0.0, Rgba::rgb(255, 0, 0)), GradientStop::new(1.0, Rgba::rgb(0, 0, 255))];
        let fill = Fill { kind: FillKind::Angular { angle_degrees: 0.0, stops }, opacity: 0.5, is_visible: true };
        doc.item_mut(rect).unwrap().paint = Some(Paint { fills: vec![fill], ..Default::default() });
        let svg = crate::export::svg::export(&doc, &[rect], &no_assets).unwrap().svg;
        assert!(svg.contains(&format!(r#"<clipPath id="fc-fill-{rect}-0"><rect"#)), "{svg}");
        assert!(svg.contains(r#"opacity="0.5" shape-rendering="crispEdges""#), "{svg}");
        assert_eq!(svg.matches(r#"<path d="M0 0L"#).count(), crate::paint::ANGULAR_WEDGES);
        assert!(svg.contains(r##"fill="#fe0001""##), "red at the start: {svg}");
        assert!(svg.contains(r##"fill="#0100fe""##), "blue at the end: {svg}");
    }

    #[test]
    fn a_text_with_gradient_fills_is_drawn_again_over_its_colour_and_an_angular_one_is_clipped_to_the_glyphs() {
        let mut doc = Document::default();
        let text = doc.add_item(ItemKind::Text { text: "Hi".into(), font_size: 40.0 }, v2(0.0, 0.0), v2(80.0, 50.0));
        let stops = vec![GradientStop::new(0.0, Rgba::rgb(255, 0, 0)), GradientStop::new(1.0, Rgba::rgb(0, 0, 255))];
        let fill = |kind| Fill { kind, opacity: 1.0, is_visible: true };
        let fills = vec![
            fill(FillKind::Linear { angle_degrees: 0.0, stops: stops.clone() }),
            fill(FillKind::Angular { angle_degrees: 0.0, stops }),
            fill(FillKind::Image { asset: "a".repeat(64), fit: crate::paint::ImageFit::Fill, scale: 1.0 }),
        ];
        doc.item_mut(text).unwrap().paint = Some(Paint { fills, ..Default::default() });
        let svg = crate::export::svg::export(&doc, &[text], &no_assets).unwrap().svg;
        assert_eq!(svg.matches("<text ").count(), 3, "its colour, the linear fill, and the angular fill's clip: {svg}");
        assert!(svg.contains(&format!(r#"<linearGradient id="fc-fill-{text}-0""#)), "{svg}");
        assert!(svg.contains(&format!(r##" fill="url(#fc-fill-{text}-0)""##)), "{svg}");
        assert!(svg.contains(&format!(r#"<clipPath id="fc-fill-{text}-1"><text "#)), "{svg}");
        assert_eq!(svg.matches(r#"<path d="M0 0L"#).count(), crate::paint::ANGULAR_WEDGES);
    }

    #[test]
    fn a_mask_group_clips_its_members_to_its_lowest_one() {
        let mut doc = Document::default();
        let group = doc.add_item(ItemKind::Group(Group { is_mask: true }), v2(0.0, 0.0), v2(100.0, 100.0));
        let mask = doc.add_item(ItemKind::Ellipse, v2(0.0, 0.0), v2(100.0, 100.0));
        let shown = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(100.0, 100.0));
        for member in [mask, shown] {
            doc.item_mut(member).unwrap().group = Some(group);
        }
        let svg = crate::export::svg::export(&doc, &[group], &no_assets).unwrap().svg;
        assert!(svg.contains(&format!(r#"<clipPath id="fc-mask-{group}"><ellipse"#)), "{svg}");
        assert!(svg.contains(&format!(r#"clip-path="url(#fc-mask-{group})""#)));
        assert_eq!(svg.matches("<ellipse").count(), 1, "the mask itself isn't drawn");
    }

    #[test]
    fn stacked_strokes_are_one_element_each_bottom_first_and_the_widest_sets_the_mask() {
        use crate::paint::StrokeLayer;
        let mut doc = Document::default();
        let rect = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(100.0, 100.0));
        let item = doc.item_mut(rect).unwrap();
        item.style.stroke = Rgba::rgb(255, 0, 0);
        item.style.stroke_width = 8.0;
        let top = StrokeLayer::new(Rgba::rgb(0, 0, 255), 16.0);
        let mut hidden = StrokeLayer::new(Rgba::rgb(0, 255, 0), 30.0);
        hidden.is_visible = false;
        item.paint = Some(Paint {
            strokes: vec![top, hidden],
            stroke: StrokeStyle { align: Some(StrokeAlign::Outside), ..Default::default() },
            ..Paint::default()
        });
        let svg = crate::export::svg::export(&doc, &[rect], &no_assets).unwrap().svg;
        let red = svg.find(r##"stroke="#ff0000""##).expect("the first stroke is drawn");
        let blue = svg.find(r##"stroke="#0000ff""##).expect("the stroke over it is drawn");
        assert!(red < blue, "the top stroke is written last, so it covers the first");
        assert!(svg.contains(r#"stroke-width="16""#) && svg.contains(r#"stroke-width="32""#), "doubled for outside");
        assert!(!svg.contains("#00ff00"), "a hidden stroke is not drawn");
        assert!(svg.contains("fc-stroke-") && svg.matches("<mask").count() == 2);
    }
}
