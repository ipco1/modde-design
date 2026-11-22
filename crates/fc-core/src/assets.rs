//! Media assets (images, GIFs, videos) copied into the project folder.
//!
//! OWNER: agent `core-assets`. Signatures are the contract; bodies are stubs.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// File name inside `<project>/assets/`, e.g. `3f9a…c1.png` (content hash + extension).
pub type AssetId = String;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MediaKind {
    Image,
    Gif,
    Video,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedAsset {
    pub id: AssetId,
    pub kind: MediaKind,
    /// Pixel size if it could be read cheaply (images/GIFs). Videos: `None` (the app probes them).
    pub size: Option<(u32, u32)>,
    /// Original file name without directories, for a default caption.
    pub original_name: String,
}

#[derive(Debug)]
pub enum AssetError {
    Io(std::io::Error),
    Unsupported(String),
}

impl std::fmt::Display for AssetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AssetError::Io(e) => write!(f, "{e}"),
            AssetError::Unsupported(s) => write!(f, "unsupported file: {s}"),
        }
    }
}

impl From<std::io::Error> for AssetError {
    fn from(e: std::io::Error) -> Self {
        AssetError::Io(e)
    }
}

/// Detects the media kind from magic bytes, falling back to the extension. `None` = not media.
pub fn detect_kind(_path: &Path, _head: &[u8]) -> Option<MediaKind> {
    todo!("core-assets")
}

/// Copies `src` into `assets_dir` under a content-hash name (dedupes identical files).
pub fn import_file(_assets_dir: &Path, _src: &Path) -> Result<ImportedAsset, AssetError> {
    todo!("core-assets")
}

/// Same as [`import_file`] for in-memory bytes (clipboard paste). `ext_hint` like "png".
pub fn import_bytes(_assets_dir: &Path, _bytes: &[u8], _ext_hint: &str, _name: &str) -> Result<ImportedAsset, AssetError> {
    todo!("core-assets")
}

/// Absolute path of an asset.
pub fn asset_path(assets_dir: &Path, id: &str) -> PathBuf {
    assets_dir.join(id)
}
