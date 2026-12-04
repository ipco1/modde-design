//! A render queue item and what it can override (spec MO23.2, MO23.3, MO22.2, MO22.3).
//!
//! An item starts from its composition's output settings and may change them for itself: the range, the frame
//! rate, the resolution (a factor or a fixed size that fits or crops), the quality, several output modules (more
//! formats drawn from the same frames), a folder inside the project, a name template and what to do when the file
//! already exists. Everything here is plain data that syncs: the folder is relative to the project, never a path
//! of this machine (an absolute folder is `composition_export`'s `save_to`).

use super::{AfterRender, EncodeSettings, ExportFormat, RENDERS_DIR};
use crate::model::Id;
use crate::motion::composition::{MAX_FPS, MIN_FPS};
use crate::motion::composition::{Composition, Repeat};
use crate::motion::markers::{RenderRange, TimeSpan};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most formats one item writes (every format there is).
pub const MAX_MODULES: usize = ExportFormat::ALL.len();
/// Longest folder and name template, in characters.
pub const MAX_PATH_CHARS: usize = 200;
pub const MAX_TEMPLATE_CHARS: usize = 120;
/// Largest side of a fixed size, in pixels (a render has at most 4096 × 4096 pixels).
pub const MAX_FIXED_SIDE: u32 = 4096;
/// What a name template may use (`{composition}` is the default name).
pub const TEMPLATE_VARIABLES: [&str; 9] =
    ["composition", "frame", "format", "width", "height", "size", "fps", "scale", "date"];

/// How much the encoder keeps (MO23.2 "quality"): MP4 and WebM constant quality, the GIF palette's dithering.
/// A PNG sequence and a Lottie file have no quality to give.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    /// Slowest, cleanest: what renders always used.
    #[default]
    Best,
    /// Smaller files, a little softer.
    Good,
    /// Fast and rough, to check timing.
    Draft,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::Best, Quality::Good, Quality::Draft];

    pub fn label(self) -> &'static str {
        match self {
            Quality::Best => "Best quality",
            Quality::Good => "Good quality",
            Quality::Draft => "Draft",
        }
    }

    pub fn is_best(&self) -> bool {
        *self == Quality::Best
    }
}

/// What to do when a file an item writes already exists (spec MO23.3's rule).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Overwrite {
    /// Don't render until someone says: the queue row (or the tool's result) names the files.
    #[default]
    Ask,
    /// Write over it.
    Replace,
    /// Keep it and write `name-2`, `name-3`…
    Rename,
    /// Keep it and write nothing for that module.
    Skip,
}

impl Overwrite {
    pub const ALL: [Overwrite; 4] = [Overwrite::Ask, Overwrite::Replace, Overwrite::Rename, Overwrite::Skip];

    pub fn label(self) -> &'static str {
        match self {
            Overwrite::Ask => "Ask",
            Overwrite::Replace => "Replace it",
            Overwrite::Rename => "Keep both",
            Overwrite::Skip => "Skip",
        }
    }

    pub fn is_ask(&self) -> bool {
        *self == Overwrite::Ask
    }
}

/// How a fixed size takes the frame (MO22.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FitMode {
    /// The whole frame shows; what's left over is the background (or transparent).
    #[default]
    Fit,
    /// The frame fills the size and what falls outside is cut, centred.
    Crop,
}

impl FitMode {
    pub fn label(self) -> &'static str {
        match self {
            FitMode::Fit => "Fit",
            FitMode::Crop => "Crop",
        }
    }
}

/// A render at an exact size in pixels instead of a factor of the frame (MO22.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FixedSize {
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub mode: FitMode,
}

impl FixedSize {
    /// `self` if both sides are 1 to [`MAX_FIXED_SIDE`].
    pub fn checked(self) -> Result<FixedSize, String> {
        let range = 1..=MAX_FIXED_SIDE;
        if !range.contains(&self.width) || !range.contains(&self.height) {
            return Err(format!(
                "a fixed size goes from 1 to {MAX_FIXED_SIDE} pixels a side, not {} × {}",
                self.width, self.height
            ));
        }
        Ok(self)
    }

