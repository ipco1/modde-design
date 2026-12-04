//! Headless captures of Settings › Agent and MCP, Notifications and Language and region, light and dark, to put
//! next to the Pencil renders in `docs/design/review/settings/`. A whole app frame runs without a window and its
//! meshes are filled by a small CPU rasterizer (nearest texel, blending in gamma space as egui's renderers do).
//!
//! Not a check: run it by hand when the look changes.
//! `scripts/cargo-limited.sh test -p fc-app track_d_captures -- --ignored --test-threads=1`

use super::full_app::AppHarness;
use crate::settings::Section;
use crate::theme::{self, ThemeMode};
use eframe::egui::{self, Color32, Pos2, Rect, TextureId, Vec2, epaint};
use fc_core::remote::{ClientHello, Request};
use std::collections::HashMap;

/// The pen renders sections with a 48 px margin on the sides, 36 above and 60 below the 880 px window.
const MARGIN_SIDE: f32 = 48.0;
const MARGIN_TOP: f32 = 36.0;
const MARGIN_BOTTOM: f32 = 60.0;

/// The textures uploaded so far, applied in order (whole images and patches).
fn textures(delta: &egui::TexturesDelta) -> HashMap<TextureId, epaint::ColorImage> {
    let mut textures: HashMap<TextureId, epaint::ColorImage> = HashMap::new();
    for (id, image_delta) in delta.set.iter().flat_map(|(id, deltas)| deltas.iter().map(move |delta| (id, delta))) {
        let epaint::ImageData::Color(image) = &image_delta.image;
        match image_delta.pos {
            None => {
                textures.insert(*id, (**image).clone());
            }
            Some([left, top]) => {
                let Some(target) = textures.get_mut(id) else { continue };
                for y in 0..image.size[1] {
                    for x in 0..image.size[0] {
                        let (tx, ty) = (left + x, top + y);
                        if tx < target.size[0] && ty < target.size[1] {
                            target.pixels[ty * target.size[0] + tx] = image.pixels[y * image.size[0] + x];
                        }
                    }
                }
            }
        }
    }
    textures
}

/// Premultiplied RGBA in 0..=1.
pub(crate) type Pixel = [f32; 4];

/// The last frame drawn by a small CPU rasterizer: premultiplied pixels, the width and the height.
pub(crate) fn rasterize(harness: &mut AppHarness) -> (Vec<Pixel>, usize, usize) {
    let output = harness.last_output.take().expect("a frame ran");
    let pixels_per_point = 1.0;
    let primitives = harness.ctx.tessellate(output.shapes, pixels_per_point);
    let textures = textures(&harness.textures);
    let width = harness.screen.x as usize;
    let height = harness.screen.y as usize;
    let mut canvas = vec![[0.0_f32; 4]; width * height];
    for primitive in primitives {
        let epaint::Primitive::Mesh(mesh) = primitive.primitive else { continue };
        let Some(texture) = textures.get(&mesh.texture_id) else { continue };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width as f32, height as f32));
        let clip = primitive.clip_rect.intersect(screen);
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(|index| &mesh.vertices[index as usize]);
            fill_triangle(&mut canvas, width, clip, [a, b, c], texture);
        }
    }
    (canvas, width, height)
}

fn edge(a: Pos2, b: Pos2, p: Pos2) -> f32 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}

fn fill_triangle(
    canvas: &mut [Pixel],
    width: usize,
    clip: Rect,
    corners: [&epaint::Vertex; 3],
    texture: &epaint::ColorImage,
) {
    let [a, b, c] = corners;
    let area = edge(a.pos, b.pos, c.pos);
    if area.abs() < 1e-8 {
        return;
    }
    let bounds = Rect::from_points(&[a.pos, b.pos, c.pos]).intersect(clip);
    if !bounds.is_positive() {
        return;
    }
    let (x0, x1) = (bounds.min.x.floor().max(0.0) as usize, bounds.max.x.ceil() as usize);
    let (y0, y1) = (bounds.min.y.floor().max(0.0) as usize, bounds.max.y.ceil() as usize);
    let color = |vertex: &epaint::Vertex| vertex.color.to_array().map(|channel| f32::from(channel) / 255.0);
    let (ca, cb, cc) = (color(a), color(b), color(c));
    for y in y0..y1 {
        for x in x0..x1 {
            let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
            if !clip.contains(p) {
                continue;
            }
            let wa = edge(b.pos, c.pos, p) / area;
            let wb = edge(c.pos, a.pos, p) / area;
            let wc = 1.0 - wa - wb;
            if wa < -1e-4 || wb < -1e-4 || wc < -1e-4 {
                continue;
            }
            let u = wa * a.uv.x + wb * b.uv.x + wc * c.uv.x;
            let v = wa * a.uv.y + wb * b.uv.y + wc * c.uv.y;
            let tx = ((u * texture.size[0] as f32) as usize).min(texture.size[0] - 1);
            let ty = ((v * texture.size[1] as f32) as usize).min(texture.size[1] - 1);
            let texel = texture.pixels[ty * texture.size[0] + tx].to_array().map(|channel| f32::from(channel) / 255.0);
            let mut source = [0.0; 4];
            for channel in 0..4 {
                let vertex = wa * ca[channel] + wb * cb[channel] + wc * cc[channel];
                source[channel] = vertex * texel[channel];
            }
            let target = &mut canvas[y * width + x];
            let keep = 1.0 - source[3];
            for channel in 0..4 {
                target[channel] = source[channel] + target[channel] * keep;
            }
        }
    }
}

