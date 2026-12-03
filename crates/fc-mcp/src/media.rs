//! `media_import`: copy files into `<project>/assets/` and drop one media card per file. A file can be a path, its
//! bytes, or a web URL (DR5.5.1); a URL's card keeps the URL as its origin ("From example.com").

use crate::Server;
use fc_core::assets::{self, AssetError, ImportedAsset};
use fc_core::command::{self, Command, ItemCreate, ItemUpdate};
use fc_core::origin::Origin;
use fc_core::{BoardId, Document, Id, ItemKind, MediaKind, V2, project, v2, wall};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;

/// Card width of an imported file (same as the app's drop/paste import).
pub const CARD_W: f32 = 280.0;
/// Gap between cards when several files land in a grid.
pub const GAP: f32 = 16.0;

/// Imports images, GIFs and videos onto a board as media cards, like dropping or pasting files,
/// using the file picker, or pasting an image URL. Each file is copied (or downloaded) into the
/// project's assets folder. Several files are laid out in a grid around `at`, or stacked in
/// `wall`. A downloaded file's card shows where it came from. Returns the new item ids and the
/// files that were skipped, with the reason.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MediaImport {
    pub board: BoardId,
    /// One entry per file: `{"path": "/abs/file.png"}`, `{"base64": "...", "name": "file.png"}` or
    /// `{"url": "https://example.com/cat.jpg"}`.
    pub files: Vec<MediaFile>,
    /// Center of the group of new cards. Default: right of the existing content.
    #[serde(default)]
    pub at: Option<V2>,
    /// Stack the new cards in this wall (then `at` is ignored).
    #[serde(default)]
    pub wall: Option<Id>,
    /// Position of the first new card inside `wall` (0 = top). Default: end.
    #[serde(default)]
    pub index: Option<usize>,
}

/// A file that wasn't imported, and why.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Skipped {
    name: String,
    reason: String,
}

/// A file on this machine, or its bytes as base64.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum MediaFile {
    Path {
        /// Path of an image, GIF or video (absolute or `~/…`).
        path: String,
    },
    Bytes {
        /// File content as base64 (standard or URL-safe; a `data:` URL is accepted too).
        base64: String,
        /// Original file name, used as the card's name.
        name: String,
        /// Extension hint such as "png" when `name` has none. The file's magic bytes win.
        #[serde(default)]
        ext: Option<String>,
    },
    Url {
        /// `http` or `https` address of an image, GIF or video. Addresses on this computer or the local network
        /// are refused; downloads stop at 200 MB.
        url: String,
    },
}

/// A file copied into the project, ready for its card.
pub struct Imported {
    /// The card's name: the file name.
    pub name: String,
    pub asset: ImportedAsset,
    /// Where it was downloaded from, for a URL.
    pub origin: Option<Origin>,
}

impl MediaFile {
    pub(crate) fn name(&self) -> String {
        match self {
            MediaFile::Path { path } => {
                let p = std::path::Path::new(path);
                p.file_name().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned())
            }
            MediaFile::Bytes { name, .. } => name.clone(),
            MediaFile::Url { url } => {
                let path = url.split(['?', '#']).next().unwrap_or(url);
                let last = path.trim_end_matches('/').rsplit('/').next().unwrap_or(path);
                last.to_owned()
            }
        }
    }

    pub(crate) fn import(&self, assets_dir: &std::path::Path) -> Result<(ImportedAsset, Option<Origin>), String> {
        let res = match self {
            MediaFile::Path { path } => assets::import_file(assets_dir, &expand_tilde(path)),
            MediaFile::Bytes { base64, name, ext } => {
                let bytes = crate::base64::decode(base64)?;
                let hint = ext.clone().unwrap_or_else(|| {
                    std::path::Path::new(name).extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default()
                });
                assets::import_bytes(assets_dir, &bytes, &hint, name)
            }
            MediaFile::Url { url } => {
                let downloaded = fc_net::cards::download_media(assets_dir, url.trim()).map_err(|e| e.to_string())?;
                return Ok((downloaded.0, Some(downloaded.1)));
            }
        };
        let asset = res.map_err(|e| match e {
            AssetError::Unsupported(_) => "not an image, GIF or video".to_owned(),
            AssetError::Io(e) => e.to_string(),
            too_large @ AssetError::TooLarge { .. } => too_large.to_string(),
        })?;
        Ok((asset, None))
    }
}

/// `~/x` → `<home>/x` (and `~\x` on Windows), with the home of [`home_dir`]. Anything else is returned as is.
pub fn expand_tilde(path: &str) -> PathBuf {
    expand_tilde_from(path, home_dir())
}

