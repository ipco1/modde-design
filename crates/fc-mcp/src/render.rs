//! Pictures of a design for the agent (`design_render`): the SVG export (`fc_core::export::svg`) rasterized with
//! resvg, the library the app draws SVG files with, into a PNG.
//!
//! **Fonts.** resvg draws text with the fonts installed on the machine plus the faces fc-core bundles (Inter,
//! Geist Mono), so text renders even where Inter isn't installed. [`register_families`] also hands installed faces
//! of the families a board uses to fc-core's text measurement, so sizes and the picture agree.

use fc_core::Document;
use fc_core::model::ItemKind;
use resvg::{tiny_skia, usvg};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};

/// Most pixels one render has (4096 × 4096); a bigger request is scaled down to fit.
pub const MAX_PIXELS: f32 = 16_777_216.0;
/// Scales a render accepts.
pub const MIN_SCALE: f32 = 0.05;
pub const MAX_SCALE: f32 = 4.0;
/// The family generic names (`sans-serif`) fall back to.
const FALLBACK_FAMILY: &str = "Inter";

/// The installed fonts and the bundled faces, loaded once (scanning the system takes ~100 ms).
fn fonts() -> Arc<usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    let fonts = FONTS.get_or_init(|| {
        let mut database = usvg::fontdb::Database::new();
        database.load_system_fonts();
        for (_, _, bytes) in fc_core::text_metrics::BUNDLED_FACES {
            database.load_font_data(bytes.to_vec());
        }
        database.set_sans_serif_family(FALLBACK_FAMILY);
        database.set_serif_family(FALLBACK_FAMILY);
        Arc::new(database)
    });
    Arc::clone(fonts)
}

/// Gives fc-core's text measurement the installed faces of every family the board's text uses that it doesn't
/// know yet. Each family is looked up once per process.
pub fn register_families(doc: &Document) {
    static ASKED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let asked = ASKED.get_or_init(|| Mutex::new(HashSet::new()));
    let families: HashSet<String> = doc
        .items
        .iter()
        .filter(|item| matches!(item.kind, ItemKind::Text { .. }))
        .filter_map(|item| item.typeface.as_ref()?.family.clone())
        .filter(|family| !fc_core::text_metrics::has_family(family))
        .collect();
    let mut asked = asked.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let database = fonts();
    for family in families {
        if !asked.insert(family.to_lowercase()) {
            continue;
        }
        let faces: Vec<_> = database
            .faces()
            .filter(|face| face.families.iter().any(|(name, _)| name.eq_ignore_ascii_case(&family)))
            .map(|face| face.id)
            .collect();
        for face in faces {
            if let Some(bytes) = database.with_face_data(face, |data, _| data.to_vec()) {
                fc_core::text_metrics::register_face(bytes);
            }
        }
    }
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
