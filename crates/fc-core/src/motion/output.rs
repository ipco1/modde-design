//! What a composition renders to (spec MO22) and the render queue (MO23): the output settings of a composition
//! (format and resolution, the output section at the top of Motion's properties panel) and the items waiting to be
//! rendered (Add to queue, Ctrl+M).
//!
//! Only the settings and the queue are shared data. Rendering writes files outside the model (spec 0.4.4) and its
//! progress is the app's or the MCP server's own state, so a queue item has no status here. The file a render writes
//! is named after the composition in the project's `renders/` folder ([`file_name`]), never a local path.

use super::composition::Composition;
use crate::model::Id;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Resolutions a render accepts, × the frame's size (spec MO22.3).
pub const MIN_SCALE: f32 = 0.25;
pub const MAX_SCALE: f32 = 4.0;
/// Most items a board's render queue holds.
pub const MAX_QUEUE_ITEMS: usize = 100;
/// The folder renders go to, inside the project folder.
pub const RENDERS_DIR: &str = "renders";

/// A file format a composition renders to (spec MO22.4, P0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    /// H.264 video, no transparency (social media, slides).
    #[default]
    Mp4,
    /// A looping GIF (light animation; 1-bit transparency is not used).
    Gif,
    /// One PNG per frame in a folder, with transparency (for another tool).
    PngSequence,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 3] = [ExportFormat::Mp4, ExportFormat::Gif, ExportFormat::PngSequence];

    /// How the output section and the render queue name it.
    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Mp4 => "MP4 (H.264)",
            ExportFormat::Gif => "GIF",
            ExportFormat::PngSequence => "PNG sequence",
        }
    }

    /// The file's extension; a PNG sequence is a folder.
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Mp4 => "mp4",
            ExportFormat::Gif => "gif",
            ExportFormat::PngSequence => "png",
        }
    }
}

/// How a composition renders by default (the output section). A queue item copies it and may change it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Output {
    #[serde(default)]
    pub format: ExportFormat,
    /// × the frame's size, 0.25–4. Default 1.
    #[serde(default = "one")]
    pub scale: f32,
}

fn one() -> f32 {
    1.0
}

impl Default for Output {
    fn default() -> Self {
        Output { format: ExportFormat::default(), scale: 1.0 }
    }
}

impl Output {
    pub fn is_default(&self) -> bool {
        *self == Output::default()
    }
}

/// A composition waiting in the render queue (spec MO23.1), with its own format and resolution.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderItem {
    /// Unique in the board's queue.
    pub id: u64,
    /// The composition's frame. An item whose composition was deleted stays, and renders as "composition missing"
    /// (MO1.5).
    pub composition: Id,
    pub format: ExportFormat,
    pub scale: f32,
}

/// `scale` if a render can use it.
pub fn check_scale(scale: f32) -> Result<f32, String> {
    if !scale.is_finite() || !(MIN_SCALE..=MAX_SCALE).contains(&scale) {
        return Err(format!("the resolution scale goes from {MIN_SCALE} to {MAX_SCALE}, not {scale}"));
    }
    Ok(scale)
}

/// The file a render of `composition` in `format` writes, inside [`RENDERS_DIR`]: the composition's name with
/// anything that isn't a letter, a digit, a dash or an underscore turned into `-` (a PNG sequence is a folder of
/// that name).
pub fn file_name(composition: &Composition, format: ExportFormat) -> String {
    let stem: String = composition
        .name
        .chars()
        .map(|character| if character.is_alphanumeric() || character == '_' { character } else { '-' })
        .take(super::apply::MAX_NAME_CHARS)
        .collect();
    let stem = stem.trim_matches('-');
    let stem = if stem.is_empty() { "composition" } else { stem };
    match format {
        ExportFormat::PngSequence => format!("{stem}-png"),
        ExportFormat::Mp4 | ExportFormat::Gif => format!("{stem}.{}", format.extension()),
    }
}

/// The size in pixels of a render of a `width` × `height` frame at `scale`: at least 1, and even for MP4 (H.264's
/// 4:2:0 needs even sides).
pub fn pixel_size(width: f32, height: f32, scale: f32, format: ExportFormat) -> (u32, u32) {
    let side = |length: f32| {
        let pixels = (length * scale).round().max(1.0) as u32;
        match format {
            ExportFormat::Mp4 => (pixels + 1) & !1,
            ExportFormat::Gif | ExportFormat::PngSequence => pixels,
        }
    };
    (side(width), side(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_render_file_is_named_after_the_composition_without_path_characters() {
        let mut composition = Composition::new(1, "Card · Entrance".into());
        assert_eq!(file_name(&composition, ExportFormat::Mp4), "Card---Entrance.mp4");
        composition.name = "../../etc/passwd".into();
        let name = file_name(&composition, ExportFormat::Gif);
        assert!(!name.contains('/') && !name.contains(".."), "{name}");
        composition.name = "///".into();
        assert_eq!(file_name(&composition, ExportFormat::PngSequence), "composition-png");
    }

    #[test]
    fn an_mp4_has_even_sides_and_other_formats_keep_the_frame_size() {
        assert_eq!(pixel_size(1081.0, 1351.0, 1.0, ExportFormat::Mp4), (1082, 1352));
        assert_eq!(pixel_size(1081.0, 1351.0, 1.0, ExportFormat::Gif), (1081, 1351));
        assert_eq!(pixel_size(0.1, 0.1, 0.25, ExportFormat::PngSequence), (1, 1));
    }

    #[test]
    fn a_scale_outside_the_range_is_refused() {
        assert!(check_scale(0.1).is_err());
        assert!(check_scale(f32::NAN).is_err());
        assert_eq!(check_scale(2.0), Ok(2.0));
    }
}
