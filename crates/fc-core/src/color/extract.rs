//! Palette extraction (DR5.11.3): the main colours of an image, from its decoded pixels.
//!
//! The pixels are binned into a 15-bit RGB histogram, then the bins are clustered with weighted k-means in OKLab,
//! so the result follows what the eye groups together. The first centres are chosen deterministically (the most
//! common colour, then each time the colour farthest from the chosen ones), so one image always gives the same
//! palette. Callers decode the image (fc-core does no image I/O) and should pass a thumbnail: the cost is linear
//! in the pixel count up to [`MAX_SAMPLES`], then constant.

use super::convert::{Oklab, oklab_to_rgba, rgba_to_oklab};
use crate::model::Rgba;

/// Pixels looked at, at most. Larger images are sampled with a stride. 65 536 samples of a 256 × 256 thumbnail
/// take a few milliseconds.
pub const MAX_SAMPLES: usize = 65_536;
/// Pixels more transparent than this (alpha 0–255) are ignored.
const MIN_ALPHA: u8 = 128;
/// Bits kept per channel in the histogram: 5 bits = 32 768 bins.
const HISTOGRAM_BITS: u32 = 5;
/// k-means rounds. The centres barely move after about 8 on photos.
const ROUNDS: usize = 12;
/// Two centres closer than this (squared OKLab distance) look like the same colour; the smaller one is dropped.
const SAME_COLOR_DISTANCE_SQUARED: f32 = 0.0016;
/// A colour covering less than this share of the opaque pixels is noise (an edge, a speck), not a main colour.
const MIN_SHARE: f32 = 0.005;

/// Up to `count` main colours of an image, most common first. `rgba` is tightly packed 8-bit RGBA (4 bytes per
/// pixel). An image with fewer distinct colours gives fewer; a fully transparent one gives none.
pub fn dominant_colors(rgba: &[u8], count: usize) -> Vec<Rgba> {
    let bins = histogram(rgba);
    if bins.is_empty() || count == 0 {
        return Vec::new();
    }
    let mut centres = first_centres(&bins, count);
    let mut weights = vec![0.0; centres.len()];
    for _ in 0..ROUNDS {
        let (moved, moved_weights) = refine(&bins, &centres);
        centres = moved;
        weights = moved_weights;
    }
    let total: f32 = weights.iter().sum();
    let is_main = |weight: f32| weight > 0.0 && weight >= total * MIN_SHARE;
    let mut clusters: Vec<(Oklab, f32)> = centres.into_iter().zip(weights).filter(|(_, w)| is_main(*w)).collect();
    clusters.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut kept: Vec<Oklab> = Vec::with_capacity(clusters.len());
    for (centre, _) in clusters {
        if kept.iter().all(|other| other.distance_squared(centre) >= SAME_COLOR_DISTANCE_SQUARED) {
            kept.push(centre);
        }
    }
    kept.into_iter().map(oklab_to_rgba).collect()
}

/// One histogram bin: the mean colour of its pixels and how many there were.
struct Bin {
    color: Oklab,
    weight: f32,
}

fn histogram(rgba: &[u8]) -> Vec<Bin> {
    let pixel_count = rgba.len() / 4;
    let stride = pixel_count.div_ceil(MAX_SAMPLES).max(1);
    let bin_count = 1usize << (HISTOGRAM_BITS * 3);
    let mut sums = vec![[0u32; 4]; bin_count];
    for pixel in rgba.as_chunks::<4>().0.iter().step_by(stride) {
        if pixel[3] < MIN_ALPHA {
            continue;
        }
        let shift = 8 - HISTOGRAM_BITS;
        let index = (usize::from(pixel[0] >> shift) << (HISTOGRAM_BITS * 2))
            | (usize::from(pixel[1] >> shift) << HISTOGRAM_BITS)
            | usize::from(pixel[2] >> shift);
        let sum = &mut sums[index];
        sum[0] += u32::from(pixel[0]);
        sum[1] += u32::from(pixel[1]);
        sum[2] += u32::from(pixel[2]);
        sum[3] += 1;
    }
    sums.into_iter()
        .filter(|sum| sum[3] > 0)
        .map(|[r, g, b, n]| {
            let mean = |total: u32| u8::try_from(total / n).unwrap_or(u8::MAX);
            Bin { color: rgba_to_oklab(Rgba([mean(r), mean(g), mean(b), u8::MAX])), weight: n as f32 }
        })
        .collect()
}

