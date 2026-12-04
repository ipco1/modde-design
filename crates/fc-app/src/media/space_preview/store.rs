//! The pictures of design spaces kept on disk (DR5.21.4), in the project's `.previews` folder: one PNG per space,
//! version and side, named `v<FORMAT>-<space>-<version>-<side>.png`. The version is `space_card::preview_version`,
//! so a file is only read for the layers it was drawn from, and a space that changed since the last launch is the
//! only one drawn again.
//!
//! It is a cache, not project data: it holds nothing the layers can't make again, it is never part of an export
//! or a sync, and every failure here (a full disk, a read-only folder, a broken file) only costs a render. Everything
//! in it is read as hostile: a file is checked for size and for the dimensions in its header before it is decoded.
//!
//! **Budget.** A picture is drawn at a card's size (128, 256 or 512 px), and the folder holds [`MAX_BYTES`] at most,
//! the oldest files going first. Saving a space's picture also deletes its files of older versions, and any file of
//! another [`FORMAT`].

use fc_core::BoardId;
use resvg::tiny_skia::Pixmap;
use std::path::PathBuf;
use std::time::SystemTime;

/// Bumped when the renderer changes how the same layers look, so stored pictures are drawn again.
const FORMAT: u32 = 1;
/// Most bytes the stored pictures take together.
// ponytail: 48 MB is my estimate. A flat design takes about 1 KB per picture (measured on three 256 px spaces), one
// full of photographs perhaps a few hundred KB at 512 px (not measured), so 100 spaces at three sizes fit. Measure a
// photo-heavy project and change it if the folder is ever full.
pub const MAX_BYTES: u64 = 48 * 1024 * 1024;
/// A file bigger than this is not read: the largest picture (512 px square, RGBA) is 1 MB raw, and PNG only shrinks it.
const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;
/// Where a PNG says its width and height: two big-endian `u32`s right after the signature and the `IHDR` chunk head.
const PNG_SIZE_AT: std::ops::Range<usize> = 16..24;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// The folder of stored pictures.
#[derive(Clone, Debug, Default)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Store { dir }
    }

    /// The stored picture of `space` made from `version` at `side` px, `None` when there is none or the file is not
    /// a PNG of a sane size.
    pub fn load(&self, space: BoardId, version: &str, side: u32) -> Option<Pixmap> {
        let bytes = std::fs::read(self.dir.join(file_name(space, version, side))).ok()?;
        if bytes.len() > MAX_FILE_BYTES {
            return None;
        }
        let (width, height) = png_size(&bytes)?;
        if width.max(height) > fc_render::space::MAX_SIDE {
            return None;
        }
        Pixmap::decode_png(&bytes).ok()
    }

    /// Keeps `picture` as the one of `space` made from `version` at `side` px, and deletes what that makes obsolete.
    pub fn save(&self, space: BoardId, version: &str, side: u32, picture: &Pixmap) {
        // Every `return` below leaves the cache without this picture, which only costs a render next time.
        let Ok(bytes) = picture.encode_png() else { return };
        if std::fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let name = file_name(space, version, side);
        let temp = self.dir.join(format!("{name}.tmp"));
        let written = std::fs::write(&temp, &bytes).and_then(|()| std::fs::rename(&temp, self.dir.join(&name)));
        if written.is_err() {
            // The temp file may or may not exist; a leftover is swept by the next save's prune.
            let _ = std::fs::remove_file(&temp);
            return;
        }
        self.prune(space, version);
    }

    /// Deletes the files of `space`'s other versions, leftovers of an interrupted save and files of another format,
    /// then the oldest files while the folder holds more than [`MAX_BYTES`].
    fn prune(&self, space: BoardId, current_version: &str) {
        let Ok(listing) = std::fs::read_dir(&self.dir) else { return };
        let this_format = format!("v{FORMAT}-");
        let this_space = format!("{this_format}{space}-");
        let this_picture = format!("{this_space}{current_version}-");
        let mut kept: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        for entry in listing.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_png = name.ends_with(".png");
            let is_leftover = name.ends_with(".tmp");
            let is_other_format = is_png && !name.starts_with(&this_format);
            let is_old_version = is_png && name.starts_with(&this_space) && !name.starts_with(&this_picture);
            if is_leftover || is_other_format || is_old_version {
                // Obsolete files are deleted on a best effort: one that stays is tried again by the next prune.
                let _ = std::fs::remove_file(entry.path());
                continue;
            }
            // A file that isn't a picture is not ours to count or to delete.
            if !is_png {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                kept.push((meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len(), entry.path()));
            }
        }
        let mut total: u64 = kept.iter().map(|(_, length, _)| length).sum();
        kept.sort();
        for (_, length, path) in kept {
            if total <= MAX_BYTES {
                break;
            }
            // The same best effort: a file that can't go now is counted as gone, and the next prune counts it again.
            let _ = std::fs::remove_file(path);
            total -= length;
        }
    }
}

fn file_name(space: BoardId, version: &str, side: u32) -> String {
    format!("v{FORMAT}-{space}-{version}-{side}.png")
}

