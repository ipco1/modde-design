//! Pictures for the frame preview cards Send to Draft puts on a Draft board (spec MO28, `ItemKind::FramePreview`):
//! the frame rendered with `fc_render` (the same pixels an export makes) on one worker thread, at the size the card
//! covers on screen, and for a composition a loop of frames the card plays.
//!
//! Budgets, as for videos (`media/mod.rs`): one worker; at most [`MAX_PLAYING`] previews animate at once (the
//! others show their still); a loop holds at most [`MAX_FRAMES`] frames at [`PREVIEW_FPS`] and no side over
//! [`MAX_SIDE`]; previews not drawn for [`EVICT_AFTER`] are dropped. A preview renders again when its frame or its
//! composition changes (checked only when the app's revision moves) or when the card grows past its size bucket.
//!
//! **The still and the loop are separate pictures.** Every preview has a still, one render. The loop (up to
//! [`MAX_FRAMES`] renders) is made only for a preview that is about to play, so a browser of a hundred frames costs
//! a hundred renders, not four thousand. The still is the frame as designed, or the instant the composition's
//! poster frame names (`poster_ms`, MO1.4): at time 0 an intro that fades in is an empty frame, and a thumbnail of
//! that is a grey box.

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
    /// The picture shown while the preview isn't playing.
    still: Option<egui::TextureHandle>,
    /// The loop, when it was asked for (`has_loop`) and has come back.
    frames: Vec<egui::TextureHandle>,
    /// Whether the job in flight, or the last one that finished, includes the loop.
    has_loop: bool,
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
    /// Render the loop too, not only the still.
    with_loop: bool,
    assets: PathBuf,
}

struct Done {
    key: PreviewKey,
    generation: u64,
    result: Result<Rendered, String>,
}

