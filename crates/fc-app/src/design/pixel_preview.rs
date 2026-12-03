//! A 1× raster of the visible Design canvas, using the same artwork renderer as PNG export.

use crate::app::FrankApp;
use crate::canvas::camera::visible_world;
use eframe::egui::{self, Color32, ColorImage, Painter, Rect, TextureHandle};
use fc_core::export::svg::{self, Framing};
use fc_core::{Aabb, BoardId, Document, V2, assets, project, v2};
use std::cell::Cell;
use std::io::Read;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, TryRecvError};

// ponytail: keep one aligned viewport texture and one render in flight. Pan within its margin without re-rendering.
const TILE_SIDE: f32 = 128.0;
const MAX_SIDE: f32 = 2_048.0;
const MAX_ASSET_BYTES: u64 = 24 * 1_024 * 1_024;
// ponytail: under 100% the normal canvas is easier to read; the preference is kept for the next zoom-in.
const MIN_ZOOM: f32 = 1.0;

#[derive(Clone, Copy, PartialEq)]
struct Key {
    board: BoardId,
    revision: u64,
    region: Aabb,
}

type RenderResult = Result<Option<ColorImage>, String>;

#[derive(Default)]
pub(crate) struct Preview {
    pending: Option<(Key, Receiver<RenderResult>)>,
    cached: Option<(Key, Option<TextureHandle>)>,
    warned_about_size: bool,
}

/// True if the pixel preview replaced the normal artwork. Editing and an in-flight render keep the live view.
pub(crate) fn paint(app: &mut FrankApp, painter: &Painter, rect: Rect) -> bool {
    let enabled = app.canvas.view.shows_pixel_preview && super::is_design_board(app);
    let cam = app.canvas.cam;
    let state = &mut app.canvas.view.pixel_preview;
    if !enabled {
        state.cached = None;
    }
    if let Some((key, receiver)) = &state.pending {
        let key = *key;
        let result = match receiver.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Disconnected) => {
                Some(Err("the renderer stopped before producing pixels".into()))
            }
            Err(TryRecvError::Empty) => None,
        };
        if let Some(result) = result {
            state.pending = None;
            if enabled && key.board == app.current && key.revision == app.doc_revision {
                let texture = match result {
                    Ok(image) => image.map(|image| {
                        painter.ctx().load_texture(
                            "design-pixel-preview",
                            image,
                            egui::TextureOptions::NEAREST,
                        )
                    }),
                    Err(error) => {
                        app.status = format!("Pixel preview unavailable: {error}");
                        None
                    }
                };
                state.cached = Some((key, texture));
            }
        }
    }
    if !enabled || cam.zoom < MIN_ZOOM || app.canvas.editing.is_some() {
        return false;
    }
    let visible = visible_world(&cam, rect);
    if let Some((key, texture)) = &state.cached
        && key.board == app.current
        && key.revision == app.doc_revision
        && contains(key.region, visible)
    {
        let Some(texture) = texture else { return false };
        let screen = Rect::from_two_pos(
            cam.to_screen(rect, key.region.min),
            cam.to_screen(rect, key.region.max),
        );
        let uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
        painter
            .with_clip_rect(rect)
            .image(texture.id(), screen, uv, Color32::WHITE);
        return true;
    }
    if state.pending.is_some() {
        return false;
    }
    let Some(region) = render_region(visible) else {
        if !state.warned_about_size {
            state.warned_about_size = true;
            app.status = "Zoom in to use Pixel preview for this view.".into();
        }
        return false;
    };
    state.warned_about_size = false;
    let key = Key {
        board: app.current,
        revision: app.doc_revision,
        region,
    };
    let ctx = painter.ctx().clone();
    let doc = app.doc.clone();
    let asset_dir = project::assets_dir(&app.root);
    let (sender, receiver) = mpsc::sync_channel(1);
    let worker = std::thread::Builder::new()
        .name("design-pixel-preview".into())
        .spawn(move || {
            let result = render(&doc, key.region, &asset_dir);
            if sender.send(result).is_ok() {
                ctx.request_repaint();
            }
        });
    match worker {
        Ok(_) => state.pending = Some((key, receiver)),
        Err(error) => {
            app.status = format!("Could not start Pixel preview: {error}");
            state.cached = Some((key, None));
        }
    }
    false
}

