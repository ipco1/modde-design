//! How a render's files are encoded (spec MO22.4.2 codec settings, MO22.5 colour profile, MO22.6 alpha) and what
//! happens when a render ends (MO23.3.2).
//!
//! One [`EncodeSettings`] belongs to a queue item and applies to each of its output modules: a module uses the
//! fields its format has (a GIF reads the palette and loops, an MP4 the bitrate and key frames, an MP4, WebM and
//! MOV the colour and range) and ignores the rest.
// ponytail: the settings are per item, not per module (an item with MP4 + GIF shares one bitrate and one palette
// size). A per-module list is a bigger model change; do it when a scenario needs two bitrates in one item.

use super::{CompatibilityNote, ExportFormat, NoteTopic};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Bitrates a render accepts, in kilobits per second.
pub const MIN_BITRATE_KBPS: u32 = 50;
pub const MAX_BITRATE_KBPS: u32 = 200_000;
/// Most frames between two key frames (a key frame every N frames).
pub const MAX_KEYFRAME_EVERY: u32 = 600;
/// Palette sizes a GIF accepts.
pub const MIN_GIF_COLORS: u16 = 2;
pub const MAX_GIF_COLORS: u16 = 256;
/// Most times a looping format plays (0 is forever).
pub const MAX_LOOPS: u32 = 1_000;

/// The colour space a video says its colours are in (MO22.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ColourSpace {
    /// What screens and the web assume; what Motion draws in.
    #[default]
    Srgb,
    /// Wide gamut: the pixels are converted from sRGB so the colours look the same, and the file says Display P3.
    DisplayP3,
    /// Broadcast video: the file says Rec. 709 (same primaries as sRGB, video transfer curve).
    Rec709,
}

impl ColourSpace {
    pub const ALL: [ColourSpace; 3] = [ColourSpace::Srgb, ColourSpace::DisplayP3, ColourSpace::Rec709];

    pub fn label(self) -> &'static str {
        match self {
            ColourSpace::Srgb => "sRGB",
            ColourSpace::DisplayP3 => "Display P3",
            ColourSpace::Rec709 => "Rec. 709",
        }
    }

    pub fn is_default(&self) -> bool {
        *self == ColourSpace::Srgb
    }
}

/// Whether a video uses the whole 0–255 range or the 16–235 broadcast range (MO22.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ColourRange {
    /// What players expect of most video.
    #[default]
    Limited,
    Full,
}

impl ColourRange {
    pub const ALL: [ColourRange; 2] = [ColourRange::Limited, ColourRange::Full];

    pub fn label(self) -> &'static str {
        match self {
            ColourRange::Limited => "Limited (16–235)",
            ColourRange::Full => "Full (0–255)",
        }
    }

    pub fn is_default(&self) -> bool {
        *self == ColourRange::Limited
    }
}

/// How a GIF mixes its palette's colours (MO22.4.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GifDither {
    /// A regular pattern: small files, steady between frames. What a quality gives by default.
    #[default]
    Bayer,
    /// Error diffusion: smoother gradients, noisier between frames and bigger.
    FloydSteinberg,
    /// Flat colours only: best for flat UI.
    None,
}

impl GifDither {
    pub const ALL: [GifDither; 3] = [GifDither::Bayer, GifDither::FloydSteinberg, GifDither::None];

    pub fn label(self) -> &'static str {
        match self {
            GifDither::Bayer => "Pattern",
            GifDither::FloydSteinberg => "Diffusion",
            GifDither::None => "None",
        }
    }

    pub fn is_default(&self) -> bool {
        *self == GifDither::Bayer
    }
}

/// What to do when an item's render ends well (MO23.3.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AfterRender {
    #[default]
    Nothing,
    /// Show the files' folder in the system's file manager (the app only).
    OpenFolder,
    /// Add the first file that can be a card (video, GIF, APNG, WebP) to the project's assets and put it on the
    /// Draft board above the design space.
    ImportToDraft,
}

impl AfterRender {
    pub const ALL: [AfterRender; 3] = [AfterRender::Nothing, AfterRender::OpenFolder, AfterRender::ImportToDraft];

    pub fn label(self) -> &'static str {
        match self {
            AfterRender::Nothing => "Do nothing",
            AfterRender::OpenFolder => "Open the folder",
            AfterRender::ImportToDraft => "Import into Draft",
        }
    }

    pub fn is_nothing(&self) -> bool {
        *self == AfterRender::Nothing
    }
}

