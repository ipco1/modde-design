//! Track mattes in the viewer (MO8.9, pen `Motion · MOA10 + MOA11` "Matte preview"). egui paints no masks, so the
//! matted layers (and what is inside them) are drawn from a picture of them that `fc_render` makes with the same
//! SVG masks a render has (`export::svg::matte`), at the size the frame covers on screen, for the playhead's pose.
//! The viewer draws that picture where the first matted layer comes in the draw order and leaves the matted layers
//! and their sources out of its own drawing (a source shows only when its matte says so).
//!
//! Budget: one worker thread and one picture at a time, at most [`MAX_SIDE`] px a side (a 2048 × 2048 RGBA texture
//! is 16 MB). A job carries a copy of only the matted layers and their sources, never the board. While a newer
//! picture is on its way the last one stays, so scrubbing lags by a frame or two instead of blanking.
// ponytail: all matted layers share one picture at the first one's place in the draw order; a layer between two
// matted ones draws under both. Per-layer pictures come if a person notices.

use eframe::egui;
use fc_core::math::Aabb;
use fc_core::motion::composition::Matte;
use fc_core::{Document, Id};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

/// Longest side of the picture (px).
const MAX_SIDE: f32 = 2_048.0;

/// What a picture was made for: the board's revision, the pose's instant and the picture's size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    revision: u64,
    frame: Id,
    time_ms: f32,
    width: u32,
    height: u32,
}

#[derive(Default)]
pub struct MattePreview {
    worker: Option<Worker>,
    shown: Option<(Key, egui::TextureHandle)>,
    in_flight: Option<Key>,
    /// The job asked for while another was rendering; sent when that one comes back.
    waiting: Option<Job>,
}

struct Worker {
    jobs: Sender<Job>,
    done: Receiver<(Key, Result<egui::ColorImage, String>)>,
}

struct Job {
    key: Key,
    doc: Document,
    items: Vec<Id>,
    mattes: BTreeMap<Id, Matte>,
    area: Aabb,
    assets: PathBuf,
}

/// The layers the viewer leaves to the picture: the matted ones with what is inside them, and the matte sources
/// (with theirs) that aren't shown.
#[derive(Clone, Debug, Default)]
pub struct Matted {
    pub mattes: BTreeMap<Id, Matte>,
    /// Drawn in the picture, not as cards.
    pub in_picture: HashSet<Id>,
    /// Not drawn at all by the viewer (sources that only matte).
    pub hidden: HashSet<Id>,
}

impl Matted {
    pub fn of(doc: &Document, mattes: BTreeMap<Id, Matte>) -> Matted {
        let mut matted = Matted { mattes, ..Default::default() };
        let shown: HashSet<Id> =
            matted.mattes.values().filter(|matte| matte.is_source_shown).map(|matte| matte.source).collect();
        for (target, matte) in &matted.mattes {
            matted.in_picture.extend(fc_core::design_tree::subtree(doc, *target));
            if !shown.contains(&matte.source) {
                matted.hidden.extend(fc_core::design_tree::subtree(doc, matte.source));
            }
        }
        matted
    }

    pub fn is_empty(&self) -> bool {
        self.mattes.is_empty()
    }
}

impl MattePreview {
    /// The picture of the matted layers of `posed` (the board at `time_ms`) over `area`, `screen_px` big, if one
    /// is ready: the one for this pose, else the last one while this one renders.
    pub fn picture(
        &mut self,
        ctx: &egui::Context,
        posed: &Document,
        matted: &Matted,
        request: &PictureRequest,
    ) -> Option<egui::TextureId> {
        self.poll(ctx);
        let scale = (MAX_SIDE / request.screen_px.x.max(request.screen_px.y).max(1.0)).min(1.0);
        let key = Key {
            revision: request.revision,
            frame: request.frame,
            time_ms: request.time_ms,
            width: (request.screen_px.x * scale).round().max(1.0) as u32,
            height: (request.screen_px.y * scale).round().max(1.0) as u32,
        };
        let is_shown = self.shown.as_ref().is_some_and(|(shown, _)| *shown == key);
        let is_asked = self.in_flight == Some(key) || self.waiting.as_ref().is_some_and(|job| job.key == key);
        if !is_shown && !is_asked {
            let job = job(posed, matted, request, key);
            self.send(job);
            ctx.request_repaint();
        }
        if self.in_flight.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
        self.shown.as_ref().map(|(_, texture)| texture.id())
    }

