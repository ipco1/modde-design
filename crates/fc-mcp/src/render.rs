//! Pictures of a design for the agent (`design_render`): the SVG export (`fc_core::export::svg`) rasterized with
//! resvg, the library the app draws SVG files with, into a PNG.
//!
//! **Fonts.** resvg draws text with the fonts installed on the machine, the faces fc-core bundles (Inter, Geist,
//! Geist Mono), so text renders even where Inter isn't installed, and the faces `crate::fonts` adds: the project's
//! own copies (`project_font_embed`) and Google Fonts downloads. `crate::fonts` hands the same files to fc-core's
//! text measurement, so sizes and the picture agree.

use resvg::{tiny_skia, usvg};
use std::sync::{Arc, OnceLock, RwLock};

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

/// A rendered picture.
pub struct Png {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// The scale used, after the pixel budget.
    pub scale: f32,
}

/// Rasterizes `svg` (sized `size` world units) at `scale` pixels per world unit, within [`MAX_PIXELS`]. Only
/// `data:` images inside the SVG load; nothing else is read.
pub fn png(svg: &str, size: fc_core::V2, scale: f32) -> Result<Png, String> {
    let mut scale = scale.clamp(MIN_SCALE, MAX_SCALE);
    let pixels = size.x * size.y * scale * scale;
    if pixels > MAX_PIXELS {
        scale *= (MAX_PIXELS / pixels).sqrt();
    }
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
    let tree = usvg::Tree::from_str(svg, &options).map_err(|error| format!("the SVG didn't parse: {error}"))?;
    let width = (size.x * scale).round().max(1.0) as u32;
    let height = (size.y * scale).round().max(1.0) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("the picture has no size")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let bytes = pixmap.encode_png().map_err(|error| format!("PNG encoding failed: {error}"))?;
    Ok(Png { bytes, width, height, scale })
}
