//! What a composition renders to (spec MO22) and the render queue (MO23): the output settings of a composition
//! (format and resolution, the output section at the top of Motion's properties panel) and the items waiting to be
//! rendered (Add to queue, Ctrl+M).
//!
//! Only the settings and the queue are shared data. Rendering writes files outside the model (spec 0.4.4) and its
//! progress is the app's or the MCP server's own state, so a queue item has no status here. The file a render writes
//! is named after the composition in the project's `renders/` folder ([`file_name`]), never a local path.

use super::composition::Composition;
use super::markers::RenderRange;
use crate::model::Id;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

mod after;
mod encode;
mod queue;
mod template;

pub use after::media_card;
pub use encode::{
    AfterRender, ColourRange, ColourSpace, EncodeSettings, EncodeUpdate, GifDither, MAX_BITRATE_KBPS, MAX_GIF_COLORS,
    MAX_KEYFRAME_EVERY, MAX_LOOPS, MIN_BITRATE_KBPS, MIN_GIF_COLORS,
};
pub use template::{MAX_TEMPLATES, OutputTemplate, check_template_name};
pub use queue::{
    FitMode, FixedSize, MAX_FIXED_SIDE, MAX_MODULES, NameFacts, Overwrite, Quality, RenderItem, TEMPLATE_VARIABLES,
    check_fps, check_folder, check_modules, check_template, civil_date, civil_date_time, estimate_remaining_ms, expand_template, frame_count,
    module_file_name, render_size,
};

/// Resolutions a render accepts, × the frame's size (spec MO22.3).
pub const MIN_SCALE: f32 = 0.25;
pub const MAX_SCALE: f32 = 4.0;
/// Most items a board's render queue holds.
pub const MAX_QUEUE_ITEMS: usize = 100;
/// The folder renders go to, inside the project folder.
pub const RENDERS_DIR: &str = "renders";

/// A file format a composition renders to (spec MO22.4: the P0 formats, and WebM and Lottie for the web).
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
    /// VP9 video in WebM with an alpha channel: plays in Chrome, Edge and Firefox with what is under it showing
    /// where the composition is transparent (web pages).
    #[serde(rename = "webm")]
    WebM,
    /// A Lottie animation (JSON) for web and app players such as lottie-web: shapes stay vectors, texts, icons and
    /// images become pictures inside the file, every frame's motion is baked as keys (`export::lottie`).
    Lottie,
    /// QuickTime with Apple ProRes 4444 and an alpha channel (video editors).
    Mov,
    /// An animated PNG: full colour and alpha, plays in every browser.
    Apng,
    /// An animated WebP: smaller than an APNG, with alpha.
    #[serde(rename = "webp")]
    WebP,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 8] = [
        ExportFormat::Mp4,
        ExportFormat::Gif,
        ExportFormat::PngSequence,
        ExportFormat::WebM,
        ExportFormat::Lottie,
        ExportFormat::Mov,
        ExportFormat::Apng,
        ExportFormat::WebP,
    ];

    /// How the output section and the render queue name it.
    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Mp4 => "MP4 (H.264)",
            ExportFormat::Gif => "GIF",
            ExportFormat::PngSequence => "PNG sequence",
            ExportFormat::WebM => "WebM (VP9, alpha)",
            ExportFormat::Lottie => "Lottie (JSON)",
            ExportFormat::Mov => "MOV (ProRes 4444, alpha)",
            ExportFormat::Apng => "APNG (alpha)",
            ExportFormat::WebP => "Animated WebP (alpha)",
        }
    }

    /// The short name of the summary line ("WebM · 1440 × 1024 · 30 fps").
    pub fn short_label(self) -> &'static str {
        match self {
            ExportFormat::Mp4 => "MP4",
            ExportFormat::Gif => "GIF",
            ExportFormat::PngSequence => "PNG",
            ExportFormat::WebM => "WebM",
            ExportFormat::Lottie => "Lottie",
            ExportFormat::Mov => "MOV",
            ExportFormat::Apng => "APNG",
            ExportFormat::WebP => "WebP",
        }
    }

    /// The file's extension; a PNG sequence is a folder.
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Mp4 => "mp4",
            ExportFormat::Gif => "gif",
            ExportFormat::PngSequence => "png",
            ExportFormat::WebM => "webm",
            ExportFormat::Lottie => "json",
            ExportFormat::Mov => "mov",
            ExportFormat::Apng => "png",
            ExportFormat::WebP => "webp",
        }
    }

    /// Whether the file keeps transparency: where the composition has no background and nothing is drawn, what
    /// is under the file shows (MO22.6). The others paint white there.
    pub fn has_alpha(self) -> bool {
        match self {
            ExportFormat::PngSequence
            | ExportFormat::WebM
            | ExportFormat::Lottie
            | ExportFormat::Mov
            | ExportFormat::Apng
            | ExportFormat::WebP => true,
            ExportFormat::Mp4 | ExportFormat::Gif => false,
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
    /// An exact size in pixels that fits or crops the frame, instead of `scale` (MO22.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_size: Option<FixedSize>,
    /// What a render of it draws by default: the whole composition, the work area or a custom stretch (MO22.1).
    #[serde(default, skip_serializing_if = "RenderRange::is_whole")]
    pub range: RenderRange,
}

fn one() -> f32 {
    1.0
}

impl Default for Output {
    fn default() -> Self {
        Output { format: ExportFormat::default(), scale: 1.0, fixed_size: None, range: RenderRange::Whole }
    }
}

impl Output {
    pub fn is_default(&self) -> bool {
        *self == Output::default()
    }
}

/// `scale` if a render can use it.
pub fn check_scale(scale: f32) -> Result<f32, String> {
    if !scale.is_finite() || !(MIN_SCALE..=MAX_SCALE).contains(&scale) {
        return Err(format!("the resolution scale goes from {MIN_SCALE} to {MAX_SCALE}, not {scale}"));
    }
    Ok(scale)
}

/// Most layer ids a compatibility note lists (its `count` says how many there are).
pub const MAX_NOTE_ITEMS: usize = 20;

/// Something a format can't carry as Design and Motion show it, said before an export (the output section) and
/// with its result (spec MO22.4.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CompatibilityNote {
    pub topic: NoteTopic,
    /// What happens, in a sentence for the user.
    pub note: String,
    /// How many layers it is about (0: the whole file).
    #[serde(default)]
    pub count: usize,
    /// The first of those layers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Id>,
}

