//! The fonts installed on this computer: one scan, shared by everything in the process.
//!
//! fontdb's `load_system_fonts` reads `%SYSTEMROOT%\Fonts` and the per-user folders under `%USERPROFILE%` on
//! Windows, `/System/Library/Fonts`, `/Library/Fonts`, `~/Library/Fonts` and the downloadable-font folders on
//! macOS, and on Linux the folders fontconfig's configuration names. [`USER_FONT_FOLDERS`] adds the folders it can
//! miss: `%LOCALAPPDATA%\Microsoft\Windows\Fonts` when `LOCALAPPDATA` isn't under the user profile, and on Linux
//! the XDG and legacy user folders and the system folders, in case fontconfig's configuration is missing or
//! doesn't list them. A file already read is never read twice.
//!
//! [`embedding`] reads a face's licence bits (OpenType `OS/2.fsType`): a project only carries a copy of an
//! installed font whose bits allow installing or editing it.

use crate::Style;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Folders walked at most this deep below an extra font folder.
const MAX_FOLDER_DEPTH: usize = 8;
/// Files read at most from the extra folders, so a huge or looping folder can't stall the scan.
const MAX_EXTRA_FILES: usize = 20_000;
/// Font file extensions, compared without case.
const FONT_EXTENSIONS: [&str; 4] = ["ttf", "otf", "ttc", "otc"];

/// An installed family and the styles it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledFamily {
    pub family: String,
    /// Upright first, lightest first.
    pub styles: Vec<Style>,
}

/// What a font's licence bits let a project do with a copy of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Embedding {
    /// Installable or editable embedding: the project may carry the file.
    Allowed,
    /// Restricted, or preview and print only: the project names the font and each computer needs it installed.
    Forbidden,
}

/// One face's file, read for drawing, measuring or copying.
#[derive(Clone, Debug)]
pub struct FaceFile {
    /// The family as the file names itself.
    pub family: String,
    /// The style found (the nearest one installed).
    pub style: Style,
    pub bytes: Vec<u8>,
    /// The face inside a collection (TTC); 0 for a plain file.
    pub index: u32,
    pub embedding: Embedding,
}

/// The installed fonts. The first call scans the system (up to a second): call it on a worker thread.
pub fn database() -> &'static fontdb::Database {
    static DATABASE: OnceLock<fontdb::Database> = OnceLock::new();
    DATABASE.get_or_init(|| {
        let mut database = fontdb::Database::new();
        database.load_system_fonts();
        load_extra_folders(&mut database, &extra_folders());
        database
    })
}

/// Whether the scan is done, so [`families`] and [`database`] answer at once.
pub fn is_scanned() -> bool {
    families_cell().get().is_some()
}

fn families_cell() -> &'static OnceLock<Vec<InstalledFamily>> {
    static FAMILIES: OnceLock<Vec<InstalledFamily>> = OnceLock::new();
    &FAMILIES
}

/// Every installed family, alphabetical (ignoring case). Scans on first call, like [`database`].
pub fn families() -> &'static [InstalledFamily] {
    families_cell().get_or_init(|| families_of(database()))
}

/// The installed family named `family`, ignoring case. Scans on first call, like [`database`].
pub fn find(family: &str) -> Option<&'static InstalledFamily> {
    let wanted = family.trim();
    families().iter().find(|installed| installed.family.eq_ignore_ascii_case(wanted))
}

fn families_of(database: &fontdb::Database) -> Vec<InstalledFamily> {
    let mut families: BTreeMap<String, (String, Vec<Style>)> = BTreeMap::new();
    for face in database.faces() {
        let Some((family, _)) = face.families.first() else { continue };
        let family = family.trim();
        if family.is_empty() {
            continue;
        }
        let entry = families.entry(family.to_lowercase()).or_insert_with(|| (family.to_owned(), Vec::new()));
        entry.1.push(style_of(face));
    }
    families
        .into_values()
        .map(|(family, mut styles)| {
            styles.sort_by_key(|style| (style.is_italic, style.weight));
            styles.dedup();
            InstalledFamily { family, styles }
        })
        .collect()
}

fn style_of(face: &fontdb::FaceInfo) -> Style {
    Style { weight: face.weight.0, is_italic: face.style != fontdb::Style::Normal }
}

/// The installed face of `family` nearest `style`, with its bytes. `None` when the family isn't installed or the
/// file can't be read. Scans on first call, like [`database`].
pub fn face_file(family: &str, style: Style) -> Option<FaceFile> {
    let database = database();
    let wanted = family.trim();
    let id = database
        .faces()
        .filter(|face| face.families.iter().any(|(name, _)| name.eq_ignore_ascii_case(wanted)))
        .min_by_key(|face| {
            let found = style_of(face);
            (found.is_italic != style.is_italic, found.weight.abs_diff(style.weight), found.weight < style.weight)
        })?
        .id;
    let info = database.face(id)?;
    let found_family = info.families.first().map_or_else(|| wanted.to_owned(), |(name, _)| name.clone());
    let found_style = style_of(info);
    let (bytes, index) = database.with_face_data(id, |data, index| (data.to_vec(), index))?;
    let embedding = embedding(&bytes, index);
    Some(FaceFile { family: found_family, style: found_style, bytes, index, embedding })
}