/// The user's home folder: `$HOME`, else on Windows `%USERPROFILE%`, since `HOME` is usually not set there (as in
/// `fc_core::project::default_root`).
pub fn home_dir() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let home = set("HOME").or_else(|| if cfg!(windows) { set("USERPROFILE") } else { None });
    home.map(PathBuf::from)
}

fn expand_tilde_from(path: &str, home: Option<PathBuf>) -> PathBuf {
    // On Unix a `\` is part of a file name, so `~\x` is a folder named `~\x` there.
    let rest = path.strip_prefix("~/").or_else(|| if cfg!(windows) { path.strip_prefix("~\\") } else { None });
    match (rest, home) {
        (Some(rest), Some(home)) => home.join(rest),
        (None, Some(home)) if path == "~" => home,
        _ => PathBuf::from(path),
    }
}

/// Card size for an asset: [`CARD_W`] wide, height from the pixel aspect (video 16:9, unknown 4:3).
pub fn card_size(a: &ImportedAsset) -> V2 {
    match a.size {
        Some((w, h)) if w > 0 && h > 0 => v2(CARD_W, CARD_W * h as f32 / w as f32),
        _ if a.kind == MediaKind::Video => v2(CARD_W, CARD_W * 9.0 / 16.0),
        _ => v2(CARD_W, CARD_W * 3.0 / 4.0),
    }
}

/// Width and height of the grid [`grid_centers`] builds.
fn grid_extent(sizes: &[V2]) -> V2 {
    let n = sizes.len();
    if n == 0 {
        return V2::ZERO;
    }
    let cols = (n as f32).sqrt().ceil() as usize;
    let rows: Vec<f32> = sizes.chunks(cols).map(|r| r.iter().fold(0.0_f32, |m, s| m.max(s.y))).collect();
    let used = cols.min(n) as f32;
    v2(used * CARD_W + (used - 1.0) * GAP, rows.iter().sum::<f32>() + (rows.len() as f32 - 1.0) * GAP)
}

/// Centers for cards laid out row by row in a grid centered on `at`: `ceil(sqrt(n))` columns,
/// each row as tall as its tallest card, cards top-aligned. Same layout as the app's import
/// (`fc-app/src/import.rs::grid_centers`).
pub fn grid_centers(sizes: &[V2], at: V2) -> Vec<V2> {
    let n = sizes.len();
    if n == 0 {
        return Vec::new();
    }
    let cols = (n as f32).sqrt().ceil() as usize;
    let ext = grid_extent(sizes);
    let (left, mut top) = (at.x - ext.x / 2.0, at.y - ext.y / 2.0);
    let mut out = Vec::with_capacity(n);
    for row in sizes.chunks(cols) {
        for (c, s) in row.iter().enumerate() {
            out.push(v2(left + c as f32 * (CARD_W + GAP) + CARD_W / 2.0, top + s.y / 2.0));
        }
        top += row.iter().fold(0.0_f32, |m, s| m.max(s.y)) + GAP;
    }
    out
}

/// One `ItemCreate` per imported asset, positioned on `doc` (the target board's canvas).
pub fn commands(doc: &Document, args: &MediaImport, imported: &[Imported]) -> Vec<Command> {
    let sizes: Vec<V2> = imported.iter().map(|file| card_size(&file.asset)).collect();
    let at = args.at.unwrap_or_else(|| command::free_spot(doc) + grid_extent(&sizes) * 0.5);
    let centers = grid_centers(&sizes, at);
    imported
        .iter()
        .zip(sizes.iter().zip(centers))
        .enumerate()
        .map(|(k, (file, (size, center)))| {
            Command::ItemCreate(ItemCreate {
                board: args.board,
                kind: ItemKind::Media { asset: file.asset.id.clone(), media: file.asset.kind },
                pos: if args.wall.is_some() { None } else { Some(center) },
                size: Some(*size),
                name: Some(file.name.clone()),
                wall: args.wall,
                index: args.index.map(|i| i + k),
            })
        })
        .collect()
}