/// Writes the Settings window (with the pen's margins) of the last frame to `docs/design/review/settings/<name>`.
fn save(harness: &mut AppHarness, name: &str) {
    let (canvas, width, _) = rasterize(harness);
    let window = harness.window();
    let crop = Rect::from_min_max(
        window.min - Vec2::new(MARGIN_SIDE, MARGIN_TOP),
        window.max + Vec2::new(MARGIN_SIDE, MARGIN_BOTTOM),
    );
    let (left, top) = (crop.min.x as usize, crop.min.y as usize);
    let (crop_width, crop_height) = (crop.width() as u32, crop.height() as u32);
    let image = image::RgbaImage::from_fn(crop_width, crop_height, |x, y| {
        let pixel = canvas[(top + y as usize) * width + left + x as usize];
        let rgba = Color32::from_rgba_premultiplied(
            (pixel[0] * 255.0).round() as u8,
            (pixel[1] * 255.0).round() as u8,
            (pixel[2] * 255.0).round() as u8,
            255,
        );
        image::Rgba(rgba.to_array())
    });
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/review/settings");
    image.save(dir.join(name)).expect("the capture is written");
}

fn hello(name: &str, session: u64, version: &str) -> ClientHello {
    ClientHello { client: name.into(), session, fc_mcp_version: version.into() }
}

/// The pen's Connected list: Kiro connected and editing, T3 Code seen yesterday, Claude Desktop with an old fc-mcp.
#[cfg(unix)]
fn pens_agents(harness: &mut AppHarness) {
    use fc_core::{Command, ItemKind, command, v2};
    let kiro = hello("Kiro", 1, crate::remote::APP_VERSION);
    let note = Command::ItemCreate(command::ItemCreate {
        board: harness.app.current,
        kind: ItemKind::Note { text: "Mood".into() },
        pos: Some(v2(0.0, 0.0)),
        size: None,
        name: None,
        wall: None,
        index: None,
    });
    let agent = Some(fc_core::remote::AgentTurn { client: "Kiro".into(), turn: 1 });
    harness.ask(Request::Apply { command: note, agent }, Some(kiro));
    harness.ask(Request::Hello, Some(hello("Claude Desktop", 3, "0.0.1+old")));
    let yesterday = fc_core::author::unix_ms_now() - 30 * 3_600_000;
    let t3 = crate::remote::KnownAgent { name: "T3 Code".into(), last_seen_ms: yesterday };
    crate::prefs::update(|prefs| prefs.known_agents = vec![t3]);
}

fn scroll_down(harness: &mut AppHarness) {
    let window = harness.window();
    let over_content = window.center() + Vec2::new(100.0, 0.0);
    harness.frame(vec![egui::Event::PointerMoved(over_content)]);
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: Vec2::new(0.0, -600.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    };
    harness.frame(vec![egui::Event::PointerMoved(over_content), wheel]);
    for _ in 0..30 {
        harness.frame(vec![egui::Event::PointerMoved(over_content)]);
    }
}

fn capture(name: &str, section: Section, mode: ThemeMode, prepare: impl FnOnce(&mut AppHarness)) {
    let mut harness = AppHarness::with_textures(&format!("capture-{name}"), true);
    theme::set_mode(&harness.ctx, mode);
    prepare(&mut harness);
    crate::settings::open_at(&mut harness.app, section);
    // Off the window, so no hover shows; then past the window's fade-in.
    harness.frame(vec![egui::Event::PointerMoved(Pos2::new(2.0, 890.0))]);
    for _ in 0..60 {
        harness.frame(vec![]);
    }
    save(&mut harness, name);
}

#[cfg(unix)]
#[test]
#[ignore = "writes the captures into docs/; run by hand"]
fn track_d_captures() {
    let _turn = crate::settings::tests::shared_preferences_turn();
    for (mode, suffix) in [(ThemeMode::Light, ""), (ThemeMode::Dark, "-dark")] {
        capture(&format!("09-notifications{suffix}-track-d.png"), Section::Notifications, mode, |_| {});
        capture(&format!("10-language-region{suffix}-track-d.png"), Section::Region, mode, |_| {});
        capture(&format!("11-agent-mcp{suffix}-track-d.png"), Section::Agent, mode, pens_agents);
        capture(&format!("11-agent-mcp-bottom{suffix}-track-d.png"), Section::Agent, mode, |harness| {
            pens_agents(harness);
            crate::settings::open_at(&mut harness.app, Section::Agent);
            harness.settle();
            scroll_down(harness);
        });
    }
    let stopped = fc_core::remote::PrefsSet { is_agent_server_on: Some(false), ..Default::default() };
    crate::prefs::apply_set(&stopped).expect("valid");
    capture("11-agent-mcp-stopped-track-d.png", Section::Agent, ThemeMode::Light, |_| {});
    let started = fc_core::remote::PrefsSet { is_agent_server_on: Some(true), ..Default::default() };
    crate::prefs::apply_set(&started).expect("valid");
    crate::prefs::update(|prefs| prefs.known_agents.clear());
    let mut harness = AppHarness::new("capture-reset");
    theme::set_mode(&harness.ctx, ThemeMode::Light);
    harness.frame(vec![]);
}
