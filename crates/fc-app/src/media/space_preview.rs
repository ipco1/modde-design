//! Pictures for design space cards on Draft boards (DR5.21.4): the space's cover frame, or all its visible top-level
//! layers, drawn by the Design renderer (`fc_render::space`, the same pixels `space_preview_read` gives agents) on one
//! worker thread, at the size the card covers on screen.
//!
//! **Versioned and stored.** Every picture is made from one *version* of the space (`space_card::preview_version`, a
//! hash of its layers) and the worker keeps it in the project's `.previews` folder under that version
//! (`store.rs`). The next launch shows a space's picture as soon as the file is read, and only the spaces that
//! changed since are drawn again. The UI thread never reads a space's layers: it tells "the space changed" from a
//! [`ContentKey`], three numbers the board already carries, so a drag on the Draft board costs a card nothing.
//!
//! **Updating.** When the space changed, its card keeps the old picture marked as updating and draws a new one once
//! the space has been still for [`SETTLE_FOR`] (an agent editing the space live doesn't render once per command). A
//! card that grows past its size bucket renders again at once.
//!
//! **Budgets.** One worker; at most one job in flight per space; sides of 128, 256 or [`MAX_SIDE`] px; pictures not
//! drawn for [`EVICT_AFTER`] leave memory (512 px RGBA is 1 MB of VRAM, so 40 space cards on screen stay near
//! 40 MB) and come back from the disk's copy; the folder's own budget is in `store.rs`.

mod store;

use eframe::egui;
use fc_core::project_info::{FontSource, ProjectFont};
use fc_core::{AssetId, Board, BoardId, Document};
use resvg::tiny_skia::Pixmap;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use store::Store;

/// Longest side of a space picture (px). Smaller cards render at 128 or 256.
// ponytail: 512 px RGBA is 1 MB of VRAM per card, so 40 space cards on screen stay near 40 MB.
const MAX_SIDE: u32 = 512;
const MIN_SIDE: u32 = 128;
/// A changed space renders again once it has been still this long (the spec's 2–5 s).
const SETTLE_FOR: Duration = Duration::from_secs(2);
/// Pictures not drawn for this long leave memory.
const EVICT_AFTER: Duration = Duration::from_secs(30);
/// The folder of stored pictures, beside the project's `assets` folder.
// ponytail: the name is my choice (hidden like `.history`); it is a cache, so a project can delete it any time.
const STORE_DIR: &str = ".previews";

/// What a design space card shows.
pub enum SpacePicture {
    /// Nothing drawn yet: the card draws its block thumbnail meanwhile.
    Loading,
    /// The picture, `size` pixels. `is_updating`: the space changed since, and a new picture is on its way.
    Ready { texture: egui::TextureId, size: egui::Vec2, is_updating: bool },
    /// The space has nothing visible to draw: the card shows its empty state.
    Empty,
    /// The render failed (`space_preview_read` says why): the card draws its block thumbnail.
    Failed,
}

/// What the UI thread can tell about a space's content without reading its layers: the board's last change, how
/// many items it holds, and the app's generation of undo, redo and version restores (they write boards without a new
/// change stamp). Equal keys mean the same picture. Two edits in one millisecond that leave the item count equal
/// can't be told apart, but a render draws the board as it is when it starts, so it holds both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContentKey {
    changed_ms: Option<u64>,
    item_count: usize,
    generation: u64,
}

impl ContentKey {
    /// The key of `board`, whose layers are `doc`, in the app's `generation` (`BoardThumbnails::generation`).
    pub fn of(board: &Board, doc: &Document, generation: u64) -> Self {
        let changed_ms = board.changed.as_ref().map(|stamp| stamp.at_ms);
        ContentKey { changed_ms, item_count: doc.items.len(), generation }
    }
}

/// What a card asks for this frame.
pub struct SpaceRequest<'a> {
    pub space: BoardId,
    /// The space's board.
    pub doc: &'a Document,
    /// Longest side the card's tile covers on screen (physical pixels).
    pub display_px: f32,
    pub key: ContentKey,
    /// The project's fonts: their files are made known to the renderer before a picture is drawn, so text shows in
    /// its own face.
    pub project_fonts: &'a [ProjectFont],
}

