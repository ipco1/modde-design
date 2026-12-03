//! Design's projected layers are painted from the same pixels as PNG export, not from egui mesh depth.

use super::Camera;
use crate::app::FrankApp;
use eframe::egui::{self, Color32, ColorImage, Context, Painter, Rect, TextureHandle, TextureOptions};
use fc_core::projection::Scopes;
use fc_core::{BoardId, Document, Id, V2, assets, project};
use fc_render::raster::projection::{Composited, MAX_CONTEXT_PIXELS, MAX_CONTEXTS, Scene};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Clone, Copy, PartialEq)]
struct DocumentKey {
    board: BoardId,
    revision: u64,
}

#[derive(Clone, Copy, PartialEq)]
struct RenderKey {
    document: DocumentKey,
    scale: f32,
}

#[derive(Default)]
pub(super) struct Preview {
    document: Option<DocumentKey>,
    scopes: Scopes,
    rendered: Option<RenderKey>,
    pictures: HashMap<Id, Picture>,
    pending: Option<Pending>,
}

struct Picture {
    output: Composited,
    texture: TextureHandle,
}

struct Pending {
    key: RenderKey,
    results: Receiver<RenderReply>,
}

type RenderReply = Result<Vec<(Id, Result<Composited, String>)>, String>;

impl Preview {
    pub(super) fn is_active(&self) -> bool {
        !self.scopes.is_empty()
    }

    pub(super) fn root_of(&self, item: Id) -> Option<Id> {
        self.scopes.root_of(item)
    }

    pub(super) fn paint(&self, root: Id, camera: &Camera, painter: &Painter, rect: Rect) {
        let Some(picture) = self.pictures.get(&root) else { return };
        let bounds = picture.output.bounds;
        let screen = Rect::from_min_max(camera.to_screen(rect, bounds.min), camera.to_screen(rect, bounds.max));
        if screen.intersects(painter.clip_rect()) {
            painter.image(
                picture.texture.id(), screen, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE,
            );
        }
    }

    fn accept(&mut self, ctx: &Context, key: RenderKey, reply: RenderReply) -> Option<String> {
        let mut errors = Vec::new();
        self.rendered = Some(key);
        self.pictures.clear();
        match reply {
            Ok(results) => {
                for (root, result) in results {
                    match result {
                        Ok(output) => {
                            let size = [output.pixels.width() as usize, output.pixels.height() as usize];
                            let image = ColorImage::from_rgba_premultiplied(size, output.pixels.data());
                            let texture = ctx.load_texture(format!("3D context {root}"), image, TextureOptions::LINEAR);
                            self.pictures.insert(root, Picture { output, texture });
                        }
                        Err(error) => errors.push(format!("layer {root}: {error}")),
                    }
                }
            }
            Err(error) => errors.push(error),
        }
        (!errors.is_empty()).then(|| format!("3D preview: {}", errors.join("; ")))
    }
}