/// The codec, colour and alpha settings of one queue item. `Default` is what renders always did.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EncodeSettings {
    /// A target bitrate in kbit/s for MP4 and WebM instead of the quality's constant quality.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate_kbps: Option<u32>,
    /// A key frame every this many frames (MP4, WebM). `None`: the encoder's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyframe_every: Option<u32>,
    /// GIF palette size, 2–256. `None`: what the quality says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gif_colors: Option<u16>,
    #[serde(default, skip_serializing_if = "GifDither::is_default")]
    pub gif_dither: GifDither,
    /// Times a GIF, APNG or animated WebP plays; 0 is forever. `None`: forever, or once for a composition that
    /// plays once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loops: Option<u32>,
    #[serde(default, skip_serializing_if = "ColourSpace::is_default")]
    pub colour: ColourSpace,
    #[serde(default, skip_serializing_if = "ColourRange::is_default")]
    pub range: ColourRange,
    /// Whether a format with an alpha channel keeps transparency (MO22.6); off, it paints the composition's
    /// background (white without one) like MP4 does.
    #[serde(default = "is_on", skip_serializing_if = "is_true")]
    pub alpha: bool,
}

fn is_on() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

impl Default for EncodeSettings {
    fn default() -> Self {
        EncodeSettings {
            bitrate_kbps: None,
            keyframe_every: None,
            gif_colors: None,
            gif_dither: GifDither::Bayer,
            loops: None,
            colour: ColourSpace::Srgb,
            range: ColourRange::Limited,
            alpha: true,
        }
    }
}

/// A change to an item's codec, colour and alpha settings; fields left out stay, `null` clears the optional ones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EncodeUpdate {
    /// kbit/s, 50–200000 (MP4, WebM); `null`: constant quality.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub bitrate_kbps: Option<Option<u32>>,
    /// Key frame every N frames, 1–600 (MP4, WebM).
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub keyframe_every: Option<Option<u32>>,
    /// GIF colours, 2–256.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub gif_colors: Option<Option<u16>>,
    /// GIF dither.
    #[serde(default)]
    pub gif_dither: Option<GifDither>,
    /// Plays of a GIF, APNG or WebP, 0 (forever) to 1000.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub loops: Option<Option<u32>>,
    /// Colour space tagged in MP4, WebM and MOV.
    #[serde(default)]
    pub colour: Option<ColourSpace>,
    /// Video range.
    #[serde(default)]
    pub range: Option<ColourRange>,
    /// `false`: paint the background instead of keeping transparency.
    #[serde(default)]
    pub alpha: Option<bool>,
}

impl EncodeSettings {
    pub fn is_default(&self) -> bool {
        *self == EncodeSettings::default()
    }

    /// Applies `update`, checking each value; on an error `self` is unchanged.
    pub fn patched(&mut self, update: &EncodeUpdate) -> Result<(), String> {
        let mut next = *self;
        if let Some(bitrate) = update.bitrate_kbps {
            next.bitrate_kbps = bitrate.map(check_bitrate).transpose()?;
        }
        if let Some(every) = update.keyframe_every {
            next.keyframe_every = every.map(check_keyframe).transpose()?;
        }
        if let Some(colors) = update.gif_colors {
            next.gif_colors = colors.map(check_gif_colors).transpose()?;
        }
        if let Some(dither) = update.gif_dither {
            next.gif_dither = dither;
        }
        if let Some(loops) = update.loops {
            next.loops = loops.map(check_loops).transpose()?;
        }
        if let Some(colour) = update.colour {
            next.colour = colour;
        }
        if let Some(range) = update.range {
            next.range = range;
        }
        if let Some(alpha) = update.alpha {
            next.alpha = alpha;
        }
        *self = next;
        Ok(())
    }

    /// Whether `format` writes the colour space in its file: only the video formats do.
    pub fn tags_colour(format: ExportFormat) -> bool {
        matches!(format, ExportFormat::Mp4 | ExportFormat::WebM | ExportFormat::Mov)
    }

    /// What these settings ask of `format` that its file can't carry (MO22.4.1, MO22.5): a colour space it has no
    /// place to write.
    pub fn compatibility(&self, format: ExportFormat) -> Vec<CompatibilityNote> {
        if self.colour == ColourSpace::Srgb || EncodeSettings::tags_colour(format) {
            return Vec::new();
        }
        let note = format!(
            "{} can't say which colour space it uses, so {} isn't written in it: its colours stay sRGB. MP4, WebM and \
             MOV carry {}.",
            format.short_label(),
            self.colour.label(),
            self.colour.label()
        );
        vec![CompatibilityNote::whole(NoteTopic::ColourNotTagged, &note)]
    }

