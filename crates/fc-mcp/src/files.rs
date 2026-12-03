//! File, audio and video tools that need the disk or ffmpeg: `file_import`, `file_export` and `video_frame_grab`.
//!
//! Each one does what the app does around a plain command: copy the file into `assets/` and create its card (a
//! drop), copy a card's file out (Save a copy), or pull a frame out of a video with ffmpeg and place it next to
//! the video (Grab frame). The cards come from fc-core (`kinds::file::imported_card`, `video::frame_create`), so
//! the app and an agent get the same result.

use crate::Server;
use crate::media::{MediaFile, expand_tilde};
use fc_core::assets::{self, AssetError, Imported};
use fc_core::command::{self, Command, ItemCreate};
use fc_core::kinds::{self, file::imported_card};
use fc_core::{BoardId, Id, ItemKind, MediaKind, V2, place, project, video, wall};
use fc_core::video::WebFrame;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// Imports any files onto a board, like dropping them on the canvas: images, GIFs and videos become media cards,
/// sound files audio cards, anything else a file card with its type icon, name and size. Each file is copied into
/// the project's assets folder (limits: 100 MB per image, 5 GB per other file). With `item`, the one file goes
/// into that card instead: a file card takes it (fills a placeholder or replaces its file), an audio card takes a
/// sound file as its sound or an image as its cover. Returns the new item ids and the files skipped, with the
/// reason.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FileImport {
    pub board: BoardId,
    /// One entry per file: `{"path": "/abs/file.pdf"}` or `{"base64": "...", "name": "file.pdf"}`.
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
    /// A card to put the file in: a file card (a placeholder, or a card whose file is replaced) or an audio card
    /// (a sound file, or an image for its cover). Takes exactly one file.
    #[serde(default)]
    pub item: Option<Id>,
}

/// Saves a copy of a file card's file (or an audio card's sound, or a media card's original) to `path` on this
/// machine, like the card's "Save a copy…" menu entry. Never overwrites an existing file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FileExport {
    pub board: BoardId,
    pub item: Id,
    /// Where to write the copy (absolute or `~/…`). Its folder must exist.
    pub path: String,
}

/// Grabs the video's frame at `at_ms` as a new image card next to the video, linked from it, like the video's
/// "Grab frame" menu entry (DR5.8.3). In a wall, the frame goes right under the video. Needs ffmpeg on this
/// machine. A web video card (YouTube, Vimeo) has no file: its frame is one of the stills the service publishes
/// (`still`, default the cover; Vimeo only has the cover), downloaded from the service and credited to the video's
/// page, like its menu "Grab frame ›". Returns the new image item and link.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VideoFrameGrab {
    pub board: BoardId,
    /// The video card: an uploaded video, or a YouTube or Vimeo card.
    pub item: Id,
    /// Time in the video, in milliseconds from its start. Uploaded videos only.
    #[serde(default)]
    pub at_ms: u64,
    /// Web video cards only: which still to grab (`cover`, `start`, `middle`, `end`). Default `cover`.
    #[serde(default)]
    pub still: Option<WebFrame>,
}

/// A file that wasn't imported, and why.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Skipped {
    name: String,
    reason: String,
}