/// What the licence bits of face `index` in `bytes` allow. A file that doesn't parse is [`Embedding::Forbidden`].
pub fn embedding(bytes: &[u8], index: u32) -> Embedding {
    let Ok(face) = ttf_parser::Face::parse(bytes, index) else { return Embedding::Forbidden };
    match face.permissions() {
        // No OS/2 table: nothing restricts it (old Mac fonts).
        None | Some(ttf_parser::Permissions::Installable | ttf_parser::Permissions::Editable) => Embedding::Allowed,
        Some(ttf_parser::Permissions::Restricted | ttf_parser::Permissions::PreviewAndPrint) => Embedding::Forbidden,
    }
}

/// The folders fontdb's own scan can miss on this OS (see the module docs).
pub fn extra_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if cfg!(target_os = "windows") {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            folders.push(PathBuf::from(local).join("Microsoft").join("Windows").join("Fonts"));
        }
    } else if cfg!(target_os = "macos") {
        // fontdb reads every usual macOS folder.
    } else {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| home.as_ref().map(|home| home.join(".local/share")));
        if let Some(data_home) = data_home {
            folders.push(data_home.join("fonts"));
        }
        if let Some(home) = &home {
            folders.push(home.join(".fonts"));
        }
        folders.push(PathBuf::from("/usr/share/fonts"));
        folders.push(PathBuf::from("/usr/local/share/fonts"));
    }
    folders
}

/// Reads the font files under `folders` that the database doesn't have yet.
fn load_extra_folders(database: &mut fontdb::Database, folders: &[PathBuf]) {
    let mut known: HashSet<PathBuf> = database
        .faces()
        .filter_map(|face| match &face.source {
            fontdb::Source::File(path) | fontdb::Source::SharedFile(path, _) => Some(path.clone()),
            fontdb::Source::Binary(_) => None,
        })
        .collect();
    let mut files = Vec::new();
    for folder in folders {
        font_files(folder, 0, &mut files);
    }
    for file in files {
        // Compare resolved paths too: fontconfig may list a folder through a symlink.
        let resolved = std::fs::canonicalize(&file).unwrap_or_else(|_| file.clone());
        if known.contains(&file) || known.contains(&resolved) {
            continue;
        }
        if let Err(error) = database.load_font_file(&file) {
            eprintln!("fonts: can't read {}: {error}", file.display());
        }
        known.insert(file);
        known.insert(resolved);
    }
}

/// The font files under `folder`, depth first, at most [`MAX_EXTRA_FILES`] in all.
fn font_files(folder: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    if depth > MAX_FOLDER_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        if files.len() >= MAX_EXTRA_FILES {
            return;
        }
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            font_files(&path, depth + 1, files);
        } else if is_font_file(&path) {
            files.push(path);
        }
    }
}

fn is_font_file(path: &Path) -> bool {
    let extension = path.extension().and_then(|extension| extension.to_str()).unwrap_or("");
    FONT_EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(extension))
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTER: &[u8] = include_bytes!("../../fc-app/assets/fonts/Inter-Regular.ttf");

    #[test]
    fn an_open_font_may_be_carried_and_a_broken_file_may_not() {
        assert_eq!(embedding(INTER, 0), Embedding::Allowed);
        assert_eq!(embedding(b"not a font", 0), Embedding::Forbidden);
        assert_eq!(embedding(&INTER[..200], 0), Embedding::Forbidden);
    }

    #[test]
    fn a_restricted_licence_forbids_carrying_the_font() {
        let mut restricted = INTER.to_vec();
        set_fs_type(&mut restricted, 0x0002);
        assert_eq!(embedding(&restricted, 0), Embedding::Forbidden);
        set_fs_type(&mut restricted, 0x0004);
        assert_eq!(embedding(&restricted, 0), Embedding::Forbidden, "preview and print only");
        set_fs_type(&mut restricted, 0x0008);
        assert_eq!(embedding(&restricted, 0), Embedding::Allowed, "editable");
    }

    /// Writes `fs_type` into the OS/2 table of a TrueType file (offset 8 of the table).
    fn set_fs_type(font: &mut [u8], fs_type: u16) {
        let table_count = usize::from(u16::from_be_bytes([font[4], font[5]]));
        for table in 0..table_count {
            let record = 12 + table * 16;
            if &font[record..record + 4] == b"OS/2" {
                let offset = u32::from_be_bytes(font[record + 8..record + 12].try_into().unwrap()) as usize;
                font[offset + 8..offset + 10].copy_from_slice(&fs_type.to_be_bytes());
                return;
            }
        }
        panic!("no OS/2 table");
    }

    #[test]
    fn extra_folders_are_walked_for_font_files_only() {
        let folder = tempfile::tempdir().unwrap();
        let nested = folder.path().join("a/b");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("Ghost.TTF"), INTER).unwrap();
        std::fs::write(folder.path().join("notes.txt"), "x").unwrap();
        let mut files = Vec::new();
        font_files(folder.path(), 0, &mut files);
        assert_eq!(files, [nested.join("Ghost.TTF")]);
        let mut database = fontdb::Database::new();
        load_extra_folders(&mut database, &[folder.path().to_path_buf()]);
        load_extra_folders(&mut database, &[folder.path().to_path_buf()]);
        assert_eq!(database.len(), 1, "a file already read is not read again");
        let families = families_of(&database);
        assert_eq!(families, [InstalledFamily { family: "Inter".into(), styles: vec![Style::upright(400)] }]);
    }

    #[test]
    fn every_os_has_a_list_of_extra_folders_that_are_absolute() {
        for folder in extra_folders() {
            assert!(folder.is_absolute(), "{}", folder.display());
        }
    }
}