    /// Whether `format`'s file keeps transparency with these settings.
    pub fn keeps_alpha(&self, format: ExportFormat) -> bool {
        format.has_alpha() && self.alpha
    }
}

fn check_bitrate(kbps: u32) -> Result<u32, String> {
    if !(MIN_BITRATE_KBPS..=MAX_BITRATE_KBPS).contains(&kbps) {
        return Err(format!("the bitrate goes from {MIN_BITRATE_KBPS} to {MAX_BITRATE_KBPS} kbit/s, not {kbps}"));
    }
    Ok(kbps)
}

fn check_keyframe(frames: u32) -> Result<u32, String> {
    if !(1..=MAX_KEYFRAME_EVERY).contains(&frames) {
        return Err(format!("a key frame every N frames goes from 1 to {MAX_KEYFRAME_EVERY}, not {frames}"));
    }
    Ok(frames)
}

fn check_gif_colors(colors: u16) -> Result<u16, String> {
    if !(MIN_GIF_COLORS..=MAX_GIF_COLORS).contains(&colors) {
        return Err(format!("a GIF palette has {MIN_GIF_COLORS} to {MAX_GIF_COLORS} colours, not {colors}"));
    }
    Ok(colors)
}

fn check_loops(loops: u32) -> Result<u32, String> {
    if loops > MAX_LOOPS {
        return Err(format!("loops goes from 0 (forever) to {MAX_LOOPS}, not {loops}"));
    }
    Ok(loops)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_changes_what_it_names_and_null_clears() {
        let mut settings = EncodeSettings::default();
        let update: EncodeUpdate =
            serde_json::from_str(r#"{"bitrate_kbps":4000,"colour":"display_p3","alpha":false,"gif_colors":64}"#).unwrap();
        settings.patched(&update).unwrap();
        assert_eq!(
            (settings.bitrate_kbps, settings.colour, settings.alpha, settings.gif_colors),
            (Some(4000), ColourSpace::DisplayP3, false, Some(64))
        );
        let clear: EncodeUpdate = serde_json::from_str(r#"{"bitrate_kbps":null}"#).unwrap();
        settings.patched(&clear).unwrap();
        assert_eq!((settings.bitrate_kbps, settings.gif_colors), (None, Some(64)), "only the named field cleared");
    }

    #[test]
    fn a_value_out_of_range_is_refused_and_nothing_changes() {
        let mut settings = EncodeSettings::default();
        let update = EncodeUpdate { bitrate_kbps: Some(Some(10)), colour: Some(ColourSpace::Rec709), ..Default::default() };
        assert!(settings.patched(&update).unwrap_err().contains("bitrate"));
        assert!(settings.is_default(), "the colour in the same update was not applied either");
        for bad in [
            EncodeUpdate { keyframe_every: Some(Some(0)), ..Default::default() },
            EncodeUpdate { gif_colors: Some(Some(1)), ..Default::default() },
            EncodeUpdate { gif_colors: Some(Some(300)), ..Default::default() },
            EncodeUpdate { loops: Some(Some(5_000)), ..Default::default() },
        ] {
            assert!(EncodeSettings::default().patched(&bad).is_err());
        }
    }

    #[test]
    fn default_settings_write_nothing_and_old_items_read_as_default() {
        assert_eq!(serde_json::to_string(&EncodeSettings::default()).unwrap(), "{}");
        let read: EncodeSettings = serde_json::from_str("{}").unwrap();
        assert!(read.is_default() && read.alpha);
    }

    #[test]
    fn a_colour_space_is_noted_on_formats_that_cannot_carry_it() {
        let p3 = EncodeSettings { colour: ColourSpace::DisplayP3, ..Default::default() };
        assert!(p3.compatibility(ExportFormat::Mp4).is_empty() && p3.compatibility(ExportFormat::Mov).is_empty());
        let notes = p3.compatibility(ExportFormat::Gif);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].topic, NoteTopic::ColourNotTagged);
        assert!(notes[0].note.contains("Display P3") && notes[0].note.contains("GIF"));
        assert!(EncodeSettings::default().compatibility(ExportFormat::Gif).is_empty(), "sRGB is what every file has");
    }

    #[test]
    fn alpha_needs_both_a_format_with_alpha_and_the_switch() {
        let mut settings = EncodeSettings::default();
        assert!(settings.keeps_alpha(ExportFormat::WebM) && !settings.keeps_alpha(ExportFormat::Mp4));
        settings.alpha = false;
        assert!(!settings.keeps_alpha(ExportFormat::WebM));
    }
}
