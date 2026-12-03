//! What Settings › Storage measures on disk, off the UI thread: the project folder's files by kind (media, fonts,
//! other), the cache folder (downloaded fonts and the Google Fonts catalogue, `fc_fonts::cache`), and the free space
//! on the project folder's disk. Clearing the cache deletes that folder's contents.

use std::path::{Path, PathBuf};

/// Files a measurement counts before it stops, so a project folder pointed at a huge tree can't stall the worker.
// ponytail: 200 000 files is far past the target load (a few thousand assets); the total then reads low.
const MAX_FILES_COUNTED: usize = 200_000;
/// Free space under which the meter says the disk is almost full.
// ponytail: 2 GB is my call: a few minutes of imported video.
pub const ALMOST_FULL_BYTES: u64 = 2_000_000_000;
/// File extensions of font files in `assets/` (the font cards and the fonts a project carries).
const FONT_EXTENSIONS: [&str; 5] = ["ttf", "otf", "ttc", "woff", "woff2"];

/// Bytes on disk, by kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiskUse {
    /// Pictures, videos, sounds and other files in `assets/`.
    pub media: u64,
    /// The cache folder: downloaded fonts and catalogues, rebuilt when needed.
    pub cache: u64,
    /// Font files in `assets/`.
    pub fonts: u64,
    /// Everything else in the project folder: `workspace.json`, saved versions, view state.
    pub other: u64,
    /// Free space on the project folder's disk; `None` where the app can't ask.
    pub free: Option<u64>,
}

impl DiskUse {
    /// The project's own bytes and its cache.
    pub fn total(&self) -> u64 {
        self.media + self.cache + self.fonts + self.other
    }
}

/// Measures `root` (the project folder) and `cache` (the cache folder, when there is one). Runs on a worker.
pub fn measure(root: &Path, cache: Option<&Path>) -> DiskUse {
    let mut counted = 0;
    let assets = fc_core::project::assets_dir(root);
    let mut disk_use = DiskUse::default();
    for (path, bytes) in files(root, &mut counted) {
        if !path.starts_with(&assets) {
            disk_use.other += bytes;
        } else if is_font(&path) {
            disk_use.fonts += bytes;
        } else {
            disk_use.media += bytes;
        }
    }
    if let Some(cache) = cache {
        disk_use.cache = files(cache, &mut counted).iter().map(|(_, bytes)| bytes).sum();
    }
    disk_use.free = free_bytes(root);
    disk_use
}

/// Deletes what is inside `cache` and answers the bytes freed. A file that can't be deleted (in use, no right)
/// stays; the rest still goes.
pub fn clear(cache: &Path) -> u64 {
    let mut counted = 0;
    let before: u64 = files(cache, &mut counted).iter().map(|(_, bytes)| bytes).sum();
    let Ok(entries) = std::fs::read_dir(cache) else { return 0 };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        // What can't be removed stays and is measured again below.
        let _ = if is_folder { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
    }
    counted = 0;
    let after: u64 = files(cache, &mut counted).iter().map(|(_, bytes)| bytes).sum();
    before.saturating_sub(after)
}

/// Every file under `folder` with its size, without following links, up to [`MAX_FILES_COUNTED`] in all.
fn files(folder: &Path, counted: &mut usize) -> Vec<(PathBuf, u64)> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(next) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&next) else { continue };
        for entry in entries.flatten() {
            if *counted >= MAX_FILES_COUNTED {
                return found;
            }
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file() {
                *counted += 1;
                let bytes = entry.metadata().map_or(0, |metadata| metadata.len());
                found.push((entry.path(), bytes));
            }
        }
    }
    found
}

fn is_font(path: &Path) -> bool {
    let extension = path.extension().and_then(|extension| extension.to_str()).unwrap_or("");
    FONT_EXTENSIONS.iter().any(|font| extension.eq_ignore_ascii_case(font))
}

/// Free bytes on the disk that holds `path`.
#[cfg(unix)]
fn free_bytes(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: `name` is a NUL-terminated path that lives through the call, and `statvfs` only writes the zeroed
    // struct we pass, which is a valid value of that plain C struct.
    let mut stats = unsafe { std::mem::zeroed::<libc::statvfs>() };
    let result = unsafe { libc::statvfs(name.as_ptr(), &mut stats) };
    if result != 0 {
        return None;
    }
    #[cfg_attr(target_os = "linux", expect(clippy::useless_conversion, reason = "the types differ between Unixes"))]
    let free = u64::from(stats.f_bavail).saturating_mul(u64::from(stats.f_frsize));
    Some(free)
}

// ponytail: Windows and other systems need their own call (GetDiskFreeSpaceExW); the meter then shows no free space.
#[cfg(not(unix))]
fn free_bytes(_path: &Path) -> Option<u64> {
    None
}

/// A size as people read it: "2.4 GB", "620 MB", "12 KB" (powers of 1000, as file managers on Linux and macOS).
pub fn size_label(bytes: u64) -> String {
    const UNITS: [(&str, u64); 4] =
        [("TB", 1_000_000_000_000), ("GB", 1_000_000_000), ("MB", 1_000_000), ("KB", 1_000)];
    for (unit, size) in UNITS {
        if bytes >= size {
            let value = bytes as f64 / size as f64;
            let decimals = if value < 10.0 { 1 } else { 0 };
            return format!("{} {unit}", crate::i18n::numbers::number_label(value, decimals));
        }
    }
    format!("{bytes} bytes")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_with_one_decimal_under_ten_and_whole_above() {
        assert_eq!(size_label(2_400_000_000), "2.4 GB");
        assert_eq!(size_label(620_000_000), "620 MB");
        assert_eq!(size_label(212_000_000_000), "212 GB");
        assert_eq!(size_label(12_300), "12 KB");
        assert_eq!(size_label(5), "5 bytes");
    }

    #[test]
    fn the_project_folder_splits_into_media_fonts_and_other_and_clearing_empties_the_cache() {
        let root = std::env::temp_dir().join(format!("fc-storage-disk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (project, cache) = (root.join("project"), root.join("cache"));
        let assets = fc_core::project::assets_dir(&project);
        std::fs::create_dir_all(&assets).unwrap();
        std::fs::create_dir_all(cache.join("fonts/google/inter")).unwrap();
        std::fs::write(assets.join("a.png"), vec![0; 300]).unwrap();
        std::fs::write(assets.join("b.TTF"), vec![0; 40]).unwrap();
        std::fs::write(project.join("workspace.json"), vec![0; 7]).unwrap();
        std::fs::write(cache.join("fonts/google/inter/Inter.ttf"), vec![0; 1_000]).unwrap();
        let measured = measure(&project, Some(&cache));
        assert_eq!((measured.media, measured.fonts, measured.other, measured.cache), (300, 40, 7, 1_000));
        assert_eq!(measured.total(), 1_347);
        assert_eq!(clear(&cache), 1_000);
        assert!(cache.is_dir(), "the cache folder itself stays");
        assert_eq!(measure(&project, Some(&cache)).cache, 0);
        let _ = std::fs::remove_dir_all(&root);
    }
}
