//! Pictures for design space cards on Draft boards (DR5.21.4): the space's cover frame, or all its top-level layers,
//! drawn by the Design renderer (`fc_render::space`, the same pixels `space_preview_read` gives agents) on one
//! worker thread, at the size the card covers on screen.
//!
//! **Versioned.** A picture is keyed by a fingerprint of what the space shows. The fingerprint is taken only when
//! the app's revision moved, and at most every [`RECHECK_EVERY`] per space, so a drag on the Draft board doesn't
//! hash every space card each frame. When the space changed, the card keeps its old picture marked as updating and
//! renders again once the space has been still for [`SETTLE_FOR`] (an agent editing the space live doesn't render
//! once per command). A card that grows past its size bucket renders again at once.
//!
//! **Budgets.** One worker; at most one job in flight per space; sides of
//! 128, 256 or [`MAX_SIDE`] px; pictures not drawn for [`EVICT_AFTER`] are dropped.

use eframe::egui;
use fc_core::{BoardId, Document};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

/// Longest side of a space picture (px). Smaller cards render at 128 or 256.
// ponytail: 512 px RGBA is 1 MB of VRAM per card, so 40 space cards on screen stay near 40 MB.
const MAX_SIDE: u32 = 512;
const MIN_SIDE: u32 = 128;
/// A space is looked at again at most this often while the app's revision moves.
const RECHECK_EVERY: Duration = Duration::from_millis(500);
/// A changed space renders again once it has been still this long (the spec's 2–5 s).
const SETTLE_FOR: Duration = Duration::from_secs(2);
/// Pictures not drawn for this long are dropped.
const EVICT_AFTER: Duration = Duration::from_secs(30);

/// What a design space card shows.
pub enum SpacePicture {
    /// Nothing rendered yet: the card draws its block thumbnail meanwhile.
    Loading,
    /// The picture, `size` pixels. `is_updating`: the space changed since, and a new picture is on its way.
    Ready { texture: egui::TextureId, size: egui::Vec2, is_updating: bool },
    /// The space has nothing to show, or the render failed: the card draws its block thumbnail.
    Missing,
}

/// What a card asks for this frame.
pub struct SpaceRequest<'a> {
    pub space: BoardId,
    /// The space's board.
    pub doc: &'a Document,
    /// Longest side the card's tile covers on screen (physical pixels).
    pub display_px: f32,
    /// The app's revision this frame (`FrankApp::doc_revision`).
    pub revision: u64,
}

#[derive(Default)]
pub struct SpacePreviews {
    entries: HashMap<BoardId, Entry>,
    worker: Option<Worker>,
    assets_dir: PathBuf,
}

struct Entry {
    /// What the space shows now, as last looked at, and when that last changed.
    seen: u64,
    seen_since: Instant,
    /// The revision and time the space was last looked at.
    checked_revision: u64,
    checked_at: Option<Instant>,
    /// What the picture was rendered from, and at which side.
    rendered: u64,
    side: u32,
    /// The job on its way: its generation, fingerprint and side.
    in_flight: Option<(u64, u64, u32)>,
    generation: u64,
    texture: Option<egui::TextureHandle>,
    size: egui::Vec2,
    missing: Option<String>,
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
}

struct Done {
    space: BoardId,
    generation: u64,
    result: Result<Option<egui::ColorImage>, String>,
}

impl SpacePreviews {
    pub fn new(assets_dir: PathBuf) -> Self {
        SpacePreviews { assets_dir, ..Default::default() }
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
        let entry = self.entries.entry(request.space).or_insert_with(|| Entry::new(now));
        entry.last_used = now;
        look_again(ctx, entry, request, now);
        let job = next_job(ctx, entry, side, now).map(|(generation, side)| Job {
            space: request.space,
            generation,
            doc: request.doc.clone(),
            side,
            assets: self.assets_dir.clone(),
        });
        if let Some(job) = job
            && !self.send(ctx, job)
            && let Some(entry) = self.entries.get_mut(&request.space)
        {
            // The worker was gone: forget this render so the next frame asks again.
            entry.in_flight = None;
        }
        let Some(entry) = self.entries.get(&request.space) else { return SpacePicture::Loading };
        match (&entry.texture, &entry.missing) {
            (Some(texture), _) => {
                let is_updating = entry.rendered != entry.seen;
                SpacePicture::Ready { texture: texture.id(), size: entry.size, is_updating }
            }
            (None, Some(_)) => SpacePicture::Missing,
            (None, None) => SpacePicture::Loading,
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
            let Some((generation, fingerprint, side)) = entry.in_flight else { continue };
            if generation != done.generation {
                continue;
            }
            entry.in_flight = None;
            entry.rendered = fingerprint;
            entry.side = side;
            match done.result {
                Ok(Some(image)) => {
                    entry.missing = None;
                    entry.size = egui::vec2(image.size[0] as f32, image.size[1] as f32);
                    let name = format!("space-preview-{}", done.space);
                    match &mut entry.texture {
                        Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                        None => entry.texture = Some(ctx.load_texture(name, image, egui::TextureOptions::LINEAR)),
                    }
                }
                Ok(None) => {
                    entry.texture = None;
                    entry.missing = Some("The design space is empty".into());
                }
                Err(error) => {
                    entry.texture = None;
                    entry.missing = Some(error);
                }
            }
        }
    }
}

impl Entry {
    fn new(now: Instant) -> Self {
        Entry {
            seen: 0,
            seen_since: now,
            checked_revision: u64::MAX,
            checked_at: None,
            rendered: 0,
            side: 0,
            in_flight: None,
            generation: 0,
            texture: None,
            size: egui::Vec2::ZERO,
            missing: None,
            last_used: now,
        }
    }
}

