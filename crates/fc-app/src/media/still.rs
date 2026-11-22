//! Blocking image and GIF decoding (run on media workers, never on the UI thread),
//! plus the pure GIF timing helper.
//!
//! SVGs (stored sanitised by the import, DR5.5.8) are rasterised with resvg at the size the card covers on
//! screen, so they stay sharp as you zoom in, up to `IMAGE_MAX_SIDE`.
//!
//! Colour adjustments (DR5.5.5) are applied to the decoded pixels. An adjusted card asks the media cache for its
//! own entry, named by [`cache_key`] (`<asset>#<adjustments>`), so the original and the adjusted pixels never
//! mix; [`split_key`] gets the asset and the adjustments back on the worker.

use eframe::egui::{Color32, ColorImage};
use fc_core::kinds::Adjust;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, RgbaImage};
use resvg::{tiny_skia, usvg};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::{Arc, OnceLock};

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

/// Separates an asset id from the adjustments in a media cache key.
const KEY_SEPARATOR: char = '#';

/// The media cache key of an asset shown with `adjust`: the asset id itself when nothing is adjusted.
pub fn cache_key(asset: &str, adjust: Adjust) -> String {
    if adjust.is_neutral() {
        return asset.to_owned();
    }
    format!("{asset}{KEY_SEPARATOR}{}_{}_{}", adjust.brightness, adjust.contrast, adjust.saturation)
}

/// The asset id and the adjustments of a media cache key (see [`cache_key`]). Asset ids never hold a `#`.
pub fn split_key(key: &str) -> (&str, Adjust) {
    let Some((asset, values)) = key.split_once(KEY_SEPARATOR) else { return (key, Adjust::default()) };
    let mut numbers = values.split('_').map(|value| value.parse::<i8>().unwrap_or(0));
    let brightness = numbers.next().unwrap_or(0);
    let contrast = numbers.next().unwrap_or(0);
    let saturation = numbers.next().unwrap_or(0);
    (asset, Adjust { brightness, contrast, saturation })
}

fn is_svg(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
}

/// Decodes a still image (or rasterises an SVG), applies EXIF orientation and `adjust`, fits it inside
/// `max_side`. Returns the image and its natural (oriented, pre-downscale) size.
pub fn decode_image(path: &Path, max_side: u32, adjust: Adjust) -> Result<(ColorImage, [u32; 2]), String> {
    let (mut image, natural) = if is_svg(path) { rasterize_svg(path, max_side)? } else { decode_raster(path, max_side)? };
    apply_adjust(&mut image, adjust);
    Ok((to_color_image(&image), natural))
}

fn decode_raster(path: &Path, max_side: u32) -> Result<(RgbaImage, [u32; 2]), String> {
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
    Ok((img.to_rgba8(), natural))
}

/// The font SVG text falls back to, bundled with the app.
const SVG_FALLBACK_FONT: &[u8] = crate::theme::INTER_REGULAR;
const SVG_FALLBACK_FAMILY: &str = "Inter";

/// System fonts for text in SVGs, loaded once on the first SVG (on a worker; it takes ~100 ms).
fn svg_fonts() -> Arc<usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    let fonts = FONTS.get_or_init(|| {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_system_fonts();
        // The generic families map to Inter, which ships with the app, so text shows even on a system without
        // the defaults fontdb expects (Arial, Times New Roman).
        fonts.load_font_data(SVG_FALLBACK_FONT.to_vec());
        fonts.set_sans_serif_family(SVG_FALLBACK_FAMILY);
        fonts.set_serif_family(SVG_FALLBACK_FAMILY);
        Arc::new(fonts)
    });
    Arc::clone(fonts)
}

/// Parses an SVG with no access to other files: embedded raster images load, any other `href` is ignored.
/// The import already removed such references; this is the second lock on the same door.
fn parse_svg(path: &Path) -> Result<usvg::Tree, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let options = usvg::Options {
        resources_dir: None,
        font_family: SVG_FALLBACK_FAMILY.to_owned(),
        fontdb: svg_fonts(),
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    usvg::Tree::from_data(&data, &options).map_err(|e| e.to_string())
}

/// The size an SVG reports as its natural size: its own size scaled so the longest side is `IMAGE_MAX_SIDE`.
/// A vector has no pixel size; this keeps its aspect ratio, and lets the cache ask for sharper renders as the
/// card grows on screen.
fn svg_natural(tree: &usvg::Tree) -> [u32; 2] {
    let size = tree.size();
    let scale = IMAGE_MAX_SIDE as f32 / size.width().max(size.height()).max(f32::EPSILON);
    [(size.width() * scale).round().max(1.0) as u32, (size.height() * scale).round().max(1.0) as u32]
}

