//! Layer blur and blend modes on the canvas (D7.4, D9.2, D9.5). egui can't blur a shape or read back what is under it,
//! so the picture is made the way the export makes it (`fc_core::export::svg::layer`), drawn by `fc_render` on a
//! worker thread, and shown as one texture where the layer is. Same shape as background blur (`../glass.rs`), whose
//! [`Glasses`](super::Glasses) holds this cache so the app's per-frame call reaches it.
//!
//! - **Blur**: the layer alone at rest, in its own space. The texture is drawn through the item's current transform,
//!   so dragging, rotating or fading a blurred layer makes no new picture; only a change to what it looks like does.
//! - **Blend**: the backdrop (what is behind the layer and reaches it) is drawn without and with the layer; the
//!   texture is what the layer adds over the backdrop (`backdrop_delta`), so laid over the canvas it gives the
//!   exact blended pixels, and the layer's normal drawing is skipped. A blend picture is placed in the world, so it is
//!   drawn only while the layer is where it was made for; while it moves the layer draws plainly.
//!
//! Budgets: one worker thread (latest request for an item wins); a picture is made at the size the layer covers on
//! screen (64 to 2048 px on its longest side, doubling), grows when the layer is zoomed past its bucket, never
//! shrinks while kept; the old picture stays until the new one is ready. A picture is made again only when what it
//! shows changed (a hash taken when the app's revision moved). **Memory:** textures are RGBA, at most
//! [`MAX_BYTES`] (128 MiB) in all: pictures not drawn for [`EVICT_AFTER`] are dropped; over budget, the least recently
//! drawn picture that was not drawn last frame goes first; a new picture that would still not fit is not uploaded
//! and its layer draws plainly. One 2048 px picture is 16 MiB, one at 512 px is 1 MiB. The UI thread only picks the
//! items behind a blended layer (indices, no copies) and hashes them.

use eframe::egui;
use fc_core::export::svg::layer::{self, Blend, Pass};
use fc_core::{Aabb, BoardId, Document, Id, Item, Transform, V2, v2};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

/// Smallest and largest side of a picture (px).
const MIN_SIDE: u32 = 64;
const MAX_SIDE: u32 = 2_048;
/// All the pictures' texture memory (bytes).
pub const MAX_BYTES: usize = 128 * 1024 * 1024;
/// Pictures not drawn for this long are dropped.
const EVICT_AFTER: Duration = Duration::from_secs(10);

/// What a blurred or blended layer shows.
pub enum LayerFrame {
    /// Draw the picture: four world corners (top left, top right, bottom right, bottom left), and its opacity.
    Ready { texture: egui::TextureId, corners: [V2; 4], opacity: f32 },
    /// The picture is being made (or is for another place); the layer draws plainly for now.
    Loading,
    /// Nothing to add: no blur or blend, nothing behind a blended layer, or it can't be drawn as SVG.
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
    board: BoardId,
    item: Id,
}

/// What a layer asks for this frame.
pub struct LayerRequest<'a> {
    pub board: BoardId,
    /// The board's content (`app.doc`).
    pub doc: &'a Document,
    pub item: &'a Item,
    /// The item's transform now (it may be animated: Motion poses it).
    pub transform: &'a Transform,
    /// The item's opacity now.
    pub opacity: f32,
    /// The longest side the layer covers on screen (physical pixels).
    pub display_px: f32,
}

#[derive(Default)]
pub struct LayerFx {
    entries: HashMap<Key, Entry>,
    worker: Option<Worker>,
    revision: u64,
    frame_number: u64,
    /// The board's frame and group containment at one revision, shared by every blended layer asked about at it.
    parents: Option<((BoardId, u64), HashMap<Id, Id>)>,
    assets_dir: PathBuf,
}

/// Where a finished picture goes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    /// Blur: the layer's box plus room for the blur, centred on the item, `size` world units, drawn with the item's
    /// transform.
    Local { size: V2 },
    /// Blend: this world box, drawn where it was made.
    World(Aabb),
}

struct Made {
    texture: egui::TextureHandle,
    place: Place,
    bytes: usize,
}

struct Entry {
    /// What the picture was made from (see [`blur_fingerprint`], [`blend_fingerprint`]).
    fingerprint: u64,
    /// The revision the fingerprint was taken at.
    checked_at: u64,
    side: u32,
    generation: u64,
    /// Whether there is something to draw (a picture is being made or is ready).
    has_layer: bool,
    made: Option<Made>,
    last_used: Instant,
    last_frame: u64,
}

