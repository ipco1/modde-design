//! Cutting a flat background out of a picture (DR5.5.6): "Remove background" for pictures whose edges are one plain
//! colour, such as a product on white, a logo on a flat colour or a sprite on a coloured sheet.
//!
//! This is not a subject detector and uses no model. It finds the colour the picture's edges are made of, then makes
//! transparent every pixel of that colour (within a tolerance) that reaches the edge without crossing anything else.
//! A picture whose edges are not one flat colour (a landscape, a room) is refused with the reason, and nothing is
//! made up. Background the subject surrounds without touching the edge, like the hole of a ring, stays.
//!
//! Pure: it works on a straight-alpha RGBA buffer and gives the same result for the same input. The picture's file is
//! read and written by the caller (`fc_render::cutout`), and the new file reaches the card through
//! `ImageCommand::RemoveBackground`.

use std::fmt;

/// How far each colour channel of a pixel may be from the background colour (0..=255) and still be background.
pub const DEFAULT_TOLERANCE: u8 = 32;
/// Largest picture cut, in pixels (6 000 × 4 000). The cut holds the picture, a bit per pixel and a stack of spans,
/// so this bounds what one cut takes from the machine.
pub const MAX_PIXELS: usize = 24_000_000;
/// Share of the edge pixels that must be within tolerance of the background colour: past that the edges are not one
/// flat colour and the picture is refused.
const MIN_EDGE_AGREEMENT: f32 = 0.7;
/// A cut that removes less than this share of the picture has nothing to remove; one that removes more than
/// [`MAX_REMOVED_SHARE`] has a subject of the background's own colour.
const MIN_REMOVED_SHARE: f32 = 0.01;
const MAX_REMOVED_SHARE: f32 = 0.97;
/// Pixels with less alpha than this count as background already.
const TRANSPARENT_ALPHA: u8 = 16;
/// Edge pixels with at least this alpha vote for the background colour.
const OPAQUE_ALPHA: u8 = 128;
/// The edge pixels next to the cut fade out over this many tolerances beyond the first: a pixel one tolerance past
/// the background colour is clear, and one at twice that is solid.
const SOFT_EDGE_TOLERANCES: f32 = 1.0;
/// The lowest share of a soft edge pixel's colour taken from the picture when the background is taken out of it, so
/// an almost clear pixel isn't stretched to noise.
const MIN_EDGE_COVERAGE: f32 = 0.25;
/// Channel bits kept when the edge colours are counted: 16 levels per channel.
const HISTOGRAM_SHIFT: u32 = 4;

/// Why a picture was not cut. The `Display` text is written for the user or the agent that asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CutoutError {
    /// The buffer is not `width × height × 4` bytes, or the picture has no pixels.
    BadBuffer,
    /// More than [`MAX_PIXELS`].
    TooLarge,
    /// Most of the picture's edge is transparent already.
    AlreadyTransparent,
    /// The edges are not one flat colour.
    EdgesNotPlain,
    /// Almost no pixel is background.
    NothingToRemove,
    /// Almost every pixel is background: the subject has the background's colour.
    WouldRemoveEverything,
}

impl fmt::Display for CutoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            CutoutError::BadBuffer => "the picture's pixels are not the size it says",
            CutoutError::TooLarge => "the picture is too large to cut (6 000 × 4 000 pixels at most)",
            CutoutError::AlreadyTransparent => "the picture's edges are transparent already",
            CutoutError::EdgesNotPlain => {
                "the picture's edges are not one plain colour, and removing a busy background needs a model this \
                 app doesn't have"
            }
            CutoutError::NothingToRemove => "there is no plain background to remove",
            CutoutError::WouldRemoveEverything => "the subject has the colour of the background; nothing would be left",
        };
        f.write_str(text)
    }
}

impl std::error::Error for CutoutError {}

/// What a cut did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cutout {
    /// The colour the picture's edges were.
    pub background: [u8; 3],
    /// Pixels made transparent.
    pub removed_pixels: usize,
    /// Pixels in the picture.
    pub total_pixels: usize,
}

impl Cutout {
    /// The share of the picture that was removed (0..=1).
    pub fn removed_share(&self) -> f32 {
        self.removed_pixels as f32 / self.total_pixels.max(1) as f32
    }
}

