//! Font card: a project font shown with sample text, its name and weights (DR5.12). The font is a
//! project font (`ProjectInfo::fonts`), the base of Design's text styles later. `command::apply`
//! checks that it exists.
//!
//! A project font is installed on the computer (`FontSource::System`), from a library, or a file the user added
//! (`FontSource::Uploaded`). [`import_font_bytes`] copies such a file into the project's assets; the app and
//! fc-mcp read its family and weight and then create the project font and the card.

use super::{kind_command, kind_mut, wrong_kind};
use crate::assets::{self, AssetId};
use crate::command::{CommandError, Outcome};
use crate::ids::FontId;
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Text a font card shows when its own sample is empty.
// ponytail: an English pangram, so every letter shows; a project setting for the default sample can come later.
pub const DEFAULT_SAMPLE: &str = "The quick brown fox jumps over the lazy dog";
/// Weights a font can have (CSS / OpenType `usWeightClass`).
pub const WEIGHT_RANGE: std::ops::RangeInclusive<u16> = 1..=1000;
/// Largest font file the project accepts. Big CJK families are ~20 MB; anything larger is likely not one font.
pub const MAX_FONT_FILE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FontSample {
    /// The project font shown (create it with `project_font_create`).
    pub font: FontId,
    /// Text written in the font. Empty = the app's default sample.
    #[serde(default)]
    pub sample: String,
    /// Weights the card shows, one line each, such as [400, 700]. Empty = every weight of the project font.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weights: Vec<u16>,
}

impl FontSample {
    /// The text to write: the card's sample, or [`DEFAULT_SAMPLE`].
    pub fn sample_text(&self) -> &str {
        if self.sample.trim().is_empty() { DEFAULT_SAMPLE } else { &self.sample }
    }
}

/// The usual name of a weight, such as "Regular" for 400 (nearest hundred).
pub fn weight_name(weight: u16) -> &'static str {
    match (weight + 50) / 100 {
        0 | 1 => "Thin",
        2 => "ExtraLight",
        3 => "Light",
        4 => "Regular",
        5 => "Medium",
        6 => "SemiBold",
        7 => "Bold",
        8 => "ExtraBold",
        _ => "Black",
    }
}

kind_command!(
    /// Edits a font card.
    FontCommand { Update(FontSampleUpdate) }
);

/// Changes which project font a font card shows, its sample text, or which weights it lists (font card
/// inspector).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FontSampleUpdate {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub font: Option<FontId>,
    #[serde(default)]
    pub sample: Option<String>,
    /// Weights to show, 1–1000 each. `[]` = every weight of the font.
    #[serde(default)]
    pub weights: Option<Vec<u16>>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &FontCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let FontCommand::Update(update) = cmd;
    if let Some(weights) = &update.weights
        && let Some(bad) = weights.iter().find(|weight| !WEIGHT_RANGE.contains(weight))
    {
        return super::error(format!("weight {bad} is outside 1–1000"));
    }
    let sample = match kind_mut(doc, item)? {
        ItemKind::Font(sample) => sample,
        other => return Err(wrong_kind(item, "font card", other)),
    };
    patch::set(&mut sample.font, &update.font);
    patch::set(&mut sample.sample, &update.sample);
    if let Some(weights) = &update.weights {
        let mut weights = weights.clone();
        weights.sort_unstable();
        weights.dedup();
        sample.weights = weights;
    }
    Ok(Outcome::default())
}

// ------------------------------------------------------------------ font files

/// Why a font file wasn't added to the project.
#[derive(Debug)]
pub enum FontFileError {
    Io(std::io::Error),
    /// Not a TrueType or OpenType file (WOFF and WOFF2 are refused: the app can't draw them).
    NotAFont,
    TooLarge { bytes: usize },
}

impl std::fmt::Display for FontFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FontFileError::Io(e) => write!(f, "{e}"),
            FontFileError::NotAFont => f.write_str("not a TTF, OTF or TTC font (convert WOFF files first)"),
            FontFileError::TooLarge { bytes } => {
                write!(f, "font file of {} MB is over the {} MB limit", bytes >> 20, MAX_FONT_FILE_BYTES >> 20)
            }
        }
    }
}

impl std::error::Error for FontFileError {}

impl From<std::io::Error> for FontFileError {
    fn from(e: std::io::Error) -> Self {
        FontFileError::Io(e)
    }
}

/// The asset extension of a font file from its first four bytes: `ttf`, `otf` or `ttc`.
pub fn font_extension(head: &[u8]) -> Option<&'static str> {
    match head.get(..4)? {
        [0x00, 0x01, 0x00, 0x00] | b"true" => Some("ttf"),
        b"OTTO" => Some("otf"),
        b"ttcf" => Some("ttc"),
        _ => None,
    }
}