struct Worker {
    jobs: Sender<Job>,
    done: Receiver<Done>,
}

enum Work {
    Blur(Box<Item>),
    Blend(Box<Blend>),
}

struct Job {
    key: Key,
    generation: u64,
    work: Work,
    side: u32,
    assets: PathBuf,
}

struct Done {
    key: Key,
    generation: u64,
    result: Result<Option<(egui::ColorImage, Place)>, String>,
}

impl LayerFx {
    pub fn new(assets_dir: PathBuf) -> Self {
        LayerFx { assets_dir, ..Default::default() }
    }

    /// Called once per frame with the app's revision: drops old pictures, and the least used ones when over budget.
    pub fn begin_frame(&mut self, revision: u64) {
        self.revision = revision;
        self.frame_number += 1;
        self.entries.retain(|_, entry| entry.last_used.elapsed() < EVICT_AFTER);
        let mut total = self.bytes();
        if total <= MAX_BYTES {
            return;
        }
        let previous = self.frame_number - 1;
        let mut idle: Vec<(Key, Instant)> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.made.is_some() && entry.last_frame < previous)
            .map(|(key, entry)| (*key, entry.last_used))
            .collect();
        idle.sort_by_key(|(_, last_used)| *last_used);
        for (key, _) in idle {
            if total <= MAX_BYTES {
                break;
            }
            if let Some(entry) = self.entries.remove(&key) {
                total -= entry.made.map_or(0, |made| made.bytes);
            }
        }
    }

    fn bytes(&self) -> usize {
        self.entries.values().filter_map(|entry| entry.made.as_ref()).map(|made| made.bytes).sum()
    }

    /// The picture for a layer now, asking the worker for a new one when it is missing or stale.
    pub fn frame(&mut self, ctx: &egui::Context, request: &LayerRequest<'_>) -> LayerFrame {
        self.receive(ctx);
        let Some(pass) = layer::pass_of(request.item) else { return LayerFrame::Nothing };
        let key = Key { board: request.board, item: request.item.id };
        let side = side_for(request.display_px);
        let revision = self.revision;
        let needs_look = self
            .entries
            .get(&key)
            .is_none_or(|entry| entry.checked_at != revision || side > entry.side || entry.generation == 0);
        if needs_look {
            let job = self.plan(key, side, pass, request);
            if let Some(job) = job {
                self.send(ctx, job);
            }
        }
        let frame_number = self.frame_number;
        let Some(entry) = self.entries.get_mut(&key) else { return LayerFrame::Nothing };
        entry.last_used = Instant::now();
        entry.last_frame = frame_number;
        match (&entry.made, entry.has_layer) {
            (Some(made), true) => made.frame(request),
            (None, true) => LayerFrame::Loading,
            (_, false) => LayerFrame::Nothing,
        }
    }

    /// Looks at what the layer's picture would be made from; the job to make it when that changed.
    fn plan(&mut self, key: Key, side: u32, pass: Pass, request: &LayerRequest<'_>) -> Option<Job> {
        let (fingerprint, indices) = match pass {
            Pass::Blur => (Some(blur_fingerprint(request.item)), Vec::new()),
            Pass::Blend => {
                let indices = {
                    let parents = self.parents_at(request.board, request.doc);
                    layer::behind_indices(request.doc, parents, request.item).unwrap_or_default()
                };
                // Nothing behind: the layer blends with nothing, so it draws as it is.
                let fingerprint = (!indices.is_empty()).then(|| blend_fingerprint(request.doc, request.item, &indices));
                (fingerprint, indices)
            }
        };
        let generation = self.look(key, side, fingerprint)?;
        let work = match pass {
            Pass::Blur => Work::Blur(Box::new(request.item.clone())),
            Pass::Blend => Work::Blend(Box::new(Blend::new(request.doc, request.item, &indices))),
        };
        Some(Job { key, generation, work, side: self.entries[&key].side, assets: self.assets_dir.clone() })
    }

    /// Notes the layer's fingerprint (`None`: nothing to draw); the generation of the picture to make, when it
    /// has to be made again.
    fn look(&mut self, key: Key, side: u32, fingerprint: Option<u64>) -> Option<u64> {
        let revision = self.revision;
        let entry = self.entries.entry(key).or_insert_with(Entry::empty);
        let is_first_look = entry.generation == 0;
        entry.checked_at = revision;
        entry.last_used = Instant::now();
        let Some(seen) = fingerprint else {
            entry.has_layer = false;
            entry.fingerprint = 0;
            entry.made = None;
            entry.generation += 1;
            return None;
        };
        let is_grown = side > entry.side;
        if seen == entry.fingerprint && !is_grown && !is_first_look {
            return None;
        }
        entry.has_layer = true;
        entry.fingerprint = seen;
        entry.side = entry.side.max(side);
        entry.generation += 1;
        Some(entry.generation)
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

    /// Uploads what the worker finished, within the memory budget.
    fn receive(&mut self, ctx: &egui::Context) {
        let Some(worker) = &self.worker else { return };
        let finished: Vec<Done> = worker.done.try_iter().collect();
        for done in finished {
            let others: usize = self
                .entries
                .iter()
                .filter(|(key, _)| **key != done.key)
                .filter_map(|(_, entry)| entry.made.as_ref())
                .map(|made| made.bytes)
                .sum();
            let Some(entry) = self.entries.get_mut(&done.key) else { continue };
            if entry.generation != done.generation {
                continue;
            }
            match done.result {
                Ok(Some((image, place))) => {
                    let bytes = image.pixels.len() * 4;
                    if others + bytes > MAX_BYTES {
                        // ponytail: over budget, the layer draws plainly; a smaller bucket or zooming out lets it in.
                        eprintln!("layer picture: over the {} MiB texture budget", MAX_BYTES / (1024 * 1024));
                        entry.made = None;
                        continue;
                    }
                    let name = format!("layer-{}-{}", done.key.board, done.key.item);
                    let texture = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
                    entry.made = Some(Made { texture, place, bytes });
                }
                Ok(None) => {
                    entry.has_layer = false;
                    entry.made = None;
                }
                Err(error) => {
                    eprintln!("layer picture: {error}");
                    entry.has_layer = false;
                }
            }
        }
    }
}