/// The width and height a PNG's header gives, without decoding it. `None` for anything that isn't a PNG.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < PNG_SIZE_AT.end || bytes[..PNG_SIGNATURE.len()] != PNG_SIGNATURE {
        return None;
    }
    let size = &bytes[PNG_SIZE_AT];
    let width = u32::from_be_bytes(size[..4].try_into().ok()?);
    let height = u32::from_be_bytes(size[4..].try_into().ok()?);
    Some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A throwaway folder that is deleted when the test ends.
    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            // A folder that stays in the temp directory is harmless.
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn store(label: &str) -> (Folder, Store) {
        let dir = std::env::temp_dir().join(format!("fc-space-store-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.join(".previews"));
        (Folder(dir), store)
    }

    fn picture(width: u32, height: u32) -> Pixmap {
        let mut pixmap = Pixmap::new(width, height).unwrap();
        pixmap.fill(resvg::tiny_skia::Color::from_rgba8(200, 30, 30, 255));
        pixmap
    }

    fn files(store: &Store) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&store.dir)
            .map(|listing| listing.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn a_saved_picture_comes_back_for_its_version_and_side_only() {
        let (_dir, store) = store("round-trip");
        store.save(7, "aaaa", 256, &picture(256, 192));
        let loaded = store.load(7, "aaaa", 256).expect("stored");
        assert_eq!((loaded.width(), loaded.height()), (256, 192));
        assert_eq!(loaded.data()[..4], picture(1, 1).data()[..4], "the same pixels");
        assert!(store.load(7, "bbbb", 256).is_none(), "another version of the layers");
        assert!(store.load(7, "aaaa", 128).is_none(), "another size");
        assert!(store.load(8, "aaaa", 256).is_none(), "another space");
    }

    #[test]
    fn saving_a_new_version_deletes_the_spaces_older_ones_and_nobody_elses() {
        let (_dir, store) = store("newer-version");
        store.save(7, "aaaa", 128, &picture(128, 96));
        store.save(7, "aaaa", 256, &picture(256, 192));
        store.save(70, "aaaa", 128, &picture(128, 96));
        store.save(7, "bbbb", 128, &picture(128, 96));
        assert_eq!(files(&store), ["v1-7-bbbb-128.png", "v1-70-aaaa-128.png"], "space 70 is not space 7");
    }

    #[test]
    fn leftovers_and_files_of_another_format_are_swept_and_foreign_files_stay() {
        let (_dir, store) = store("sweep");
        std::fs::create_dir_all(&store.dir).unwrap();
        std::fs::write(store.dir.join("v0-7-aaaa-128.png"), b"old format").unwrap();
        std::fs::write(store.dir.join("v1-9-cccc-128.png.tmp"), b"interrupted").unwrap();
        std::fs::write(store.dir.join("notes.txt"), b"not ours").unwrap();
        store.save(7, "aaaa", 128, &picture(128, 96));
        assert_eq!(files(&store), ["notes.txt", "v1-7-aaaa-128.png"]);
    }

    #[test]
    fn a_broken_or_hostile_file_is_a_miss_not_a_crash() {
        let (_dir, store) = store("hostile");
        std::fs::create_dir_all(&store.dir).unwrap();
        let path = |version: &str| store.dir.join(file_name(7, version, 128));
        std::fs::write(path("empty"), b"").unwrap();
        std::fs::write(path("text"), b"this is not a picture at all, just words").unwrap();
        let mut truncated = picture(128, 96).encode_png().unwrap();
        truncated.truncate(40);
        std::fs::write(path("cut"), &truncated).unwrap();
        // A header that claims 60 000 × 60 000 pixels: it must be refused before any buffer of that size exists.
        let mut huge = picture(128, 96).encode_png().unwrap();
        huge[PNG_SIZE_AT.start..PNG_SIZE_AT.start + 4].copy_from_slice(&60_000_u32.to_be_bytes());
        huge[PNG_SIZE_AT.start + 4..PNG_SIZE_AT.end].copy_from_slice(&60_000_u32.to_be_bytes());
        std::fs::write(path("huge"), &huge).unwrap();
        std::fs::write(path("big"), vec![0_u8; MAX_FILE_BYTES + 1]).unwrap();
        for version in ["empty", "text", "cut", "huge", "big", "missing"] {
            assert!(store.load(7, version, 128).is_none(), "{version}");
        }
    }

    #[test]
    fn the_oldest_files_go_when_the_folder_passes_its_budget() {
        let (_dir, store) = store("budget");
        std::fs::create_dir_all(&store.dir).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3_600);
        let old_file = store.dir.join(file_name(1, "old", 512));
        let filler = std::fs::File::create(&old_file).unwrap();
        filler.set_len(MAX_BYTES).unwrap();
        filler.set_modified(old).unwrap();
        store.save(2, "new", 128, &picture(128, 96));
        assert_eq!(files(&store), ["v1-2-new-128.png"], "the old file went to make room for the new one");
    }

    #[test]
    fn a_png_header_gives_its_size_and_nothing_else_does() {
        let bytes = picture(300, 200).encode_png().unwrap();
        assert_eq!(png_size(&bytes), Some((300, 200)));
        assert_eq!(png_size(&bytes[..23]), None, "cut inside the size");
        assert_eq!(png_size(b"GIF89a, not a PNG, but long enough to hold a size"), None);
        assert_eq!(png_size(&[]), None);
    }
}
