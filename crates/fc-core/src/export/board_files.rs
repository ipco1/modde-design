//! Every file of a board in one zip (DR14.1.4): the pictures, GIFs, videos, sounds and attachments its cards show,
//! under the names the user gave them.
//!
//! The assets folder names files by their content hash, which says nothing to the person who opens the zip, so each
//! file is written as `<card name or caption>.<extension>`. A file two cards share is written once; two different
//! files with the same name get ` (2)`, ` (3)` after it. Media is compressed already, so entries are stored, not
//! deflated, and each file is copied through the zip without being read whole (a video can be gigabytes).
//!
//! [`write_file`] is the one entry the app and the MCP server call for every export that is not a picture: it writes the
//! board's words as a document (`board_document.rs`) or this zip.
//!
//! This is the second writer that reads the assets folder (`project_archive.rs` is the first).

use crate::assets;
use crate::export::board_document::{self, DocumentFormat, SubBoards};
use crate::project_info::ProjectColor;
use crate::kinds::asset_ids;
use crate::kinds::page::export::file_stem;
use crate::model::{Document, Item, ItemKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Write as _;
use std::path::Path;

/// Files in one zip. A board holds a few hundred; the cap stops a runaway board.
const MAX_FILES: usize = 100_000;

/// What an export wrote.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FilesSummary {
    pub path: String,
    /// Files in the zip.
    pub files: usize,
    /// Files the cards name that are not in the project folder (left out).
    pub missing: Vec<String>,
}

/// What [`write_file`] wrote.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DocumentExported {
    pub path: String,
    /// Size of the file.
    pub bytes: u64,
    /// For a zip: the files in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<usize>,
    /// For a zip: files the cards name that are not in the project folder (left out).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_files: Vec<String>,
}

/// Writes the board as a file of a non-picture `format` at `path`: a document of its words (DR14.1.3) or a zip of
/// every file (DR14.1.4). A picture format is an error, since the app draws those. `sub_boards` (empty for none) are
/// read under their board cards, and their files go in the zip. Runs on the caller's thread; the app calls it from a
/// worker.
pub fn write_file(
    doc: &Document,
    sub_boards: &SubBoards,
    title: &str,
    format: crate::remote::ExportFormat,
    project_colors: &[ProjectColor],
    assets_dir: &std::path::Path,
    path: &std::path::Path,
) -> Result<DocumentExported, String> {
    use crate::remote::ExportFormat;
    let document_format = match format {
        ExportFormat::Markdown => DocumentFormat::Markdown,
        ExportFormat::PlainText => DocumentFormat::PlainText,
        ExportFormat::Word => DocumentFormat::Word,
        ExportFormat::Zip => {
            let summary = if sub_boards.is_empty() {
                export(doc, assets_dir, path)?
            } else {
                export(&sub_boards.merged_into(doc), assets_dir, path)?
            };
            let bytes = std::fs::metadata(path).map_or(0, |metadata| metadata.len());
            let (files, missing_files) = (Some(summary.files), summary.missing);
            return Ok(DocumentExported { path: summary.path, bytes, files, missing_files });
        }
        ExportFormat::Png | ExportFormat::Jpeg | ExportFormat::Pdf => {
            return Err("a picture is drawn by the app; documents and zips are written from the board's data".into());
        }
    };
    let bytes = board_document::export_with(title, doc, sub_boards, document_format, project_colors);
    std::fs::write(path, &bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(DocumentExported { path: path.display().to_string(), bytes: bytes.len() as u64, files: None, missing_files: Vec::new() })
}


/// One file to write: the asset and the name it gets in the zip.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    asset: String,
    name: String,
}

