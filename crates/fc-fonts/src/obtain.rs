//! The files of a family, from wherever this computer can get them, and copying them into a project.
//!
//! [`obtain`] looks in the installed fonts first, then in Google Fonts (downloading on first use). An installed
//! font whose licence bits forbid copying it is swapped for the Google Fonts files of the same family when there
//! are some (they are all under open licences); otherwise it is only named by the project.
//!
//! [`carry`] then copies the files into the project's `assets/` by content hash and returns the
//! `project_font_embed` command for the caller to apply (the app dispatches it, fc-mcp applies it offline or
//! sends it to the running app). Blocks: call both from a worker thread.

use crate::installed::{self, Embedding};
use crate::{Style, catalogue, google};
use fc_core::kinds::font::import_font_bytes;
use fc_core::project_info::{FontFace, FontSource, ProjectFontEmbed};
use fc_core::BoardId;
use std::path::Path;

/// Where a family's files came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Installed,
    GoogleFonts,
}

impl Origin {
    /// The project font source for files from here.
    pub fn source(self) -> FontSource {
        match self {
            Origin::Installed => FontSource::System,
            Origin::GoogleFonts => FontSource::google_fonts(),
        }
    }
}

/// One style's file.
#[derive(Clone, Debug)]
pub struct StyleFile {
    pub style: Style,
    pub bytes: Vec<u8>,
    /// The face inside a collection (TTC); 0 for a plain file.
    pub index: u32,
}

/// The files of some styles of one family.
#[derive(Clone, Debug)]
pub struct FontFiles {
    /// As the source writes it, such as "Playfair Display" for "playfair display".
    pub family: String,
    pub origin: Origin,
    pub files: Vec<StyleFile>,
    /// Why the project can't carry these files, if it can't (licence bits, a font collection).
    pub cannot_carry: Option<String>,
}

/// Why a family's files couldn't be had.
#[derive(Debug, PartialEq, Eq)]
pub enum ObtainError {
    /// Not installed here and not on Google Fonts.
    NotFound(String),
    Download(google::DownloadError),
}

