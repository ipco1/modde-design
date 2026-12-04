//! Background blur on the canvas (D7.5): a frosted shape shows a blurred picture of what is behind it. egui can't
//! read back what it has drawn, so the picture is made the way the export makes it (`fc_core::export::svg::glass`:
//! the items behind the shape, blurred, clipped to its outline) and drawn by `fc_render`, then shown as one
//! texture over the shape's box.
//!
//! Budgets: one worker thread; a picture is rendered at the size the shape covers on screen (128, 256 or 512 px on
//! its longest side), not at the world size; a picture is made again only when what is behind the shape or the shape
//! itself changed (checked only when the app's revision moves, by a hash of the items behind it) or when the shape
//! grows past its size bucket, and the old picture stays until the new one is ready; pictures not drawn for
//! [`EVICT_AFTER`] are dropped. Nothing is read or decoded on the UI thread: it only picks the items behind the
//! shape (a copy of the ones that reach it).
//!
//! Layer blur and blend modes (D7.4, D9.2) are pictures of the same kind made by the same sort of worker
//! (`glass/layers.rs`); [`Glasses`] holds that cache as `layers` so the app's one per-frame call reaches both.

pub mod layers;

use eframe::egui;
use fc_core::export::svg::glass::{self, Glass};
use fc_core::{Aabb, BoardId, Document, Id, Item};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

/// Smallest and largest side of a picture (px).
const MIN_SIDE: u32 = 128;
const MAX_SIDE: u32 = 512;
/// Pictures not drawn for this long are dropped.
const EVICT_AFTER: Duration = Duration::from_secs(10);

/// What a frosted shape shows under itself.
pub enum GlassFrame {
    /// The picture is being made; the shape draws without it for now.
    Loading,
    Ready { texture: egui::TextureId, bounds: Aabb },
    /// Nothing to show: the shape has no blur, no outline, or nothing behind it.
    Nothing,
}

/// One frosted shape of one board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
    board: BoardId,
    item: Id,
}

/// What a shape asks for this frame.
pub struct GlassRequest<'a> {
    pub board: BoardId,
    /// The board's content (`app.doc`).
    pub doc: &'a Document,
    pub item: &'a Item,
    /// The longest side the shape covers on screen (physical pixels).
    pub display_px: f32,
}

#[derive(Default)]
pub struct Glasses {
    entries: HashMap<Key, Entry>,
    worker: Option<Worker>,
    /// The app's revision this frame; a picture looks at its source again only when it moves.
    revision: u64,
    /// The board's frame and group containment at one revision, shared by every shape asked about at it.
    parents: Option<((BoardId, u64), HashMap<Id, Id>)>,
    assets_dir: PathBuf,
    /// Layer blur and blend pictures (D7.4, D9.2).
    pub layers: layers::LayerFx,
}

struct Entry {
    /// What the picture was made from (see [`fingerprint`]).
    fingerprint: u64,
    /// The revision the fingerprint was taken at.
    checked_at: u64,
    side: u32,
    generation: u64,
    /// Whether the shape has something behind it to blur.
    has_glass: bool,
    texture: Option<(egui::TextureHandle, Aabb)>,
    last_used: Instant,
}

struct Worker {
    jobs: Sender<Job>,
    done: Receiver<Done>,
}

struct Job {
    key: Key,
    generation: u64,
    glass: Glass,
    side: u32,
    assets: PathBuf,
}

struct Done {
    key: Key,
    generation: u64,
    result: Result<Option<(egui::ColorImage, Aabb)>, String>,
}

impl Glasses {
    pub fn new(assets_dir: PathBuf) -> Self {
        Glasses { layers: layers::LayerFx::new(assets_dir.clone()), assets_dir, ..Default::default() }
    }

    /// Called once per frame with the app's revision.
    pub fn begin_frame(&mut self, revision: u64) {
        self.revision = revision;
        self.entries.retain(|_, entry| entry.last_used.elapsed() < EVICT_AFTER);
        self.layers.begin_frame(revision);
    }