pub fn import(server: &mut Server, args: FileImport) -> Result<Value, String> {
    if args.files.is_empty() {
        return Err("`files` is empty: pass at least one {path} or {base64, name}".into());
    }
    if args.files.len() > crate::limits::MAX_FILES_PER_IMPORT {
        let max = crate::limits::MAX_FILES_PER_IMPORT;
        return Err(format!("{} files in one call; at most {max}. Send them in several calls", args.files.len()));
    }
    // Check the target first, so a bad board, wall or card doesn't leave copied files behind for nothing.
    let (doc, live) = server.board_doc(args.board)?;
    if let Some(wall_id) = args.wall
        && !wall::is_wall(&doc, wall_id)
    {
        return Err(format!("item {wall_id} is not a wall on board {}", args.board));
    }
    if let Some(item) = args.item {
        let Some(found) = doc.item(item) else { return Err(format!("item {item} does not exist")) };
        if !matches!(found.kind, ItemKind::File(_) | ItemKind::Audio(_)) {
            return Err(format!("item {item} is a {}, not a file or audio card", found.kind.label()));
        }
        if args.files.len() != 1 {
            return Err("a file card takes exactly one file".into());
        }
    }

    let assets_dir = project::assets_dir(server.root());
    let mut imported = Vec::new();
    let mut skipped = Vec::new();
    for file in &args.files {
        let name = file.name();
        match import_any(file, &assets_dir) {
            Ok(done) => imported.push(done),
            Err(reason) => skipped.push(Skipped { name, reason }),
        }
    }
    if imported.is_empty() {
        let why: Vec<String> = skipped.iter().map(|file| format!("{}: {}", file.name, file.reason)).collect();
        return Err(format!("nothing imported ({})", why.join("; ")));
    }
    if let Some(item) = args.item
        && let Some(card) = doc.item(item)
    {
        let size_bytes = imported_size_bytes(&assets_dir, &imported[0]);
        let fill = kinds::file::fill_command(args.board, card, &imported[0], size_bytes).map_err(|e| e.to_string())?;
        server.apply(fill)?;
        return Ok(json!({ "items": [item], "skipped": skipped }));
    }

    let cards: Vec<(ItemKind, String)> = imported.iter().map(imported_card).collect();
    let sizes: Vec<V2> = imported.iter().zip(&cards).map(|(done, (kind, _))| card_size(done, kind)).collect();
    let at = args.at.unwrap_or_else(|| command::free_spot(&doc) + group_half_size(&sizes));
    let centers = place::grid_centers(&sizes, at, place::MEDIA_CARD_WIDTH, place::DROP_GAP);
    let commands: Vec<Command> = cards
        .into_iter()
        .zip(sizes.into_iter().zip(centers))
        .enumerate()
        .map(|(offset, ((kind, name), (size, center)))| {
            Command::ItemCreate(ItemCreate {
                board: args.board,
                kind,
                pos: if args.wall.is_some() { None } else { Some(center) },
                size: Some(size),
                name: Some(name),
                wall: args.wall,
                index: args.index.map(|first| first + offset),
            })
        })
        .collect();
    let items = apply_creates(server, live, &commands, &mut skipped)?;
    Ok(json!({ "items": items, "skipped": skipped }))
}

pub fn export(server: &mut Server, args: FileExport) -> Result<Value, String> {
    let (doc, _) = server.board_doc(args.board)?;
    let Some(item) = doc.item(args.item) else { return Err(format!("item {} does not exist", args.item)) };
    let asset = match &item.kind {
        ItemKind::File(attachment) => attachment.asset.clone(),
        ItemKind::Audio(audio) => audio.asset.clone(),
        ItemKind::Media { asset, .. } => Some(asset.clone()),
        other => return Err(format!("item {} is a {}, it has no file", args.item, other.label())),
    };
    let Some(asset) = asset else { return Err(format!("item {} is empty: it has no file yet", args.item)) };
    let source = assets::asset_path(&project::assets_dir(server.root()), &asset);
    let target = expand_tilde(&args.path);
    copy_new(&source, &target)?;
    Ok(json!({ "path": target }))
}

pub fn frame_grab(server: &mut Server, args: VideoFrameGrab) -> Result<Value, String> {
    let (doc, _) = server.board_doc(args.board)?;
    let assets_dir = project::assets_dir(server.root());
    let create = match doc.item(args.item).map(|item| &item.kind) {
        Some(ItemKind::Media { asset, media: MediaKind::Video }) => {
            let png = grab_png(&assets::asset_path(&assets_dir, asset), args.at_ms)?;
            let frame = assets::import_bytes(&assets_dir, &png, "png", "frame.png").map_err(|e| e.to_string())?;
            video::frame_create(&doc, args.board, args.item, frame.id, frame.size, args.at_ms)
        }
        Some(ItemKind::Bookmark(bookmark)) if bookmark.embed.is_some() => {
            let (_, embed) = video::web_video_item(&doc, args.item).map_err(|e| e.to_string())?;
            let still = args.still.unwrap_or_default();
            let frame = fc_net::cards::web_video_frame(&assets_dir, embed, still).map_err(|e| e.to_string())?;
            video::web_frame_create(&doc, args.board, args.item, frame.id, frame.size, still)
        }
        Some(other) => return Err(format!("item {} is a {}, not a video", args.item, other.label())),
        None => return Err(format!("item {} does not exist", args.item)),
    };
    let create = create.map_err(|e| e.to_string())?;
    let created = server.apply(Command::ItemCreate(create))?;
    let Some(&image) = created.items.first() else { return Err("the frame card was not created".into()) };
    let linked = server.apply(Command::LinkCreate(video::frame_link(args.board, args.item, image)))?;
    if let Some(origin) = video::frame_origin(&doc, args.board, args.item, image) {
        server.apply(Command::ItemUpdate(origin))?;
    }
    Ok(json!({ "items": [image], "links": linked.links }))
}

