//! Pictures for the frame preview cards Send to Draft puts on a Draft board (spec MO28, `ItemKind::FramePreview`):
//! the frame rendered with `fc_render` (the same pixels an export makes) on one worker thread, at the size the card
//! covers on screen, and for a composition a loop of frames the card plays.
//!
//! Budgets, as for videos (`media/mod.rs`): one worker; at most [`MAX_PLAYING`] previews animate at once (the
//! others show their first frame); a loop holds at most [`MAX_FRAMES`] frames at [`PREVIEW_FPS`] and no side over
//! [`MAX_SIDE`]; previews not drawn for [`EVICT_AFTER`] are dropped. A preview renders again when its frame or its
//! composition changes (checked only when the app's revision moves) or when the card grows past its size bucket.

use eframe::egui;
use fc_core::motion::composition::Composition;
use fc_core::motion::pose_cache::PosedBoard;
use fc_core::{BoardId, Document, Id};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

/// Previews that play their loop at once; the hovered one always plays on top of these.
// ponytail: 6, the same budget as videos; each holds up to MAX_FRAMES textures.
pub const MAX_PLAYING: usize = 6;
/// Frames per second a preview loop is rendered at.
const PREVIEW_FPS: f32 = 12.0;
/// Most frames one loop holds (a 2 s composition at 12 fps is 24).
// ponytail: 48 frames at 384 × 288 take ~21 MB per preview, so the 6 playing ones stay near 130 MB of VRAM; a
// longer composition plays at a lower frame rate in its card.
const MAX_FRAMES: usize = 48;
/// Longest side of a preview (px). Smaller cards render at 128 or 256.
const MAX_SIDE: u32 = 384;
const MIN_SIDE: u32 = 128;
/// Previews not drawn for this long are dropped.
const EVICT_AFTER: Duration = Duration::from_secs(10);

/// What a preview card can show.
pub enum PreviewFrame {
    Loading,
    Ready { texture: egui::TextureId, size: egui::Vec2 },
    /// The design space or the frame is gone, or the render failed.
    Missing(String),
}

/// The preview of one frame of one design space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PreviewKey {
    pub board: BoardId,
    pub frame: Id,
}

/// What a card asks for this frame.
pub struct PreviewRequest<'a> {
    pub key: PreviewKey,
    /// The design space's board.
    pub source: &'a Document,
    /// Longest side the card covers on screen (physical pixels).
    pub display_px: f32,
    /// The card may play (hovered or within the budget, and motion isn't reduced).
    pub wants_play: bool,
    pub is_hovered: bool,
}

#[derive(Default)]
pub struct FramePreviews {
    entries: HashMap<PreviewKey, Entry>,
    worker: Option<Worker>,
    /// The app's revision this frame; previews look at their source again only when it moves.
    revision: u64,
    playing_now: usize,
    assets_dir: PathBuf,
}

struct Entry {
    /// What the frames were rendered from (see [`fingerprint`]).
    fingerprint: u64,
    /// The revision the fingerprint was taken at.
    checked_at: u64,
    side: u32,
    generation: u64,
    frames: Vec<egui::TextureHandle>,
    size: egui::Vec2,
    /// The composition the loop was rendered from (its repeat mode times the loop); `None` for a still frame.
    composition: Option<Composition>,
    /// Composition time between two frames of the loop.
    frame_ms: f32,
    failure: Option<String>,
    last_used: Instant,
}

struct Worker {
    jobs: Sender<Job>,
    done: Receiver<Done>,
}

struct Job {
    key: PreviewKey,
    generation: u64,
    doc: Document,
    side: u32,
    frame_count: usize,
    assets: PathBuf,
}

struct Done {
    key: PreviewKey,
    generation: u64,
    result: Result<(Vec<egui::ColorImage>, f32), String>,
}

impl FramePreviews {
    pub fn new(assets_dir: PathBuf) -> Self {
        FramePreviews { assets_dir, ..Default::default() }
    }

    /// Called once per canvas frame with the app's revision.
    pub fn begin_frame(&mut self, revision: u64) {
        self.revision = revision;
        self.playing_now = 0;
        self.entries.retain(|_, entry| entry.last_used.elapsed() < EVICT_AFTER);
    }

