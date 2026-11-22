//! Blocking image and GIF decoding (run on media workers, never on the UI thread),
//! plus the pure GIF timing helper.

use eframe::egui::{Color32, ColorImage};
use image::{AnimationDecoder, DynamicImage, ImageDecoder, RgbaImage};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// Longest side a still image decodes at, however big its card is on screen.
pub const IMAGE_MAX_SIDE: u32 = 2048;
/// Longest side GIF frames decode at, however big the card is on screen.
pub const GIF_MAX_SIDE: u32 = 768;
/// Frames kept per GIF; the rest are dropped.
pub const GIF_MAX_FRAMES: usize = 300;
/// Shortest frame delay. Browsers clamp tiny GIF delays the same way.
const GIF_MIN_DELAY_MS: u32 = 20;
/// Delay used when a GIF frame says 0.
const GIF_ZERO_DELAY_MS: u32 = 100;

/// Decoded GIF: frames with their delays in milliseconds.
pub struct GifFrames {
    pub frames: Vec<ColorImage>,
    pub delays_ms: Vec<u32>,
    /// Pixel size before downscaling.
    pub natural: [u32; 2],
}

/// Decodes a still image, applies EXIF orientation, fits it inside `max_side`.
/// Returns the image and its natural (oriented, pre-downscale) size.
pub fn decode_image(path: &Path, max_side: u32) -> Result<(ColorImage, [u32; 2]), String> {
    let reader = image::ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    let natural = [img.width(), img.height()];
    let longest = img.width().max(img.height());
    // Both keep the aspect ratio and fit inside the box.
    if is_big_reduction(longest, max_side) {
        img = img.thumbnail(max_side, max_side);
    } else if longest > max_side {
        img = img.resize(max_side, max_side, image::imageops::FilterType::Triangle);
    }
    Ok((to_color_image(&img.to_rgba8()), natural))
}

/// Decodes up to `GIF_MAX_FRAMES` composited frames, each fit inside `max_side`.
pub fn decode_gif(path: &Path, max_side: u32) -> Result<GifFrames, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let decoder = image::codecs::gif::GifDecoder::new(BufReader::new(file)).map_err(|e| e.to_string())?;
    let mut out = GifFrames { frames: Vec::new(), delays_ms: Vec::new(), natural: [0, 0] };
    for frame in decoder.into_frames().take(GIF_MAX_FRAMES) {
        let frame = match frame {
            Ok(f) => f,
            // A truncated GIF still plays the frames we got.
            // ponytail: the broken tail is dropped silently.
            Err(_) if !out.frames.is_empty() => break,
            Err(e) => return Err(e.to_string()),
        };
        let (num, den) = frame.delay().numer_denom_ms();
        out.delays_ms.push(clamp_delay(num.checked_div(den).unwrap_or(0)));
        let buf = frame.into_buffer();
        if out.frames.is_empty() {
            out.natural = [buf.width(), buf.height()];
        }
        out.frames.push(to_color_image(&fit(buf, max_side)));
    }
    if out.frames.is_empty() {
        return Err("GIF has no frames".into());
    }
    Ok(out)
}

/// Keeps every n-th frame so the frames fit in `max_bytes`. A kept frame also shows for the frames dropped after
/// it, so the loop keeps its length. The first frame always stays, so a GIF with no room left becomes a still.
pub fn thin_frames(gif: &mut GifFrames, max_bytes: usize) {
    let frame_bytes = gif.frames.first().map_or(0, |frame| frame.pixels.len() * size_of::<Color32>());
    let max_frames = (max_bytes / frame_bytes.max(1)).max(1);
    if gif.frames.len() <= max_frames {
        return;
    }
    let step = gif.frames.len().div_ceil(max_frames);
    let frames = std::mem::take(&mut gif.frames);
    let delays_ms = std::mem::take(&mut gif.delays_ms);
    for (index, (frame, delay_ms)) in frames.into_iter().zip(delays_ms).enumerate() {
        if index % step == 0 {
            gif.frames.push(frame);
            gif.delays_ms.push(delay_ms);
        } else if let Some(kept_delay_ms) = gif.delays_ms.last_mut() {
            *kept_delay_ms = kept_delay_ms.saturating_add(delay_ms);
        }
    }
}

/// Cheap header-only size probe.
pub fn probe_size(path: &Path) -> Result<[u32; 2], String> {
    // ponytail: ignores EXIF rotation; the full decode corrects the size later.
    image::image_dimensions(path).map(|(w, h)| [w, h]).map_err(|e| e.to_string())
}

fn clamp_delay(ms: u32) -> u32 {
    if ms == 0 { GIF_ZERO_DELAY_MS } else { ms.max(GIF_MIN_DELAY_MS) }
}