    /// Where a `frame_width` × `frame_height` frame lands in this size, in output pixels: the scale it is drawn at
    /// and its top-left corner (negative when a crop cuts it).
    pub fn placement(&self, frame_width: f32, frame_height: f32) -> (f32, f32, f32) {
        let (width, height) = (self.width as f32, self.height as f32);
        let across = width / frame_width.max(1.0);
        let down = height / frame_height.max(1.0);
        let scale = match self.mode {
            FitMode::Fit => across.min(down),
            FitMode::Crop => across.max(down),
        };
        (scale, (width - frame_width * scale) / 2.0, (height - frame_height * scale) / 2.0)
    }
}

/// A composition waiting in the render queue (spec MO23.1), with its own settings. What it leaves out is what its
/// composition says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderItem {
    /// Unique in the board's queue.
    pub id: u64,
    /// The composition's frame. An item whose composition was deleted stays, and renders as "composition missing"
    /// (MO1.5).
    pub composition: Id,
    /// The first output module's format.
    pub format: ExportFormat,
    pub scale: f32,
    /// What it renders: the whole composition (default), the work area, between two markers or two times
    /// (MO23.2).
    #[serde(default, skip_serializing_if = "RenderRange::is_whole")]
    pub range: RenderRange,
    /// The render checkbox (MO23.4.1): only checked items render when no one names items.
    #[serde(default = "is_on", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// Frames per second for this item; `None`: the composition's (MO22.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f32>,
    #[serde(default, skip_serializing_if = "Quality::is_best")]
    pub quality: Quality,
    /// An exact size; `None`: the frame × `scale` (MO22.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_size: Option<FixedSize>,
    /// More output modules (MO23.3): the item also writes these formats, drawn once with the first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_formats: Vec<ExportFormat>,
    /// A folder inside the project (`renders/ads`); `None`: `renders`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// File name template without extension (`{composition}-{size}`); `None`: the composition's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Overwrite::is_ask")]
    pub overwrite: Overwrite,
    /// This item's own motion blur choice (MO23.2): `Some` replaces the composition's switch for this render,
    /// `None` follows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_motion_blur: Option<bool>,
    /// Codec, colour and alpha settings of its output modules (MO22.4.2, MO22.5, MO22.6).
    #[serde(default, skip_serializing_if = "EncodeSettings::is_default")]
    pub settings: EncodeSettings,
    /// What happens when it renders well (MO23.3.2).
    #[serde(default, skip_serializing_if = "AfterRender::is_nothing")]
    pub after: AfterRender,
}

fn is_on() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

impl RenderItem {
    /// A checked item with the composition's settings (no overrides).
    pub fn new(id: u64, composition: Id, format: ExportFormat, scale: f32, range: RenderRange) -> Self {
        RenderItem {
            id,
            composition,
            format,
            scale,
            range,
            enabled: true,
            fps: None,
            quality: Quality::Best,
            fixed_size: None,
            extra_formats: Vec::new(),
            folder: None,
            name: None,
            overwrite: Overwrite::Ask,
            has_motion_blur: None,
            settings: EncodeSettings::default(),
            after: AfterRender::Nothing,
        }
    }

    /// Writes this item's motion blur choice onto the copy of the board a render draws from (the composition's
    /// switch), so the render needs no extra setting. The board itself is never changed.
    pub fn apply_motion_blur_choice(&self, doc: &mut crate::model::Document) {
        let Some(has_motion_blur) = self.has_motion_blur else { return };
        let composition = doc.timeline.compositions.iter_mut().find(|composition| composition.id() == self.composition);
        if let Some(composition) = composition {
            composition.motion_blur.is_on = has_motion_blur;
        }
    }

    /// Every output module's format, the first one first, each once.
    pub fn formats(&self) -> Vec<ExportFormat> {
        let mut formats = vec![self.format];
        for format in &self.extra_formats {
            if !formats.contains(format) {
                formats.push(*format);
            }
        }
        formats
    }

    /// The folder it writes to, relative to the project.
    pub fn folder_or_default(&self) -> &str {
        self.folder.as_deref().unwrap_or(RENDERS_DIR)
    }
}

/// How many frames a render of `span` draws at `fps`, the count `markers::frame_times` gives without making the
/// list (the queue rows ask every frame).
pub fn frame_count(composition: &Composition, span: TimeSpan, fps: f32) -> usize {
    let frame_ms = 1_000.0 / fps;
    let count = (span.length_ms() / frame_ms).round().max(1.0) as usize;
    match composition.repeat {
        Repeat::Once => count + 1,
        Repeat::Loop => count,
        Repeat::PingPong => count + 1 + count.saturating_sub(2),
    }
}