    /// The picture under a frosted shape now, asking the worker for a new one when it is missing or stale.
    pub fn frame(&mut self, ctx: &egui::Context, request: &GlassRequest<'_>) -> GlassFrame {
        self.receive(ctx);
        let key = Key { board: request.board, item: request.item.id };
        let side = side_for(request.display_px);
        let revision = self.revision;
        let needs_look = self
            .entries
            .get(&key)
            .is_none_or(|entry| entry.checked_at != revision || side > entry.side || entry.generation == 0);
        if needs_look {
            let glass = {
                let parents = self.parents_at(request.board, request.doc);
                glass::behind(request.doc, parents, request.item, &|_| true)
            };
            let job = self.look(key, side, glass);
            if let Some(job) = job {
                self.send(ctx, job);
            }
        }
        let Some(entry) = self.entries.get_mut(&key) else { return GlassFrame::Nothing };
        entry.last_used = Instant::now();
        match (&entry.texture, entry.has_glass) {
            (Some((texture, bounds)), true) => GlassFrame::Ready { texture: texture.id(), bounds: *bounds },
            (None, true) => GlassFrame::Loading,
            (_, false) => GlassFrame::Nothing,
        }
    }

    /// Notes what the shape's picture would be made from; the job to make it when that changed.
    fn look(&mut self, key: Key, side: u32, glass: Option<Glass>) -> Option<Job> {
        let revision = self.revision;
        let entry = self.entries.entry(key).or_insert_with(Entry::empty);
        let is_first_look = entry.generation == 0;
        entry.checked_at = revision;
        entry.last_used = Instant::now();
        let glass = glass.filter(|glass| !glass.behind.items.is_empty());
        entry.has_glass = glass.is_some();
        let Some(glass) = glass else {
            entry.fingerprint = 0;
            entry.texture = None;
            entry.generation += 1;
            return None;
        };
        let seen = fingerprint(&glass);
        let is_grown = side > entry.side;
        if seen == entry.fingerprint && !is_grown && !is_first_look {
            return None;
        }
        entry.fingerprint = seen;
        entry.side = entry.side.max(side);
        entry.generation += 1;
        Some(Job { key, generation: entry.generation, glass, side: entry.side, assets: self.assets_dir.clone() })
    }

    fn parents_at(&mut self, board: BoardId, doc: &Document) -> &HashMap<Id, Id> {
        let at = (board, self.revision);
        if self.parents.as_ref().is_none_or(|(known, _)| *known != at) {
            self.parents = Some((at, fc_core::export::svg::drawing_parents(doc)));
        }
        &self.parents.as_ref().expect("set above").1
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
                Ok(Some((image, bounds))) => {
                    let name = format!("glass-{}-{}", done.key.board, done.key.item);
                    entry.texture = Some((ctx.load_texture(name, image, egui::TextureOptions::LINEAR), bounds));
                }
                Ok(None) => {
                    entry.has_glass = false;
                    entry.texture = None;
                }
                Err(error) => {
                    eprintln!("background blur: {error}");
                    entry.has_glass = false;
                }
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
            has_glass: false,
            texture: None,
            last_used: Instant::now(),
        }
    }
}

/// The side for a shape covering `display_px`: 128, 256 or 512.
fn side_for(display_px: f32) -> u32 {
    let mut side = MIN_SIDE;
    while (side as f32) < display_px && side < MAX_SIDE {
        side *= 2;
    }
    side.min(MAX_SIDE)
}

/// A hash of what a picture shows: the shape and the items behind it. Taken only when the app's revision moved.
fn fingerprint(glass: &Glass) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_vec(&glass.item).unwrap_or_default().hash(&mut hasher);
    serde_json::to_vec(&glass.behind.items).unwrap_or_default().hash(&mut hasher);
    hasher.finish().max(1)
}

