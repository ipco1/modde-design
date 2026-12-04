//! Motion blur in the viewer (MO18.1, MO18.2: "the preview can use fewer samples than the render"). egui paints no
//! blur, so the layers with their switch on (and what is inside them) are drawn from a picture `fc_render` makes:
//! the layers at [`PREVIEW_SAMPLES`] instants of the shutter, averaged with the same code a render uses
//! (`fc_render::blur`). The viewer draws that picture where the first blurred layer comes in the draw order and
//! leaves the blurred layers out of its own drawing.
//!
//! Budget: one worker thread and one picture at a time, at most [`MAX_SIDE`] px a side (a 1024 × 1024 RGBA texture
//! is 4 MB, and the sums of the average 8 MB while it is made). The worker keeps a copy of the open frame's nodes
//! and of the composition, sent again only when the board's revision changes, so scrubbing and playing send the
//! playhead and nothing else. While a newer picture is on its way the last one stays, so the blurred layers lag a
//! frame or two behind the sharp ones instead of blanking.
// ponytail: all blurred layers share one picture at the first one's place in the draw order, a layer between two
// blurred ones draws over both, and a blurred layer that is also matted is drawn sharp. Per-layer pictures come if
// a person notices.

use eframe::egui;
use fc_core::math::Aabb;
use fc_core::motion::blur::{BlurSample, PREVIEW_SAMPLES};
use fc_core::motion::composition::Composition;
use fc_core::motion::pose_cache::PosedBoard;
use fc_core::{Document, Id};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

/// Longest side of the picture (px): a cheap preview, a quarter of what a 2048 px picture costs.
const MAX_SIDE: f32 = 1_024.0;

/// What a picture was made for: the board's revision, the playhead and the picture's size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    revision: u64,
    frame: Id,
    time_ms: f32,
    width: u32,
    height: u32,
}

#[derive(Default)]
pub struct BlurPreview {
    worker: Option<Worker>,
    shown: Option<(Key, egui::TextureHandle)>,
    in_flight: Option<Key>,
    /// The request asked for while another was rendering; sent when that one comes back.
    waiting: Option<Request>,
    /// The revision and frame the worker's scene was sent for.
    scene_sent_for: Option<(u64, Id)>,
}

struct Worker {
    requests: Sender<Message>,
    done: Receiver<(Key, Result<egui::ColorImage, String>)>,
}

enum Message {
    /// The open frame's nodes and its composition, for the board's revision.
    Scene(Box<Scene>),
    Draw(Request),
}

struct Scene {
    doc: Document,
    composition: Composition,
    assets: PathBuf,
}

#[derive(Clone)]
struct Request {
    key: Key,
    area: Aabb,
}

/// The layers the viewer leaves to the picture: the blurred ones with what is inside them.
#[derive(Clone, Debug, Default)]
pub struct Blurred {
    pub in_picture: HashSet<Id>,
}

impl Blurred {
    /// The nodes of the layers with their switch on, with what is inside them, when the composition blurs.
    pub fn of(doc: &Document, composition: &Composition) -> Blurred {
        if !composition.is_blurred(None) {
            return Blurred::default();
        }
        let nodes = composition.layers.iter().filter(|layer| layer.has_motion_blur).map(|layer| layer.node);
        Blurred { in_picture: nodes.flat_map(|node| fc_core::design_tree::subtree(doc, node)).collect() }
    }

    pub fn is_empty(&self) -> bool {
        self.in_picture.is_empty()
    }
}

/// What the viewer asks for.
pub struct PictureRequest<'a> {
    pub revision: u64,
    pub doc: &'a Document,
    pub composition: &'a Composition,
    pub time_ms: f32,
    /// The world box the picture covers (the frame's).
    pub area: Aabb,
    /// How many physical pixels that box covers on screen.
    pub screen_px: egui::Vec2,
    pub assets: PathBuf,
    /// The nodes of the frame, which the worker's copy holds; asked for only when the board changed.
    pub inside_frame: &'a dyn Fn() -> HashSet<Id>,
}

