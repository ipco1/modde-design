//! Motion blur's average (MO18): the pictures of a frame's instants added up and divided, so a layer that moved
//! while the shutter was open smears along its path. Which instants to draw, and which look the same, is
//! `fc_core::motion::blur` and `PosedBoard::blur_samples`; this is only the pixel sum, shared by the renders
//! (`video.rs`) and the viewer's preview.
//!
//! Budget: one 16-bit sum per channel, so a 1920 × 1080 frame holds 16.6 MB while it accumulates (a 4096 × 4096 one
//! 134 MB, the render's largest). The sums can't overflow: at most [`fc_core::motion::blur::MAX_SAMPLES`] pictures
//! of 255 fit in 16 bits.

use crate::raster::{self, Png};
use fc_core::export::svg::{self, Framing, SkippedItem};
use fc_core::motion::blur::MAX_SAMPLES;
use fc_core::motion::composition::Composition;
use fc_core::motion::pose_cache::PosedBoard;
use fc_core::Document;
use resvg::tiny_skia;

/// The instants around a frame a blurred render draws, or `None` when this composition renders sharp (its switch
/// is off, the shutter is shut, or no layer, nested ones included, has its switch on).
pub fn offsets(doc: &Document, composition: &Composition) -> Option<Vec<f32>> {
    let expanded = fc_core::motion::instances::with_instances(doc, composition);
    if !expanded.is_blurred(None) {
        return None;
    }
    let settings = composition.motion_blur;
    Some(settings.offsets_ms(composition.frame_ms(), settings.samples))
}

/// A blurred picture of a composition's frame, with what the export left out.
pub struct Still {
    pub png: Png,
    pub skipped: Vec<SkippedItem>,
}

/// The composition at `time_ms` drawn as its render draws it, motion blur included (the `composition_render`
/// tool's pictures). `None` when nothing is blurred: the caller keeps its own, cheaper path.
pub fn still(
    doc: &Document,
    composition: &Composition,
    time_ms: f32,
    scale: f32,
    framing: &Framing,
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Option<Still>, String> {
    let Some(offsets) = offsets(doc, composition) else { return Ok(None) };
    let mut posed = PosedBoard::default();
    let samples = posed.blur_samples(doc, 0, composition, time_ms, &offsets);
    let mut sum: Option<Accumulator> = None;
    let mut skipped = Vec::new();
    let mut size = (0, 0, scale);
    for sample in &samples {
        posed.pose_sampled_at(doc, 0, composition, time_ms, sample.offset_ms);
        let export = svg::export_framed(&posed.doc, &[composition.frame], read_asset, framing.clone())
            .map_err(|error| error.to_string())?;
        size = raster::fitted_size(export.size, scale);
        let pixmap = raster::pixels(&export.svg, export.size, size.0, size.1)?;
        sum.get_or_insert_with(|| Accumulator::new(size.0, size.1)).add(&pixmap, sample.weight)?;
        skipped = export.skipped;
    }
    let Some(sum) = sum else { return Ok(None) };
    let bytes = sum.finish().encode_png().map_err(|error| format!("PNG encoding failed: {error}"))?;
    Ok(Some(Still { png: Png { bytes, width: size.0, height: size.1, scale: size.2 }, skipped }))
}

/// Pictures of one size added together, weighted.
pub struct Accumulator {
    width: u32,
    height: u32,
    /// Premultiplied RGBA, each channel the weighted sum of the pictures' channels.
    sums: Vec<u16>,
    weight: u32,
}

impl Accumulator {
    pub fn new(width: u32, height: u32) -> Self {
        Accumulator { width, height, sums: vec![0; width as usize * height as usize * 4], weight: 0 }
    }

    /// Adds `picture` `weight` times. A picture of another size or more than [`MAX_SAMPLES`] in all is refused.
    pub fn add(&mut self, picture: &tiny_skia::Pixmap, weight: u32) -> Result<(), String> {
        if picture.width() != self.width || picture.height() != self.height {
            return Err("the blurred pictures differ in size".into());
        }
        if self.weight + weight > MAX_SAMPLES {
            return Err(format!("motion blur averages at most {MAX_SAMPLES} pictures"));
        }
        self.weight += weight;
        let weight = weight as u16;
        for (sum, channel) in self.sums.iter_mut().zip(picture.data()) {
            *sum += u16::from(*channel) * weight;
        }
        Ok(())
    }

    /// The average of what was added: premultiplied pixels, as tiny-skia keeps them (a premultiplied average is the
    /// right blend, so a half-covered pixel stays half as opaque). Nothing added is a clear picture.
    pub fn finish(self) -> tiny_skia::Pixmap {
        let mut pixmap = tiny_skia::Pixmap::new(self.width, self.height).expect("a picture was added at this size");
        if self.weight == 0 {
            return pixmap;
        }
        let total = self.weight;
        for (channel, sum) in pixmap.data_mut().iter_mut().zip(&self.sums) {
            // Rounded to nearest.
            *channel = ((u32::from(*sum) + total / 2) / total) as u8;
        }
        pixmap
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(red: u8, alpha: u8) -> tiny_skia::Pixmap {
        let mut pixmap = tiny_skia::Pixmap::new(2, 1).unwrap();
        for pixel in pixmap.pixels_mut() {
            *pixel = tiny_skia::PremultipliedColorU8::from_rgba(red.min(alpha), 0, 0, alpha).unwrap();
        }
        pixmap
    }

    #[test]
    fn the_average_is_weighted_and_rounded() {
        let mut sum = Accumulator::new(2, 1);
        sum.add(&solid(200, 255), 1).unwrap();
        sum.add(&solid(0, 255), 3).unwrap();
        let average = sum.finish();
        assert_eq!(average.pixels()[0].red(), 50);
        assert_eq!(average.pixels()[0].alpha(), 255);
    }

    #[test]
    fn a_picture_that_covers_half_the_instants_is_half_as_opaque() {
        let mut sum = Accumulator::new(2, 1);
        sum.add(&solid(255, 255), 1).unwrap();
        sum.add(&tiny_skia::Pixmap::new(2, 1).unwrap(), 1).unwrap();
        let average = sum.finish();
        assert_eq!(average.pixels()[1].alpha(), 128);
    }

    #[test]
    fn too_many_pictures_or_another_size_are_refused() {
        let mut sum = Accumulator::new(2, 1);
        assert!(sum.add(&solid(1, 255), MAX_SAMPLES).is_ok());
        assert!(sum.add(&solid(1, 255), 1).is_err());
        assert!(Accumulator::new(3, 1).add(&solid(1, 255), 1).is_err());
    }
}
