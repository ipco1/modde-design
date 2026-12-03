//! An image with the drawings stuck to its card baked in (DR5.17.6): the image viewer's "Download original" and the
//! agent's `image_export` save the same PNG. The SVG comes from `fc_core::kinds::image::drawings::baked_svg`.

use fc_core::Document;
use fc_core::kinds::image::drawings;

/// The picture of the image card `image` (its file's `bytes`, named `asset`, `source_size` pixels) with its
/// drawings drawn on it, as a PNG at the picture's own size (within the raster budget). `Ok(None)` when nothing
/// would change: no drawing is stuck to it, or the file is a kind the bake keeps as it is (GIF, SVG, BMP, video).
pub fn render(
    doc: &Document,
    image: fc_core::Id,
    asset: &str,
    bytes: &[u8],
    source_size: [u32; 2],
) -> Result<Option<crate::Png>, String> {
    if drawings::drawings_on(doc, image).is_empty() {
        return Ok(None);
    }
    let Some(href) = drawings::picture_href(asset, bytes) else { return Ok(None) };
    let Some(svg) = drawings::baked_svg(doc, image, source_size, &href) else { return Ok(None) };
    let size = fc_core::v2(source_size[0].max(1) as f32, source_size[1].max(1) as f32);
    crate::raster::png(&svg, size, 1.0).map(Some)
}