fn import_any(file: &MediaFile, assets_dir: &Path) -> Result<Imported, String> {
    let imported = match file {
        MediaFile::Path { path } => assets::import_any_file(assets_dir, &expand_tilde(path)),
        MediaFile::Bytes { base64, name, .. } => {
            let bytes = crate::base64::decode(base64)?;
            assets::import_any_bytes(assets_dir, &bytes, name)
        }
        // ponytail: a web file goes through `url_add` or `media_import` (A8's downloads); file cards take local files.
        MediaFile::Url { .. } => return Err("a URL is not a file here: use url_add or media_import".into()),
    };
    imported.map_err(|error| match error {
        AssetError::Unsupported(_) => "a folder, not a file".to_owned(),
        AssetError::Io(_) | AssetError::TooLarge { .. } => error.to_string(),
    })
}

/// Size of an imported file: known for a generic file, read from the copy in `assets/` for media.
fn imported_size_bytes(assets_dir: &Path, imported: &Imported) -> u64 {
    match imported {
        Imported::Media(asset) => {
            let path = assets::asset_path(assets_dir, &asset.id);
            std::fs::metadata(path).map_or(0, |meta| meta.len())
        }
        Imported::File(file) => file.size_bytes,
    }
}

fn card_size(imported: &Imported, kind: &ItemKind) -> V2 {
    match imported {
        Imported::Media(asset) => asset.card_size(),
        Imported::File(_) => kinds::file::imported_card_size(kind),
    }
}

/// Half the size of the grid the cards make, so the group's top-left corner lands on the free spot.
fn group_half_size(sizes: &[V2]) -> V2 {
    let centers = place::grid_centers(sizes, V2::ZERO, place::MEDIA_CARD_WIDTH, place::DROP_GAP);
    let right = centers.iter().zip(sizes).map(|(center, size)| center.x + size.x * 0.5).fold(0.0, f32::max);
    let bottom = centers.iter().zip(sizes).map(|(center, size)| center.y + size.y * 0.5).fold(0.0, f32::max);
    fc_core::v2(right, bottom)
}

/// Applies the `ItemCreate`s: one by one in the live app (like its own import), or all or none offline.
fn apply_creates(
    server: &mut Server,
    live: bool,
    commands: &[Command],
    skipped: &mut Vec<Skipped>,
) -> Result<Vec<Id>, String> {
    if !live {
        let outcomes = server.apply_all_offline(commands)?;
        return Ok(outcomes.into_iter().flat_map(|outcome| outcome.items).collect());
    }
    let mut items = Vec::new();
    for create in commands {
        match server.apply_live(create.clone()) {
            Ok(outcome) => items.extend(outcome.items),
            Err(reason) => {
                let name = match create {
                    Command::ItemCreate(create) => create.name.clone().unwrap_or_default(),
                    _ => String::new(),
                };
                skipped.push(Skipped { name, reason });
            }
        }
    }
    Ok(items)
}

/// Copies `source` to `target`, refusing to replace a file that is already there.
fn copy_new(source: &Path, target: &PathBuf) -> Result<(), String> {
    let mut input = std::fs::File::open(source).map_err(|e| format!("can't read the card's file: {e}"))?;
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(|e| format!("can't write {}: {e}", target.display()))?;
    std::io::copy(&mut input, &mut output).map_err(|e| format!("can't write {}: {e}", target.display()))?;
    Ok(())
}

/// The video frame at `at_ms` as PNG bytes, at the video's own size (ffmpeg).
fn grab_png(path: &Path, at_ms: u64) -> Result<Vec<u8>, String> {
    let at_s = format!("{:.3}", at_ms as f64 / 1000.0);
    let output = std::process::Command::new(fc_core::bundled::program("ffmpeg"))
        .args(["-v", "error", "-nostdin", "-ss", &at_s, "-i"])
        .arg(path)
        .args(["-an", "-sn", "-dn", "-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "-"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("can't run ffmpeg (install FFmpeg to grab frames): {e}"))?;
    if output.stdout.is_empty() {
        let reason = String::from_utf8_lossy(&output.stderr);
        let reason = reason.lines().next().unwrap_or("the time is past the end of the video");
        return Err(format!("no frame at {}: {reason}", video::timecode(at_ms)));
    }
    Ok(output.stdout)
}