impl Made {
    /// Where the picture goes for this request, `None` when it was made for another place (a blend that moved).
    fn frame(&self, request: &LayerRequest<'_>) -> LayerFrame {
        let texture = self.texture.id();
        match self.place {
            Place::Local { size } => {
                let half = size * 0.5;
                let corners = [v2(-half.x, -half.y), v2(half.x, -half.y), v2(half.x, half.y), v2(-half.x, half.y)]
                    .map(|corner| request.transform.local_to_world(corner));
                LayerFrame::Ready { texture, corners, opacity: request.opacity }
            }
            Place::World(bounds) => {
                let is_there = is_where_made(request.transform, &request.item.transform)
                    && bounds == layer::blend_area(request.item);
                if !is_there {
                    return LayerFrame::Loading;
                }
                let corners = [bounds.min, v2(bounds.max.x, bounds.min.y), bounds.max, v2(bounds.min.x, bounds.max.y)];
                LayerFrame::Ready { texture, corners, opacity: 1.0 }
            }
        }
    }
}

/// Whether the transform drawn now places the item where the document does (Motion poses items elsewhere).
fn is_where_made(shown: &Transform, stored: &Transform) -> bool {
    shown.pos == stored.pos
        && shown.size == stored.size
        && shown.rotation == stored.rotation
        && shown.scale == stored.scale
}

impl Entry {
    fn empty() -> Self {
        Entry {
            fingerprint: 0,
            checked_at: u64::MAX,
            side: 0,
            generation: 0,
            has_layer: false,
            made: None,
            last_used: Instant::now(),
            last_frame: 0,
        }
    }
}

/// The side for a layer covering `display_px`: 64, 128, ... 2048.
fn side_for(display_px: f32) -> u32 {
    let mut side = MIN_SIDE;
    while (side as f32) < display_px && side < MAX_SIDE {
        side *= 2;
    }
    side.min(MAX_SIDE)
}

/// A hash of what a blurred layer looks like at rest: the item without where it is (position, rotation, scale,
/// opacity) or who touched it last, so moving it asks for nothing.
fn blur_fingerprint(item: &Item) -> u64 {
    let mut at_rest = item.clone();
    at_rest.transform.pos = v2(0.0, 0.0);
    at_rest.transform.rotation = 0.0;
    at_rest.transform.scale = 1.0;
    at_rest.transform.opacity = 1.0;
    at_rest.created = None;
    at_rest.edited = None;
    hash_json(&[&at_rest])
}

