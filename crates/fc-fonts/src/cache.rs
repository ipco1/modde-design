//! The user's cache folder for Frankencanvas, where downloaded fonts and the refreshed Google Fonts catalogue
//! live. Everything in it can be deleted: it is downloaded again when needed. Projects never point into it; a
//! font a project uses is copied into the project's `assets/` (`project_font_embed`).
//!
//! | OS | Folder |
//! |:--|:--|
//! | Linux and other Unix | `$XDG_CACHE_HOME/frankencanvas`, else `~/.cache/frankencanvas` |
//! | macOS | `~/Library/Caches/frankencanvas` |
//! | Windows | `%LOCALAPPDATA%\frankencanvas` |

use std::path::{Path, PathBuf};

/// The folder name inside the OS's cache folder.
const APP_FOLDER: &str = "frankencanvas";

/// The cache folder, or `None` when the environment names no home (a bare service account). Not created here.
pub fn cache_dir() -> Option<PathBuf> {
    os_cache_dir().map(|base| base.join(APP_FOLDER))
}

#[cfg(target_os = "windows")]
fn os_cache_dir() -> Option<PathBuf> {
    absolute_env("LOCALAPPDATA").or_else(|| absolute_env("USERPROFILE").map(|home| home.join("AppData\\Local")))
}

#[cfg(target_os = "macos")]
fn os_cache_dir() -> Option<PathBuf> {
    absolute_env("HOME").map(|home| home.join("Library/Caches"))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn os_cache_dir() -> Option<PathBuf> {
    absolute_env("XDG_CACHE_HOME").or_else(|| absolute_env("HOME").map(|home| home.join(".cache")))
}

/// An environment variable that holds an absolute path. A relative one is ignored, as the XDG spec says.
fn absolute_env(name: &str) -> Option<PathBuf> {
    let value = PathBuf::from(std::env::var_os(name)?);
    if value.is_absolute() { Some(value) } else { None }
}

/// Writes `bytes` to `path` through a temporary file in the same folder, so a reader never sees half a file and
/// two processes writing the same file don't mix their bytes. Creates the folder.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let folder = path.parent().ok_or_else(|| std::io::Error::other("the path has no folder"))?;
    std::fs::create_dir_all(folder)?;
    let file_name = path.file_name().and_then(|name| name.to_str()).unwrap_or("file");
    let temporary = folder.join(format!(".{file_name}.{}.tmp", std::process::id()));
    std::fs::write(&temporary, bytes)?;
    let renamed = std::fs::rename(&temporary, path);
    if renamed.is_err() {
        // Best effort: the rename error below is what the caller reports; a leftover temp file is harmless.
        let _ = std::fs::remove_file(&temporary);
    }
    renamed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_folder_ends_in_the_app_folder() {
        if let Some(folder) = cache_dir() {
            assert!(folder.is_absolute());
            assert!(folder.ends_with(APP_FOLDER));
        }
    }

    #[test]
    fn an_atomic_write_creates_the_folder_and_leaves_no_temporary_file() {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join("fonts").join("a.ttf");
        write_atomically(&path, b"one").unwrap();
        write_atomically(&path, b"two").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        let names: Vec<_> = std::fs::read_dir(path.parent().unwrap()).unwrap().collect();
        assert_eq!(names.len(), 1);
    }
}