fn contains(outer: Aabb, inner: Aabb) -> bool {
    outer.contains(inner.min) && outer.contains(inner.max)
}

fn render_region(visible: Aabb) -> Option<Aabb> {
    let align = |point: V2, round: fn(f32) -> f32| {
        v2(round(point.x / TILE_SIDE), round(point.y / TILE_SIDE)) * TILE_SIDE
    };
    let padding = v2(TILE_SIDE, TILE_SIDE);
    let padded = Aabb {
        min: align(visible.min, f32::floor) - padding,
        max: align(visible.max, f32::ceil) + padding,
    };
    let size = padded.max - padded.min;
    (size.x > 0.0 && size.y > 0.0 && size.x <= MAX_SIDE && size.y <= MAX_SIDE).then_some(padded)
}

fn render(doc: &Document, region: Aabb, asset_dir: &Path) -> RenderResult {
    let items: Vec<_> = doc
        .items
        .iter()
        .filter(|item| !item.is_hidden && item.transform.aabb().intersects(&region))
        .map(|item| item.id)
        .collect();
    if items.is_empty() {
        return Ok(None);
    }
    let available = Cell::new(MAX_ASSET_BYTES);
    let read = |id: &str| {
        let mut bytes = Vec::new();
        let limit = available.get();
        let mut asset = std::fs::File::open(assets::asset_path(asset_dir, id))
            .ok()?
            .take(limit + 1);
        asset.read_to_end(&mut bytes).ok()?;
        let amount = bytes.len() as u64;
        available.set(limit.saturating_sub(amount));
        (amount <= limit).then_some(bytes)
    };
    let svg = svg::export_framed(
        doc,
        &items,
        &read,
        Framing {
            area: Some(region),
            ..Default::default()
        },
    )
    .map_err(|error| error.to_string())?;
    // ponytail: when raster export cannot draw part of the view, keep the full live canvas rather than hiding it.
    if !svg.skipped.is_empty() {
        return Err(format!(
            "{} layer(s) could not be rasterized",
            svg.skipped.len()
        ));
    }
    let size = (svg.size.x as u32, svg.size.y as u32);
    let pixels = fc_render::raster::pixels(&svg.svg, svg.size, size.0, size.1)?;
    Ok(Some(ColorImage::from_rgba_premultiplied(
        [size.0 as usize, size.1 as usize],
        pixels.data(),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::{ItemKind, Workspace, command};

    #[test]
    fn pixel_preview_preferences_keep_the_grid_and_outlines_independent() {
        let mut prefs = crate::prefs::Prefs::default();
        let set = fc_core::remote::PrefsSet {
            shows_pixel_preview: Some(true),
            ..Default::default()
        };
        crate::prefs::patch(&mut prefs, &set);
        assert!(
            prefs.shows_pixel_preview && prefs.shows_pixel_grid && !prefs.shows_design_outlines
        );
    }

    #[test]
    fn pixel_preview_samples_in_world_units_at_a_negative_origin() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Artwork");
        let create = command::ItemCreate {
            board,
            kind: ItemKind::Rect { radius: 0.0 },
            pos: Some(v2(-8.0, 8.0)),
            size: Some(v2(4.0, 4.0)),
            name: None,
            wall: None,
            index: None,
        };
        command::apply(
            &mut workspace,
            &fc_core::Command::ItemCreate(create),
            &fc_core::Stamp::now(fc_core::Author::User),
        )
        .unwrap();
        let region = Aabb::from_points(v2(-16.0, 0.0), v2(0.0, 16.0));
        let image = render(&workspace.board(board).unwrap().doc, region, Path::new("."))
            .unwrap()
            .unwrap();
        assert_eq!(image.size, [16, 16]);
        assert_eq!(image.pixels[8 * 16 + 5].a(), 0);
        assert!(image.pixels[8 * 16 + 8].a() > 0);
        assert_eq!(image.pixels[8 * 16 + 10].a(), 0);
    }
}