/// Makes the plain background of the `width` × `height` picture in `rgba` (straight alpha, 4 bytes a pixel, rows from
/// the top) transparent, in place: every pixel within `tolerance` of the colour the edges are made of that is
/// joined to the edge through such pixels. The pixels next to the cut fade out so the subject has a soft edge. On an
/// error the buffer is left as it was.
pub fn remove_plain_background(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    tolerance: u8,
) -> Result<Cutout, CutoutError> {
    let Some(total_pixels) = width.checked_mul(height) else { return Err(CutoutError::TooLarge) };
    if total_pixels > MAX_PIXELS {
        return Err(CutoutError::TooLarge);
    }
    if total_pixels == 0 || rgba.len() != total_pixels * 4 {
        return Err(CutoutError::BadBuffer);
    }
    let picture = Picture { rgba, width, height };
    let background = picture.edge_colour(tolerance)?;
    let mut marks = Marks::new(total_pixels);
    picture.flood_from_the_edge(background, tolerance, &mut marks);
    let removed_pixels = marks.count();
    let removed_share = removed_pixels as f32 / total_pixels as f32;
    if removed_share < MIN_REMOVED_SHARE {
        return Err(CutoutError::NothingToRemove);
    }
    if removed_share > MAX_REMOVED_SHARE {
        return Err(CutoutError::WouldRemoveEverything);
    }
    soften_the_edge(rgba, width, height, background, tolerance, &marks);
    for index in marks.indexes() {
        rgba[index * 4..index * 4 + 4].fill(0);
    }
    Ok(Cutout { background, removed_pixels, total_pixels })
}

/// A picture's pixels, read only.
struct Picture<'a> {
    rgba: &'a [u8],
    width: usize,
    height: usize,
}

impl Picture<'_> {
    fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        let at = (y * self.width + x) * 4;
        [self.rgba[at], self.rgba[at + 1], self.rgba[at + 2], self.rgba[at + 3]]
    }

    /// Whether the pixel counts as background: clear already, or within `tolerance` of `background` on every channel.
    fn is_background(&self, x: usize, y: usize, background: [u8; 3], tolerance: u8) -> bool {
        let [red, green, blue, alpha] = self.pixel(x, y);
        alpha < TRANSPARENT_ALPHA || channel_distance([red, green, blue], background) <= tolerance
    }

    /// The pixels on the picture's border, once each (a picture one pixel wide or tall is all border).
    fn edge(&self) -> Vec<(usize, usize)> {
        let (width, height) = (self.width, self.height);
        let mut edge = Vec::with_capacity(2 * (width + height));
        for x in 0..width {
            edge.push((x, 0));
            if height > 1 {
                edge.push((x, height - 1));
            }
        }
        for y in 1..height.saturating_sub(1) {
            edge.push((0, y));
            if width > 1 {
                edge.push((width - 1, y));
            }
        }
        edge
    }

    /// The colour the picture's edges are made of, or why they are not one flat colour.
    fn edge_colour(&self, tolerance: u8) -> Result<[u8; 3], CutoutError> {
        let edge = self.edge();
        let clear = edge.iter().filter(|&&(x, y)| self.pixel(x, y)[3] < TRANSPARENT_ALPHA).count();
        if clear * 2 > edge.len() {
            return Err(CutoutError::AlreadyTransparent);
        }
        let guess = self.most_common_edge_colour(&edge).ok_or(CutoutError::EdgesNotPlain)?;
        // The guess is the middle of the commonest bin of colours; the colour itself is the mean of the edge pixels
        // within tolerance of it, so a flat colour that straddles two bins is still found.
        let mut sums = [0_u64; 3];
        let mut agreeing = 0_u64;
        for &(x, y) in &edge {
            let [red, green, blue, alpha] = self.pixel(x, y);
            if alpha >= OPAQUE_ALPHA && channel_distance([red, green, blue], guess) <= tolerance {
                sums[0] += u64::from(red);
                sums[1] += u64::from(green);
                sums[2] += u64::from(blue);
                agreeing += 1;
            }
        }
        if agreeing == 0 || (agreeing as f32) < MIN_EDGE_AGREEMENT * edge.len() as f32 {
            return Err(CutoutError::EdgesNotPlain);
        }
        let mean = |sum: u64| u8::try_from(sum / agreeing).unwrap_or(u8::MAX);
        Ok([mean(sums[0]), mean(sums[1]), mean(sums[2])])
    }

    /// The middle of the bin of similar colours that most edge pixels fall in; `None` when no edge pixel is solid.
    fn most_common_edge_colour(&self, edge: &[(usize, usize)]) -> Option<[u8; 3]> {
        const BINS: usize = 1 << (3 * (8 - HISTOGRAM_SHIFT));
        let mut counts = vec![0_u32; BINS];
        let mut sums = vec![[0_u32; 3]; BINS];
        for &(x, y) in edge {
            let [red, green, blue, alpha] = self.pixel(x, y);
            if alpha < OPAQUE_ALPHA {
                continue;
            }
            let bin = bin_of([red, green, blue]);
            counts[bin] += 1;
            sums[bin][0] += u32::from(red);
            sums[bin][1] += u32::from(green);
            sums[bin][2] += u32::from(blue);
        }
        // `max_by_key` keeps the last of equal counts, so ties go to the highest bin: the same on every run.
        let (bin, count) = counts.iter().copied().enumerate().max_by_key(|&(_, count)| count)?;
        if count == 0 {
            return None;
        }
        let mean = |sum: u32| u8::try_from(sum / count).unwrap_or(u8::MAX);
        Some([mean(sums[bin][0]), mean(sums[bin][1]), mean(sums[bin][2])])
    }

    /// Marks every background pixel joined to the picture's edge through background pixels (4-connected), by
    /// filling whole rows at a time so the work stack holds runs, not pixels.
    fn flood_from_the_edge(&self, background: [u8; 3], tolerance: u8, marks: &mut Marks) {
        let width = self.width;
        let is_open = |marks: &Marks, x: usize, y: usize| {
            !marks.is_set(y * width + x) && self.is_background(x, y, background, tolerance)
        };
        let mut runs = self.edge();
        while let Some((x, y)) = runs.pop() {
            if !is_open(marks, x, y) {
                continue;
            }
            let mut left = x;
            while left > 0 && is_open(marks, left - 1, y) {
                left -= 1;
            }
            let mut right = x;
            while right + 1 < width && is_open(marks, right + 1, y) {
                right += 1;
            }
            for fill_x in left..=right {
                marks.set(y * width + fill_x);
            }
            let above = y.checked_sub(1);
            let below = if y + 1 < self.height { Some(y + 1) } else { None };
            for next_y in above.into_iter().chain(below) {
                let mut is_in_run = false;
                for next_x in left..=right {
                    let is_next_open = is_open(marks, next_x, next_y);
                    if is_next_open && !is_in_run {
                        runs.push((next_x, next_y));
                    }
                    is_in_run = is_next_open;
                }
            }
        }
    }
}