    fn send(&mut self, job: Job) {
        if self.in_flight.is_some() {
            self.waiting = Some(job);
            return;
        }
        let worker = self.worker.get_or_insert_with(spawn);
        let key = job.key;
        // The worker only hangs up when the app closes.
        if worker.jobs.send(job).is_ok() {
            self.in_flight = Some(key);
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(worker) = &self.worker else { return };
        let mut arrived = Vec::new();
        while let Ok(done) = worker.done.try_recv() {
            arrived.push(done);
        }
        for (key, result) in arrived {
            self.in_flight = None;
            if let Ok(image) = result {
                let texture = ctx.load_texture("motion-matte-preview", image, egui::TextureOptions::LINEAR);
                self.shown = Some((key, texture));
            }
            if let Some(job) = self.waiting.take() {
                self.send(job);
            }
        }
    }
}

/// What the viewer asks for.
pub struct PictureRequest {
    pub revision: u64,
    pub frame: Id,
    pub time_ms: f32,
    /// The world box the picture covers (the frame's).
    pub area: Aabb,
    /// How many physical pixels that box covers on screen.
    pub screen_px: egui::Vec2,
    pub assets: PathBuf,
}

/// A copy of only what the picture draws: the matted layers, their sources and what is inside them.
fn job(posed: &Document, matted: &Matted, request: &PictureRequest, key: Key) -> Job {
    let mut wanted: HashSet<Id> = matted.in_picture.clone();
    for matte in matted.mattes.values() {
        wanted.extend(fc_core::design_tree::subtree(posed, matte.source));
    }
    let items = posed.items.iter().filter(|item| wanted.contains(&item.id)).cloned().collect();
    let doc = Document { items, ..Default::default() };
    let items = doc.items.iter().map(|item| item.id).collect();
    Job { key, doc, items, mattes: matted.mattes.clone(), area: request.area, assets: request.assets.clone() }
}

fn spawn() -> Worker {
    let (jobs, inbox) = mpsc::channel::<Job>();
    let (outbox, done) = mpsc::channel();
    let spawned = std::thread::Builder::new().name("fc-matte-preview".to_owned()).spawn(move || {
        while let Ok(job) = inbox.recv() {
            let result = render(&job);
            // The viewer only hangs up when the app closes.
            if outbox.send((job.key, result)).is_err() {
                break;
            }
        }
    });
    if let Err(error) = spawned {
        eprintln!("frankencanvas: the matte preview worker didn't start: {error}");
    }
    Worker { jobs, done }
}

fn render(job: &Job) -> Result<egui::ColorImage, String> {
    let framing = fc_core::export::svg::Framing { area: Some(job.area), background: None, mattes: job.mattes.clone(), ..Default::default() };
    let read_asset = |id: &str| std::fs::read(fc_core::assets::asset_path(&job.assets, id)).ok();
    let export = fc_core::export::svg::export_framed(&job.doc, &job.items, &read_asset, framing)
        .map_err(|error| error.to_string())?;
    let pixmap = fc_render::raster::pixels(&export.svg, export.size, job.key.width, job.key.height)?;
    let pixels = pixmap
        .pixels()
        .iter()
        .map(|pixel| egui::Color32::from_rgba_premultiplied(pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()))
        .collect();
    Ok(egui::ColorImage::new([job.key.width as usize, job.key.height as usize], pixels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::math::v2;
    use fc_core::motion::composition::MatteMode;
    use fc_core::ItemKind;

    #[test]
    fn a_picture_of_the_matted_layers_shows_them_only_where_the_source_is() {
        let mut doc = Document::default();
        let word = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(50.0, 50.0), v2(100.0, 100.0));
        let wipe = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(25.0, 50.0), v2(50.0, 100.0));
        for item in &mut doc.items {
            item.style.fill = fc_core::Rgba::rgb(255, 255, 255);
            item.style.stroke_width = 0.0;
        }
        let mattes = BTreeMap::from([(word, Matte { source: wipe, mode: MatteMode::Alpha, is_source_shown: false })]);
        let matted = Matted::of(&doc, mattes);
        assert!(matted.hidden.contains(&wipe) && matted.in_picture.contains(&word));
        let request = PictureRequest {
            revision: 1,
            frame: word,
            time_ms: 0.0,
            area: Aabb { min: v2(0.0, 0.0), max: v2(100.0, 100.0) },
            screen_px: egui::vec2(100.0, 100.0),
            assets: PathBuf::new(),
        };
        let key = Key { revision: 1, frame: word, time_ms: 0.0, width: 100, height: 100 };
        let image = render(&job(&doc, &matted, &request, key)).unwrap();
        let alpha_at = |x: usize| image.pixels[50 * 100 + x].a();
        assert_eq!(alpha_at(20), 255, "inside the wipe the word shows");
        assert_eq!(alpha_at(80), 0, "outside it the picture is clear");
    }
}