pub fn run(server: &mut Server, args: MediaImport) -> Result<Value, String> {
    if args.files.is_empty() {
        return Err("`files` is empty: pass at least one {path} or {base64, name}".into());
    }
    if args.files.len() > crate::limits::MAX_FILES_PER_IMPORT {
        let max = crate::limits::MAX_FILES_PER_IMPORT;
        return Err(format!("{} files in one call; at most {max}. Send them in several calls", args.files.len()));
    }
    // Check the target first, so a bad board or wall doesn't leave copied files behind for nothing.
    let (doc, live) = server.board_doc(args.board)?;
    if let Some(w) = args.wall
        && !wall::is_wall(&doc, w)
    {
        return Err(format!("item {w} is not a wall on board {}", args.board));
    }

    let assets_dir = project::assets_dir(server.root());
    let mut imported = Vec::new();
    let mut skipped = Vec::new();
    for f in &args.files {
        let name = f.name();
        match f.import(&assets_dir) {
            Ok((asset, origin)) => imported.push(Imported { name, asset, origin }),
            Err(reason) => skipped.push(Skipped { name, reason }),
        }
    }
    if imported.is_empty() {
        let why: Vec<String> = skipped.iter().map(|file| format!("{}: {}", file.name, file.reason)).collect();
        return Err(format!("nothing imported ({})", why.join("; ")));
    }

    let cmds = commands(&doc, &args, &imported);
    // The card made for each imported file, when it was made.
    let mut cards: Vec<(Id, &Imported)> = Vec::new();
    if live {
        // One Apply per card, like the app's own import.
        for (cmd, file) in cmds.into_iter().zip(&imported) {
            match server.apply_live(cmd) {
                Ok(out) => cards.extend(out.items.into_iter().map(|id| (id, file))),
                Err(reason) => skipped.push(Skipped { name: file.name.clone(), reason }),
            }
        }
    } else {
        // All the cards or none, in the agent's turn.
        let outcomes = server.apply_all_offline(&cmds)?;
        cards = outcomes.into_iter().flat_map(|out| out.items).zip(&imported).collect();
    }
    set_origins(server, args.board, &cards, live)?;
    let items: Vec<Id> = cards.iter().map(|(id, _)| *id).collect();
    Ok(json!({ "items": items, "skipped": skipped }))
}

/// Gives each downloaded file's card its origin, in the same turn as the cards (so one undo removes both).
fn set_origins(server: &mut Server, board: BoardId, cards: &[(Id, &Imported)], live: bool) -> Result<(), String> {
    let updates: Vec<Command> = cards
        .iter()
        .filter_map(|(item, file)| {
            let origin = file.origin.clone()?;
            let update = ItemUpdate { board, item: *item, origin: Some(Some(origin)), ..Default::default() };
            Some(Command::ItemUpdate(update))
        })
        .collect();
    if updates.is_empty() {
        return Ok(());
    }
    if live {
        for update in updates {
            server.apply_live(update)?;
        }
        return Ok(());
    }
    server.apply_all_offline(&updates).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_matches_the_app_layout() {
        assert_eq!(grid_centers(&[v2(280.0, 140.0)], v2(10.0, 20.0)), vec![v2(10.0, 20.0)]);
        let sizes = [v2(280.0, 100.0), v2(280.0, 200.0), v2(280.0, 150.0), v2(280.0, 100.0), v2(280.0, 50.0)];
        let c = grid_centers(&sizes, V2::ZERO);
        assert_eq!(c[0].x, -436.0 + 140.0);
        assert_eq!(c[1].x, 0.0);
        assert_eq!(c[0].y, -158.0 + 50.0);
        assert_eq!(c[3].y, -158.0 + 200.0 + 16.0 + 50.0);
        assert_eq!(grid_extent(&sizes), v2(872.0, 316.0));
    }

    #[test]
    fn card_sizes() {
        let a = |kind, size| ImportedAsset { id: "x".into(), kind, size, original_name: "x".into() };
        assert_eq!(card_size(&a(MediaKind::Image, Some((200, 100)))), v2(280.0, 140.0));
        assert_eq!(card_size(&a(MediaKind::Video, None)), v2(280.0, 157.5));
        assert_eq!(card_size(&a(MediaKind::Image, None)), v2(280.0, 210.0));
    }

    #[test]
    fn tilde_expansion() {
        let home = home_dir().expect("a home folder: HOME, or USERPROFILE on Windows");
        assert_eq!(expand_tilde("~/a/b.png"), home.join("a/b.png"));
        assert_eq!(expand_tilde("~"), home);
        assert_eq!(expand_tilde("/abs/x.png"), PathBuf::from("/abs/x.png"));
        assert_eq!(expand_tilde("~other/x"), PathBuf::from("~other/x"));
        let home = PathBuf::from("home");
        assert_eq!(expand_tilde_from("~/x", None), PathBuf::from("~/x"), "no home: left as is");
        #[cfg(windows)]
        assert_eq!(expand_tilde_from("~\\a\\b.png", Some(home)), PathBuf::from("home").join("a\\b.png"));
        #[cfg(unix)]
        assert_eq!(expand_tilde_from("~\\a", Some(home)), PathBuf::from("~\\a"), "a file name on Unix");
    }
}
