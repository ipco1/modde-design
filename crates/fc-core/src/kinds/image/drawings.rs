//! Drawings on an image, baked into its picture (DR5.17.6): "Download original" in the image viewer and the
//! `image_export` tool save the whole picture at its own size with the strokes stuck to its card drawn on it.
//!
//! The strokes are placed in the picture's pixels through the card's crop, so what was drawn on a cropped card
//! lands on the same spot of the uncropped picture. [`baked_svg`] builds the SVG; the caller rasterizes it
//! (`fc_render::png`), so fc-core stays free of pixels. Writing into a `String` can't fail, so the results of
//! `write!` are dropped.

use super::Crop;
use crate::kinds::drawing::{Drawing, Stroke, StrokeTool};
use crate::math::{V2, v2};
use crate::model::{Document, Id, Item, ItemKind, Transform};
use std::fmt::Write as _;

/// Opacity of highlighter ink, as the canvas paints it.
pub const HIGHLIGHTER_OPACITY: f32 = 0.4;
/// Pressure changes smaller than this along a stroke draw it as one line instead of one segment per step.
const EVEN_PRESSURE: f32 = 0.02;

/// The shown drawings stuck to `image`, in draw order.
pub fn drawings_on(doc: &Document, image: Id) -> Vec<&Item> {
    doc.items
        .iter()
        .filter(|item| !item.is_hidden)
        .filter(|item| matches!(&item.kind, ItemKind::Drawing(drawing) if drawing.attached_to == Some(image)))
        .collect()
}

/// A raster picture as a `data:` URL for [`baked_svg`], by its file's extension. `None` for files the bake can't
/// draw on (see [`picture_mime`]): those download as they are.
pub fn picture_href(asset: &str, bytes: &[u8]) -> Option<String> {
    let mime = picture_mime(asset)?;
    Some(format!("data:{mime};base64,{}", crate::export::svg::base64(bytes)))
}

/// The MIME type of a picture the bake draws on, by its file's extension: PNG, JPEG and WebP. `None` for videos,
/// GIFs (a still can't keep their frames), SVG and BMP files.
pub fn picture_mime(asset: &str) -> Option<&'static str> {
    let extension = asset.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    match extension.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

/// An SVG of the picture of `source_size` pixels (`picture_href`, a `data:` URL) with the shown drawings stuck to
/// its card on top, one SVG unit per picture pixel. `None` when the item isn't on the board, isn't a media card or
/// has no drawing on it.
pub fn baked_svg(doc: &Document, image: Id, source_size: [u32; 2], picture_href: &str) -> Option<String> {
    let card = doc.item(image)?;
    if !matches!(card.kind, ItemKind::Media { .. }) {
        return None;
    }
    let drawings = drawings_on(doc, image);
    if drawings.is_empty() {
        return None;
    }
    let [width, height] = source_size.map(|side| side.max(1) as f32);
    let place = Placement::of(card, v2(width, height));
    let mut svg = String::new();
    let _ = write!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">"#
    );
    let _ = write!(svg, r#"<image href="{picture_href}" width="{width}" height="{height}"/>"#);
    for item in drawings {
        let ItemKind::Drawing(drawing) = &item.kind else { continue };
        write_drawing(&mut svg, &place, &item.transform, drawing);
    }
    svg.push_str("</svg>");
    Some(svg)
}

/// How world points on the card map to the picture's pixels.
struct Placement {
    card: Transform,
    /// The card's picture area (without the caption row), world units.
    shown: V2,
    crop: Crop,
    source: V2,
}

impl Placement {
    fn of(card: &Item, source: V2) -> Placement {
        let caption = if card.caption.is_empty() { 0.0 } else { super::CAPTION_HEIGHT };
        let shown = v2(card.transform.size.x.max(1e-3), (card.transform.size.y - caption).max(1e-3));
        let crop = card.image.as_ref().and_then(|edits| edits.crop).unwrap_or(Crop::FULL);
        Placement { card: card.transform, shown, crop, source }
    }

    /// The picture pixel under a world point.
    fn pixel(&self, world: V2) -> V2 {
        let local = self.card.world_to_local(world) + self.card.size * 0.5;
        let share = v2(local.x / self.shown.x, local.y / self.shown.y);
        let picture = v2(self.crop.x + share.x * self.crop.width, self.crop.y + share.y * self.crop.height);
        v2(picture.x * self.source.x, picture.y * self.source.y)
    }

    /// Picture pixels per world unit, along the card's width.
    fn pixels_per_unit(&self) -> f32 {
        self.source.x * self.crop.width / self.shown.x / self.card.scale.max(1e-4)
    }
}

/// One drawing's strokes, highlighter under pencil as the canvas paints them.
fn write_drawing(svg: &mut String, place: &Placement, transform: &Transform, drawing: &Drawing) {
    for tool in [StrokeTool::Highlighter, StrokeTool::Pencil] {
        for stroke in drawing.strokes.iter().filter(|stroke| stroke.tool == tool) {
            write_stroke(svg, place, transform, stroke);
        }
    }
}

