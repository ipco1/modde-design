//! The picture of a design space (DR5.21.4): its cover frame, or all its visible top-level layers framed together
//! (`fc_core::space_card::preview_content`), drawn by the Design renderer so the cards on Draft, the agent's
//! `space_preview_read` and an export show the same pixels. A flat space is its SVG export rasterized with resvg; a
//! space with Design 3D layers (which SVG can't hold) goes through the projected compositor that `design_render`
//! and Copy as PNG use.

use crate::raster::projection;
use fc_core::math::Aabb;
use fc_core::projection::Scopes;
use fc_core::space_card::{self, PreviewContent};
use fc_core::{Document, V2};
use resvg::tiny_skia;

/// Longest side a space picture may ask for (px).
pub const MAX_SIDE: u32 = 2_048;
/// Shortest side a space picture renders at (px), so a thin strip still has pixels.
const MIN_SIDE: u32 = 1;

/// A rendered space picture.
pub struct SpacePicture {
    /// Premultiplied RGBA, `width` × `height`.
    pub pixmap: tiny_skia::Pixmap,
    /// What it shows.
    pub content: PreviewContent,
    /// Layers SVG can't draw (videos), left out of the picture.
    pub skipped: Vec<fc_core::export::svg::SkippedItem>,
}

/// Renders a design space's board with its longest side `side` pixels (clamped to 1–[`MAX_SIDE`]). `Ok(None)` for
/// an empty space; `read_asset` gives an image file's bytes by its asset id. A space with 3D layers comes out near
/// that size: the projected compositor holds the scale to its own limits.
pub fn render(
    doc: &Document,
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
    side: u32,
) -> Result<Option<SpacePicture>, String> {
    let Some(content) = space_card::preview_content(doc) else { return Ok(None) };
    let side = side.clamp(MIN_SIDE, MAX_SIDE);
    let has_3d_layers = !Scopes::new(doc).selected_roots(doc, &content.items).is_empty();
    let picture = if has_3d_layers {
        render_projected(doc, read_asset, side, content)?
    } else {
        render_flat(doc, read_asset, side, content)?
    };
    Ok(Some(picture))
}

/// The SVG export of the layers, rasterized to `side` pixels on its longest side.
fn render_flat(
    doc: &Document,
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
    side: u32,
    content: PreviewContent,
) -> Result<SpacePicture, String> {
    let framing = fc_core::export::svg::Framing { area: content.area, ..Default::default() };
    let export = fc_core::export::svg::export_framed(doc, &content.items, read_asset, framing)
        .map_err(|error| error.to_string())?;
    let (width, height) = fit(export.size, side);
    let pixmap = crate::raster::pixels(&export.svg, export.size, width, height)?;
    Ok(SpacePicture { pixmap, content, skipped: export.skipped })
}

/// The layers through the projected compositor, at the scale that gives `side` pixels on the longest side of the
/// layers' box.
fn render_projected(
    doc: &Document,
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
    side: u32,
    content: PreviewContent,
) -> Result<SpacePicture, String> {
    let size = content_size(doc, &content);
    let scale = side as f32 / size.x.max(size.y).max(1.0);
    let (png, skipped) = projection::design_png(doc, &content.items, read_asset, scale)?;
    let pixmap = tiny_skia::Pixmap::decode_png(&png.bytes)
        .map_err(|error| format!("the projected picture did not decode: {error}"))?;
    Ok(SpacePicture { pixmap, content, skipped })
}

/// The box the layers cover, in world units: the cover frame's box, or every layer's box together.
fn content_size(doc: &Document, content: &PreviewContent) -> V2 {
    let boxes = content.items.iter().filter_map(|id| doc.item(*id)).map(|item| item.transform.aabb());
    let union = boxes.reduce(|a, b| Aabb { min: a.min.min(b.min), max: a.max.max(b.max) });
    let bounds = content.area.or(union).unwrap_or(Aabb { min: V2::ZERO, max: V2::ZERO });
    bounds.max - bounds.min
}

