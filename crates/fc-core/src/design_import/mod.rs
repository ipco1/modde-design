//! Import a Sketch (`.sketch`) or a Figma (`.fig`) file as Design pages (I7.2, I7.1).
//!
//! [`read`] opens the file, turns every page into a list of Design node specs (the same `NodeSpec` that
//! `design_apply` takes), copies the pictures into the project's `assets/` and returns the command
//! ([`DesignImport`], carried by `PagesCommand::Import`). The command holds everything it needs as plain data, so it
//! means the same on every replica that applies it (code-style 8.1). [`apply`] makes one Design page per file page
//! and builds the nodes with `design_apply`, so layout, text sizes and undo behave as for any Design edit.
//!
//! What a layer becomes, for both formats:
//!
//! | Source | Design |
//! |:--|:--|
//! | page / canvas | a Design page of the same name |
//! | artboard / frame | frame (clipping kept, background as the fill) |
//! | group | group |
//! | rectangle, oval | rect (corner radii kept), ellipse |
//! | shape path / vector | a pen path (curves kept with mirrored handles) |
//! | text | text (font, size, colour, alignment, line height, letter spacing) |
//! | bitmap / image fill | image node / image fill, the picture stored once by content |
//! | symbol master / instance | component / instance (instances of a master on another page are linked) |
//! | fills, borders, shadows, blur | fills (solid, gradient, image), stroke, effects |
//!
//! Everything else is dropped and listed in the outcome's `notes` as `N × what`: shared styles, masks, blend
//! modes, boolean operations, flips, rotated groups, symbol overrides, text spans with their own style, and so on.
//! The file is outside data: sizes, counts and depth are capped by the constants below, nothing here panics on a
//! broken file, and a part that can't be read is refused with an [`ImportError`] or listed as dropped, never guessed.
//!
//! `.fig` is Figma's closed binary format (a "fig-kiwi" container); [`fig`] and [`kiwi`] read it on a best-effort
//! basis. Sketch is plain zip and JSON ([`sketch`]).

mod apply;
mod build;
mod fig;
mod kiwi;
mod package;
mod sketch;
#[cfg(test)]
mod tests;

pub(crate) use apply::apply;

use crate::model::PathPoint;
use crate::workspace::BoardId;
use crate::design_tree::NodeSpec;
use package::Package;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::io::Read;
use std::path::Path;

/// Biggest file read (bytes).
pub const MAX_FILE_BYTES: u64 = 1024 * 1024 * 1024;
/// Biggest single part of a file once unpacked: one Sketch page, `document.json` or a Figma canvas (bytes).
pub const MAX_ENTRY_BYTES: u64 = 128 * 1024 * 1024;
/// Most bytes a file may unpack to in all, pictures included, so a zip bomb is refused.
pub const MAX_UNPACKED_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Most entries a zip may have.
pub const MAX_ZIP_ENTRIES: usize = 50_000;
/// Most pages one import makes.
pub const MAX_PAGES: usize = 200;
/// Most nodes one import makes, over all pages.
pub const MAX_NODES: usize = 100_000;
/// Deepest nesting of layers kept. A node tree is serialised as JSON, and `serde_json` refuses more than 128 levels
/// (a node adds two: the object and its `children` list).
pub const MAX_DEPTH: usize = 32;

/// The file format an import came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportFormat {
    Sketch,
    Figma,
}

impl ImportFormat {
    pub fn label(self) -> &'static str {
        match self {
            ImportFormat::Sketch => "Sketch",
            ImportFormat::Figma => "Figma",
        }
    }
}

/// Adds the pages of a Sketch or Figma file as Design pages of this space (Design: File ▸ Import, or drop the file
/// on the canvas). The tool reads the file and fills `pages`; nothing is read from disk when the command is applied.
/// If the board you name is an empty page, the first file page goes into it and renames it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignImport {
    /// Any page of the Design space the file's pages join.
    pub board: BoardId,
    pub format: ImportFormat,
    pub pages: Vec<ImportedPage>,
    /// What the reader left out, as `N × what` lines. They come back in the outcome's `notes`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dropped: Vec<String>,
}

/// One page of the file, as nodes ready for `design_apply`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImportedPage {
    pub name: String,
    /// Top-level nodes, back to front, positioned from the page's origin.
    pub nodes: Vec<NodeSpec>,
    /// Things `design_apply` can't insert, done to the nodes afterwards, by the node's `key`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fixups: BTreeMap<String, Fixup>,
}