fn fit(img: RgbaImage, max_side: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let longest = w.max(h);
    if longest <= max_side {
        return img;
    }
    let scale = max_side as f64 / longest as f64;
    let nw = ((w as f64 * scale).round() as u32).max(1);
    let nh = ((h as f64 * scale).round() as u32).max(1);
    if is_big_reduction(longest, max_side) {
        return image::imageops::thumbnail(&img, nw, nh);
    }
    image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle)
}

/// Whether shrinking `longest` to `max_side` is a reduction by half or more, as for any card on a zoomed-out board.
/// Those use `thumbnail`, which averages the source pixels in one pass, several times faster than the Triangle
/// filter; a smaller reduction keeps Triangle, because plain averaging aliases there.
fn is_big_reduction(longest: u32, max_side: u32) -> bool {
    longest >= max_side.saturating_mul(2)
}

fn to_color_image(img: &RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

/// Which GIF frame shows at time `t_s` (looping), and seconds until it changes.
/// `delays_ms` must be non-empty and every delay > 0.
pub fn gif_frame_at(delays_ms: &[u32], t_s: f64) -> (usize, f64) {
    let total: u64 = delays_ms.iter().map(|&d| d as u64).sum();
    if delays_ms.len() <= 1 || total == 0 {
        return (0, f64::INFINITY);
    }
    // Rounded so float noise (0.1 s -> 99.999 ms) does not hold a frame back.
    let t_ms = (t_s.max(0.0) * 1000.0).round() as u64 % total;
    let mut acc = 0u64;
    for (i, &d) in delays_ms.iter().enumerate() {
        acc += d as u64;
        if t_ms < acc {
            let left_ms = (acc - t_ms) as f64;
            return (i, left_ms / 1000.0);
        }
    }
    (delays_ms.len() - 1, 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gif_frame_selection_loops() {
        let d = [100, 200, 100]; // 400 ms loop
        assert_eq!(gif_frame_at(&d, 0.0).0, 0);
        assert_eq!(gif_frame_at(&d, 0.099).0, 0);
        assert_eq!(gif_frame_at(&d, 0.1).0, 1);
        assert_eq!(gif_frame_at(&d, 0.299).0, 1);
        assert_eq!(gif_frame_at(&d, 0.3).0, 2);
        assert_eq!(gif_frame_at(&d, 0.4).0, 0);
        assert_eq!(gif_frame_at(&d, 1.35).0, 1); // 1350 % 400 = 150 ms
        let (_, next) = gif_frame_at(&d, 0.15);
        assert!((next - 0.15).abs() < 1e-9);
    }

    #[test]
    fn single_frame_never_repaints() {
        assert_eq!(gif_frame_at(&[100], 5.0), (0, f64::INFINITY));
    }

    #[test]
    fn delay_clamping() {
        assert_eq!(clamp_delay(0), 100);
        assert_eq!(clamp_delay(10), 20);
        assert_eq!(clamp_delay(70), 70);
    }

    #[test]
    fn fit_keeps_aspect() {
        let img = RgbaImage::new(1600, 400);
        let out = fit(img, 768);
        assert_eq!(out.dimensions(), (768, 192));
    }

    #[test]
    fn decodes_gif_from_disk() {
        use image::codecs::gif::GifEncoder;
        use image::{Delay, Frame, Rgba};
        let path = std::env::temp_dir().join(format!("fc-media-test-{}.gif", std::process::id()));
        {
            let file = File::create(&path).unwrap();
            let mut enc = GifEncoder::new(file);
            for c in [255u8, 0] {
                let buf = RgbaImage::from_pixel(10, 6, Rgba([c, 0, 0, 255]));
                enc.encode_frame(Frame::from_parts(buf, 0, 0, Delay::from_numer_denom_ms(0, 1))).unwrap();
            }
        }
        let gif = decode_gif(&path, GIF_MAX_SIDE).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(gif.frames.len(), 2);
        assert_eq!(gif.natural, [10, 6]);
        assert_eq!(gif.delays_ms, vec![100, 100]);
    }

    #[test]
    fn thinning_fits_the_budget_and_keeps_the_loop_length() {
        let frame = ColorImage::filled([4, 4], Color32::BLACK);
        let frame_bytes = 4 * 4 * size_of::<Color32>();
        let mut gif = GifFrames { frames: vec![frame; 10], delays_ms: vec![100; 10], natural: [4, 4] };

        thin_frames(&mut gif, frame_bytes * 3);
        assert_eq!(gif.frames.len(), 3, "every 4th frame: 0, 4 and 8");
        assert_eq!(gif.delays_ms, vec![400, 400, 200]);

        thin_frames(&mut gif, 0);
        assert_eq!(gif.frames.len(), 1, "no room left: a still");
        assert_eq!(gif.delays_ms, vec![1000]);
    }
}