/// Takes the space's fingerprint again when the revision moved and the last look is old enough; otherwise asks
/// for a frame when that time comes.
fn look_again(ctx: &egui::Context, entry: &mut Entry, request: &SpaceRequest<'_>, now: Instant) {
    if entry.checked_revision == request.revision {
        return;
    }
    let since_last = entry.checked_at.map_or(RECHECK_EVERY, |at| now.duration_since(at));
    if since_last < RECHECK_EVERY {
        ctx.request_repaint_after(RECHECK_EVERY - since_last);
        return;
    }
    entry.checked_revision = request.revision;
    entry.checked_at = Some(now);
    let seen = fingerprint(request.doc);
    if seen != entry.seen {
        entry.seen = seen;
        entry.seen_since = now;
    }
}

/// The generation and side of the render to start now, if any: the first picture at once, a bigger card at once, a
/// changed space once it has settled. Nothing while the same render is on its way.
fn next_job(ctx: &egui::Context, entry: &mut Entry, side: u32, now: Instant) -> Option<(u64, u32)> {
    let wanted_side = side.max(entry.side);
    if let Some((_, fingerprint, in_flight_side)) = entry.in_flight
        && fingerprint == entry.seen
        && in_flight_side >= wanted_side
    {
        return None;
    }
    let has_picture = entry.texture.is_some() || entry.missing.is_some();
    let is_stale = entry.rendered != entry.seen;
    let is_too_small = side > entry.side;
    if has_picture && !is_too_small {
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
    entry.in_flight = Some((entry.generation, entry.seen, wanted_side));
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

/// A hash of what a space's picture shows: its layers. Taken only when the revision
/// moved (see [`look_again`]), so its cost (serializing the board) is paid on a change, not per frame.
fn fingerprint(doc: &Document) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let items = serde_json::to_vec(&doc.items).unwrap_or_default();
    items.hash(&mut hasher);
    hasher.finish().max(1)
}

fn start_worker(ctx: egui::Context) -> Worker {
    let (jobs, inbox) = mpsc::channel::<Job>();
    let (report, done) = mpsc::channel::<Done>();
    let spawned = std::thread::Builder::new().name("fc-space-previews".to_owned()).spawn(move || {
        while let Ok(first) = inbox.recv() {
            for job in latest_per_space(first, &inbox) {
                // A panic inside the renderer (a broken SVG, a font) must not leave the card waiting forever.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render(&job)))
                    .unwrap_or_else(|_| Err("The preview could not be drawn".to_owned()));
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

/// Renders a space's picture on the worker.
fn render(job: &Job) -> Result<Option<egui::ColorImage>, String> {
    let read_asset = |id: &str| std::fs::read(fc_core::assets::asset_path(&job.assets, id)).ok();
    let Some(picture) = fc_render::space::render(&job.doc, &read_asset, job.side)? else { return Ok(None) };
    let pixmap = picture.pixmap;
    let pixels: Vec<egui::Color32> = pixmap
        .pixels()
        .iter()
        .map(|pixel| egui::Color32::from_rgba_premultiplied(pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()))
        .collect();
    Ok(Some(egui::ColorImage::new([pixmap.width() as usize, pixmap.height() as usize], pixels)))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let mut entry = Entry::new(start);
        entry.seen = 7;
        assert_eq!(next_job(&ctx, &mut entry, 256, start), Some((1, 256)), "the first picture renders at once");
        assert_eq!(next_job(&ctx, &mut entry, 256, start), None, "not twice while it is on its way");
        // The picture arrives, then the space changes.
        entry.in_flight = None;
        entry.rendered = 7;
        entry.side = 256;
        entry.missing = Some(String::new());
        entry.seen = 8;
        entry.seen_since = start;
        assert_eq!(next_job(&ctx, &mut entry, 256, start + Duration::from_millis(500)), None, "still settling");
        assert_eq!(next_job(&ctx, &mut entry, 256, start + SETTLE_FOR), Some((2, 256)));
    }

    #[test]
    fn a_card_that_grows_renders_bigger_at_once() {
        let ctx = egui::Context::default();
        let now = Instant::now();
        let mut entry = Entry::new(now);
        entry.seen = 3;
        entry.rendered = 3;
        entry.side = 128;
        entry.missing = Some(String::new());
        assert_eq!(next_job(&ctx, &mut entry, 128, now), None, "up to date");
        assert_eq!(next_job(&ctx, &mut entry, 512, now), Some((1, 512)));
    }

    #[test]
    fn a_space_picture_is_drawn_on_the_worker_and_comes_back_as_a_texture() {
        let ctx = egui::Context::default();
        let mut previews = SpacePreviews::new(std::env::temp_dir());
        let mut doc = Document::default();
        let frame = fc_core::ItemKind::Frame(fc_core::kinds::frame::Frame::default());
        doc.add_item(frame, fc_core::v2(0.0, 0.0), fc_core::v2(400.0, 300.0));
        let request = SpaceRequest { space: 1, doc: &doc, display_px: 200.0, revision: 1 };
        assert!(matches!(previews.picture(&ctx, &request), SpacePicture::Loading), "nothing blocks the frame");
        for _ in 0..500 {
            std::thread::sleep(Duration::from_millis(10));
            if let SpacePicture::Ready { size, is_updating, .. } = previews.picture(&ctx, &request) {
                assert_eq!(size, egui::vec2(256.0, 192.0), "the 256 bucket, in the frame's 4:3 shape");
                assert!(!is_updating);
                return;
            }
        }
        panic!("the picture never arrived");
    }
}