    /// The app's revision this frame, for other previews that version their pictures by it (space cards).
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The picture a preview card shows now, asking the worker for it when it is missing or stale.
    pub fn frame(&mut self, ctx: &egui::Context, request: &PreviewRequest<'_>) -> PreviewFrame {
        self.receive(ctx);
        let key = request.key;
        if request.source.item(key.frame).is_none() {
            return PreviewFrame::Missing("The frame was deleted".into());
        }
        let side = side_for(request.display_px);
        let revision = self.revision;
        let composition = request.source.timeline.composition(key.frame);
        let entry = self.entries.entry(key).or_insert_with(Entry::empty);
        entry.last_used = Instant::now();
        let mut is_stale = entry.generation == 0;
        if entry.checked_at != revision {
            entry.checked_at = revision;
            let seen = fingerprint(request.source, key.frame);
            is_stale |= seen != entry.fingerprint;
            entry.fingerprint = seen;
        }
        let job = if is_stale || side > entry.side {
            entry.generation += 1;
            entry.side = side.max(entry.side);
            entry.composition = composition.cloned();
            Some(Job {
                key,
                generation: entry.generation,
                doc: request.source.clone(),
                side: entry.side,
                frame_count: loop_frames(composition),
                assets: self.assets_dir.clone(),
            })
        } else {
            None
        };
        if let Some(job) = job {
            self.send(ctx, job);
        }
        let Some(entry) = self.entries.get(&key) else { return PreviewFrame::Loading };
        if let Some(failure) = &entry.failure {
            return PreviewFrame::Missing(failure.clone());
        }
        if entry.frames.is_empty() {
            return PreviewFrame::Loading;
        }
        let may_play = request.wants_play && (request.is_hovered || self.playing_now < MAX_PLAYING);
        let index = match (&entry.composition, may_play && entry.frames.len() > 1) {
            (Some(composition), true) => {
                self.playing_now += 1;
                let elapsed_ms = (ctx.input(|input| input.time) * 1_000.0) as f32;
                let time_ms = composition.time_at(elapsed_ms);
                ctx.request_repaint_after(Duration::from_secs_f32(entry.frame_ms / 1_000.0));
                ((time_ms / entry.frame_ms) as usize).min(entry.frames.len() - 1)
            }
            _ => still_index(entry.composition.as_ref(), entry.frame_ms, entry.frames.len()),
        };
        PreviewFrame::Ready { texture: entry.frames[index].id(), size: entry.size }
    }

    fn send(&mut self, ctx: &egui::Context, job: Job) {
        let worker = self.worker.get_or_insert_with(|| start_worker(ctx.clone()));
        if worker.jobs.send(job).is_err() {
            // The worker is gone (it panicked); the next request starts another.
            self.worker = None;
        }
    }

    /// Uploads what the worker finished.
    fn receive(&mut self, ctx: &egui::Context) {
        let Some(worker) = &self.worker else { return };
        while let Ok(done) = worker.done.try_recv() {
            let Some(entry) = self.entries.get_mut(&done.key) else { continue };
            if entry.generation != done.generation {
                continue;
            }
            match done.result {
                Ok((images, frame_ms)) => {
                    entry.failure = None;
                    entry.size = images.first().map_or(egui::Vec2::ZERO, |image| {
                        egui::vec2(image.size[0] as f32, image.size[1] as f32)
                    });
                    entry.frames = images
                        .into_iter()
                        .enumerate()
                        .map(|(index, image)| {
                            let name = format!("frame-preview-{}-{}-{index}", done.key.board, done.key.frame);
                            ctx.load_texture(name, image, egui::TextureOptions::LINEAR)
                        })
                        .collect();
                    entry.frame_ms = frame_ms;
                }
                Err(error) => entry.failure = Some(error),
            }
        }
    }
}

impl Entry {
    fn empty() -> Self {
        Entry {
            fingerprint: 0,
            checked_at: u64::MAX,
            side: 0,
            generation: 0,
            frames: Vec::new(),
            size: egui::Vec2::ZERO,
            composition: None,
            frame_ms: 1_000.0 / PREVIEW_FPS,
            failure: None,
            last_used: Instant::now(),
        }
    }
}

/// The decode side for a card covering `display_px`: 128, 256 or 384.
fn side_for(display_px: f32) -> u32 {
    let mut side = MIN_SIDE;
    while (side as f32) < display_px && side < MAX_SIDE {
        side *= 2;
    }
    side.min(MAX_SIDE)
}

/// The frame a preview shows when it isn't playing: the composition's poster frame (MO1.4), the first frame of a
/// still. `frame_count` is at least 1.
fn still_index(composition: Option<&Composition>, frame_ms: f32, frame_count: usize) -> usize {
    let Some(composition) = composition else { return 0 };
    let index = (composition.poster_time() / frame_ms.max(f32::EPSILON)).round() as usize;
    index.min(frame_count.saturating_sub(1))
}