/// What a [`CompatibilityNote`] is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NoteTopic {
    /// The format has no transparency: where nothing is drawn shows white.
    NoTransparency,
    /// Safari doesn't play a WebM's transparency.
    SafariTransparency,
    /// Texts are pictures inside a Lottie file.
    TextAsPicture,
    /// Icons are pictures inside a Lottie file.
    IconAsPicture,
    /// Images are pictures; a GIF keeps its first frame.
    ImageAsPicture,
    /// Gradients, image fills, effects and inside or outside strokes are drawn as pictures.
    PaintAsPicture,
    /// Fill or corner keys on a layer drawn as a picture don't play.
    KeysOnPicture,
    /// Layers the format can't draw at all (video, cards with no picture).
    LeftOut,
    /// A composition that plays once: Lottie files don't say how many times to play.
    PlaysOnce,
    /// A track matte whose source Lottie can't use as one (it holds other layers or isn't drawn as one shape).
    MatteLeftOut,
    /// Motion blur is drawn into video and picture files, not into a Lottie file.
    MotionBlurLeftOut,
    /// The format has no colour profile: a Display P3 or Rec. 709 choice isn't written in the file.
    ColourNotTagged,
    /// This computer's ffmpeg has no encoder for the format: nothing was written for it.
    EncoderMissing,
    /// Preserve transparency is drawn into video and picture files, not into a Lottie file.
    PreserveTransparencyLeftOut,
}

impl CompatibilityNote {
    /// A note about `items` (the first [`MAX_NOTE_ITEMS`] are listed).
    pub fn about(topic: NoteTopic, note: String, items: &[Id]) -> Self {
        let listed = items.iter().take(MAX_NOTE_ITEMS).copied().collect();
        CompatibilityNote { topic, note, count: items.len(), items: listed }
    }

    /// A note about the whole file.
    pub fn whole(topic: NoteTopic, note: &str) -> Self {
        CompatibilityNote { topic, note: note.to_owned(), count: 0, items: Vec::new() }
    }
}

/// What a render of `composition` in `format` won't carry, in the order the output section lists it. Empty when
/// the file shows what Motion shows.
pub fn compatibility(
    doc: &crate::model::Document,
    composition: &Composition,
    format: ExportFormat,
) -> Vec<CompatibilityNote> {
    let mut notes = Vec::new();
    if !format.has_alpha() && composition.background.is_none() && has_transparency(doc, composition) {
        let note = format!(
            "{} has no transparency: where the composition is transparent the file shows white. WebM, Lottie and \
             PNG keep it.",
            format.short_label()
        );
        notes.push(CompatibilityNote::whole(NoteTopic::NoTransparency, &note));
    }
    match format {
        ExportFormat::WebM if composition.background.is_none() && has_transparency(doc, composition) => {
            notes.push(CompatibilityNote::whole(
                NoteTopic::SafariTransparency,
                "Safari doesn't show a WebM's transparency; Chrome, Edge and Firefox do. For Safari, use Lottie.",
            ));
        }
        ExportFormat::Lottie => {
            notes.extend(crate::export::lottie::check(doc, composition));
            let keeps = super::evaluate::keeps_transparency(doc, composition);
            if !keeps.is_empty() {
                let keeps: Vec<Id> = keeps.into_iter().collect();
                notes.push(CompatibilityNote::about(
                    NoteTopic::PreserveTransparencyLeftOut,
                    format!(
                        "{} layers keep the transparency below them, which a Lottie file can't say: they draw whole. \
                         MP4, GIF, WebM and PNG sequence draw it.",
                        keeps.len()
                    ),
                    &keeps,
                ));
            }
            if composition.is_blurred(None) {
                notes.push(CompatibilityNote::whole(
                    NoteTopic::MotionBlurLeftOut,
                    "Motion blur isn't in a Lottie file: layers keep their motion and play sharp. MP4, GIF, WebM and \
                     PNG sequence draw it.",
                ));
            }
        }
        ExportFormat::Mp4
        | ExportFormat::Gif
        | ExportFormat::PngSequence
        | ExportFormat::WebM
        | ExportFormat::Mov
        | ExportFormat::Apng
        | ExportFormat::WebP => {}
    }
    notes
}