#[derive(Default)]
pub struct SpacePreviews {
    entries: HashMap<BoardId, Entry>,
    worker: Option<Worker>,
    assets_dir: PathBuf,
    store: Store,
}

/// What the last finished render of a space came to.
enum Drawn {
    /// No render has finished yet.
    Nothing,
    Picture { texture: egui::TextureHandle, size: egui::Vec2 },
    Empty,
    Failed,
}

/// A render on its way: which job, from what, at which side.
#[derive(Clone, Copy)]
struct InFlight {
    generation: u64,
    key: ContentKey,
    side: u32,
}

struct Entry {
    /// What the space looks like now, and since when.
    seen: ContentKey,
    seen_since: Instant,
    /// What `drawn` was made from, and at which side. `None` until the first render ends.
    rendered: Option<ContentKey>,
    side: u32,
    in_flight: Option<InFlight>,
    generation: u64,
    drawn: Drawn,
    last_used: Instant,
}

struct Worker {
    jobs: Sender<Job>,
    done: Receiver<Done>,
}

struct Job {
    space: BoardId,
    generation: u64,
    doc: Document,
    side: u32,
    assets: PathBuf,
    store: Store,
    /// The project's font files.
    fonts: Vec<AssetId>,
}

struct Done {
    space: BoardId,
    generation: u64,
    result: Result<Option<egui::ColorImage>, String>,
}

impl SpacePreviews {
    /// The cache of a project whose media live in `assets_dir`; its stored pictures go beside it.
    pub fn new(assets_dir: PathBuf) -> Self {
        let store = Store::new(assets_dir.with_file_name(STORE_DIR));
        SpacePreviews { assets_dir, store, ..Default::default() }
    }

    /// Drops the pictures no card drew for a while. Called once per frame.
    pub fn end_frame(&mut self) {
        self.entries.retain(|_, entry| entry.last_used.elapsed() < EVICT_AFTER);
    }

    /// The picture a space card shows now, asking the worker for a new one when the space changed and settled, or
    /// the card grew.
    pub fn picture(&mut self, ctx: &egui::Context, request: &SpaceRequest<'_>) -> SpacePicture {
        self.receive(ctx);
        let now = Instant::now();
        let side = side_for(request.display_px);
        let entry = self.entries.entry(request.space).or_insert_with(|| Entry::new(now, request.key));
        entry.last_used = now;
        if entry.seen != request.key {
            entry.seen = request.key;
            entry.seen_since = now;
        }
        let job = next_job(ctx, entry, side, now).map(|(generation, side)| Job {
            space: request.space,
            generation,
            doc: request.doc.clone(),
            side,
            assets: self.assets_dir.clone(),
            store: self.store.clone(),
            fonts: font_files(request.project_fonts),
        });
        if let Some(job) = job
            && !self.send(ctx, job)
            && let Some(entry) = self.entries.get_mut(&request.space)
        {
            // The worker was gone: forget this render so the next frame asks again.
            entry.in_flight = None;
        }
        let Some(entry) = self.entries.get(&request.space) else { return SpacePicture::Loading };
        match &entry.drawn {
            Drawn::Nothing => SpacePicture::Loading,
            Drawn::Picture { texture, size } => {
                let is_updating = entry.rendered != Some(entry.seen);
                SpacePicture::Ready { texture: texture.id(), size: *size, is_updating }
            }
            Drawn::Empty => SpacePicture::Empty,
            Drawn::Failed => SpacePicture::Failed,
        }
    }

    /// Hands a job to the worker; false when the worker is gone (the next request starts another).
    fn send(&mut self, ctx: &egui::Context, job: Job) -> bool {
        let worker = self.worker.get_or_insert_with(|| start_worker(ctx.clone()));
        if worker.jobs.send(job).is_err() {
            self.worker = None;
            return false;
        }
        true
    }