/// The time a render still needs, from the time its frames so far took; `None` before the first frame and when
/// nothing is left.
pub fn estimate_remaining_ms(elapsed_ms: u128, done: u32, total: u32) -> Option<u128> {
    if done == 0 || total <= done {
        return None;
    }
    Some(elapsed_ms * u128::from(total - done) / u128::from(done))
}

/// `fps` if a render can use it.
pub fn check_fps(fps: f32) -> Result<f32, String> {
    if !fps.is_finite() || !(MIN_FPS..=MAX_FPS).contains(&fps) {
        return Err(format!("fps goes from {MIN_FPS} to {MAX_FPS}, not {fps}"));
    }
    Ok(fps)
}

/// The formats of one item's modules, at most [`MAX_MODULES`], none twice.
pub fn check_modules(formats: &[ExportFormat]) -> Result<Vec<ExportFormat>, String> {
    let mut unique: Vec<ExportFormat> = Vec::new();
    for format in formats {
        if !unique.contains(format) {
            unique.push(*format);
        }
    }
    if unique.len() > MAX_MODULES {
        return Err(format!("an item has at most {MAX_MODULES} output modules"));
    }
    Ok(unique)
}

/// A folder inside the project, as `renders/ads`: relative, no `..`, no characters a file system refuses. Backslashes
/// become `/`, so the same text means the same folder on every machine.
pub fn check_folder(folder: &str) -> Result<String, String> {
    let folder = folder.trim().replace('\\', "/");
    if folder.starts_with('/') || folder.as_bytes().get(1) == Some(&b':') {
        return Err("the folder is inside the project, so it can't be an absolute path".into());
    }
    let folder = folder.trim_end_matches('/');
    if folder.is_empty() {
        return Err("the folder is empty; clear it to use `renders`".into());
    }
    if folder.chars().count() > MAX_PATH_CHARS {
        return Err(format!("a folder has at most {MAX_PATH_CHARS} characters"));
    }
    for part in folder.split('/') {
        let is_bad = part.is_empty()
            || part == "."
            || part == ".."
            || part.chars().any(|character| character.is_control() || "<>:\"|?*".contains(character));
        if is_bad {
            return Err(format!("`{part}` can't be part of a folder inside the project"));
        }
    }
    Ok(folder.to_owned())
}

/// A name template such as `{composition}-{size}`: at most [`MAX_TEMPLATE_CHARS`] characters and only the
/// variables in [`TEMPLATE_VARIABLES`].
pub fn check_template(template: &str) -> Result<String, String> {
    let template = template.trim();
    if template.is_empty() {
        return Err("the name is empty; clear it to use the composition's name".into());
    }
    if template.chars().count() > MAX_TEMPLATE_CHARS {
        return Err(format!("a name has at most {MAX_TEMPLATE_CHARS} characters"));
    }
    for variable in variables_in(template) {
        if !TEMPLATE_VARIABLES.contains(&variable) {
            return Err(format!("`{{{variable}}}` is not a name variable; use {}", variable_list()));
        }
    }
    Ok(template.to_owned())
}

fn variable_list() -> String {
    TEMPLATE_VARIABLES.iter().map(|name| format!("{{{name}}}")).collect::<Vec<_>>().join(", ")
}

/// The words between braces in `template`.
fn variables_in(template: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        found.push(&after[..close]);
        rest = &after[close + 1..];
    }
    found
}

/// What a name template can say about the file it names.
pub struct NameFacts<'a> {
    pub composition: &'a str,
    /// The name of the composition's Design frame (a frame with several compositions has one name for all).
    pub frame: &'a str,
    pub format: ExportFormat,
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub scale: f32,
    /// `2026-12-03`; the caller's clock (core keeps no clock).
    pub date: &'a str,
}

/// The file name (without extension) `template` makes: its variables filled in, then turned into a safe name.
pub fn expand_template(template: &str, facts: &NameFacts<'_>) -> String {
    let mut text = template.to_owned();
    let values: [(&str, String); 9] = [
        ("composition", facts.composition.to_owned()),
        ("frame", facts.frame.to_owned()),
        ("format", facts.format.short_label().to_lowercase()),
        ("width", facts.width.to_string()),
        ("height", facts.height.to_string()),
        ("size", format!("{}x{}", facts.width, facts.height)),
        ("fps", format!("{}", facts.fps)),
        ("scale", format!("{}", facts.scale)),
        ("date", facts.date.to_owned()),
    ];
    for (name, value) in values {
        text = text.replace(&format!("{{{name}}}"), &value);
    }
    super::file_stem(&text)
}