impl BlurPreview {
    /// The picture of the blurred layers at the playhead, if one is ready: the one for this instant, else the last
    /// one while this one renders.
    pub fn picture(&mut self, ctx: &egui::Context, request: &PictureRequest<'_>) -> Option<egui::TextureId> {
        self.poll(ctx);
        let scale = (MAX_SIDE / request.screen_px.x.max(request.screen_px.y).max(1.0)).min(1.0);
        let key = Key {
            revision: request.revision,
            frame: request.composition.frame,
            time_ms: request.time_ms,
            width: (request.screen_px.x * scale).round().max(1.0) as u32,
            height: (request.screen_px.y * scale).round().max(1.0) as u32,
        };
        let is_shown = self.shown.as_ref().is_some_and(|(shown, _)| *shown == key);
        let is_asked = self.in_flight == Some(key) || self.waiting.as_ref().is_some_and(|waiting| waiting.key == key);
        if !is_shown && !is_asked {
            self.send_scene_if_new(request);
            self.send(Request { key, area: request.area });
            ctx.request_repaint();
        }
        if self.in_flight.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
        self.shown.as_ref().map(|(_, texture)| texture.id())
    }

    /// Sends the worker its copy of the frame's nodes and the composition when the board changed since the last.
    fn send_scene_if_new(&mut self, request: &PictureRequest<'_>) {
        let version = (request.revision, request.composition.frame);
        if self.scene_sent_for == Some(version) {
            return;
        }
        let inside_frame = (request.inside_frame)();
        let items = request.doc.items.iter().filter(|item| inside_frame.contains(&item.id)).cloned().collect();
        let scene = Scene {
            doc: Document { items, ..Default::default() },
            composition: request.composition.clone(),
            assets: request.assets.clone(),
        };
        let worker = self.worker.get_or_insert_with(spawn);
        // The worker only hangs up when the app closes.
        if worker.requests.send(Message::Scene(Box::new(scene))).is_ok() {
            self.scene_sent_for = Some(version);
        }
    }

    fn send(&mut self, request: Request) {
        if self.in_flight.is_some() {
            self.waiting = Some(request);
            return;
        }
        let worker = self.worker.get_or_insert_with(spawn);
        let key = request.key;
        if worker.requests.send(Message::Draw(request)).is_ok() {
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
                let texture = ctx.load_texture("motion-blur-preview", image, egui::TextureOptions::LINEAR);
                self.shown = Some((key, texture));
            }
            if let Some(request) = self.waiting.take() {
                self.send(request);
            }
        }
    }

    /// Forgets the picture and the worker's scene (the composition no longer blurs).
    pub fn clear(&mut self) {
        self.shown = None;
        self.waiting = None;
        self.scene_sent_for = None;
    }
}

fn spawn() -> Worker {
    let (requests, inbox) = mpsc::channel::<Message>();
    let (outbox, done) = mpsc::channel();
    let spawned = std::thread::Builder::new().name("fc-blur-preview".to_owned()).spawn(move || {
        let mut scene: Option<Scene> = None;
        let mut posed = PosedBoard::default();
        let mut revision = 0u64;
        while let Ok(message) = inbox.recv() {
            match message {
                Message::Scene(next) => {
                    scene = Some(*next);
                    revision += 1;
                }
                Message::Draw(request) => {
                    let result = match &scene {
                        Some(scene) => render(scene, &mut posed, revision, &request),
                        None => Err("the blur preview has no scene".to_owned()),
                    };
                    // The viewer only hangs up when the app closes.
                    if outbox.send((request.key, result)).is_err() {
                        break;
                    }
                }
            }
        }
    });
    if let Err(error) = spawned {
        eprintln!("frankencanvas: the blur preview worker didn't start: {error}");
    }
    Worker { requests, done }
}

