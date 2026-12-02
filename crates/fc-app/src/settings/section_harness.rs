//! Settings › Canvas, Media and Storage inside a whole app frame, headless: an app on a board covered by one huge
//! rectangle (so any press that leaks through the window selects it), clicks and keys by the texts painted, a turn
//! on the shared preferences, and a software capture of the window to a PNG for comparing with the pen.

use crate::app::FrankApp;
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, Vec2, pos2};
use fc_core::{Command, ItemKind, command, v2};
use std::collections::HashMap;

/// The screen the window opens on: large enough for the 880 × 620 window with the pen render's margins around it.
const SCREEN: Vec2 = Vec2::new(1440.0, 900.0);
/// Seconds between two clicks, so egui never reads them as a double-click.
const CLICK_PAUSE_SECS: f64 = 1.0;
/// The pen renders a section with 48 px on the sides and 36 px above for its shadow (`settings-review.md`).
const CAPTURE_MARGIN_X: f32 = 48.0;
const CAPTURE_MARGIN_TOP: f32 = 36.0;
const CAPTURE_SIZE: Vec2 = Vec2::new(976.0, 716.0);

/// The preferences are shared by the whole process; the tests that change them take turns and put them back.
static SHARED_PREFERENCES: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Holds the turn on the shared preferences and restores them when dropped.
pub struct PrefsTurn {
    saved: crate::prefs::Prefs,
    _turn: std::sync::MutexGuard<'static, ()>,
}

impl PrefsTurn {
    pub fn take() -> Self {
        let turn = SHARED_PREFERENCES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        PrefsTurn { saved: crate::prefs::get(), _turn: turn }
    }
}

impl Drop for PrefsTurn {
    /// Puts back this track's preferences only: other tests (the interface scale's) change the rest meanwhile.
    fn drop(&mut self) {
        let saved = &self.saved;
        let set = fc_core::remote::PrefsSet {
            new_board_shows_grid: Some(saved.new_board_shows_grid),
            new_board_start_zoom: Some(saved.new_board_start_zoom),
            shows_minimap: Some(saved.shows_minimap),
            new_board_snaps_to_grid: Some(saved.new_board_snaps_to_grid),
            snaps_to_items: Some(saved.snaps_to_items),
            double_click_adds_note: Some(saved.double_click_adds_note),
            keeps_tool_after_use: Some(saved.keeps_tool_after_use),
            nudge_small_px: Some(saved.nudge_small_px),
            nudge_big_px: Some(saved.nudge_big_px),
            max_playing_videos: Some(saved.max_playing_videos),
            gif_playback: Some(saved.gif_playback),
            video_sound: Some(saved.video_sound),
            image_import: Some(saved.image_import),
            ..Default::default()
        };
        // The saved values passed the same checks when they were set.
        let _ = crate::prefs::apply_set(&set);
    }
}

/// A text the frame painted, with its rect on screen.
#[derive(Clone, Debug)]
pub struct Painted {
    pub text: String,
    pub rect: Rect,
    /// The size of its first section's font (points).
    pub font_size: f32,
}

pub struct SectionHarness {
    pub ctx: egui::Context,
    pub app: FrankApp,
    time_secs: f64,
    /// Every texture the frames uploaded, for [`capture`](Self::capture).
    textures: HashMap<egui::TextureId, Texture>,
    last_shapes: Vec<egui::epaint::ClippedShape>,
    last_pixels_per_point: f32,
}

struct Texture {
    size: [usize; 2],
    pixels: Vec<egui::Color32>,
}