    /// Uploads what the worker finished.
    fn receive(&mut self, ctx: &egui::Context) {
        let Some(worker) = &self.worker else { return };
        while let Ok(done) = worker.done.try_recv() {
            let Some(entry) = self.entries.get_mut(&done.space) else { continue };
            let Some(flight) = entry.in_flight else { continue };
            if flight.generation != done.generation {
                continue;
            }
            entry.in_flight = None;
            entry.rendered = Some(flight.key);
            entry.side = flight.side;
            entry.drawn = match done.result {
                Ok(Some(image)) => {
                    let size = egui::vec2(image.size[0] as f32, image.size[1] as f32);
                    let name = format!("space-preview-{}", done.space);
                    let texture = match std::mem::replace(&mut entry.drawn, Drawn::Nothing) {
                        Drawn::Picture { mut texture, .. } => {
                            texture.set(image, egui::TextureOptions::LINEAR);
                            texture
                        }
                        _ => ctx.load_texture(name, image, egui::TextureOptions::LINEAR),
                    };
                    Drawn::Picture { texture, size }
                }
                Ok(None) => Drawn::Empty,
                Err(_) => Drawn::Failed,
            };
        }
    }
}

/// What a space's card shows, for the tests that run whole frames.
#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub enum Shown {
    /// The card never asked for this space.
    NoEntry,
    Loading,
    Picture,
    /// A picture, and the space changed since.
    Updating,
    Empty,
    Failed,
}

#[cfg(test)]
impl SpacePreviews {
    pub fn shown(&self, space: BoardId) -> Shown {
        let Some(entry) = self.entries.get(&space) else { return Shown::NoEntry };
        match &entry.drawn {
            Drawn::Nothing => Shown::Loading,
            Drawn::Picture { .. } if entry.rendered != Some(entry.seen) => Shown::Updating,
            Drawn::Picture { .. } => Shown::Picture,
            Drawn::Empty => Shown::Empty,
            Drawn::Failed => Shown::Failed,
        }
    }
}

impl Entry {
    fn new(now: Instant, key: ContentKey) -> Self {
        Entry {
            seen: key,
            seen_since: now,
            rendered: None,
            side: 0,
            in_flight: None,
            generation: 0,
            drawn: Drawn::Nothing,
            last_used: now,
        }
    }
}

/// The generation and side of the render to start now, if any: the first picture at once, a bigger card at once, a
/// changed space once it has settled. Nothing while the same render is on its way.
fn next_job(ctx: &egui::Context, entry: &mut Entry, side: u32, now: Instant) -> Option<(u64, u32)> {
    let wanted_side = side.max(entry.side);
    if let Some(flight) = entry.in_flight
        && flight.key == entry.seen
        && flight.side >= wanted_side
    {
        return None;
    }
    let has_result = !matches!(entry.drawn, Drawn::Nothing);
    let is_stale = entry.rendered != Some(entry.seen);
    let is_too_small = side > entry.side;
    if has_result && !is_too_small {
        if !is_stale {
            return None;
        }
        let still_for = now.duration_since(entry.seen_since);
        if still_for < SETTLE_FOR {
            ctx.request_repaint_after(SETTLE_FOR - still_for);
            return None;
        }
    }
    entry.generation += 1;
    entry.in_flight = Some(InFlight { generation: entry.generation, key: entry.seen, side: wanted_side });
    Some((entry.generation, wanted_side))
}

/// The render side for a card covering `display_px`: 128, 256 or 512.
fn side_for(display_px: f32) -> u32 {
    let mut side = MIN_SIDE;
    while (side as f32) < display_px && side < MAX_SIDE {
        side *= 2;
    }
    side.min(MAX_SIDE)
}

/// The font files a project carries: its copies of each face, and the files of uploaded fonts.
fn font_files(fonts: &[ProjectFont]) -> Vec<AssetId> {
    let faces = fonts.iter().flat_map(|font| font.faces.iter().map(|face| face.asset.clone()));
    let uploaded = fonts.iter().filter_map(|font| match &font.source {
        FontSource::Uploaded { asset } => Some(asset.clone()),
        FontSource::System | FontSource::Library { .. } => None,
    });
    faces.chain(uploaded).collect()
}