/// The heaviest bin, then repeatedly the bin farthest from every chosen centre (weighted by the square root of
/// its size, so a few stray pixels don't win over a real area of colour). Stops early when every bin is taken.
fn first_centres(bins: &[Bin], count: usize) -> Vec<Oklab> {
    let heaviest = bins.iter().max_by(|a, b| a.weight.total_cmp(&b.weight)).expect("bins is not empty");
    let mut centres = vec![heaviest.color];
    let mut nearest: Vec<f32> = bins.iter().map(|bin| bin.color.distance_squared(heaviest.color)).collect();
    while centres.len() < count {
        let score = |index: usize| nearest[index] * bins[index].weight.sqrt();
        let Some(farthest) = (0..bins.len()).max_by(|a, b| score(*a).total_cmp(&score(*b))) else { break };
        if nearest[farthest] <= 0.0 {
            break;
        }
        let centre = bins[farthest].color;
        centres.push(centre);
        for (distance, bin) in nearest.iter_mut().zip(bins) {
            *distance = distance.min(bin.color.distance_squared(centre));
        }
    }
    centres
}

/// One k-means round: each bin joins its nearest centre, each centre moves to its bins' weighted mean.
/// Returns the new centres and their total weights.
fn refine(bins: &[Bin], centres: &[Oklab]) -> (Vec<Oklab>, Vec<f32>) {
    let mut sums = vec![(0.0f32, 0.0f32, 0.0f32, 0.0f32); centres.len()];
    for bin in bins {
        let nearest = (0..centres.len())
            .min_by(|a, b| {
                let to_a = centres[*a].distance_squared(bin.color);
                let to_b = centres[*b].distance_squared(bin.color);
                to_a.total_cmp(&to_b)
            })
            .expect("there is at least one centre");
        let sum = &mut sums[nearest];
        sum.0 += bin.color.l * bin.weight;
        sum.1 += bin.color.a * bin.weight;
        sum.2 += bin.color.b * bin.weight;
        sum.3 += bin.weight;
    }
    let moved = sums
        .iter()
        .zip(centres)
        .map(|(sum, old)| {
            if sum.3 > 0.0 { Oklab { l: sum.0 / sum.3, a: sum.1 / sum.3, b: sum.2 / sum.3 } } else { *old }
        })
        .collect();
    (moved, sums.iter().map(|sum| sum.3).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An image made of `parts`: (colour, pixel count), as packed RGBA.
    fn image(parts: &[(Rgba, usize)]) -> Vec<u8> {
        parts.iter().flat_map(|(color, count)| std::iter::repeat_n(color.0, *count).flatten()).collect()
    }

    const RED: Rgba = Rgba([220, 30, 30, 255]);
    const BLUE: Rgba = Rgba([30, 60, 220, 255]);
    const CREAM: Rgba = Rgba([240, 230, 200, 255]);

    #[test]
    fn the_main_colours_come_back_most_common_first() {
        let pixels = image(&[(BLUE, 300), (RED, 600), (CREAM, 100)]);
        assert_eq!(dominant_colors(&pixels, 6), vec![RED, BLUE, CREAM]);
    }

    #[test]
    fn at_most_count_colours_come_back() {
        let pixels = image(&[(BLUE, 300), (RED, 600), (CREAM, 100)]);
        assert_eq!(dominant_colors(&pixels, 2).len(), 2);
    }

    #[test]
    fn a_speck_of_colour_is_not_a_main_colour() {
        let pixels = image(&[(RED, 1000), (BLUE, 2)]);
        assert_eq!(dominant_colors(&pixels, 6), vec![RED]);
    }

    #[test]
    fn transparent_pixels_are_ignored() {
        let pixels = image(&[(Rgba([0, 0, 0, 0]), 1000), (RED, 10)]);
        assert_eq!(dominant_colors(&pixels, 5), vec![RED]);
        assert!(dominant_colors(&image(&[(Rgba([9, 9, 9, 0]), 50)]), 5).is_empty());
    }

    #[test]
    fn a_gradient_gives_distinct_colours_and_the_same_result_every_time() {
        let pixels: Vec<u8> = (0..256 * 64).flat_map(|i| [(i % 256) as u8, 40, (255 - i % 256) as u8, 255]).collect();
        let palette = dominant_colors(&pixels, 6);
        assert_eq!(palette.len(), 6);
        assert_eq!(palette, dominant_colors(&pixels, 6));
        for (i, a) in palette.iter().enumerate() {
            for b in &palette[i + 1..] {
                assert!(rgba_to_oklab(*a).distance_squared(rgba_to_oklab(*b)) >= SAME_COLOR_DISTANCE_SQUARED);
            }
        }
    }
}
