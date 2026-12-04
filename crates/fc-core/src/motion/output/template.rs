//! Output templates (spec MO22.7): the settings of a queue item saved under a name ("Instagram 1080×1350 30 fps",
//! "Lottie web") and picked for a new item. One of them may be the board's default, which "Add to queue" uses.
//!
//! A template holds everything an item says about *how* it renders; not which composition or which range (those
//! are the item's). Templates are shared data on the board's timeline, so they sync and undo like the queue.

use super::{AfterRender, EncodeSettings, ExportFormat, FixedSize, Overwrite, Quality, RenderItem};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most templates a board holds.
pub const MAX_TEMPLATES: usize = 50;
/// Longest template name, in characters.
const MAX_NAME_CHARS: usize = 60;

/// A named set of output settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OutputTemplate {
    /// Unique on the board, ignoring case.
    pub name: String,
    pub format: ExportFormat,
    pub scale: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_formats: Vec<ExportFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_size: Option<FixedSize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f32>,
    #[serde(default, skip_serializing_if = "Quality::is_best")]
    pub quality: Quality,
    #[serde(default, skip_serializing_if = "EncodeSettings::is_default")]
    pub settings: EncodeSettings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// The file name template.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    #[serde(default, skip_serializing_if = "Overwrite::is_ask")]
    pub overwrite: Overwrite,
    #[serde(default, skip_serializing_if = "AfterRender::is_nothing")]
    pub after: AfterRender,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_motion_blur: Option<bool>,
}

impl OutputTemplate {
    /// What `item` says about how it renders, under `name`.
    pub fn from_item(name: String, item: &RenderItem) -> Self {
        OutputTemplate {
            name,
            format: item.format,
            scale: item.scale,
            extra_formats: item.extra_formats.clone(),
            fixed_size: item.fixed_size,
            fps: item.fps,
            quality: item.quality,
            settings: item.settings,
            folder: item.folder.clone(),
            file_name: item.name.clone(),
            overwrite: item.overwrite,
            after: item.after,
            has_motion_blur: item.has_motion_blur,
        }
    }

    /// Gives `item` these settings (its composition, range and checkbox stay).
    pub fn apply_to(&self, item: &mut RenderItem) {
        item.format = self.format;
        item.scale = self.scale;
        item.extra_formats = self.extra_formats.iter().copied().filter(|format| *format != self.format).collect();
        item.fixed_size = self.fixed_size;
        item.fps = self.fps;
        item.quality = self.quality;
        item.settings = self.settings;
        item.folder = self.folder.clone();
        item.name = self.file_name.clone();
        item.overwrite = self.overwrite;
        item.after = self.after;
        item.has_motion_blur = self.has_motion_blur;
    }
}

/// `name` trimmed, if it can name a template: 1 to 60 characters.
pub fn check_template_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a template needs a name".into());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(format!("a template name has at most {MAX_NAME_CHARS} characters"));
    }
    Ok(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::markers::RenderRange;

    #[test]
    fn a_template_carries_how_an_item_renders_and_nothing_of_what_it_renders() {
        let mut item = RenderItem::new(1, 7, ExportFormat::Mov, 2.0, RenderRange::WorkArea);
        item.quality = Quality::Good;
        item.after = AfterRender::OpenFolder;
        item.settings.loops = Some(3);
        item.name = Some("{composition}-{size}".into());
        let template = OutputTemplate::from_item("Pro".into(), &item);
        let mut other = RenderItem::new(2, 9, ExportFormat::Gif, 1.0, RenderRange::Whole);
        other.enabled = false;
        template.apply_to(&mut other);
        assert_eq!((other.format, other.scale, other.quality, other.after), (ExportFormat::Mov, 2.0, Quality::Good, AfterRender::OpenFolder));
        assert_eq!((other.settings.loops, other.name.as_deref()), (Some(3), Some("{composition}-{size}")));
        assert_eq!((other.id, other.composition, other.range, other.enabled), (2, 9, RenderRange::Whole, false));
    }

    #[test]
    fn a_template_name_is_trimmed_and_never_empty() {
        assert_eq!(check_template_name("  Reels 9:16 "), Ok("Reels 9:16".into()));
        assert!(check_template_name("   ").is_err());
        assert!(check_template_name(&"x".repeat(61)).is_err());
    }
}