/// A hash of what a blend picture shows: the layer and the items behind it.
fn blend_fingerprint(doc: &Document, item: &Item, behind: &[usize]) -> u64 {
    let mut parts: Vec<&Item> = behind.iter().map(|index| &doc.items[*index]).collect();
    parts.push(item);
    hash_json(&parts)
}

fn hash_json(items: &[&Item]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for item in items {
        serde_json::to_vec(item).unwrap_or_default().hash(&mut hasher);
    }
    hasher.finish().max(1)
}

fn start_worker(ctx: egui::Context) -> Worker {
    let (jobs, inbox) = mpsc::channel::<Job>();
    let (report, done) = mpsc::channel::<Done>();
    let spawned = std::thread::Builder::new().name("fc-layer-fx".to_owned()).spawn(move || {
        while let Ok(first) = inbox.recv() {
            // A newer request for the same layer replaces the older one still waiting; the others all run.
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
        eprintln!("layer picture: could not start the render thread");
    }
    Worker { jobs, done }
}

/// Renders a layer's picture. `None` when the layer has no SVG form.
fn render(job: &Job) -> Result<Option<(egui::ColorImage, Place)>, String> {
    let read_asset = |id: &str| std::fs::read(fc_core::assets::asset_path(&job.assets, id)).ok();
    match &job.work {
        Work::Blur(item) => {
            let Ok(picture) = fc_core::export::svg::item_picture(item, &read_asset) else { return Ok(None) };
            let (width, height) = pixel_size(picture.size, job.side);
            let pixmap = fc_render::raster::pixels(&picture.svg, picture.size, width, height)?;
            let image = image_of(width, height, premultiplied(pixmap.data()));
            Ok(Some((image, Place::Local { size: picture.size })))
        }
        Work::Blend(blend) => {
            let Some(pictures) = blend.pictures(&read_asset) else { return Ok(None) };
            let size = pictures.bounds.max - pictures.bounds.min;
            let (width, height) = pixel_size(size, job.side);
            let with = fc_render::raster::pixels(&pictures.with, size, width, height)?;
            let without = match &pictures.without {
                Some(svg) => Some(fc_render::raster::pixels(svg, size, width, height)?),
                None => None,
            };
            let pixels = backdrop_delta(without.as_ref().map(|pixmap| pixmap.data()), with.data());
            Ok(Some((image_of(width, height, pixels), Place::World(pictures.bounds))))
        }
    }
}

/// `size` world units at `side` pixels on the longest side.
fn pixel_size(size: V2, side: u32) -> (u32, u32) {
    let longest = size.x.max(size.y).max(1.0);
    let width = ((size.x / longest) * side as f32).round().max(1.0) as u32;
    let height = ((size.y / longest) * side as f32).round().max(1.0) as u32;
    (width, height)
}

fn image_of(width: u32, height: u32, pixels: Vec<egui::Color32>) -> egui::ColorImage {
    egui::ColorImage::new([width as usize, height as usize], pixels)
}

/// tiny-skia's premultiplied RGBA bytes as egui colours.
#[expect(clippy::chunks_exact_to_as_chunks, reason = "four bytes a pixel reads plainly as chunks")]
fn premultiplied(data: &[u8]) -> Vec<egui::Color32> {
    data.chunks_exact(4).map(|p| egui::Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3])).collect()
}