/// One pending worker at a time; repeated edits coalesce to the latest revision. Unchanged 2D documents never
/// create a snapshot or worker. During a zoom the previous texture stays visible until the new scale arrives.
pub(super) fn refresh(app: &mut FrankApp, ctx: &Context) {
    let is_design = crate::design::is_design_board(app);
    let document = DocumentKey { board: app.current, revision: app.doc_revision };
    let preview = &mut app.canvas.projection;
    if preview.document != Some(document) {
        preview.document = Some(document);
        preview.scopes = if is_design { Scopes::new(&app.doc) } else { Scopes::default() };
        preview.pictures.clear();
        preview.rendered = None;
    }
    let scale = visible_scale(app.canvas.cam.zoom * ctx.pixels_per_point());
    let key = RenderKey { document, scale };
    if let Some(pending) = preview.pending.take() {
        let reply = match pending.results.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Disconnected) => Err("render worker stopped before returning pixels".into()),
            Err(TryRecvError::Empty) => {
                preview.pending = Some(pending);
                return;
            }
        };
        if pending.key.document == document
            && let Some(error) = preview.accept(ctx, pending.key, reply)
        {
            app.status = error;
        }
    }
    if preview.scopes.is_empty() || preview.rendered == Some(key) {
        return;
    }

    let root_ids: Vec<_> = app.doc.items.iter()
        .filter(|item| preview.scopes.root_of(item.id) == Some(item.id)).map(|item| item.id).collect();
    // ponytail: context and aggregate pixel limits apply to all projected layers on the board, not the 2D path.
    if root_ids.len() > MAX_CONTEXTS {
        preview.rendered = Some(key);
        app.status = format!("3D preview supports at most {MAX_CONTEXTS} contexts per board");
        return;
    }
    // Include surrounding 2D containers so both the preview and export apply the same clips.
    let snapshot = Document {
        items: app.doc.items.iter().filter(|item| {
            preview.scopes.root_of(item.id).is_some() || preview.scopes.contains_context(item.id)
        }).cloned().collect(),
        ..Document::default()
    };
    let directory = project::assets_dir(&app.root);
    let font_assets: Vec<_> = app.ws.project_info(app.current).fonts.iter()
        .flat_map(|font| font.faces.iter().map(|face| face.asset.clone())).collect();
    let repaint = ctx.clone();
    let (sender, results) = mpsc::channel();
    match std::thread::Builder::new().name("design projection".into()).spawn(move || {
        let read_asset = |id: &str| std::fs::read(assets::asset_path(&directory, id)).ok();
        let reply = register_fonts(&font_assets, &read_asset).and_then(|()| {
            let scopes = Scopes::new(&snapshot);
            let mut used_pixels = 0;
            let results = root_ids.into_iter().map(|root| {
                let result = Scene::new(&snapshot, root, &scopes)
                    .and_then(|scene| scene.composite(&read_asset, scale))
                    .and_then(|result| {
                        used_pixels += u64::from(result.pixels.width()) * u64::from(result.pixels.height());
                        if used_pixels > MAX_CONTEXT_PIXELS {
                            return Err("the board exceeds the combined 3D pixel budget; zoom out".into());
                        }
                        Ok(result)
                    });
                (root, result)
            }).collect();
            Ok(results)
        });
        if sender.send(reply).is_ok() {
            repaint.request_repaint();
        }
    }) {
        Ok(_) => preview.pending = Some(Pending { key, results }),
        Err(error) => {
            preview.rendered = Some(key);
            app.status = format!("Could not start 3D preview: {error}");
        }
    }
}

// ponytail: use the shared pixel hit map for picking, but keep the existing 2D editing handles.
pub(super) fn hit(app: &FrankApp, point: V2) -> Option<Option<Id>> {
    let preview = &app.canvas.projection;
    if preview.scopes.is_empty() {
        return None;
    }
    let frames = &app.design_ui.frames;
    Some(app.doc.items.iter().rev().find_map(|item| {
        if item.is_hidden || frames.is_hidden_by_frame(item.id) {
            return None;
        }
        if let Some(root) = preview.root_of(item.id) {
            if item.id != root {
                return None;
            }
            preview.pictures.get(&root)?.output.hit(point)
        } else {
            app.doc.item_contains(item, point, app.time).then_some(item.id)
        }
    }))
}

fn visible_scale(scale: f32) -> f32 {
    // ponytail: power-of-two resolution tiers centered on 1 px/world unit avoid rebuilding for every zoom tick.
    scale.log2().round().clamp(-4.0, 2.0).exp2()
}

pub(crate) fn scope_root(app: &FrankApp, id: Id) -> Option<Id> {
    app.canvas.projection.root_of(id)
}

pub(crate) fn can_export(app: &FrankApp, id: Id) -> bool {
    let scopes = &app.canvas.projection.scopes;
    scopes.contains_context(id)
}

pub(crate) fn register_fonts(
    ids: &[String], read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<(), String> {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static REGISTERED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let mut font_cache = REGISTERED.get_or_init(Default::default).lock().map_err(|error| error.to_string())?;
    for id in ids {
        if !font_cache.contains(id) {
            let bytes = read_asset(id).ok_or_else(|| format!("project font asset {id} is missing"))?;
            fc_render::add_face(bytes);
            font_cache.insert(id.clone());
        }
    }
    Ok(())
}