fn start_worker(ctx: egui::Context) -> Worker {
    let (jobs, inbox) = mpsc::channel::<Job>();
    let (report, done) = mpsc::channel::<Done>();
    let spawned = std::thread::Builder::new().name("fc-glass".to_owned()).spawn(move || {
        while let Ok(first) = inbox.recv() {
            // A newer request for the same shape replaces the older one still waiting; the others all run.
            let mut waiting: HashMap<Key, Job> = HashMap::from([(first.key, first)]);
            while let Ok(next) = inbox.try_recv() {
                waiting.insert(next.key, next);
            }
            for job in waiting.into_values() {
                let result = render(&job);
                if report.send(Done { key: job.key, generation: job.generation, result }).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        }
    });
    if spawned.is_err() {
        eprintln!("background blur: could not start the render thread");
    }
    Worker { jobs, done }
}

/// Renders a shape's picture: its box at `side` pixels on the longest side. `None` when it has no glass layer.
fn render(job: &Job) -> Result<Option<(egui::ColorImage, Aabb)>, String> {
    let read_asset = |id: &str| std::fs::read(fc_core::assets::asset_path(&job.assets, id)).ok();
    let Some(picture) = job.glass.picture(&read_asset) else { return Ok(None) };
    let size = picture.bounds.max - picture.bounds.min;
    let longest = size.x.max(size.y).max(1.0);
    let width = ((size.x / longest) * job.side as f32).round().max(1.0) as u32;
    let height = ((size.y / longest) * job.side as f32).round().max(1.0) as u32;
    let pixmap = fc_render::raster::pixels(&picture.svg, size, width, height)?;
    let pixels: Vec<egui::Color32> = pixmap
        .pixels()
        .iter()
        .map(|pixel| egui::Color32::from_rgba_premultiplied(pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()))
        .collect();
    let image = egui::ColorImage::new([width as usize, height as usize], pixels);
    Ok(Some((image, picture.bounds)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::{ItemKind, Rgba, v2};
    use fc_core::paint::{Effect, EffectKind, Paint};

    /// A red rectangle with a frosted one over its right half.
    fn board() -> (Document, Id) {
        let mut doc = Document::default();
        let backdrop = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(200.0, 100.0));
        doc.item_mut(backdrop).unwrap().style.fill = Rgba::rgb(255, 0, 0);
        let glass = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(50.0, 0.0), v2(100.0, 60.0));
        let blur = Effect { kind: EffectKind::BackgroundBlur { radius: 8.0 }, is_visible: true };
        doc.item_mut(glass).unwrap().paint = Some(Paint { effects: vec![blur], ..Paint::default() });
        (doc, glass)
    }

    #[test]
    fn a_picture_is_asked_for_once_and_again_only_when_what_is_behind_changes_or_the_shape_grows() {
        let (mut doc, glass) = board();
        let mut glasses = Glasses::new(PathBuf::new());
        let key = Key { board: 1, item: glass };
        let item = doc.item(glass).unwrap().clone();
        let ask = |glasses: &mut Glasses, doc: &Document, item: &Item, side: u32| {
            glasses.revision += 1;
            let parents = fc_core::export::svg::drawing_parents(doc);
            let found = glass::behind(doc, &parents, item, &|_| true);
            glasses.look(key, side, found)
        };
        let first = ask(&mut glasses, &doc, &item, 128).expect("the first look makes a job");
        assert_eq!((first.generation, first.side, first.glass.behind.items.len()), (1, 128, 1));
        assert!(ask(&mut glasses, &doc, &item, 128).is_none(), "nothing changed");
        assert!(ask(&mut glasses, &doc, &item, 256).is_some(), "the shape grew past its bucket");
        let backdrop = doc.items[0].id;
        doc.item_mut(backdrop).unwrap().style.fill = Rgba::rgb(0, 0, 255);
        assert!(ask(&mut glasses, &doc, &item, 256).is_some(), "what is behind it changed");
        doc.items.remove(0);
        assert!(ask(&mut glasses, &doc, &item, 256).is_none(), "nothing behind: nothing to render");
        assert!(!glasses.entries[&key].has_glass);
    }

    #[test]
    fn a_picture_renders_the_blurred_backdrop_clipped_to_the_shape() {
        let (doc, glass) = board();
        let parents = fc_core::export::svg::drawing_parents(&doc);
        let found = glass::behind(&doc, &parents, doc.item(glass).unwrap(), &|_| true).unwrap();
        let key = Key { board: 1, item: glass };
        let job = Job { key, generation: 1, glass: found, side: 128, assets: PathBuf::new() };
        let (image, bounds) = render(&job).unwrap().expect("a picture");
        assert_eq!((bounds.min, bounds.max), (v2(0.0, -30.0), v2(100.0, 30.0)));
        assert_eq!(image.size, [128, 77]);
        let middle = image.pixels[image.size[0] * image.size[1] / 2 + image.size[0] / 2];
        assert!(middle.r() > 240 && middle.g() < 16 && middle.a() == 255, "red behind the middle: {middle:?}");
    }

    #[test]
    fn the_side_follows_the_size_on_screen_up_to_a_limit() {
        assert_eq!([side_for(10.0), side_for(200.0), side_for(400.0), side_for(5_000.0)], [128, 256, 512, 512]);
    }
}