fn start_worker(ctx: egui::Context) -> Worker {
    let (jobs, inbox) = mpsc::channel::<Job>();
    let (report, done) = mpsc::channel::<Done>();
    let spawned = std::thread::Builder::new().name("fc-space-previews".to_owned()).spawn(move || {
        while let Ok(first) = inbox.recv() {
            for job in latest_per_space(first, &inbox) {
                // A panic inside the renderer (a broken SVG, a font) must not leave the card waiting forever.
                let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| produce(&job)))
                    .unwrap_or_else(|_| Err("The preview could not be drawn".to_owned()));
                let result = made.map(|picture| picture.map(|pixmap| color_image(&pixmap)));
                if report.send(Done { space: job.space, generation: job.generation, result }).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        }
    });
    if spawned.is_err() {
        eprintln!("space previews: could not start the render thread");
    }
    Worker { jobs, done }
}

/// `first` plus every job already waiting, keeping only the newest one per space: zooming a board walks each card
/// through 128, 256 and 512 px, and only the last of those renders is still wanted.
fn latest_per_space(first: Job, inbox: &Receiver<Job>) -> Vec<Job> {
    let mut jobs = vec![first];
    while let Ok(job) = inbox.try_recv() {
        match jobs.iter_mut().find(|queued| queued.space == job.space) {
            Some(queued) => *queued = job,
            None => jobs.push(job),
        }
    }
    jobs
}

/// What the worker makes of a job: the stored picture of these layers at this side when there is one, else a fresh
/// render, which it stores for the next launch. `Ok(None)`: nothing visible to draw.
fn produce(job: &Job) -> Result<Option<Pixmap>, String> {
    let version = fc_core::space_card::preview_version(&job.doc);
    if let Some(stored) = job.store.load(job.space, &version, job.side) {
        return Ok(Some(stored));
    }
    for font in &job.fonts {
        // A font file that is gone only makes its text draw in a fallback face.
        let _ = fc_render::raster::add_asset_face(&job.assets, font);
    }
    let read_asset = |id: &str| std::fs::read(fc_core::assets::asset_path(&job.assets, id)).ok();
    let Some(picture) = fc_render::space::render(&job.doc, &read_asset, job.side)? else { return Ok(None) };
    job.store.save(job.space, &version, job.side, &picture.pixmap);
    Ok(Some(picture.pixmap))
}