/// A change made to a node after `design_apply` created it: its angle, or the pen path it really is. The node is
/// inserted as a rectangle of the right box and becomes the path here, since `design_apply` does not insert paths.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Fixup {
    /// Degrees, clockwise on screen, about the node's centre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_degrees: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathData>,
}

/// A pen path in the local space of its node: points relative to the node's centre, as `ItemKind::Path` keeps them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PathData {
    pub points: Vec<PathPoint>,
    pub closed: bool,
}

/// Why a file was not imported.
#[derive(Debug)]
pub enum ImportError {
    /// The file can't be opened or read from disk.
    Io(String),
    /// It is not a Sketch or Figma file.
    NotSupported(String),
    /// It is one, but a part is broken, truncated or not what the format says.
    Unreadable(String),
    /// A size or count cap was hit.
    TooLarge(String),
    /// A real Figma or Sketch feature this reader refuses instead of guessing (zstd data, FigJam boards).
    Unsupported(String),
    /// The pages asked for are not in the file.
    NoSuchPage { asked: String, available: String },
}

impl fmt::Display for ImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportError::Io(message) => write!(formatter, "{message}"),
            ImportError::NotSupported(message) => write!(formatter, "not a Sketch or Figma file: {message}"),
            ImportError::Unreadable(message) => write!(formatter, "the file can't be read: {message}"),
            ImportError::TooLarge(message) => write!(formatter, "the file is too big to import: {message}"),
            ImportError::Unsupported(message) => write!(formatter, "not supported yet: {message}"),
            ImportError::NoSuchPage { asked, available } if available.is_empty() => {
                write!(formatter, "the file has no pages (asked for {asked})")
            }
            ImportError::NoSuchPage { asked, available } => {
                write!(formatter, "the file has no page named {asked}; its pages are: {available}")
            }
        }
    }
}

impl std::error::Error for ImportError {}

/// What a reader makes of one file.
pub(super) struct Converted {
    pub format: ImportFormat,
    pub pages: Vec<ImportedPage>,
    pub dropped: Vec<String>,
}

/// Reads the Sketch or Figma file at `path` into the command that imports it into the Design space of `board`.
/// Pictures are copied into `assets_dir`. `only_pages` names the pages to import (case-insensitive); empty imports
/// every page. The kind of file comes from its first bytes, not its extension.
pub fn read(
    board: BoardId,
    path: &Path,
    assets_dir: &Path,
    only_pages: &[String],
) -> Result<DesignImport, ImportError> {
    let io_error = |error: std::io::Error| ImportError::Io(format!("{}: {error}", path.display()));
    let size_bytes = std::fs::metadata(path).map_err(io_error)?.len();
    if size_bytes > MAX_FILE_BYTES {
        return Err(ImportError::TooLarge(format!("the file is over {} MB", MAX_FILE_BYTES / 1_000_000)));
    }
    let mut head = Vec::new();
    let file = std::fs::File::open(path).map_err(io_error)?;
    file.take(fig::MAGIC.len() as u64).read_to_end(&mut head).map_err(io_error)?;
    let converted = if head.starts_with(b"PK") {
        let package = Package::open(path, assets_dir)?;
        if package.has(sketch::DOCUMENT_ENTRY) {
            sketch::read(package, only_pages)?
        } else if package.has(fig::CANVAS_ENTRY) {
            fig::read_package(package, only_pages)?
        } else {
            return Err(ImportError::NotSupported("the zip has no document.json or canvas.fig".into()));
        }
    } else if head.starts_with(fig::MAGIC) {
        let bytes = std::fs::read(path).map_err(io_error)?;
        // A bare fig-kiwi file carries no pictures: only the zip form of a `.fig` has an `images/` folder.
        fig::read_bytes(&bytes, None, only_pages)?
    } else if head.starts_with(fig::JAM_MAGIC) {
        return Err(ImportError::Unsupported("FigJam boards have no Design layers to import".into()));
    } else {
        return Err(ImportError::NotSupported("its first bytes are neither a zip nor fig-kiwi".into()));
    };
    Ok(DesignImport { board, format: converted.format, pages: converted.pages, dropped: converted.dropped })
}