/// The picture to lay over `without` (the backdrop; premultiplied RGBA bytes, `None` for nothing) so that the
/// result is `with` (the backdrop and the blended layer): for each pixel the premultiplied colour and alpha that,
/// composited source-over onto the backdrop's pixel, give the pixel of `with`. A pixel that didn't change is
/// transparent, so the picture adds only what the layer changes, and what the canvas drew behind stays.
#[expect(clippy::chunks_exact_to_as_chunks, reason = "four bytes a pixel reads plainly as chunks")]
fn backdrop_delta(without: Option<&[u8]>, with: &[u8]) -> Vec<egui::Color32> {
    const NOTHING: [u8; 4] = [0; 4];
    let mut backdrop = without.map(|bytes| bytes.chunks_exact(4));
    with.chunks_exact(4)
        .map(|after| {
            let before: &[u8] = backdrop.as_mut().and_then(|pixels| pixels.next()).unwrap_or(&NOTHING);
            if before == after {
                return egui::Color32::TRANSPARENT;
            }
            let (alpha_before, alpha_after) = (f32::from(before[3]) / 255.0, f32::from(after[3]) / 255.0);
            if before[3] == 255 {
                // Nothing of the backdrop shows through what covers it: it covers it whole.
                return egui::Color32::from_rgba_premultiplied(after[0], after[1], after[2], 255);
            }
            let alpha = ((alpha_after - alpha_before) / (1.0 - alpha_before)).clamp(0.0, 1.0);
            let channel = |index: usize| {
                let left = f32::from(after[index]) - f32::from(before[index]) * (1.0 - alpha);
                left.clamp(0.0, alpha * 255.0).round() as u8
            };
            egui::Color32::from_rgba_premultiplied(channel(0), channel(1), channel(2), (alpha * 255.0).round() as u8)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::paint::{BlendMode, Effect, EffectKind, Paint};
    use fc_core::{ItemKind, Rgba};

    /// A red backdrop, then a blue rectangle over its right half.
    fn board(blend: BlendMode) -> (Document, Id) {
        let mut doc = Document::default();
        let backdrop = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(200.0, 100.0));
        doc.item_mut(backdrop).unwrap().style.fill = Rgba::rgb(255, 255, 0);
        doc.item_mut(backdrop).unwrap().style.stroke_width = 0.0;
        let top = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(50.0, 0.0), v2(100.0, 60.0));
        doc.item_mut(top).unwrap().style.fill = Rgba::rgb(0, 255, 255);
        doc.item_mut(top).unwrap().style.stroke_width = 0.0;
        doc.item_mut(top).unwrap().paint = Some(Paint { blend, ..Paint::default() });
        (doc, top)
    }

    fn middle(image: &egui::ColorImage) -> egui::Color32 {
        image.pixels[image.size[0] * (image.size[1] / 2) + image.size[0] / 2]
    }

    #[test]
    fn the_delta_laid_over_the_backdrop_gives_the_blended_pixels() {
        let backdrop = [255, 0, 0, 255, 0, 128, 0, 128, 0, 0, 0, 0];
        let blended = [0, 0, 0, 255, 0, 160, 0, 192, 0, 0, 255, 255];
        let delta = backdrop_delta(Some(&backdrop), &blended);
        // An opaque backdrop pixel that changed becomes the new pixel; a half transparent one gets what is missing.
        assert_eq!(delta[0], egui::Color32::from_rgba_premultiplied(0, 0, 0, 255));
        let over = |source: egui::Color32, below: [u8; 4]| -> [u8; 4] {
            let keep = 1.0 - f32::from(source.a()) / 255.0;
            let mix = |source: u8, below: u8| (f32::from(source) + f32::from(below) * keep).round() as u8;
            [mix(source.r(), below[0]), mix(source.g(), below[1]), mix(source.b(), below[2]), mix(source.a(), below[3])]
        };
        let result = over(delta[1], [0, 128, 0, 128]);
        assert!(result.iter().zip([0u8, 160, 0, 192]).all(|(got, want)| got.abs_diff(want) <= 1), "{result:?}");
        // A pixel with nothing under it takes the layer as it is.
        assert_eq!(delta[2], egui::Color32::from_rgba_premultiplied(0, 0, 255, 255));
        let same = backdrop_delta(Some(&backdrop), &backdrop);
        assert!(same.iter().all(|pixel| *pixel == egui::Color32::TRANSPARENT));
        assert_eq!(backdrop_delta(None, &blended)[2], egui::Color32::from_rgba_premultiplied(0, 0, 255, 255));
    }

    #[test]
    fn a_multiply_picture_is_the_product_of_the_layer_and_the_backdrop() {
        let (doc, top) = board(BlendMode::Multiply);
        let item = doc.item(top).unwrap().clone();
        let indices = layer::behind_indices(&doc, &HashMap::new(), &item).unwrap();
        let job = Job {
            key: Key { board: 1, item: top },
            generation: 1,
            work: Work::Blend(Box::new(Blend::new(&doc, &item, &indices))),
            side: 128,
            assets: PathBuf::new(),
        };
        let (image, place) = render(&job).unwrap().expect("a picture");
        assert_eq!(place, Place::World(layer::blend_area(&item)));
        // Yellow × cyan is green where they overlap; the margin around the layer is unchanged, so transparent.
        let green = middle(&image);
        assert!(green.r() < 8 && green.g() > 240 && green.b() < 8 && green.a() == 255, "{green:?}");
        assert_eq!(image.pixels[0], egui::Color32::TRANSPARENT);
    }

    #[test]
    fn a_blur_picture_is_the_layer_alone_and_blurred() {
        let (mut doc, top) = board(BlendMode::Normal);
        let blur = Effect { kind: EffectKind::LayerBlur { radius: 12.0 }, is_visible: true };
        doc.item_mut(top).unwrap().paint = Some(Paint { effects: vec![blur], ..Paint::default() });
        let item = doc.item(top).unwrap().clone();
        let job = Job {
            key: Key { board: 1, item: top },
            generation: 1,
            work: Work::Blur(Box::new(item)),
            side: 128,
            assets: PathBuf::new(),
        };
        let (image, place) = render(&job).unwrap().expect("a picture");
        let Place::Local { size } = place else { panic!("a blur is placed with the item") };
        assert!(size.x > 100.0 && size.y > 60.0, "room for the blur around the box: {size:?}");
        let centre = middle(&image);
        assert!(centre.g() > 240 && centre.b() > 240 && centre.a() == 255, "{centre:?}");
        let corner = image.pixels[0];
        assert_eq!(corner, egui::Color32::TRANSPARENT, "nothing out in the corner");
        let edge = image.pixels[image.size[0] * (image.size[1] / 2) + image.size[0] / 8];
        assert!(edge.a() > 0 && edge.a() < 255, "the blur fades the edge: {edge:?}");
    }

    #[test]
    fn a_picture_is_asked_for_once_and_again_only_when_it_changed_or_the_layer_grew() {
        let (mut doc, top) = board(BlendMode::Multiply);
        let mut cache = LayerFx::new(PathBuf::new());
        let key = Key { board: 1, item: top };
        let print = |doc: &Document| {
            let item = doc.item(top).unwrap();
            let indices = layer::behind_indices(doc, &HashMap::new(), item).unwrap();
            blend_fingerprint(doc, item, &indices)
        };
        let ask = |cache: &mut LayerFx, side: u32, fingerprint: Option<u64>| {
            cache.revision += 1;
            cache.look(key, side, fingerprint)
        };
        assert_eq!(ask(&mut cache, 128, Some(print(&doc))), Some(1));
        assert_eq!(ask(&mut cache, 128, Some(print(&doc))), None, "nothing changed");
        assert_eq!(ask(&mut cache, 256, Some(print(&doc))), Some(2), "the layer grew past its bucket");
        assert_eq!(ask(&mut cache, 128, Some(print(&doc))), None, "a bucket never shrinks while kept");
        let backdrop = doc.items[0].id;
        doc.item_mut(backdrop).unwrap().style.fill = Rgba::rgb(0, 0, 255);
        assert_eq!(ask(&mut cache, 256, Some(print(&doc))), Some(3), "what is behind changed");
        assert_eq!(ask(&mut cache, 256, None), None, "nothing behind: nothing to make");
        assert!(!cache.entries[&key].has_layer);
    }

    #[test]
    fn a_blurred_layer_that_only_moves_keeps_its_picture() {
        let (mut doc, top) = board(BlendMode::Normal);
        let blur = Effect { kind: EffectKind::LayerBlur { radius: 8.0 }, is_visible: true };
        doc.item_mut(top).unwrap().paint = Some(Paint { effects: vec![blur], ..Paint::default() });
        let before = blur_fingerprint(doc.item(top).unwrap());
        let item = doc.item_mut(top).unwrap();
        item.transform.pos = v2(400.0, 90.0);
        item.transform.rotation = 0.5;
        item.transform.opacity = 0.4;
        assert_eq!(blur_fingerprint(doc.item(top).unwrap()), before);
        doc.item_mut(top).unwrap().transform.size = v2(120.0, 60.0);
        assert_ne!(blur_fingerprint(doc.item(top).unwrap()), before, "a new size is a new picture");
    }

    #[test]
    fn the_side_follows_the_size_on_screen_up_to_a_limit() {
        assert_eq!([side_for(10.0), side_for(200.0), side_for(900.0), side_for(50_000.0)], [64, 256, 1_024, 2_048]);
    }

    #[test]
    fn a_blend_picture_is_drawn_only_where_it_was_made() {
        let (doc, top) = board(BlendMode::Multiply);
        let item = doc.item(top).unwrap();
        assert!(is_where_made(&item.transform, &item.transform));
        let mut moved = item.transform;
        moved.pos = v2(10.0, 0.0);
        assert!(!is_where_made(&moved, &item.transform));
    }
}