/// The pixel size of a picture of `size` world units whose longest side is `side`.
fn fit(size: V2, side: u32) -> (u32, u32) {
    let longest = size.x.max(size.y).max(1.0);
    let width = (size.x / longest * side as f32).round().max(1.0) as u32;
    let height = (size.y / longest * side as f32).round().max(1.0) as u32;
    (width, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::kinds::frame::Frame;
    use fc_core::projection::Projection;
    use fc_core::{ItemKind, Rgba, v2};

    fn space_with_two_frames() -> (Document, fc_core::Id) {
        let mut doc = Document::default();
        let phone = doc.add_item(ItemKind::Frame(Frame::default()), v2(195.0, 422.0), v2(390.0, 844.0));
        let desktop = doc.add_item(ItemKind::Frame(Frame::default()), v2(1_200.0, 512.0), v2(1_440.0, 1_024.0));
        doc.item_mut(phone).unwrap().style.fill = Rgba::rgb(200, 30, 30);
        (doc, desktop)
    }

    #[test]
    fn an_empty_space_has_no_picture() {
        assert!(render(&Document::default(), &|_| None, 256).unwrap().is_none());
    }

    #[test]
    fn a_space_picture_frames_every_frame_until_a_cover_is_set() {
        let (mut doc, desktop) = space_with_two_frames();
        let all = render(&doc, &|_| None, 512).unwrap().unwrap();
        assert_eq!(all.content.items.len(), 2);
        assert_eq!(all.pixmap.width(), 512, "the longest side is the side asked for");
        let ItemKind::Frame(frame) = &mut doc.item_mut(desktop).unwrap().kind else { unreachable!() };
        frame.is_cover = true;
        let cover = render(&doc, &|_| None, 512).unwrap().unwrap();
        assert_eq!(cover.content.cover, Some(desktop));
        assert_eq!((cover.pixmap.width(), cover.pixmap.height()), (512, 364), "the cover's 1440 × 1024 shape");
    }

    #[test]
    fn a_huge_side_is_held_to_the_budget() {
        let (doc, _) = space_with_two_frames();
        let picture = render(&doc, &|_| None, 1_000_000).unwrap().unwrap();
        assert_eq!(picture.pixmap.width().max(picture.pixmap.height()), MAX_SIDE);
    }

    #[test]
    fn a_space_whose_layers_are_all_hidden_has_no_picture() {
        let (mut doc, _) = space_with_two_frames();
        for item in &mut doc.items {
            item.is_hidden = true;
        }
        assert!(render(&doc, &|_| None, 256).unwrap().is_none());
    }

    /// A 640 × 480 frame with 3D perspective holding two planes turned the opposite ways.
    fn space_with_a_3d_frame() -> Document {
        let mut doc = Document::default();
        let center = v2(320.0, 240.0);
        let root = doc.add_item(ItemKind::Frame(Frame::default()), center, v2(640.0, 480.0));
        let artboard = doc.item_mut(root).unwrap();
        artboard.style.fill = Rgba::TRANSPARENT;
        artboard.projection = Some(Projection { distance: Some(800.0), ..Projection::default() });
        for (color, angle) in [(Rgba::rgb(235, 64, 112), 38.0), (Rgba::rgb(36, 159, 214), -38.0)] {
            let plane = doc.add_item(ItemKind::Rect { radius: 0.0 }, center, v2(300.0, 220.0));
            let item = doc.item_mut(plane).unwrap();
            item.frame = Some(root);
            item.style.fill = color;
            item.projection = Some(Projection { rotation_y_deg: angle, ..Projection::default() });
        }
        doc
    }

    #[test]
    fn a_space_with_3d_layers_still_gets_a_picture_with_the_planes_drawn() {
        let doc = space_with_a_3d_frame();
        let picture = render(&doc, &|_| None, 256).unwrap().expect("the 3D frame is a layer to picture");
        assert_eq!((picture.pixmap.width(), picture.pixmap.height()), (256, 192), "the frame's 4:3 at the side asked");
        let is_painted = picture.pixmap.pixels().iter().any(|pixel| pixel.alpha() > 0);
        assert!(is_painted, "the turned planes are in the picture");
    }
}