/// The file or folder a module writes: the template's name (or the composition's), with the format's extension; a
/// PNG sequence is a folder named `<name>-png`.
pub fn module_file_name(template: Option<&str>, facts: &NameFacts<'_>) -> String {
    let stem = match template {
        Some(template) => expand_template(template, facts),
        None => super::file_stem(facts.composition),
    };
    match facts.format {
        ExportFormat::PngSequence => format!("{stem}-png"),
        ExportFormat::Mp4
        | ExportFormat::Gif
        | ExportFormat::WebM
        | ExportFormat::Lottie
        | ExportFormat::Mov
        | ExportFormat::Apng
        | ExportFormat::WebP => format!("{stem}.{}", facts.format.extension()),
    }
}

/// `YYYY-MM-DD` (UTC) of a Unix time in seconds.
pub fn civil_date(unix_seconds: u64) -> String {
    // Howard Hinnant's days-to-civil algorithm.
    let days = (unix_seconds / 86_400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_shifted + 2) / 5 + 1;
    let month = if month_shifted < 10 { month_shifted + 3 } else { month_shifted - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// `YYYY-MM-DD HH:MM:SS` (UTC) of a Unix time in seconds, for the render log.
pub fn civil_date_time(unix_seconds: u64) -> String {
    let in_day = unix_seconds % 86_400;
    format!("{} {:02}:{:02}:{:02}", civil_date(unix_seconds), in_day / 3_600, in_day % 3_600 / 60, in_day % 60)
}

/// The pixels a render of a `width` × `height` frame has: the fixed size when the item gives one, else the frame
/// × `scale` (see [`super::pixel_size`]). Even sides for MP4 and WebM either way. A Lottie file is the frame's size.
pub fn render_size(
    width: f32,
    height: f32,
    scale: f32,
    fixed: Option<FixedSize>,
    format: ExportFormat,
) -> (u32, u32) {
    let Some(fixed) = fixed.filter(|_| format != ExportFormat::Lottie) else {
        return super::pixel_size(width, height, scale, format);
    };
    let even = |side: u32| match format {
        ExportFormat::Mp4 | ExportFormat::WebM => ((side + 1) & !1).min(MAX_FIXED_SIDE),
        ExportFormat::Gif
        | ExportFormat::PngSequence
        | ExportFormat::Lottie
        | ExportFormat::Mov
        | ExportFormat::Apng
        | ExportFormat::WebP => side,
    };
    (even(fixed.width), even(fixed.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(format: ExportFormat) -> NameFacts<'static> {
        NameFacts {
            composition: "Card · Hover",
            frame: "Card",
            format,
            width: 1440,
            height: 1024,
            fps: 30.0,
            scale: 2.0,
            date: "2026-12-03",
        }
    }

    #[test]
    fn a_name_template_fills_its_variables_and_stays_a_safe_name() {
        let name = module_file_name(Some("{composition}_{size}@{fps}fps"), &facts(ExportFormat::Mp4));
        assert_eq!(name, "Card---Hover_1440x1024-30fps.mp4");
        assert_eq!(module_file_name(None, &facts(ExportFormat::Gif)), "Card---Hover.gif");
        assert_eq!(module_file_name(Some("{frame}_{composition}"), &facts(ExportFormat::Gif)), "Card_Card---Hover.gif");
        assert_eq!(module_file_name(Some("{date}"), &facts(ExportFormat::PngSequence)), "2026-12-03-png");
        let escaped = module_file_name(Some("../{composition}/.."), &facts(ExportFormat::Mp4));
        assert!(!escaped.contains('/') && !escaped.contains(".."), "{escaped}");
    }

    #[test]
    fn a_template_with_an_unknown_variable_or_no_text_is_refused() {
        assert!(check_template("{composition}-{size}").is_ok());
        assert!(check_template("{colour}").unwrap_err().contains("{colour}"));
        assert!(check_template("   ").is_err());
        assert!(check_template(&"a".repeat(MAX_TEMPLATE_CHARS + 1)).is_err());
    }

    #[test]
    fn a_folder_stays_inside_the_project() {
        assert_eq!(check_folder("renders/ads"), Ok("renders/ads".into()));
        assert_eq!(check_folder(" social\\reels/ "), Ok("social/reels".into()));
        for bad in ["../outside", "a/../b", "/etc", "C:/Users", "", "a//b", "a/./b", "x:y", "a/b?"] {
            assert!(check_folder(bad).is_err(), "{bad} should be refused");
        }
    }

    #[test]
    fn a_fixed_size_fits_or_crops_the_frame_around_its_centre() {
        let fixed = |mode| FixedSize { width: 1080, height: 1080, mode };
        let (scale, left, top) = fixed(FitMode::Fit).placement(1920.0, 1080.0);
        assert_eq!((scale, left, top), (0.5625, 0.0, 236.25), "the whole frame shows, bars above and below");
        let (scale, left, top) = fixed(FitMode::Crop).placement(1920.0, 1080.0);
        assert_eq!((scale, top), (1.0, 0.0), "the frame's height fills the square");
        assert_eq!(left, -420.0, "the sides are cut evenly");
        assert!(FixedSize { width: 0, height: 10, mode: FitMode::Fit }.checked().is_err());
        assert!(FixedSize { width: 4097, height: 10, mode: FitMode::Fit }.checked().is_err());
    }

    #[test]
    fn a_fixed_size_is_even_for_mp4_and_the_frame_for_lottie() {
        let fixed = Some(FixedSize { width: 1081, height: 607, mode: FitMode::Crop });
        assert_eq!(render_size(1920.0, 1080.0, 1.0, fixed, ExportFormat::Mp4), (1082, 608));
        assert_eq!(render_size(1920.0, 1080.0, 1.0, fixed, ExportFormat::Gif), (1081, 607));
        assert_eq!(render_size(1920.0, 1080.0, 2.0, fixed, ExportFormat::Lottie), (1920, 1080));
        assert_eq!(render_size(1920.0, 1080.0, 0.5, None, ExportFormat::Mp4), (960, 540));
    }

    #[test]
    fn modules_keep_their_order_and_drop_repeats() {
        let mut item = RenderItem::new(1, 7, ExportFormat::Mp4, 1.0, RenderRange::Whole);
        item.extra_formats = vec![ExportFormat::Gif, ExportFormat::Mp4, ExportFormat::Gif];
        assert_eq!(item.formats(), vec![ExportFormat::Mp4, ExportFormat::Gif]);
        assert_eq!(check_modules(&ExportFormat::ALL).map(|all| all.len()), Ok(ExportFormat::ALL.len()));
    }

    #[test]
    fn the_frame_count_is_the_length_of_the_list_of_frame_times() {
        let mut composition = Composition::new(1, "Card".into());
        composition.duration_ms = 1_000.0;
        for repeat in [Repeat::Once, Repeat::Loop, Repeat::PingPong] {
            composition.repeat = repeat;
            for (end_ms, fps) in [(1_000.0, 30.0), (30.0, 30.0), (66.0, 30.0), (1_000.0, 7.5), (500.0, 60.0)] {
                let span = TimeSpan { start_ms: 0.0, end_ms };
                let times = crate::motion::markers::frame_times(&composition, span, fps);
                assert_eq!(frame_count(&composition, span, fps), times.len(), "{repeat:?} {end_ms} ms at {fps}");
            }
        }
    }

    #[test]
    fn the_estimate_is_the_time_per_frame_times_the_frames_left() {
        assert_eq!(estimate_remaining_ms(1_000, 10, 40), Some(3_000));
        assert_eq!(estimate_remaining_ms(1_000, 0, 40), None, "no frame yet, no estimate");
        assert_eq!(estimate_remaining_ms(1_000, 40, 40), None, "nothing left");
    }

    #[test]
    fn dates_come_from_unix_seconds() {
        assert_eq!(civil_date(0), "1970-01-01");
        assert_eq!(civil_date(951_782_400), "2000-02-29");
        assert_eq!(civil_date(1_764_720_000), "2025-12-03");
    }

    #[test]
    fn the_log_stamps_date_and_time() {
        assert_eq!(civil_date_time(951_782_400 + 3_661), "2000-02-29 01:01:01");
    }

    #[test]
    fn an_old_item_without_the_new_fields_reads_as_checked_with_no_overrides() {
        let item: RenderItem =
            serde_json::from_str(r#"{"id":1,"composition":5,"format":"gif","scale":0.5}"#).unwrap();
        assert_eq!(item, RenderItem::new(1, 5, ExportFormat::Gif, 0.5, RenderRange::Whole));
        let written = serde_json::to_string(&item).unwrap();
        assert!(!written.contains("enabled") && !written.contains("overwrite"), "{written}");
    }
}