/// Writes every file of `doc` to a zip at `path`. The zip is written next to `path` and renamed over it, so a
/// failed export leaves no half file. Read-only for the board.
pub fn export(doc: &Document, assets_dir: &Path, path: &Path) -> Result<FilesSummary, String> {
    let entries = entries(doc)?;
    let temporary = path.with_extension("zip.tmp");
    let missing = match write_zip(&temporary, &entries, assets_dir) {
        Ok(missing) => missing,
        Err(error) => {
            // Best effort: the temporary file may not exist.
            let _ = std::fs::remove_file(&temporary);
            return Err(error);
        }
    };
    std::fs::rename(&temporary, path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(FilesSummary { path: path.display().to_string(), files: entries.len() - missing.len(), missing })
}

/// The files of the board in the order of its items, each asset once, with their names in the zip.
fn entries(doc: &Document) -> Result<Vec<Entry>, String> {
    let mut seen_assets: HashSet<&str> = HashSet::new();
    let mut taken_names: HashSet<String> = HashSet::new();
    let mut entries = Vec::new();
    for item in &doc.items {
        for asset in asset_ids(&item.kind) {
            if !assets::is_asset_id(asset) || !seen_assets.insert(asset) {
                continue;
            }
            if entries.len() >= MAX_FILES {
                return Err(format!("the board has more than {MAX_FILES} files"));
            }
            let name = unique_name(&file_name(item, asset), &mut taken_names);
            entries.push(Entry { asset: asset.to_owned(), name });
        }
    }
    Ok(entries)
}

/// The name a card's file gets: the card's name or caption (a picture's, a video's), else the asset's own name.
fn file_name(item: &Item, asset: &str) -> String {
    let extension = asset.rsplit_once('.').map_or("", |(_, extension)| extension);
    let is_the_cards_own_file = matches!(item.kind, ItemKind::Media { .. } | ItemKind::File(_) | ItemKind::Audio(_));
    let title = if !is_the_cards_own_file {
        ""
    } else if item.name.trim().is_empty() {
        item.caption.as_str()
    } else {
        item.name.as_str()
    };
    let stem = file_stem(title, asset.rsplit_once('.').map_or(asset, |(stem, _)| stem));
    // A name that already ends in the extension (a file called `clip.mp4`) doesn't get it twice.
    let has_extension = extension.is_empty() || stem.to_lowercase().ends_with(&format!(".{}", extension.to_lowercase()));
    if has_extension { stem } else { format!("{stem}.{extension}") }
}

/// `name`, or `name (2)`, `name (3)`... before the extension when an earlier file took it (compared without
/// case: Windows and macOS file systems don't tell `A.png` from `a.png`).
fn unique_name(name: &str, taken: &mut HashSet<String>) -> String {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let mut candidate = name.to_owned();
    let mut number = 1;
    while !taken.insert(candidate.to_lowercase()) {
        number += 1;
        candidate = if extension.is_empty() { format!("{stem} ({number})") } else { format!("{stem} ({number}).{extension}") };
    }
    candidate
}

/// Writes the zip. Returns the assets that had no file.
fn write_zip(path: &Path, entries: &[Entry], assets_dir: &Path) -> Result<Vec<String>, String> {
    let file = std::fs::File::create(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true);
    let mut missing = Vec::new();
    for entry in entries {
        let source = assets::asset_path(assets_dir, &entry.asset);
        let Ok(mut input) = std::fs::File::open(&source) else {
            missing.push(entry.asset.clone());
            continue;
        };
        zip.start_file(entry.name.as_str(), stored).map_err(|error| error.to_string())?;
        std::io::copy(&mut input, &mut zip).map_err(|error| format!("{}: {error}", source.display()))?;
    }
    let mut out = zip.finish().map_err(|error| error.to_string())?;
    out.flush().map_err(|error| error.to_string())?;
    Ok(missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::MediaKind;
    use crate::math::{V2, v2};

    fn media(doc: &mut Document, asset: &str, name: &str, caption: &str) {
        let id = doc.add_item(ItemKind::Media { asset: asset.into(), media: MediaKind::Image }, V2::ZERO, v2(100.0, 100.0));
        let item = doc.item_mut(id).unwrap();
        item.name = name.into();
        item.caption = caption.into();
    }

    fn names_in(path: &Path) -> Vec<String> {
        let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        (0..archive.len()).map(|index| archive.by_index(index).unwrap().name().unwrap().into_owned()).collect()
    }

    #[test]
    fn files_get_their_card_names_once_each_and_numbers_when_names_repeat() {
        let folder = tempfile::tempdir().unwrap();
        let assets_dir = folder.path().join("assets");
        std::fs::create_dir(&assets_dir).unwrap();
        for (asset, bytes) in [("aa11.png", "one"), ("bb22.png", "two"), ("cc33.mp4", "three")] {
            std::fs::write(assets_dir.join(asset), bytes).unwrap();
        }
        let mut doc = Document::default();
        media(&mut doc, "aa11.png", "Moon", "");
        media(&mut doc, "aa11.png", "Moon again", "");
        media(&mut doc, "bb22.png", "moon", "");
        media(&mut doc, "cc33.mp4", "", "Walk: in");
        media(&mut doc, "missing.png", "Gone", "");
        let path = folder.path().join("board.zip");
        let summary = export(&doc, &assets_dir, &path).unwrap();
        assert_eq!(summary.files, 3);
        assert_eq!(summary.missing, ["missing.png"]);
        assert_eq!(names_in(&path), ["Moon.png", "moon (2).png", "Walk- in.mp4"]);
        assert!(!folder.path().join("board.zip.tmp").exists());
    }

    #[test]
    fn a_name_that_already_has_its_extension_does_not_get_it_twice() {
        let mut doc = Document::default();
        media(&mut doc, "aa11.png", "photo.PNG", "");
        assert_eq!(entries(&doc).unwrap()[0].name, "photo.PNG");
    }

    #[test]
    fn a_board_without_files_writes_an_empty_zip() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("empty.zip");
        let summary = export(&Document::default(), folder.path(), &path).unwrap();
        assert_eq!((summary.files, summary.missing.len()), (0, 0));
        assert!(names_in(&path).is_empty());
    }

    #[test]
    fn a_failed_export_leaves_no_file_behind() {
        let folder = tempfile::tempdir().unwrap();
        let mut doc = Document::default();
        media(&mut doc, "aa11.png", "Moon", "");
        let path = folder.path().join("no-such-folder").join("board.zip");
        assert!(export(&doc, folder.path(), &path).is_err());
    }
}