/// The largest difference on one colour channel.
fn channel_distance(a: [u8; 3], b: [u8; 3]) -> u8 {
    a.iter().zip(b).map(|(a, b)| a.abs_diff(b)).max().unwrap_or(0)
}

/// The histogram bin of a colour: the top bits of each channel.
fn bin_of([red, green, blue]: [u8; 3]) -> usize {
    let channel_bits = 8 - HISTOGRAM_SHIFT;
    let level = |channel: u8| usize::from(channel >> HISTOGRAM_SHIFT);
    (level(red) << (2 * channel_bits)) | (level(green) << channel_bits) | level(blue)
}

/// Fades the pixels next to the cut so the subject has a soft edge instead of a halo of background colour: a pixel
/// just past the tolerance becomes clear, one [`SOFT_EDGE_TOLERANCES`] further is left solid, and what is between is
/// as clear as its distance says, with the background taken out of its colour.
fn soften_the_edge(rgba: &mut [u8], width: usize, height: usize, background: [u8; 3], tolerance: u8, marks: &Marks) {
    let is_marked = |x: usize, y: usize| marks.is_set(y * width + x);
    let tolerance = f32::from(tolerance.max(1));
    for y in 0..height {
        for x in 0..width {
            let touches_cut = (x > 0 && is_marked(x - 1, y))
                || (x + 1 < width && is_marked(x + 1, y))
                || (y > 0 && is_marked(x, y - 1))
                || (y + 1 < height && is_marked(x, y + 1));
            if is_marked(x, y) || !touches_cut {
                continue;
            }
            let at = (y * width + x) * 4;
            let colour = [rgba[at], rgba[at + 1], rgba[at + 2]];
            let distance = f32::from(channel_distance(colour, background));
            let coverage = ((distance - tolerance) / (tolerance * SOFT_EDGE_TOLERANCES)).clamp(0.0, 1.0);
            if coverage >= 1.0 {
                continue;
            }
            for (channel, base) in background.iter().enumerate() {
                let base = f32::from(*base);
                let own = f32::from(colour[channel]);
                // The pixel is `coverage` of the subject over the background: take the background back out.
                let subject = base + (own - base) / coverage.max(MIN_EDGE_COVERAGE);
                rgba[at + channel] = subject.round().clamp(0.0, 255.0) as u8;
            }
            let alpha = f32::from(rgba[at + 3]) * coverage;
            rgba[at + 3] = alpha.round() as u8;
        }
    }
}

/// One bit per pixel of the picture.
struct Marks {
    bits: Vec<u64>,
}

impl Marks {
    fn new(pixels: usize) -> Marks {
        Marks { bits: vec![0; pixels.div_ceil(64)] }
    }

    fn is_set(&self, index: usize) -> bool {
        ((self.bits[index / 64] >> (index % 64)) & 1) == 1
    }

    fn set(&mut self, index: usize) {
        self.bits[index / 64] |= 1 << (index % 64);
    }

    fn count(&self) -> usize {
        self.bits.iter().map(|word| word.count_ones() as usize).sum()
    }

    /// The marked pixels' indexes, lowest first.
    fn indexes(&self) -> impl Iterator<Item = usize> + '_ {
        self.bits.iter().enumerate().flat_map(|(word_index, word)| {
            (0..64).filter(move |bit| ((word >> bit) & 1) == 1).map(move |bit| word_index * 64 + bit)
        })
    }
}

#[cfg(test)]
mod tests;