/// What the worker made for one job.
struct Rendered {
    still: egui::ColorImage,
    /// The loop's frames; empty when the job didn't ask for the loop or the frame isn't a composition.
    frames: Vec<egui::ColorImage>,
    frame_ms: f32,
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
        let may_play = composition.is_some() && request.wants_play && (request.is_hovered || self.playing_now < MAX_PLAYING);
        // The slot is taken when the preview is asked to play, not when its loop arrives: a board of forty cards
        // would otherwise start forty loops before the first one is counted.
        self.playing_now += usize::from(may_play);
        let entry = self.entries.entry(key).or_insert_with(Entry::empty);
        entry.last_used = Instant::now();
        let mut is_stale = entry.generation == 0;
        if entry.checked_at != revision {
            entry.checked_at = revision;
            let seen = fingerprint(request.source, key.frame);
            is_stale |= seen != entry.fingerprint;
            entry.fingerprint = seen;
        }
        let needs_loop = may_play && !entry.has_loop;
        let job = if is_stale || side > entry.side || needs_loop {
            entry.generation += 1;
            entry.side = side.max(entry.side);
            entry.composition = composition.cloned();
            entry.has_loop = may_play;
            Some(Job {
                key,
                generation: entry.generation,
                doc: request.source.clone(),
                side: entry.side,
                with_loop: may_play,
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
        let loop_composition = entry.composition.as_ref().filter(|_| may_play && entry.frames.len() > 1);
        if let Some(composition) = loop_composition {
            let elapsed_ms = (ctx.input(|input| input.time) * 1_000.0) as f32;
            let time_ms = composition.time_at(elapsed_ms);
            ctx.request_repaint_after(Duration::from_secs_f32(entry.frame_ms / 1_000.0));
            let index = ((time_ms / entry.frame_ms) as usize).min(entry.frames.len() - 1);
            return PreviewFrame::Ready { texture: entry.frames[index].id(), size: entry.size };
        }
        match &entry.still {
            Some(still) => PreviewFrame::Ready { texture: still.id(), size: entry.size },
            None => PreviewFrame::Loading,
        }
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
                Ok(rendered) => {
                    entry.failure = None;
                    entry.size = egui::vec2(rendered.still.size[0] as f32, rendered.still.size[1] as f32);
                    let name = format!("frame-preview-{}-{}", done.key.board, done.key.frame);
                    entry.still = Some(ctx.load_texture(format!("{name}-still"), rendered.still, egui::TextureOptions::LINEAR));
                    entry.frames = rendered
                        .frames
                        .into_iter()
                        .enumerate()
                        .map(|(index, image)| ctx.load_texture(format!("{name}-{index}"), image, egui::TextureOptions::LINEAR))
                        .collect();
                    entry.frame_ms = rendered.frame_ms;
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
            still: None,
            frames: Vec::new(),
            has_loop: false,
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

/// The instant a composition's still is posed at, `None` for the frame as designed.
// ponytail: `poster_ms` has no "unset", so 0 (the default) means "the design as drawn", never the instant 0: an intro
// that fades in is empty there. To pose the still at exactly 0, set 1 ms. `poster_ms: Option<f32>` in fc-core is the
// real fix (request for the lead).
fn poster_ms(composition: Option<&Composition>) -> Option<f32> {
    composition.map(Composition::poster_time).filter(|time_ms| *time_ms > 0.0)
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
        while let Ok(first) = inbox.recv() {
            // A newer request for a preview replaces its older one still waiting; the other previews' jobs keep
            // their turn (a board of a hundred frames asks for a hundred stills at once).
            let mut queue = vec![first];
            while let Ok(next) = inbox.try_recv() {
                queue.retain(|queued| queued.key != next.key);
                queue.push(next);
            }
            for job in queue {
                let result = render(&job);
                if report.send(Done { key: job.key, generation: job.generation, result }).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        }
    });
    if spawned.is_err() {
        eprintln!("frame previews: could not start the render thread");
    }
    Worker { jobs, done }
}

/// Renders a preview: the still, and the frame's box posed at each instant of its loop when the job asks.
fn render(job: &Job) -> Result<Rendered, String> {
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
    let keeps_transparency = composition
        .as_ref()
        .map(|composition| fc_core::motion::evaluate::keeps_transparency(&job.doc, composition))
        .unwrap_or_default();
    let framing = fc_core::export::svg::Framing { area: Some(area), background, mattes, keeps_transparency };
    let read_asset = |id: &str| std::fs::read(fc_core::assets::asset_path(&job.assets, id)).ok();
    let draw = |doc: &fc_core::Document| -> Result<egui::ColorImage, String> {
        let export = fc_core::export::svg::export_framed(doc, &[job.key.frame], &read_asset, framing.clone())
            .map_err(|error| error.to_string())?;
        let pixmap = fc_render::raster::pixels(&export.svg, export.size, width, height)?;
        let pixels: Vec<egui::Color32> = pixmap
            .pixels()
            .iter()
            .map(|pixel| egui::Color32::from_rgba_premultiplied(pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()))
            .collect();
        Ok(egui::ColorImage::new([width as usize, height as usize], pixels))
    };
    let mut posed = PosedBoard::default();
    let still = match (&composition, poster_ms(composition.as_ref())) {
        (Some(composition), Some(at_ms)) => {
            posed.pose_at(&job.doc, 0, composition, at_ms);
            draw(&posed.doc)?
        }
        _ => draw(&job.doc)?,
    };
    let frame_count = loop_frames(composition.as_ref());
    let duration_ms = composition.as_ref().map_or(0.0, |composition| composition.duration_ms);
    let frame_ms = duration_ms / frame_count as f32;
    let mut frames = Vec::new();
    if let Some(composition) = composition.as_ref().filter(|_| job.with_loop) {
        frames.reserve(frame_count);
        for index in 0..frame_count {
            posed.pose_at(&job.doc, 0, composition, index as f32 * frame_ms);
            frames.push(draw(&posed.doc)?);
        }
    }
    Ok(Rendered { still, frames, frame_ms: frame_ms.max(1.0) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::author::{Author, Stamp};
    use fc_core::command;
    use fc_core::design_tree::{DesignApply, DesignCommand};
    use fc_core::motion::{MotionApply, MotionCommand};
    use fc_core::{Command, Workspace};
    use serde_json::json;

    #[test]
    fn a_preview_that_isnt_playing_shows_the_design_unless_a_poster_was_set() {
        let mut composition = Composition::new(1, "Intro".into());
        composition.duration_ms = 2_000.0;
        assert_eq!(poster_ms(Some(&composition)), None, "the design as drawn by default");
        composition.poster_ms = 1_500.0;
        assert_eq!(poster_ms(Some(&composition)), Some(1_500.0));
        composition.poster_ms = 5_000.0;
        assert_eq!(poster_ms(Some(&composition)), Some(2_000.0), "clamped into the composition");
        assert_eq!(poster_ms(None), None, "a still frame");
    }

    /// A 100 × 100 white frame with a red 50 × 50 square in the middle that fades in over half a second.
    fn fading_in() -> Job {
        let stamp = Stamp { by: Author::User, at_ms: 0 };
        let mut ws = Workspace::default();
        let board = ws.add_project("Preview");
        let design = json!({ "board": board, "ops": [{ "op": "insert", "node": { "type": "frame", "key": "screen",
            "width": 100, "height": 100, "fill": "#FFFFFF", "children": [
                { "type": "rect", "key": "square", "x": 25, "y": 25, "width": 50, "height": 50, "fill": "#FF0000" }] } }] });
        let apply: DesignApply = serde_json::from_value(design).unwrap();
        let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp).unwrap();
        let motion = json!({ "board": board, "ops": [
            { "op": "composition_create", "frame": "@screen" },
            { "op": "keys_set", "nodes": ["@square"], "property": "opacity", "keys": [
                { "time_ms": 0, "value": 0 }, { "time_ms": 500, "value": 1 }] }] });
        let apply: MotionApply = serde_json::from_value(motion).unwrap();
        command::apply(&mut ws, &Command::Motion(MotionCommand::Apply(apply)), &stamp).unwrap();
        let doc = ws.board(board).unwrap().doc.clone();
        let frame = outcome.names["screen"];
        Job { key: PreviewKey { board, frame }, generation: 1, doc, side: 64, with_loop: false, assets: PathBuf::new() }
    }

    fn middle(image: &egui::ColorImage) -> egui::Color32 {
        image.pixels[(image.size[1] / 2) * image.size[0] + image.size[0] / 2]
    }

    #[test]
    fn the_still_of_an_intro_that_fades_in_shows_the_frame_not_its_empty_first_instant() {
        let mut job = fading_in();
        let rendered = render(&job).unwrap();
        assert!(rendered.frames.is_empty(), "the still alone costs one render");
        assert!(middle(&rendered.still).r() > 200 && middle(&rendered.still).g() < 60, "the red square is there");

        job.with_loop = true;
        let rendered = render(&job).unwrap();
        assert!(rendered.frames.len() > 1, "the loop is rendered when it is asked for");
        let first = middle(&rendered.frames[0]);
        assert!(first.g() > 200, "at 0 ms the square hasn't faded in: the loop starts on the white frame");
        assert!(middle(rendered.frames.last().unwrap()).g() < 60, "and ends on the red square");
    }
}