/// Copies a font file's bytes into `assets_dir` under a content-hash name (the same file is stored once).
/// Returns the asset id, which `FontSource::Uploaded` points at.
// ponytail: a font-only copy of `assets::import_bytes`; fold it in when assets.rs imports any file kind.
pub fn import_font_bytes(assets_dir: &Path, bytes: &[u8]) -> Result<AssetId, FontFileError> {
    if bytes.len() > MAX_FONT_FILE_BYTES {
        return Err(FontFileError::TooLarge { bytes: bytes.len() });
    }
    let extension = font_extension(bytes).ok_or(FontFileError::NotAFont)?;
    let hash = blake3::hash(bytes).to_hex();
    let id = format!("{}.{extension}", &hash.as_str()[..32]);
    std::fs::create_dir_all(assets_dir)?;
    let target = assets::asset_path(assets_dir, &id);
    if !target.is_file() {
        let temporary = assets_dir.join(format!(".{id}.{}.tmp", std::process::id()));
        std::fs::write(&temporary, bytes)?;
        if let Err(error) = std::fs::rename(&temporary, &target) {
            // Best effort: a leftover temp file is harmless, the error below is what the user sees.
            let _ = std::fs::remove_file(&temporary);
            return Err(error.into());
        }
    }
    Ok(id)
}

/// [`import_font_bytes`] for a file on disk.
pub fn import_font_file(assets_dir: &Path, source: &Path) -> Result<AssetId, FontFileError> {
    let size = std::fs::metadata(source)?.len();
    let size = usize::try_from(size).unwrap_or(usize::MAX);
    if size > MAX_FONT_FILE_BYTES {
        return Err(FontFileError::TooLarge { bytes: size });
    }
    import_font_bytes(assets_dir, &std::fs::read(source)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::Stamp;
    use crate::command::{self, Command, ItemCreate};
    use crate::project_info::{FontSource, ProjectCommand, ProjectFontCreate};
    use crate::workspace::Workspace;

    const INTER: &[u8] = include_bytes!("../../../fc-app/assets/fonts/Inter-Regular.ttf");

    fn font_card(ws: &mut Workspace, project: BoardId) -> Id {
        let create = ProjectFontCreate {
            project,
            family: "Inter".into(),
            source: FontSource::System,
            weights: vec![400, 600],
        };
        let font = command::apply(ws, &Command::Project(ProjectCommand::FontCreate(create)), &Stamp::default());
        let font = font.unwrap().fonts[0];
        let kind = ItemKind::Font(FontSample { font, sample: String::new(), weights: Vec::new() });
        let create = ItemCreate { board: project, kind, pos: None, size: None, name: None, wall: None, index: None };
        command::apply(ws, &Command::ItemCreate(create), &Stamp::default()).unwrap().items[0]
    }

    #[test]
    fn weights_shown_are_sorted_without_repeats_and_must_be_real_weights() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let item = font_card(&mut ws, project);
        let update = |weights: Vec<u16>| {
            let update = FontSampleUpdate { board: project, item, weights: Some(weights), ..Default::default() };
            Command::Font(FontCommand::Update(update))
        };
        command::apply(&mut ws, &update(vec![600, 400, 600]), &Stamp::default()).unwrap();
        let ItemKind::Font(sample) = &ws.board(project).unwrap().doc.item(item).unwrap().kind else { panic!() };
        assert_eq!(sample.weights, [400, 600]);
        assert!(command::apply(&mut ws, &update(vec![0]), &Stamp::default()).is_err());
        assert!(command::apply(&mut ws, &update(vec![1200]), &Stamp::default()).is_err());
    }

    #[test]
    fn an_empty_sample_shows_the_default_text() {
        let sample = FontSample { font: FontId(1), sample: "  ".into(), weights: Vec::new() };
        assert_eq!(sample.sample_text(), DEFAULT_SAMPLE);
    }

    #[test]
    fn weight_names_follow_the_nearest_hundred() {
        assert_eq!(weight_name(400), "Regular");
        assert_eq!(weight_name(650), "Bold");
        assert_eq!(weight_name(100), "Thin");
        assert_eq!(weight_name(950), "Black");
    }

    #[test]
    fn font_files_are_stored_once_by_content_and_other_files_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let assets = dir.path().join("assets");
        let first = import_font_bytes(&assets, INTER).unwrap();
        let again = import_font_bytes(&assets, INTER).unwrap();
        assert_eq!(first, again);
        assert!(first.ends_with(".ttf"));
        assert_eq!(std::fs::read_dir(&assets).unwrap().count(), 1, "one file, no temp leftovers");
        assert!(matches!(import_font_bytes(&assets, b"wOF2...."), Err(FontFileError::NotAFont)));
        assert!(matches!(import_font_bytes(&assets, b"hi"), Err(FontFileError::NotAFont)));
        assert_eq!(font_extension(b"OTTO\0\0"), Some("otf"));
    }
}