impl std::fmt::Display for ObtainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ObtainError::NotFound(family) => {
                write!(f, "`{family}` isn't installed on this computer and isn't a Google Fonts family")
            }
            ObtainError::Download(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ObtainError {}

/// The files of `styles` of `family` (each the nearest style there is), installed or from Google Fonts. Blocks:
/// scans the installed fonts on first use and may download.
pub fn obtain(family: &str, styles: &[Style]) -> Result<FontFiles, ObtainError> {
    let styles = if styles.is_empty() { vec![Style::upright(crate::REGULAR)] } else { styles.to_vec() };
    let catalogue = catalogue::catalogue();
    let on_google = catalogue.find(family);
    if let Some(installed) = installed_files(family, &styles) {
        // An installed copy that can't travel is swapped for Google's open files of the same family.
        let can_travel = installed.cannot_carry.is_none();
        match on_google {
            Some(google_family) if !can_travel => return google_files(google_family, &styles),
            _ => return Ok(installed),
        }
    }
    match on_google {
        Some(google_family) => google_files(google_family, &styles),
        None => Err(ObtainError::NotFound(family.trim().to_owned())),
    }
}

fn installed_files(family: &str, styles: &[Style]) -> Option<FontFiles> {
    installed::find(family)?;
    let mut files: Vec<StyleFile> = Vec::new();
    let mut found_family = family.trim().to_owned();
    let mut cannot_carry = None;
    for style in styles {
        let Some(face) = installed::face_file(family, *style) else { continue };
        if files.iter().any(|file| file.style == face.style) {
            continue;
        }
        if face.embedding == Embedding::Forbidden {
            cannot_carry = Some("its licence doesn't allow copying it into a project".to_owned());
        } else if is_collection(&face.bytes) {
            cannot_carry = Some("it is inside a font collection (TTC) shared with other fonts".to_owned());
        }
        found_family = face.family;
        files.push(StyleFile { style: face.style, bytes: face.bytes, index: face.index });
    }
    if files.is_empty() {
        return None;
    }
    Some(FontFiles { family: found_family, origin: Origin::Installed, files, cannot_carry })
}

fn google_files(family: &catalogue::GoogleFamily, styles: &[Style]) -> Result<FontFiles, ObtainError> {
    let downloaded = google::download(family, styles).map_err(ObtainError::Download)?;
    let files = downloaded
        .into_iter()
        .map(|downloaded| StyleFile { style: downloaded.style, bytes: downloaded.bytes, index: 0 })
        .collect();
    Ok(FontFiles { family: family.family.clone(), origin: Origin::GoogleFonts, files, cannot_carry: None })
}

/// A TrueType or OpenType collection (`ttcf`).
fn is_collection(bytes: &[u8]) -> bool {
    bytes.starts_with(b"ttcf")
}

/// What [`carry`] did.
#[derive(Debug)]
pub enum Carried {
    /// The files are in `assets/`; apply this command to record them on the project.
    Copied(ProjectFontEmbed),
    /// The project only names the font, for this reason; each computer needs it installed.
    Named { family: String, reason: String },
}

/// Gets `styles` of `family` and copies the files into `assets_dir` for `project`. Blocks (see [`obtain`]).
pub fn carry(assets_dir: &Path, project: BoardId, family: &str, styles: &[Style]) -> Result<Carried, String> {
    let files = obtain(family, styles).map_err(|error| error.to_string())?;
    copy_into(assets_dir, project, files)
}

/// Copies `files` into `assets_dir` as the faces of a `project_font_embed` command.
pub fn copy_into(assets_dir: &Path, project: BoardId, files: FontFiles) -> Result<Carried, String> {
    if let Some(reason) = files.cannot_carry {
        return Ok(Carried::Named { family: files.family, reason });
    }
    let mut faces = Vec::new();
    for file in files.files.iter().take(fc_core::project_info::MAX_FONT_FACES) {
        let asset = import_font_bytes(assets_dir, &file.bytes).map_err(|error| error.to_string())?;
        faces.push(FontFace { weight: file.style.weight, is_italic: file.style.is_italic, asset });
    }
    let embed = ProjectFontEmbed { project, family: files.family, source: files.origin.source(), faces };
    Ok(Carried::Copied(embed))
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTER: &[u8] = include_bytes!("../../fc-app/assets/fonts/Inter-Regular.ttf");

    fn files(cannot_carry: Option<&str>) -> FontFiles {
        FontFiles {
            family: "Inter".into(),
            origin: Origin::Installed,
            files: vec![StyleFile { style: Style::upright(400), bytes: INTER.to_vec(), index: 0 }],
            cannot_carry: cannot_carry.map(str::to_owned),
        }
    }

    #[test]
    fn carried_files_land_in_assets_by_hash_and_make_one_embed_command() {
        let folder = tempfile::tempdir().unwrap();
        let carried = copy_into(folder.path(), 7, files(None)).unwrap();
        let Carried::Copied(embed) = carried else { panic!("expected a copy") };
        assert_eq!(embed.project, 7);
        assert_eq!(embed.source, FontSource::System);
        assert_eq!(embed.faces.len(), 1);
        let asset = &embed.faces[0].asset;
        assert!(asset.ends_with(".ttf") && fc_core::assets::is_asset_id(asset));
        assert_eq!(std::fs::read(fc_core::assets::asset_path(folder.path(), asset)).unwrap(), INTER);
    }

    #[test]
    fn a_font_that_cannot_travel_is_named_and_nothing_is_copied() {
        let folder = tempfile::tempdir().unwrap();
        let carried = copy_into(folder.path(), 7, files(Some("its licence doesn't allow it"))).unwrap();
        assert!(matches!(carried, Carried::Named { .. }));
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_family_that_is_nowhere_is_not_found() {
        let error = obtain("No Such Family Anywhere 42", &[]).unwrap_err();
        assert_eq!(error, ObtainError::NotFound("No Such Family Anywhere 42".into()));
    }

    #[test]
    fn a_collection_is_recognised_by_its_tag() {
        assert!(is_collection(b"ttcf\0\x01\0\0"));
        assert!(!is_collection(INTER));
    }
}