impl SectionHarness {
    /// An app on a board covered by one huge rectangle, with Settings open on `section`.
    pub fn open_at(name: &str, section: super::super::Section) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-settings-c-test-{}-{name}", std::process::id()));
        // A leftover folder from an earlier run would only hold an older project; starting clean keeps runs equal.
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir));
        let project = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
        app.open_board(project.boards[0]);
        let cover = command::ItemCreate {
            board: app.current,
            kind: ItemKind::Rect { radius: 0.0 },
            pos: Some(v2(0.0, 0.0)),
            size: Some(v2(4_000.0, 4_000.0)),
            name: None,
            wall: None,
            index: None,
        };
        app.dispatch(Command::ItemCreate(cover)).unwrap();
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut harness = SectionHarness {
            ctx,
            app,
            time_secs: 0.0,
            textures: HashMap::new(),
            last_shapes: Vec::new(),
            last_pixels_per_point: 1.0,
        };
        for _ in 0..4 {
            harness.frame(vec![]);
        }
        harness.app.sel.clear();
        super::super::open_at(&mut harness.app, section);
        for _ in 0..3 {
            harness.frame(vec![]);
        }
        harness
    }

    /// One whole app frame with `events`; every text painted.
    pub fn frame(&mut self, events: Vec<egui::Event>) -> Vec<Painted> {
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            time: Some(self.time_secs),
            events,
            ..Default::default()
        };
        wait_for_full_scale();
        let app = &mut self.app;
        // Other tests change the shared interface scale while these run; the pages are measured at 100 %.
        self.ctx.set_zoom_factor(1.0);
        let mut output = self.ctx.run_ui(input, |ui| app.frame_ui(ui));
        self.keep_textures(&output.textures_delta);
        // No renderer: the textures are kept above, for the software capture.
        output.textures_delta.clear();
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect_texts(&clipped.shape, &mut texts);
        }
        self.last_shapes = output.shapes;
        self.last_pixels_per_point = output.pixels_per_point;
        texts
    }

    /// Frames until `is_done` says yes about the texts painted (a worker answered), at most ~3 s.
    pub fn frames_until(&mut self, is_done: impl Fn(&[Painted]) -> bool) -> Vec<Painted> {
        for _ in 0..300 {
            let texts = self.frame(vec![]);
            if is_done(&texts) {
                return texts;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the page never showed what the test waits for");
    }

    pub fn click(&mut self, pos: Pos2) {
        self.press(pos, PointerButton::Primary);
    }

    fn press(&mut self, pos: Pos2, button: PointerButton) {
        self.time_secs += CLICK_PAUSE_SECS;
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        let modifiers = Modifiers::NONE;
        let down = egui::Event::PointerButton { pos, button, pressed: true, modifiers };
        self.frame(vec![egui::Event::PointerMoved(pos), down]);
        let up = egui::Event::PointerButton { pos, button, pressed: false, modifiers };
        self.frame(vec![egui::Event::PointerMoved(pos), up]);
        self.frame(vec![]);
    }

    /// Drags with the primary button from `from` to `to` in a few steps.
    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        self.time_secs += CLICK_PAUSE_SECS;
        let modifiers = Modifiers::NONE;
        let button = PointerButton::Primary;
        self.frame(vec![egui::Event::PointerMoved(from)]);
        self.frame(vec![egui::Event::PointerButton { pos: from, button, pressed: true, modifiers }]);
        for step in 1..=6 {
            let pos = from + (to - from) * (step as f32 / 6.0);
            self.frame(vec![egui::Event::PointerMoved(pos)]);
        }
        self.frame(vec![egui::Event::PointerButton { pos: to, button, pressed: false, modifiers }]);
        self.frame(vec![]);
    }

    /// The centre of the `nth` (0-based) text painted that reads `label`.
    pub fn find_nth(&mut self, label: &str, nth: usize) -> Pos2 {
        let texts = self.frame(vec![]);
        let found: Vec<&Painted> = texts.iter().filter(|text| text.text == label).collect();
        let Some(text) = found.get(nth) else { panic!("“{label}” #{nth} is not painted: {:?}", names(&texts)) };
        text.rect.center()
    }

    /// Clicks the first text that reads `label`.
    pub fn click_text(&mut self, label: &str) {
        let pos = self.find_nth(label, 0);
        self.click(pos);
    }

    /// Clicks the switch of the row titled `label`: it sits on the right edge of the window's content, on the
    /// row's line.
    pub fn click_switch_of(&mut self, label: &str) {
        let row = self.find_nth(label, 0);
        let window = self.window();
        // The content's right padding is 32 px; a switch is 28 px wide.
        let offset = self.row_center_offset(label);
        self.click(pos2(window.right() - 32.0 - 14.0, row.y + offset));
    }

    /// From a row title's centre to the row's middle (the title sits above it when there is a description).
    fn row_center_offset(&mut self, label: &str) -> f32 {
        let texts = self.frame(vec![]);
        let Some(title) = texts.iter().find(|text| text.text == label) else { return 0.0 };
        // A description sits 2 px under the title, 14 px tall: the control is centred on both.
        let has_description = texts.iter().any(|text| {
            text.rect.top() > title.rect.bottom() && text.rect.top() < title.rect.bottom() + 6.0
                && (text.rect.left() - title.rect.left()).abs() < 1.0
        });
        if has_description { 8.0 } else { 0.0 }
    }

    /// Types `text` into the field at `pos`: a click focuses it, Ctrl+A selects what is there, Enter ends.
    pub fn type_into(&mut self, pos: Pos2, text: &str) {
        self.click(pos);
        let select_all = egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        self.frame(vec![select_all]);
        self.frame(vec![egui::Event::Text(text.to_owned())]);
        self.key(egui::Key::Enter, Modifiers::NONE);
    }

    /// Presses `key` with `modifiers`.
    pub fn key(&mut self, key: egui::Key, modifiers: Modifiers) {
        let press = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        self.frame(vec![egui::Event::ModifiersChanged(modifiers), press]);
        let release = egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers };
        self.frame(vec![release, egui::Event::ModifiersChanged(Modifiers::NONE)]);
    }

    /// The Settings window's rect on screen: centred, 880 × 620.
    pub fn window(&self) -> Rect {
        Rect::from_center_size(Rect::from_min_size(Pos2::ZERO, SCREEN).center(), Vec2::new(880.0, 620.0))
    }

    /// Whether a press reached the board: it would have selected the rectangle under the window.
    pub fn board_was_touched(&self) -> bool {
        !self.app.sel.items.is_empty()
    }

    fn keep_textures(&mut self, delta: &egui::TexturesDelta) {
        for (id, image_deltas) in &delta.set {
            for image_delta in image_deltas {
                self.keep_texture(*id, image_delta);
            }
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    fn keep_texture(&mut self, id: egui::TextureId, image_delta: &egui::epaint::ImageDelta) {
        let egui::ImageData::Color(image) = &image_delta.image;
        let [width, height] = image.size;
        let Some([x, y]) = image_delta.pos else {
            self.textures.insert(id, Texture { size: image.size, pixels: image.pixels.clone() });
            return;
        };
        let Some(texture) = self.textures.get_mut(&id) else { return };
        for row in 0..height {
            for column in 0..width {
                let target = (y + row) * texture.size[0] + x + column;
                if let Some(pixel) = texture.pixels.get_mut(target) {
                    *pixel = image.pixels[row * width + column];
                }
            }
        }
    }

    /// Runs frames for a second, so windows and dialogs finish fading in before a capture.
    pub fn settle(&mut self) {
        for _ in 0..60 {
            self.frame(vec![]);
        }
    }

    /// Draws the last frame in software and writes the Settings window, with the pen render's margins, to `path`.
    pub fn capture(&self, path: &std::path::Path) {
        let primitives = self.ctx.tessellate(self.last_shapes.clone(), self.last_pixels_per_point);
        let window = self.window();
        let origin = pos2(window.left() - CAPTURE_MARGIN_X, window.top() - CAPTURE_MARGIN_TOP);
        let mut canvas = Canvas::new(CAPTURE_SIZE, origin);
        for primitive in &primitives {
            let egui::epaint::Primitive::Mesh(mesh) = &primitive.primitive else { continue };
            canvas.draw_mesh(mesh, primitive.clip_rect, self.textures.get(&mesh.texture_id));
        }
        canvas.save(path);
    }
}

/// Waits while another test (`app_tests`' interface scale test) has the shared interface scale away from 100 %:
/// a frame at another scale moves every row under the pointer.
// ponytail: the settings tests should share one lock on the preferences (request for the lead); until then this
// waits up to 20 s.
fn wait_for_full_scale() {
    for _ in 0..2_000 {
        if (crate::prefs::get().interface_scale - 1.0).abs() < f32::EPSILON {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Every text's string, for failure messages.
pub fn names(texts: &[Painted]) -> Vec<&str> {
    texts.iter().map(|text| text.text.as_str()).collect()
}

fn collect_texts(shape: &egui::Shape, texts: &mut Vec<Painted>) {
    match shape {
        egui::Shape::Text(text) => {
            let rect = Rect::from_min_size(text.pos, text.galley.size());
            let font_size = text.galley.job.sections.first().map_or(0.0, |section| section.format.font_id.size);
            texts.push(Painted { text: text.galley.text().to_owned(), rect, font_size });
        }
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_texts(shape, texts);
            }
        }
        _ => {}
    }
}

/// A software rasteriser for egui's meshes: premultiplied colours blended in gamma space, as egui's own painters
/// blend, so a capture looks like the window.
struct Canvas {
    width: usize,
    height: usize,
    origin: Pos2,
    /// Premultiplied RGBA in 0..=1.
    pixels: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(size: Vec2, origin: Pos2) -> Self {
        let (width, height) = (size.x as usize, size.y as usize);
        Canvas { width, height, origin, pixels: vec![[0.0, 0.0, 0.0, 1.0]; width * height] }
    }

    fn draw_mesh(&mut self, mesh: &egui::Mesh, clip: Rect, texture: Option<&Texture>) {
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let corners = [
                &mesh.vertices[triangle[0] as usize],
                &mesh.vertices[triangle[1] as usize],
                &mesh.vertices[triangle[2] as usize],
            ];
            self.draw_triangle(corners, clip, texture);
        }
    }

    fn draw_triangle(&mut self, corners: [&egui::epaint::Vertex; 3], clip: Rect, texture: Option<&Texture>) {
        let points = corners.map(|vertex| vertex.pos - self.origin.to_vec2());
        let clip = clip.translate(-self.origin.to_vec2());
        let bounds = Rect::from_points(&points).intersect(clip);
        let min_x = bounds.left().max(0.0);
        let max_x = bounds.right().min(self.width as f32);
        let min_y = bounds.top().max(0.0);
        let max_y = bounds.bottom().min(self.height as f32);
        if min_x >= max_x || min_y >= max_y {
            return;
        }
        let area = edge(points[0], points[1], points[2]);
        if area.abs() < f32::EPSILON {
            return;
        }
        for y in (min_y.floor() as usize)..(max_y.ceil() as usize).min(self.height) {
            for x in (min_x.floor() as usize)..(max_x.ceil() as usize).min(self.width) {
                let center = pos2(x as f32 + 0.5, y as f32 + 0.5);
                if !clip.contains(center) {
                    continue;
                }
                let weights = [
                    edge(points[1], points[2], center) / area,
                    edge(points[2], points[0], center) / area,
                    edge(points[0], points[1], center) / area,
                ];
                if weights.iter().any(|weight| *weight < -1e-4) {
                    continue;
                }
                let color = shade(corners, weights, texture);
                let pixel = &mut self.pixels[y * self.width + x];
                for channel in 0..4 {
                    pixel[channel] = color[channel] + pixel[channel] * (1.0 - color[3]);
                }
            }
        }
    }

    fn save(&self, path: &std::path::Path) {
        let mut image = image::RgbaImage::new(self.width as u32, self.height as u32);
        for (index, pixel) in self.pixels.iter().enumerate() {
            let to_byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
            let rgba = image::Rgba([to_byte(pixel[0]), to_byte(pixel[1]), to_byte(pixel[2]), 255]);
            image.put_pixel((index % self.width) as u32, (index / self.width) as u32, rgba);
        }
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).unwrap();
        }
        image.save(path).unwrap();
    }
}