/// A stroke as round-capped lines: one polyline when its pressure is even (and always for the highlighter, which
/// would darken where segments overlap), else one segment per step, each as wide as its pressure.
fn write_stroke(svg: &mut String, place: &Placement, transform: &Transform, stroke: &Stroke) {
    let points: Vec<(V2, f32)> = stroke
        .points
        .iter()
        .map(|point| (place.pixel(transform.local_to_world(point.pos())), point.pressure))
        .collect();
    let width = stroke.width * transform.scale * place.pixels_per_unit();
    let [red, green, blue, alpha] = stroke.color.0;
    let mut opacity = f32::from(alpha) / 255.0;
    if stroke.tool == StrokeTool::Highlighter {
        opacity *= HIGHLIGHTER_OPACITY;
    }
    let paint = format!(
        "fill=\"none\" stroke=\"rgb({red},{green},{blue})\" stroke-opacity=\"{opacity}\" \
         stroke-linecap=\"round\" stroke-linejoin=\"round\""
    );
    let pressures = points.iter().map(|(_, pressure)| *pressure);
    let lowest = pressures.clone().fold(1.0_f32, f32::min);
    let highest = pressures.fold(0.0_f32, f32::max);
    let is_even = highest - lowest <= EVEN_PRESSURE;
    if is_even || stroke.tool == StrokeTool::Highlighter || points.len() < 2 {
        let pressure = if points.is_empty() { 1.0 } else { highest };
        let mut path = String::new();
        for (index, (point, _)) in points.iter().enumerate() {
            let command = if index == 0 { 'M' } else { 'L' };
            let _ = write!(path, "{command}{:.2} {:.2} ", point.x, point.y);
        }
        if let [(only, _)] = points.as_slice() {
            // A dot: a zero-length line still draws its round caps.
            let _ = write!(path, "L{:.2} {:.2}", only.x, only.y);
        }
        let _ = write!(svg, r#"<path d="{}" stroke-width="{:.2}" {paint}/>"#, path.trim_end(), width * pressure);
        return;
    }
    for pair in points.windows(2) {
        let ((from, from_pressure), (to, to_pressure)) = (pair[0], pair[1]);
        let segment_width = width * (from_pressure + to_pressure) * 0.5;
        let _ = write!(
            svg,
            r#"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke-width="{segment_width:.2}" {paint}/>"#,
            from.x, from.y, to.x, to.y
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::drawing::StrokePoint;
    use crate::kinds::image::ImageEdits;
    use crate::assets::MediaKind;
    use crate::model::Rgba;

    /// A 200 × 100 image card showing a 2 000 × 1 000 picture, with a drawing of one stroke stuck to it.
    fn image_with_a_drawing(crop: Option<Crop>) -> (Document, Id) {
        let mut doc = Document::default();
        let kind = ItemKind::Media { asset: "a.png".into(), media: MediaKind::Image };
        let image = doc.add_item(kind, v2(100.0, 50.0), v2(200.0, 100.0));
        doc.item_mut(image).unwrap().image = crop.map(|crop| ImageEdits { crop: Some(crop), ..Default::default() });
        let point = |x: f32, y: f32| StrokePoint { x, y, pressure: 1.0 };
        let stroke = Stroke {
            points: vec![point(-50.0, 0.0), point(50.0, 0.0)],
            tool: StrokeTool::Pencil,
            color: Rgba::rgb(200, 0, 0),
            width: 2.0,
        };
        let drawing = Drawing { strokes: vec![stroke], attached_to: Some(image), has_frame: false };
        doc.add_item(ItemKind::Drawing(drawing), v2(100.0, 50.0), v2(100.0, 4.0));
        (doc, image)
    }

    #[test]
    fn strokes_land_on_the_picture_pixels_the_card_showed_them_on() {
        let (doc, image) = image_with_a_drawing(None);
        let svg = baked_svg(&doc, image, [2_000, 1_000], "data:image/png;base64,").unwrap();
        assert!(svg.contains(r#"width="2000" height="1000""#), "{svg}");
        // The stroke ran across the middle of the card, 50 to 150 units in: 500 to 1 500 pixels, 20 px wide.
        assert!(svg.contains(r#"d="M500.00 500.00 L1500.00 500.00" stroke-width="20.00""#), "{svg}");
    }

    #[test]
    fn a_cropped_card_maps_its_strokes_back_into_the_whole_picture() {
        let right_half = Crop { x: 0.5, y: 0.0, width: 0.5, height: 1.0 };
        let (doc, image) = image_with_a_drawing(Some(right_half));
        let svg = baked_svg(&doc, image, [2_000, 1_000], "data:image/png;base64,").unwrap();
        // The card showed pixels 1 000–2 000 across its 200 units: 5 px per unit.
        assert!(svg.contains(r#"d="M1250.00 500.00 L1750.00 500.00" stroke-width="10.00""#), "{svg}");
    }

    #[test]
    fn an_image_without_drawings_or_a_missing_item_bakes_nothing() {
        let (mut doc, image) = image_with_a_drawing(None);
        assert!(baked_svg(&doc, 999, [10, 10], "").is_none());
        doc.items.retain(|item| item.id == image);
        assert!(baked_svg(&doc, image, [10, 10], "").is_none());
    }
}
