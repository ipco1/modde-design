//! The picture of a design space (DR5.21.4): its cover frame, or all its top-level layers framed together
//! (`fc_core::space_card::preview_content`), drawn by the Design renderer (the SVG export rasterized with resvg) so
//! the cards on Draft, the agent's `space_preview_read` and an export show the same pixels.

use fc_core::Document;
use fc_core::space_card::{self, PreviewContent};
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
/// an empty space; `read_asset` gives an image file's bytes by its asset id.
pub fn render(
    doc: &Document,
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
    side: u32,
) -> Result<Option<SpacePicture>, String> {
    let Some(content) = space_card::preview_content(doc) else { return Ok(None) };
    let framing = fc_core::export::svg::Framing { area: content.area, ..Default::default() };
    let export = fc_core::export::svg::export_framed(doc, &content.items, read_asset, framing)
        .map_err(|error| error.to_string())?;
    let (width, height) = fit(export.size, side.clamp(MIN_SIDE, MAX_SIDE));
    let pixmap = crate::raster::pixels(&export.svg, export.size, width, height)?;
    Ok(Some(SpacePicture { pixmap, content, skipped: export.skipped }))
}

/// The pixel size of a picture of `size` world units whose longest side is `side`.
fn fit(size: fc_core::V2, side: u32) -> (u32, u32) {
    let longest = size.x.max(size.y).max(1.0);
    let width = (size.x / longest * side as f32).round().max(1.0) as u32;
    let height = (size.y / longest * side as f32).round().max(1.0) as u32;
    (width, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::kinds::frame::Frame;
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
}