fn rasterize_svg(path: &Path, max_side: u32) -> Result<(RgbaImage, [u32; 2]), String> {
    let tree = parse_svg(path)?;
    let size = tree.size();
    let scale = max_side as f32 / size.width().max(size.height()).max(f32::EPSILON);
    let width = (size.width() * scale).round().max(1.0) as u32;
    let height = (size.height() * scale).round().max(1.0) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("SVG has no size")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    // tiny-skia pixels are premultiplied; the texture upload wants straight alpha.
    let mut pixels = pixmap.take();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        if alpha > 0 && alpha < u8::MAX {
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * 255 + u16::from(alpha) / 2) / u16::from(alpha)).min(255) as u8;
            }
        }
    }
    let image = RgbaImage::from_raw(width, height, pixels).ok_or("SVG render has the wrong size")?;
    Ok((image, svg_natural(&tree)))
}

/// Applies brightness, contrast and saturation (each -100..=100) to straight-alpha pixels.
pub fn apply_adjust(image: &mut RgbaImage, adjust: Adjust) {
    if adjust.is_neutral() {
        return;
    }
    let brightness = f32::from(adjust.brightness) / 100.0;
    let contrast = 1.0 + f32::from(adjust.contrast) / 100.0;
    let saturation = 1.0 + f32::from(adjust.saturation) / 100.0;
    for pixel in image.pixels_mut() {
        let [red, green, blue] = [pixel[0], pixel[1], pixel[2]].map(|channel| f32::from(channel) / 255.0);
        // Rec. 709 luma: the grey that keeps the perceived lightness.
        let luma = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
        let adjusted = [red, green, blue].map(|channel| {
            let saturated = luma + (channel - luma) * saturation;
            let contrasted = (saturated - 0.5) * contrast + 0.5;
            let brightened = if brightness >= 0.0 {
                contrasted + (1.0 - contrasted) * brightness
            } else {
                contrasted * (1.0 + brightness)
            };
            (brightened.clamp(0.0, 1.0) * 255.0).round() as u8
        });
        pixel[0] = adjusted[0];
        pixel[1] = adjusted[1];
        pixel[2] = adjusted[2];
    }
}

/// Decodes up to `GIF_MAX_FRAMES` composited frames, each fit inside `max_side`, with `adjust` applied.
pub fn decode_gif(path: &Path, max_side: u32, adjust: Adjust) -> Result<GifFrames, String> {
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
        let mut frame = fit(buf, max_side);
        apply_adjust(&mut frame, adjust);
        out.frames.push(to_color_image(&frame));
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
    if is_svg(path) {
        return parse_svg(path).map(|tree| svg_natural(&tree));
    }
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
        let gif = decode_gif(&path, GIF_MAX_SIDE, Adjust::default()).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(gif.frames.len(), 2);
        assert_eq!(gif.natural, [10, 6]);
        assert_eq!(gif.delays_ms, vec![100, 100]);
    }

    #[test]
    fn cache_keys_carry_the_adjustments_and_neutral_ones_are_the_asset() {
        assert_eq!(cache_key("a.png", Adjust::default()), "a.png");
        let adjust = Adjust { brightness: -20, contrast: 5, saturation: 100 };
        let key = cache_key("a.png", adjust);
        assert_eq!(split_key(&key), ("a.png", adjust));
        assert_eq!(split_key("a.png"), ("a.png", Adjust::default()));
    }

    #[test]
    fn adjustments_change_the_pixels_the_expected_way() {
        let pixel = |adjust| {
            let mut image = RgbaImage::from_pixel(1, 1, image::Rgba([200, 100, 50, 255]));
            apply_adjust(&mut image, adjust);
            image.get_pixel(0, 0).0
        };
        let grey = pixel(Adjust { saturation: -100, ..Default::default() });
        assert!(grey[0] == grey[1] && grey[1] == grey[2], "{grey:?}");
        assert_eq!(pixel(Adjust { brightness: 100, ..Default::default() }), [255, 255, 255, 255]);
        assert_eq!(pixel(Adjust { brightness: -100, ..Default::default() }), [0, 0, 0, 255]);
        let flat = pixel(Adjust { contrast: -100, ..Default::default() });
        assert_eq!(flat, [128, 128, 128, 255]);
        assert_eq!(pixel(Adjust::default()), [200, 100, 50, 255]);
    }

    #[test]
    fn svgs_rasterise_at_the_asked_size_and_keep_their_aspect() {
        let path = std::env::temp_dir().join(format!("fc-media-test-{}.svg", std::process::id()));
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="#f00"/></svg>"##;
        std::fs::write(&path, svg).unwrap();
        let (image, natural) = decode_image(&path, 256, Adjust::default()).unwrap();
        let probed = probe_size(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(image.size, [256, 128], "a 20 px wide SVG renders sharp at 256 px");
        assert_eq!(natural, [IMAGE_MAX_SIDE, IMAGE_MAX_SIDE / 2]);
        assert_eq!(probed, natural);
        assert_eq!(image.pixels[0], Color32::from_rgb(255, 0, 0));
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