/// A picture as egui's pixels (both are premultiplied RGBA).
fn color_image(pixmap: &Pixmap) -> egui::ColorImage {
    let pixels: Vec<egui::Color32> = pixmap
        .pixels()
        .iter()
        .map(|pixel| egui::Color32::from_rgba_premultiplied(pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()))
        .collect();
    egui::ColorImage::new([pixmap.width() as usize, pixmap.height() as usize], pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(changed_ms: u64) -> ContentKey {
        ContentKey { changed_ms: Some(changed_ms), item_count: 1, generation: 0 }
    }

    /// A design space holding one 400 × 300 frame.
    fn space_with_a_frame() -> Document {
        let mut doc = Document::default();
        let frame = fc_core::ItemKind::Frame(fc_core::kinds::frame::Frame::default());
        doc.add_item(frame, fc_core::v2(0.0, 0.0), fc_core::v2(400.0, 300.0));
        doc
    }

    /// A folder for one test, emptied first and deleted when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new(label: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("fc-space-preview-{}-{label}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Folder(dir)
        }

        /// The cache of a project whose assets are in this folder.
        fn previews(&self) -> SpacePreviews {
            SpacePreviews::new(self.0.join("assets"))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            // A folder left in the temp directory is harmless.
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Asks for the picture again and again until the worker's answer is a settled one.
    fn wait_for(previews: &mut SpacePreviews, request: &SpaceRequest<'_>) -> SpacePicture {
        let ctx = egui::Context::default();
        for _ in 0..500 {
            match previews.picture(&ctx, request) {
                SpacePicture::Loading => std::thread::sleep(Duration::from_millis(10)),
                settled => return settled,
            }
        }
        panic!("the picture never arrived");
    }

    #[test]
    fn a_card_renders_at_the_size_bucket_it_covers() {
        assert_eq!(side_for(40.0), 128);
        assert_eq!(side_for(200.0), 256);
        assert_eq!(side_for(3_000.0), MAX_SIDE);
    }

    #[test]
    fn a_changed_space_keeps_its_picture_until_it_settles() {
        let ctx = egui::Context::default();
        let start = Instant::now();
        let mut entry = Entry::new(start, key(7));
        assert_eq!(next_job(&ctx, &mut entry, 256, start), Some((1, 256)), "the first picture renders at once");
        assert_eq!(next_job(&ctx, &mut entry, 256, start), None, "not twice while it is on its way");
        // The picture arrives, then the space changes.
        entry.in_flight = None;
        entry.rendered = Some(key(7));
        entry.side = 256;
        entry.drawn = Drawn::Empty;
        entry.seen = key(8);
        entry.seen_since = start;
        assert_eq!(next_job(&ctx, &mut entry, 256, start + Duration::from_millis(500)), None, "still settling");
        assert_eq!(next_job(&ctx, &mut entry, 256, start + SETTLE_FOR), Some((2, 256)));
    }

    #[test]
    fn a_card_that_grows_renders_bigger_at_once() {
        let ctx = egui::Context::default();
        let now = Instant::now();
        let mut entry = Entry::new(now, key(3));
        entry.rendered = Some(key(3));
        entry.side = 128;
        entry.drawn = Drawn::Empty;
        assert_eq!(next_job(&ctx, &mut entry, 128, now), None, "up to date");
        assert_eq!(next_job(&ctx, &mut entry, 512, now), Some((1, 512)));
    }

    #[test]
    fn a_space_picture_is_drawn_on_the_worker_and_comes_back_as_a_texture() {
        let folder = Folder::new("worker");
        let mut previews = folder.previews();
        let doc = space_with_a_frame();
        let request = SpaceRequest { space: 1, doc: &doc, display_px: 200.0, key: key(1), project_fonts: &[] };
        let ctx = egui::Context::default();
        assert!(matches!(previews.picture(&ctx, &request), SpacePicture::Loading), "nothing blocks the frame");
        let SpacePicture::Ready { size, is_updating, .. } = wait_for(&mut previews, &request) else {
            panic!("a space with a frame has a picture");
        };
        assert_eq!(size, egui::vec2(256.0, 192.0), "the 256 bucket, in the frame's 4:3 shape");
        assert!(!is_updating);
    }

    #[test]
    fn an_unchanged_space_is_never_drawn_again_however_often_its_card_is_painted() {
        let folder = Folder::new("unchanged");
        let mut previews = folder.previews();
        let doc = space_with_a_frame();
        let request = SpaceRequest { space: 1, doc: &doc, display_px: 200.0, key: key(1), project_fonts: &[] };
        wait_for(&mut previews, &request);
        let ctx = egui::Context::default();
        for _ in 0..50 {
            assert!(matches!(previews.picture(&ctx, &request), SpacePicture::Ready { is_updating: false, .. }));
        }
        assert_eq!(previews.entries[&1].generation, 1, "one render for fifty frames");
    }

    #[test]
    fn a_changed_key_marks_the_picture_as_updating_while_it_stays_on_screen() {
        let folder = Folder::new("updating");
        let mut previews = folder.previews();
        let doc = space_with_a_frame();
        let request = SpaceRequest { space: 1, doc: &doc, display_px: 200.0, key: key(1), project_fonts: &[] };
        wait_for(&mut previews, &request);
        let changed = SpaceRequest { key: key(2), ..request };
        let ctx = egui::Context::default();
        let picture = previews.picture(&ctx, &changed);
        assert!(matches!(picture, SpacePicture::Ready { is_updating: true, .. }), "the old picture, marked");
        assert_eq!(previews.entries[&1].generation, 1, "and not drawn again until the space settles");
    }

    #[test]
    fn a_space_whose_layers_are_all_hidden_says_so_instead_of_failing() {
        let folder = Folder::new("hidden");
        let mut previews = folder.previews();
        let mut doc = space_with_a_frame();
        doc.items[0].is_hidden = true;
        let request = SpaceRequest { space: 1, doc: &doc, display_px: 200.0, key: key(1), project_fonts: &[] };
        assert!(matches!(wait_for(&mut previews, &request), SpacePicture::Empty));
    }

    #[test]
    fn the_worker_stores_what_it_draws_and_reads_it_back_instead_of_drawing_again() {
        let folder = Folder::new("stored");
        let doc = space_with_a_frame();
        let store = Store::new(folder.0.join(STORE_DIR));
        let job = || Job {
            space: 4,
            generation: 1,
            doc: doc.clone(),
            side: 128,
            assets: folder.0.join("assets"),
            store: store.clone(),
            fonts: Vec::new(),
        };
        let version = fc_core::space_card::preview_version(&doc);
        assert!(store.load(4, &version, 128).is_none(), "nothing stored yet");
        let drawn = produce(&job()).unwrap().expect("a picture");
        assert_eq!((drawn.width(), drawn.height()), (128, 96));
        assert!(store.load(4, &version, 128).is_some(), "the picture is kept under its version");

        // Swap the kept file for a recognisable one: a second job must hand back that one, not draw anew.
        let marker = Pixmap::new(16, 8).unwrap();
        store.save(4, &version, 128, &marker);
        let read = produce(&job()).unwrap().expect("a picture");
        assert_eq!((read.width(), read.height()), (16, 8), "read from the store, not drawn");
    }

    #[test]
    fn a_new_launch_shows_the_stored_picture_of_an_unchanged_space_without_drawing_it() {
        let folder = Folder::new("restart");
        let doc = space_with_a_frame();
        let version = fc_core::space_card::preview_version(&doc);
        let marker = Pixmap::new(16, 8).unwrap();
        Store::new(folder.0.join(STORE_DIR)).save(9, &version, 256, &marker);
        let mut previews = folder.previews();
        let request = SpaceRequest { space: 9, doc: &doc, display_px: 200.0, key: key(1), project_fonts: &[] };
        let SpacePicture::Ready { size, .. } = wait_for(&mut previews, &request) else { panic!("a stored picture") };
        assert_eq!(size, egui::vec2(16.0, 8.0), "the file's pixels: no render ran");
    }

    #[test]
    fn a_space_that_changed_since_it_was_stored_is_drawn_anew() {
        let folder = Folder::new("changed-since");
        let doc = space_with_a_frame();
        let stale = Pixmap::new(16, 8).unwrap();
        Store::new(folder.0.join(STORE_DIR)).save(9, "0123456789abcdef", 256, &stale);
        let mut previews = folder.previews();
        let request = SpaceRequest { space: 9, doc: &doc, display_px: 200.0, key: key(1), project_fonts: &[] };
        let SpacePicture::Ready { size, .. } = wait_for(&mut previews, &request) else { panic!("a picture") };
        assert_eq!(size, egui::vec2(256.0, 192.0), "the old file belongs to other layers");
    }

    #[test]
    fn a_projects_font_files_are_the_faces_it_carries_and_its_uploads() {
        use fc_core::project_info::FontFace;
        let font = |source: FontSource, faces: Vec<FontFace>| ProjectFont {
            id: Default::default(),
            family: "Lora".into(),
            source,
            weights: vec![400],
            faces,
        };
        let face = |asset: &str| FontFace { weight: 400, is_italic: false, asset: asset.into() };
        let fonts = [
            font(FontSource::System, vec![]),
            font(FontSource::google_fonts(), vec![face("a.ttf"), face("b.ttf")]),
            font(FontSource::Uploaded { asset: "c.ttf".into() }, vec![]),
        ];
        assert_eq!(font_files(&fonts), ["a.ttf", "b.ttf", "c.ttf"]);
    }
}
