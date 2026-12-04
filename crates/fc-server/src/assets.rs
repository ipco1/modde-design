//! Files by content hash (collab-server.md §8): the `AssetStore` plug-in.
//!
//! The HTTP layer streams an upload into a temporary file, hashes it as it arrives and compares the hash with the
//! asset id in the URL; only a file that matches reaches [`AssetStore::put`]. So every store, the open folder and
//! modde.design's bucket alike, holds only files whose name is their hash, and nothing a client sends ever chooses a
//! path.

use std::io;
use std::path::{Path, PathBuf};

/// Where a stored file can be read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssetSource {
    /// A file the server can stream.
    File(PathBuf),
    /// Another address that serves it (a CDN, a signed bucket link); the server answers with a redirect.
    Redirect(String),
}

pub trait AssetStore: Send + Sync + 'static {
    /// A folder on the server's disk where uploads are written before they are checked.
    fn upload_dir(&self) -> PathBuf;
    /// Keeps a file whose hash the server already checked. `file` is in [`AssetStore::upload_dir`]; the store takes it.
    fn put(&self, room: &str, id: &str, file: &Path) -> io::Result<()>;
    fn get(&self, room: &str, id: &str) -> io::Result<Option<AssetSource>>;
    /// Bytes the room's files take, for the room's quota.
    fn used_bytes(&self, room: &str) -> io::Result<u64>;
    fn room_removed(&self, room: &str) -> io::Result<()>;
}

/// Whether `id` is what `fc_core::assets` names a file: 32 hex characters of its blake3 hash, then an optional
/// extension. Returns the hash part.
pub fn hash_of_id(id: &str) -> Option<&str> {
    if id.len() > 64 || !fc_core::assets::is_asset_id(id) {
        return None;
    }
    let stem = id.split_once('.').map_or(id, |(stem, _)| stem);
    (stem.len() == 32 && stem.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())).then_some(stem)
}

/// The room's `assets/` folder, next to its `workspace.json`, so a room folder opens in the app as a project.
pub struct FolderAssets {
    rooms_dir: PathBuf,
    uploads: PathBuf,
}

impl FolderAssets {
    pub fn open(data_dir: &Path) -> io::Result<FolderAssets> {
        let uploads = data_dir.join("uploads");
        // Uploads that were in flight when the server stopped are worthless.
        let _ = std::fs::remove_dir_all(&uploads);
        std::fs::create_dir_all(&uploads)?;
        Ok(FolderAssets { rooms_dir: data_dir.join("rooms"), uploads })
    }

    fn dir(&self, room: &str) -> PathBuf {
        self.rooms_dir.join(room).join(fc_core::project::ASSETS_DIR)
    }
}

impl AssetStore for FolderAssets {
    fn upload_dir(&self) -> PathBuf {
        self.uploads.clone()
    }

    fn put(&self, room: &str, id: &str, file: &Path) -> io::Result<()> {
        let dir = self.dir(room);
        std::fs::create_dir_all(&dir)?;
        // `fc_core::assets::asset_path` refuses an id that isn't a plain file name.
        let target = fc_core::assets::asset_path(&dir, id);
        match std::fs::rename(file, &target) {
            Ok(()) => Ok(()),
            Err(_) => std::fs::copy(file, &target).and_then(|_| std::fs::remove_file(file)),
        }
    }

    fn get(&self, room: &str, id: &str) -> io::Result<Option<AssetSource>> {
        let path = fc_core::assets::asset_path(&self.dir(room), id);
        Ok(path.is_file().then_some(AssetSource::File(path)))
    }

    fn used_bytes(&self, room: &str) -> io::Result<u64> {
        let entries = match std::fs::read_dir(self.dir(room)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(error),
        };
        Ok(entries.filter_map(Result::ok).filter_map(|entry| entry.metadata().ok()).map(|meta| meta.len()).sum())
    }

    fn room_removed(&self, room: &str) -> io::Result<()> {
        // The room's folder is removed by the room store; its assets live inside it.
        let _ = room;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_hash_names_are_asset_ids() {
        let hash = "0123456789abcdef0123456789abcdef";
        assert_eq!(hash_of_id(hash), Some(hash));
        assert_eq!(hash_of_id(&format!("{hash}.png")), Some(hash));
        for bad in ["", "../x", "short.png", &format!("{hash}/x"), &format!(".{hash}"), &"A".repeat(32), &"é".repeat(16)] {
            assert_eq!(hash_of_id(bad), None, "{bad}");
        }
    }
}