/// Frames a preview loop holds: one for a still frame, else the composition at [`PREVIEW_FPS`] up to
/// [`MAX_FRAMES`].
fn loop_frames(composition: Option<&Composition>) -> usize {
    let Some(composition) = composition else { return 1 };
    let count = (composition.duration_ms / 1_000.0 * PREVIEW_FPS).round() as usize;
    count.clamp(1, MAX_FRAMES)
}

/// A hash of what a frame's preview shows: the board's items and the frame's composition. Taken only when the
/// app's revision moved, so its cost (serializing the board) is paid on a change, not per frame.
fn fingerprint(doc: &Document, frame: Id) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let items = serde_json::to_vec(&doc.items).unwrap_or_default();
    items.hash(&mut hasher);
    let composition = serde_json::to_vec(&doc.timeline.composition(frame)).unwrap_or_default();
    composition.hash(&mut hasher);
    hasher.finish().max(1)
}

fn start_worker(ctx: egui::Context) -> Worker {
    let (jobs, inbox) = mpsc::channel::<Job>();
    let (report, done) = mpsc::channel::<Done>();
    let spawned = std::thread::Builder::new().name("fc-frame-previews".to_owned()).spawn(move || {
        while let Ok(mut job) = inbox.recv() {
            // A newer request for the same preview replaces the older ones still waiting.
            while let Ok(newer) = inbox.try_recv() {
                job = newer;
            }
            let result = render(&job);
            if report.send(Done { key: job.key, generation: job.generation, result }).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    });
    if spawned.is_err() {
        eprintln!("frame previews: could not start the render thread");
    }
    Worker { jobs, done }
}

/// Renders a preview's frames: the frame's box, posed at each instant of its loop.
fn render(job: &Job) -> Result<(Vec<egui::ColorImage>, f32), String> {
    let frame = job.doc.item(job.key.frame).ok_or("The frame was deleted")?;
    let area = frame.transform.aabb();
    let size = area.max - area.min;
    let longest = size.x.max(size.y).max(1.0);
    let width = ((size.x / longest) * job.side as f32).round().max(1.0) as u32;
    let height = ((size.y / longest) * job.side as f32).round().max(1.0) as u32;
    let composition = job.doc.timeline.composition(job.key.frame).cloned();
    let background = composition.as_ref().and_then(|composition| composition.background);
    let mattes = composition
        .as_ref()
        .map(|composition| fc_core::motion::evaluate::mattes(&job.doc, composition))
        .unwrap_or_default();
    let framing = fc_core::export::svg::Framing { area: Some(area), background, mattes };
    let read_asset = |id: &str| std::fs::read(fc_core::assets::asset_path(&job.assets, id)).ok();
    let mut posed = PosedBoard::default();
    let duration_ms = composition.as_ref().map_or(0.0, |composition| composition.duration_ms);
    let frame_ms = duration_ms / job.frame_count as f32;
    let mut images = Vec::with_capacity(job.frame_count);
    for index in 0..job.frame_count {
        let doc = match &composition {
            Some(composition) => {
                posed.pose_at(&job.doc, 0, composition, index as f32 * frame_ms);
                &posed.doc
            }
            None => &job.doc,
        };
        let export = fc_core::export::svg::export_framed(doc, &[job.key.frame], &read_asset, framing.clone())
            .map_err(|error| error.to_string())?;
        let pixmap = fc_render::raster::pixels(&export.svg, export.size, width, height)?;
        let pixels: Vec<egui::Color32> = pixmap
            .pixels()
            .iter()
            .map(|pixel| egui::Color32::from_rgba_premultiplied(pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()))
            .collect();
        images.push(egui::ColorImage::new([width as usize, height as usize], pixels));
    }
    Ok((images, frame_ms.max(1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preview_that_isnt_playing_shows_the_poster_frame() {
        let mut composition = Composition::new(1, "Intro".into());
        assert_eq!(still_index(Some(&composition), 100.0, 20), 0, "the start by default");
        composition.poster_ms = 1_500.0;
        assert_eq!(still_index(Some(&composition), 100.0, 20), 15);
        composition.poster_ms = 5_000.0;
        assert_eq!(still_index(Some(&composition), 100.0, 20), 19, "clamped into the loop");
        assert_eq!(still_index(None, 100.0, 1), 0, "a still frame");
    }
}
