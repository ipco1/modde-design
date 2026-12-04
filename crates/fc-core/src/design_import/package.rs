//! A zip file opened for import: its entries read with size caps, and its pictures copied into the project.
//!
//! A `.sketch` is a zip (`document.json`, `pages/*.json`, `images/*`), and so is a `.fig` saved by current Figma
//! (`canvas.fig`, `images/<hash>`). Names, counts and sizes are all hostile input: the entry count, each entry and
//! the total unpacked size are capped, and an entry that lies about its size is cut by `Read::take`.

use super::build::Notes;
use super::{ImportError, MAX_ENTRY_BYTES, MAX_UNPACKED_BYTES, MAX_ZIP_ENTRIES};
use crate::assets::{self, AssetId, MediaKind};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

pub(super) struct Package {
    zip: zip::ZipArchive<BufReader<File>>,
    /// Entry name to its index in the zip. Folders and names that aren't text are left out.
    names: HashMap<String, usize>,
    /// Bytes unpacked so far, against [`MAX_UNPACKED_BYTES`].
    unpacked_bytes: u64,
    assets_dir: PathBuf,
    /// Pictures already copied, by entry name. `None` is a picture that could not be.
    pictures: HashMap<String, Option<AssetId>>,
}

impl Package {
    pub(super) fn open(path: &Path, assets_dir: &Path) -> Result<Package, ImportError> {
        let file = File::open(path).map_err(|error| ImportError::Io(format!("{}: {error}", path.display())))?;
        let mut zip = zip::ZipArchive::new(BufReader::new(file))
            .map_err(|error| ImportError::Unreadable(format!("the zip is broken or truncated: {error}")))?;
        if zip.len() > MAX_ZIP_ENTRIES {
            return Err(ImportError::TooLarge(format!("the zip has more than {MAX_ZIP_ENTRIES} entries")));
        }
        let mut names = HashMap::new();
        for index in 0..zip.len() {
            let entry = zip.by_index(index).map_err(|error| ImportError::Unreadable(error.to_string()))?;
            // A name that isn't valid text can't be one of ours.
            let Ok(name) = entry.name().map(|name| name.into_owned()) else { continue };
            if !entry.is_dir() {
                names.insert(name, index);
            }
        }
        Ok(Package {
            zip,
            names,
            unpacked_bytes: 0,
            assets_dir: assets_dir.to_owned(),
            pictures: HashMap::new(),
        })
    }

    pub(super) fn has(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }

    /// The bytes of entry `name`, refused when it is over `limit_bytes` unpacked.
    pub(super) fn read(&mut self, name: &str, limit_bytes: u64) -> Result<Vec<u8>, ImportError> {
        let index = *self
            .names
            .get(name)
            .ok_or_else(|| ImportError::Unreadable(format!("the file has no {name}")))?;
        let mut entry =
            self.zip.by_index(index).map_err(|error| ImportError::Unreadable(format!("{name}: {error}")))?;
        let too_large = || ImportError::TooLarge(format!("{name} is over {} MB unpacked", limit_bytes / 1_000_000));
        if entry.size() > limit_bytes {
            return Err(too_large());
        }
        let mut bytes = Vec::new();
        // The declared size can lie, so the read itself is capped too.
        entry
            .by_ref()
            .take(limit_bytes + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| ImportError::Unreadable(format!("{name}: {error}")))?;
        if bytes.len() as u64 > limit_bytes {
            return Err(too_large());
        }
        self.unpacked_bytes += bytes.len() as u64;
        if self.unpacked_bytes > MAX_UNPACKED_BYTES {
            return Err(ImportError::TooLarge(format!(
                "the file unpacks to more than {} MB",
                MAX_UNPACKED_BYTES / 1_000_000
            )));
        }
        Ok(bytes)
    }

    /// A JSON entry, read up to [`MAX_ENTRY_BYTES`].
    pub(super) fn read_entry(&mut self, name: &str) -> Result<Vec<u8>, ImportError> {
        self.read(name, MAX_ENTRY_BYTES)
    }

    /// The picture stored as entry `name`, copied into the project's assets (once per name). A picture that is
    /// missing, too big or not an image is counted in `notes` and comes back `None`.
    pub(super) fn picture(&mut self, name: &str, notes: &mut Notes) -> Option<AssetId> {
        if let Some(known) = self.pictures.get(name) {
            return known.clone();
        }
        let copied = self.copy_picture(name);
        if copied.is_none() {
            notes.add("pictures that could not be read");
        }
        self.pictures.insert(name.to_owned(), copied.clone());
        copied
    }

    fn copy_picture(&mut self, name: &str) -> Option<AssetId> {
        if !self.has(name) {
            return None;
        }
        let bytes = self.read(name, assets::MAX_IMAGE_BYTES).ok()?;
        let file_name = name.rsplit('/').next().unwrap_or(name);
        let extension = file_name.rsplit_once('.').map_or("", |(_, extension)| extension);
        let imported = assets::import_bytes(&self.assets_dir, &bytes, extension, file_name).ok()?;
        match imported.kind {
            MediaKind::Image | MediaKind::Gif => Some(imported.id),
            MediaKind::Video => None,
        }
    }
}
