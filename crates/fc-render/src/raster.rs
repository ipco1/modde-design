//! Pictures of a design: the SVG export (`fc_core::export::svg`) rasterized with resvg, the library the app draws
//! SVG files with, into a PNG ([`png`], the agent's `design_render`) or into pixels of an exact size ([`pixels`],
//! the frames of a composition export).
//!
//! **Fonts.** resvg draws text with the fonts installed on the machine, the faces fc-core bundles (Inter, Geist,
//! Geist Mono), so text renders even where Inter isn't installed, and the faces callers add with [`add_face`]: the
//! project's own copies (`project_font_embed`) and Google Fonts downloads. fc-mcp's `fonts.rs` hands the same files
//! to fc-core's text measurement, so sizes and the picture agree.

use resvg::{tiny_skia, usvg};
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

pub mod projection;

/// Most pixels one render has (4096 × 4096); a bigger request is scaled down to fit.
pub const MAX_PIXELS: f32 = 16_777_216.0;
/// Scales a render accepts.
pub const MIN_SCALE: f32 = 0.05;
pub const MAX_SCALE: f32 = 4.0;
/// The family generic names (`sans-serif`) fall back to.
const FALLBACK_FAMILY: &str = "Inter";

/// The fonts text renders with: the installed ones (`fc_fonts::installed`, one scan per process), the bundled
/// faces, and the project's copies and downloads added by `crate::fonts` ([`add_face`]).
fn database() -> &'static RwLock<Arc<usvg::fontdb::Database>> {
    static FONTS: OnceLock<RwLock<Arc<usvg::fontdb::Database>>> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut database = fc_fonts::installed::database().clone();
        for (_, _, bytes) in fc_core::text_metrics::BUNDLED_FACES {
            database.load_font_data(bytes.to_vec());
        }
        database.set_sans_serif_family(FALLBACK_FAMILY);
        database.set_serif_family(FALLBACK_FAMILY);
        RwLock::new(Arc::new(database))
    })
}

fn fonts() -> Arc<usvg::fontdb::Database> {
    Arc::clone(&database().read().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

/// Adds a font file (a project's copy or a download) to the faces renders use. A render already running keeps the
/// faces it started with.
pub fn add_face(bytes: Vec<u8>) {
    let mut database = database().write().unwrap_or_else(|poisoned| poisoned.into_inner());
    Arc::make_mut(&mut database).load_font_data(bytes);
}

/// Loads a project font asset once even when several selections use it.
pub fn add_asset_face(assets_dir: &Path, asset: &str) -> Result<(), String> {
    static REGISTERED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let mut registered = REGISTERED.get_or_init(Default::default)
        .lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if registered.contains(asset) {
        return Ok(());
    }
    let bytes = std::fs::read(fc_core::assets::asset_path(assets_dir, asset))
        .map_err(|error| format!("could not read font asset {asset}: {error}"))?;
    add_face(bytes);
    registered.insert(asset.to_owned());
    Ok(())
}

/// A rendered picture.
pub struct Png {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// The scale used, after the pixel budget.
    pub scale: f32,
}

/// Renders the selected Design layers through the same flat or projected path for clipboard and MCP output.
pub fn design_png(
    doc: &fc_core::Document, items: &[fc_core::Id], assets_dir: &Path, scale: f32,
) -> Result<(Png, Vec<fc_core::export::svg::SkippedItem>), String> {
    let read_asset = |id: &str| std::fs::read(fc_core::assets::asset_path(assets_dir, id)).ok();
    projection::design_png(doc, items, &read_asset, scale)
}

/// Rasterizes `svg` (sized `size` world units) at `scale` pixels per world unit, within [`MAX_PIXELS`]. Only
/// `data:` images inside the SVG load; nothing else is read.
pub fn png(svg: &str, size: fc_core::V2, scale: f32) -> Result<Png, String> {
    let (width, height, scale) = fitted_size(size, scale);
    let tree = parse(svg)?;
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("the picture has no size")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let bytes = pixmap.encode_png().map_err(|error| format!("PNG encoding failed: {error}"))?;
    Ok(Png { bytes, width, height, scale })
}

/// The pixel size of a picture of `size` world units at `scale` (clamped to the scales a render takes), and the
/// scale it really has once it fits [`MAX_PIXELS`].
pub fn fitted_size(size: fc_core::V2, scale: f32) -> (u32, u32, f32) {
    let mut scale = scale.clamp(MIN_SCALE, MAX_SCALE);
    let pixels = size.x * size.y * scale * scale;
    if pixels > MAX_PIXELS {
        scale *= (MAX_PIXELS / pixels).sqrt();
    }
    let width = (size.x * scale).round().max(1.0) as u32;
    let height = (size.y * scale).round().max(1.0) as u32;
    (width, height, scale)
}

/// Rasterizes `svg` (sized `size` world units) stretched to exactly `width` × `height` pixels, within
/// [`MAX_PIXELS`]. The pixels are premultiplied RGBA, as tiny-skia keeps them.
pub fn pixels(svg: &str, size: fc_core::V2, width: u32, height: u32) -> Result<tiny_skia::Pixmap, String> {
    if width as f32 * height as f32 > MAX_PIXELS {
        return Err(format!("a picture of {width} × {height} is over the {MAX_PIXELS} pixel budget"));
    }
    let tree = parse(svg)?;
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("the picture has no size")?;
    let scale_x = width as f32 / size.x.max(1.0);
    let scale_y = height as f32 / size.y.max(1.0);
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale_x, scale_y), &mut pixmap.as_mut());
    Ok(pixmap)
}

/// Rasterizes `svg` (sized `size` world units) into exactly `width` × `height` pixels the way a fixed size asks:
/// `Fit` draws the whole frame centred, with what is left over transparent; `Crop` fills the size and cuts what
/// falls outside, centred (MO22.3).
pub fn pixels_fixed(
    svg: &str,
    size: fc_core::V2,
    (width, height): (u32, u32),
    mode: fc_core::motion::output::FitMode,
) -> Result<tiny_skia::Pixmap, String> {
    if width as f32 * height as f32 > MAX_PIXELS {
        return Err(format!("a picture of {width} × {height} is over the {MAX_PIXELS} pixel budget"));
    }
    let tree = parse(svg)?;
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("the picture has no size")?;
    let placed = fc_core::motion::output::FixedSize { width, height, mode };
    let (scale, left, top) = placed.placement(size.x, size.y);
    let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(left, top);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Ok(pixmap)
}

/// Parses an SVG with the shared fonts; only `data:` images inside it load.
fn parse(svg: &str) -> Result<usvg::Tree, String> {
    let options = usvg::Options {
        resources_dir: None,
        font_family: FALLBACK_FAMILY.to_owned(),
        fontdb: fonts(),
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    usvg::Tree::from_str(svg, &options).map_err(|error| format!("the SVG didn't parse: {error}"))
}