/// Whether a render can have see-through parts: the frame's own fill isn't opaque. Content on top could still
/// cover everything; this only says the background can show.
fn has_transparency(doc: &crate::model::Document, composition: &Composition) -> bool {
    doc.item(composition.frame).is_none_or(|frame| frame.style.fill.0[3] < 255)
}

/// The file a render of `composition` in `format` writes, inside [`RENDERS_DIR`]: the composition's name with
/// anything that isn't a letter, a digit, a dash or an underscore turned into `-` (a PNG sequence is a folder of
/// that name).
pub fn file_name(composition: &Composition, format: ExportFormat) -> String {
    let stem = file_stem(&composition.name);
    match format {
        ExportFormat::PngSequence => format!("{stem}-png"),
        ExportFormat::Mp4
        | ExportFormat::Gif
        | ExportFormat::WebM
        | ExportFormat::Lottie
        | ExportFormat::Mov
        | ExportFormat::Apng
        | ExportFormat::WebP => format!("{stem}.{}", format.extension()),
    }
}

/// `name` as a file name: anything that isn't a letter, a digit or an underscore turned into `-`, never empty and
/// never a path.
pub fn file_stem(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|character| if character.is_alphanumeric() || character == '_' { character } else { '-' })
        .take(super::apply::MAX_NAME_CHARS)
        .collect();
    let stem = stem.trim_matches('-');
    if stem.is_empty() { "composition".to_owned() } else { stem.to_owned() }
}

/// The size in pixels of a render of a `width` × `height` frame at `scale`: at least 1, and even for MP4 and
/// WebM (their 4:2:0 colour needs even sides). A Lottie file is vector: its size is the frame's, whatever the
/// scale (the scale only sets how sharp its pictures are).
pub fn pixel_size(width: f32, height: f32, scale: f32, format: ExportFormat) -> (u32, u32) {
    let scale = if format == ExportFormat::Lottie { 1.0 } else { scale };
    let side = |length: f32| {
        let pixels = (length * scale).round().max(1.0) as u32;
        match format {
            ExportFormat::Mp4 | ExportFormat::WebM => (pixels + 1) & !1,
            ExportFormat::Gif
            | ExportFormat::PngSequence
            | ExportFormat::Lottie
            | ExportFormat::Mov
            | ExportFormat::Apng
            | ExportFormat::WebP => pixels,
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
        assert_eq!(file_name(&composition, ExportFormat::Lottie), "composition.json");
        assert_eq!(file_name(&composition, ExportFormat::WebM), "composition.webm");
    }

    #[test]
    fn an_mp4_has_even_sides_and_other_formats_keep_the_frame_size() {
        assert_eq!(pixel_size(1081.0, 1351.0, 1.0, ExportFormat::Mp4), (1082, 1352));
        assert_eq!(pixel_size(1081.0, 1351.0, 1.0, ExportFormat::Gif), (1081, 1351));
        assert_eq!(pixel_size(0.1, 0.1, 0.25, ExportFormat::PngSequence), (1, 1));
        assert_eq!(pixel_size(1081.0, 1351.0, 1.0, ExportFormat::WebM), (1082, 1352));
        assert_eq!(pixel_size(1081.0, 1351.0, 2.0, ExportFormat::Lottie), (1081, 1351), "vector: the frame's size");
    }

    #[test]
    fn the_new_formats_have_their_own_names_and_keep_alpha() {
        let composition = Composition::new(1, "Card".into());
        assert_eq!(file_name(&composition, ExportFormat::Mov), "Card.mov");
        assert_eq!(file_name(&composition, ExportFormat::WebP), "Card.webp");
        assert_eq!(file_name(&composition, ExportFormat::Apng), "Card.png");
        assert!([ExportFormat::Mov, ExportFormat::Apng, ExportFormat::WebP].iter().all(|format| format.has_alpha()));
        assert_eq!(pixel_size(1081.0, 1351.0, 1.0, ExportFormat::Mov), (1081, 1351), "ProRes 4444 needs no even sides");
        let names: Vec<_> = ExportFormat::ALL.iter().map(|format| serde_json::to_string(format).unwrap()).collect();
        assert!(names.contains(&"\"webp\"".to_owned()) && names.contains(&"\"apng\"".to_owned()), "{names:?}");
    }

    #[test]
    fn a_scale_outside_the_range_is_refused() {
        assert!(check_scale(0.1).is_err());
        assert!(check_scale(f32::NAN).is_err());
        assert_eq!(check_scale(2.0), Ok(2.0));
    }
}