/// The blurred layers at `request`'s instant: drawn at each distinct instant of the shutter and averaged.
fn render(scene: &Scene, posed: &mut PosedBoard, revision: u64, request: &Request) -> Result<egui::ColorImage, String> {
    let composition = &scene.composition;
    let Key { time_ms, width, height, .. } = request.key;
    let settings = composition.motion_blur;
    let offsets = settings.offsets_ms(composition.frame_ms(), PREVIEW_SAMPLES);
    let samples: Vec<BlurSample> = posed.blur_samples(&scene.doc, revision, composition, time_ms, &offsets);
    let drawn: Vec<Id> = composition
        .layers
        .iter()
        .filter(|layer| layer.has_motion_blur)
        .flat_map(|layer| fc_core::design_tree::subtree(&scene.doc, layer.node))
        .collect();
    let framing =
        fc_core::export::svg::Framing { area: Some(request.area), background: None, mattes: Default::default(), ..Default::default() };
    let read_asset = |id: &str| std::fs::read(fc_core::assets::asset_path(&scene.assets, id)).ok();
    let mut sum = fc_render::blur::Accumulator::new(width, height);
    for sample in &samples {
        posed.pose_sampled_at(&scene.doc, revision, composition, time_ms, sample.offset_ms);
        let export = fc_core::export::svg::export_framed(&posed.doc, &drawn, &read_asset, framing.clone())
            .map_err(|error| error.to_string())?;
        let pixmap = fc_render::raster::pixels(&export.svg, export.size, width, height)?;
        sum.add(&pixmap, sample.weight)?;
    }
    let pixmap = sum.finish();
    let pixels = pixmap
        .pixels()
        .iter()
        .map(|pixel| egui::Color32::from_rgba_premultiplied(pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()))
        .collect();
    Ok(egui::ColorImage::new([width as usize, height as usize], pixels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::math::v2;
    use fc_core::motion::composition::{Key as AnimationKey, KeyValue, Property};
    use fc_core::ItemKind;

    /// A 10 px black box centred at (10, 20) that runs 80 px right in a second, blurred.
    fn scene() -> (Scene, Id) {
        let mut doc = Document::default();
        let ball = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(10.0, 20.0), v2(10.0, 10.0));
        doc.item_mut(ball).unwrap().style.fill = fc_core::Rgba::rgb(0, 0, 0);
        doc.item_mut(ball).unwrap().style.stroke_width = 0.0;
        let mut composition = Composition::new(ball, "Ball".into());
        composition.duration_ms = 1_000.0;
        composition.fps = 10.0;
        composition.motion_blur.is_on = true;
        let layer = composition.layer_mut(ball);
        layer.has_motion_blur = true;
        let track = layer.track_mut(Property::X);
        track.keys.push(AnimationKey::new(0.0, KeyValue::Number(0.0)));
        track.keys.push(AnimationKey::new(1_000.0, KeyValue::Number(80.0)));
        (Scene { doc, composition, assets: PathBuf::new() }, ball)
    }

    #[test]
    fn the_blurred_layers_are_the_switched_ones_and_only_while_the_composition_blurs() {
        let (mut scene, ball) = scene();
        assert!(Blurred::of(&scene.doc, &scene.composition).in_picture.contains(&ball));
        scene.composition.motion_blur.is_on = false;
        assert!(Blurred::of(&scene.doc, &scene.composition).is_empty());
    }

    #[test]
    fn the_picture_of_a_moving_blurred_layer_has_soft_edges_where_a_sharp_one_has_none() {
        let (scene, ball) = scene();
        let mut posed = PosedBoard::default();
        let area = Aabb { min: v2(0.0, 0.0), max: v2(100.0, 40.0) };
        let key = Key { revision: 1, frame: ball, time_ms: 500.0, width: 100, height: 40 };
        let image = render(&scene, &mut posed, 1, &Request { key, area }).unwrap();
        // At 500 ms the box spans x 45 to 55 and moves 0.08 px per ms: the shutter smears it a few pixels.
        let row: Vec<u8> = (0..100).map(|x| image.pixels[20 * 100 + x].a()).collect();
        let soft = row.iter().filter(|alpha| (10..=245).contains(*alpha)).count();
        assert!(soft >= 2, "soft edges: {row:?}");
        assert_eq!(row[50], 255, "the middle stays solid");
        assert_eq!(row[20], 0, "away from it the picture is clear");
    }
}