fn edge(a: Pos2, b: Pos2, point: Pos2) -> f32 {
    (b.x - a.x) * (point.y - a.y) - (b.y - a.y) * (point.x - a.x)
}

/// The premultiplied colour at a point of a triangle: the vertex colours times the texture, both interpolated.
fn shade(corners: [&egui::epaint::Vertex; 3], weights: [f32; 3], texture: Option<&Texture>) -> [f32; 4] {
    let mut color = [0.0; 4];
    let mut uv = [0.0; 2];
    for (vertex, weight) in corners.iter().zip(weights) {
        let rgba = vertex.color.to_array();
        for channel in 0..4 {
            color[channel] += f32::from(rgba[channel]) / 255.0 * weight;
        }
        uv[0] += vertex.uv.x * weight;
        uv[1] += vertex.uv.y * weight;
    }
    let Some(texture) = texture else { return color };
    let sample = sample(texture, uv);
    [color[0] * sample[0], color[1] * sample[1], color[2] * sample[2], color[3] * sample[3]]
}

/// A bilinear sample of `texture` at `uv` (0..=1), premultiplied RGBA in 0..=1.
fn sample(texture: &Texture, uv: [f32; 2]) -> [f32; 4] {
    let [width, height] = texture.size;
    let x = (uv[0] * width as f32 - 0.5).clamp(0.0, (width - 1) as f32);
    let y = (uv[1] * height as f32 - 0.5).clamp(0.0, (height - 1) as f32);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(width - 1), (y0 + 1).min(height - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let texel = |column: usize, row: usize| texture.pixels[row * width + column].to_array();
    let channel = |index: usize| {
        let top = f32::from(texel(x0, y0)[index]) * (1.0 - fx) + f32::from(texel(x1, y0)[index]) * fx;
        let bottom = f32::from(texel(x0, y1)[index]) * (1.0 - fx) + f32::from(texel(x1, y1)[index]) * fx;
        (top * (1.0 - fy) + bottom * fy) / 255.0
    };
    [channel(0), channel(1), channel(2), channel(3)]
}

/// Where a capture run writes its PNGs: `FC_CAPTURE_DIR`, or nowhere (normal test runs write nothing).
pub fn capture_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("FC_CAPTURE_DIR").map(std::path::PathBuf::from)
}
