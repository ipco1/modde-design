//! Shared projection for Design's viewport and raster export. Each context is composited in isolation at
//! the layer's position in the 2D draw order.

use super::{MAX_SCALE, MIN_SCALE, Png, pixels, png};
use fc_core::design_tree::tree_parent;
use fc_core::export::svg::{self, ProjectionPicture, SkippedItem};
use fc_core::math::Aabb;
use fc_core::projection::{Camera, NestedDepth, Plane, Scopes, Space};
use fc_core::{Document, Id, Item, ItemKind, Transform, V2, v2};
use resvg::tiny_skia::Pixmap;
use std::collections::HashMap;

// ponytail: cap CPU work, hierarchy and texture memory for the reference compositor. Over-budget scenes
// fail explicitly; increasing these limits is not a substitute for profiling the interactive path.
const MAX_LAYERS: usize = 64;
const MAX_NESTING: usize = 16;
pub const MAX_CONTEXTS: usize = 16;
const MAX_PIXELS: u64 = 4_194_304;
const MAX_TEXTURE_PIXELS: u64 = 8_388_608;
pub const MAX_CONTEXT_PIXELS: u64 = 8_388_608;
const MAX_SAMPLES: u64 = 32_000_000;

type ReadAsset<'a> = dyn Fn(&str) -> Option<Vec<u8>> + 'a;

struct Texture {
    plane: Plane,
    bounds: Aabb,
    pixels: Pixmap,
    opacity: f32,
    item: Id,
    clips: Vec<Clip>,
}

#[derive(Clone, Copy)]
struct Clip {
    plane: Plane,
    size: V2,
    radius: f32,
    is_2d: bool,
}

impl Clip {
    fn camera(self, camera: Camera) -> Camera {
        if self.is_2d { Camera { distance: None, ..camera } } else { camera }
    }

    fn contains(self, camera: Camera, point: V2) -> bool {
        let Some((uv, _)) = self.plane.sample(self.camera(camera), point) else { return false };
        let x = ((uv.x - 0.5).abs() - 0.5) * self.size.x + self.radius;
        let y = ((uv.y - 0.5).abs() - 0.5) * self.size.y + self.radius;
        x.max(0.0).powi(2) + y.max(0.0).powi(2) <= self.radius * self.radius
    }
}

fn frame_clip(item: &Item, space: Space, is_2d: bool) -> Option<Clip> {
    let ItemKind::Frame(frame) = &item.kind else { return None };
    if !frame.clips_content {
        return None;
    }
    let size = item.transform.size;
    Some(Clip {
        plane: space.plane(item.transform, size),
        size,
        radius: frame.radius.clamp(0.0, size.x.min(size.y).max(0.0) * 0.5),
        is_2d,
    })
}

pub struct Composited {
    /// Bounds of the sample grid in projected world coordinates.
    pub bounds: Aabb,
    pub pixels: Pixmap,
    items: Vec<Id>,
    /// Zero for clear pixels; otherwise the frontmost contributing texture plus one.
    hits: Vec<u8>,
}

impl Composited {
    pub fn hit(&self, point: V2) -> Option<Id> {
        let size = self.bounds.max - self.bounds.min;
        let offset = point - self.bounds.min;
        let (width, height) = (self.pixels.width(), self.pixels.height());
        let x = offset.x / size.x * width as f32;
        let y = offset.y / size.y * height as f32;
        if !(0.0..width as f32).contains(&x) || !(0.0..height as f32).contains(&y) {
            return None;
        }
        let hit = self.hits[(y as usize) * width as usize + x as usize];
        hit.checked_sub(1).map(|index| self.items[index as usize])
    }
}

pub struct Scene<'a> {
    camera: Camera,
    pub bounds: Aabb,
    layers: Vec<Layer<'a>>,
}

struct Layer<'a> {
    item: &'a Item,
    space: Space,
    clips: Vec<Clip>,
    flattened: Option<Box<Scene<'a>>>,
    opacity: f32,
}

#[derive(Default)]
struct Budget {
    texture_pixels: u64,
    samples: u64,
}

impl<'a> Scene<'a> {
    pub fn new(doc: &'a Document, root: Id, scopes: &Scopes) -> Result<Self, String> {
        let item = doc.item(root).ok_or_else(|| format!("3D root {root} does not exist"))?;
        let effect = item.projection.ok_or_else(|| format!("item {root} has no 3D settings"))?;
        let camera = Camera { center: effect.pivot_world(item), distance: effect.distance };
        let mut children: HashMap<Id, Vec<&Item>> = HashMap::new();
        let mut count = 0;
        for item in doc.items.iter().filter(|item| scopes.root_of(item.id) == Some(root)) {
            count += 1;
            if count > MAX_LAYERS {
                return Err(format!("a 3D context supports at most {MAX_LAYERS} visible layers"));
            }
            if item.id != root
                && let Some(parent) = tree_parent(item)
            {
                children.entry(parent).or_default().push(item);
            }
        }
        let mut clips = Vec::new();
        let mut ancestor = tree_parent(item);
        for _ in 0..doc.items.len() {
            let Some(parent) = ancestor.and_then(|id| doc.item(id)) else { break };
            if matches!(&parent.kind, ItemKind::Group(group) if group.is_mask) {
                return Err(format!("3D projection inside mask group {} is not supported", parent.name));
            }
            // ponytail: the SVG wrapper isolates ancestor opacity but the 2D canvas does not.
            if parent.transform.opacity != 1.0 {
                return Err(format!("3D projection inside {} requires the container's opacity to be 100%", parent.name));
            }
            if let Some(clip) = frame_clip(parent, Space::default(), true) {
                clips.push(clip);
                if clips.len() > MAX_NESTING {
                    return Err(format!("a 3D context supports at most {MAX_NESTING} surrounding clips"));
                }
            }
            ancestor = tree_parent(parent);
        }
        let mut scene = Self { camera, bounds: item.transform.aabb(), layers: Vec::new() };
        scene.collect(item, Space::default(), &clips, &children, 0, false)?;
        Ok(scene)
    }

    fn collect(
        &mut self,
        item: &'a Item,
        mut space: Space,
        clips: &[Clip],
        children: &HashMap<Id, Vec<&'a Item>>,
        level: usize,
        flatten_root: bool,
    ) -> Result<(), String> {
        if level > MAX_NESTING {
            return Err(format!("a 3D context supports at most {MAX_NESTING} nested levels"));
        }
        if !fc_core::projection::supports(item) {
            return Err(format!("3D projection does not support {} ({})", item.name, item.kind.label()));
        }
        let mut flattened = false;
        if let Some(effect) = item.projection.filter(|_| !flatten_root) {
            effect.validate().map_err(|error| error.to_string())?;
            // ponytail: one camera per isolated context; nested cameras do not silently override it.
            if level != 0 && effect.distance.is_some() {
                return Err(format!("set Perspective on the 3D context root, not on {}", item.name));
            }
            space = space.with_effect(effect, effect.pivot_world(item));
            flattened = effect.nested == NestedDepth::Flatten;
        }
        if item.paint.as_ref().is_some_and(|paint| {
            paint.blend != fc_core::paint::BlendMode::Normal
                || paint.visible_effects().any(|effect| matches!(effect, fc_core::paint::EffectKind::BackgroundBlur { .. }))
        }) {
            return Err(format!("3D projection does not support blend modes or background blur on {}", item.name));
        }
        if !flattened && !flatten_root && children.contains_key(&item.id) && item.transform.opacity != 1.0 {
            // ponytail: group opacity needs a second isolation boundary; use Flatten to keep its existing 2D meaning.
            return Err(format!("{} has container opacity; use Flatten or set opacity to 100%", item.name));
        }
        if matches!(item.kind, ItemKind::Group(_)) && item.paint.is_some() {
            return Err(format!("3D projection does not support group effects on {}", item.name));
        }
        if flattened {
            // ponytail: project the local children with parallel rays, keeping their own foreshortening
            // and occlusion. Only the resulting plane can participate in the enclosing depth context.
            let mut local = Scene {
                camera: Camera { center: item.transform.pos, distance: None },
                bounds: item.transform.aabb(),
                layers: Vec::new(),
            };
            local.collect(item, Space::default(), &[], children, level, true)?;
            self.layers.push(Layer {
                item, space, clips: clips.to_vec(), flattened: Some(Box::new(local)), opacity: item.transform.opacity,
            });
            return Ok(());
        }
        if !matches!(item.kind, ItemKind::Group(_)) {
            let opacity = if flatten_root { 1.0 } else { item.transform.opacity };
            self.layers.push(Layer { item, space, clips: clips.to_vec(), flattened: None, opacity });
        }
        let mut child_clips = clips.to_vec();
        if let Some(clip) = frame_clip(item, space, false) {
            child_clips.push(clip);
        }
        for child in children.get(&item.id).into_iter().flatten() {
            self.collect(child, space, &child_clips, children, level + 1, false)?;
        }
        Ok(())
    }

    pub fn composite(self, read_asset: &ReadAsset<'_>, scale: f32) -> Result<Composited, String> {
        self.composite_with(read_asset, scale.clamp(MIN_SCALE, MAX_SCALE), &mut Budget::default())
    }

    fn composite_with(
        self, read_asset: &ReadAsset<'_>, scale: f32, budget: &mut Budget,
    ) -> Result<Composited, String> {
        let mut textures = Vec::new();
        let mut bounds = None;
        for layer in self.layers {
            let flattened = layer.flattened.is_some();
            let (size, transform, source) = if let Some(local) = layer.flattened {
                let picture = local.composite_with(read_asset, scale, budget)?;
                let size = picture.bounds.max - picture.bounds.min;
                let center = (picture.bounds.min + picture.bounds.max) * 0.5;
                (size, Transform::new(center, size), Source::Raster(picture.pixels))
            } else {
                let picture = svg::item_picture(layer.item, read_asset)
                    .map_err(|error| format!("cannot project {}: {error}", layer.item.name))?;
                (picture.size, layer.item.transform, Source::Svg(picture.svg))
            };
            let plane = layer.space.plane(transform, size);
            let Some(mut region) = plane.bounds(self.camera) else { continue };
            for clip in &layer.clips {
                region = match clip.plane.bounds(clip.camera(self.camera)) {
                    Some(bounds) => intersection(region, bounds),
                    None => Aabb { min: region.max, max: region.min },
                };
            }
            if let ItemKind::Frame(frame) = &layer.item.kind
                && frame.clips_content
                && frame_has_no_paint(layer.item)
                && !flattened
            {
                // Transparent artboards still define their frame, not the transparent texture margin.
                if let Some(frame_bounds) = layer.space.plane(transform, transform.size).bounds(self.camera) {
                    let frame_bounds = intersection(region, frame_bounds);
                    if frame_bounds.min.x < frame_bounds.max.x && frame_bounds.min.y < frame_bounds.max.y {
                        bounds = Some(union(bounds, frame_bounds));
                    }
                }
                continue;
            }
            if region.max.x <= region.min.x || region.max.y <= region.min.y {
                continue;
            }
            bounds = Some(union(bounds, region));
            if layer.opacity == 0.0 {
                continue;
            }
            let pixels = match source {
                Source::Raster(pixels) => pixels,
                Source::Svg(svg) => {
                    let (width, height) = dimensions(size, scale * transform.scale.abs());
                    budget.charge_texture(width, height)?;
                    pixels(&svg, size, width, height)?
                }
            };
            textures.push(Texture { plane, bounds: region, pixels,
                opacity: layer.opacity, item: layer.item.id, clips: layer.clips });
        }
        let region = sample_grid(bounds.unwrap_or(self.bounds), scale);
        let (width, height) = dimensions(region.max - region.min, scale);
        if u64::from(width) * u64::from(height) > MAX_PIXELS {
            return Err("3D context exceeds the output pixel budget; use a smaller scale".into());
        }
        budget.charge_texture(width, height)?;
        let size = region.max - region.min;
        let step = v2(size.x / width as f32, size.y / height as f32);
        let size_in_pixels = u64::from(width) * u64::from(height);
        let fragment_work = textures.iter().fold(0_u64, |work, texture| {
            let span = texture.bounds.max - texture.bounds.min;
            let (width, height) = dimensions(span, scale);
            let samples = (u64::from(width) * u64::from(height)).saturating_mul(1 + texture.clips.len() as u64);
            work.saturating_add(samples)
        });
        let work = (size_in_pixels * textures.len() as u64).saturating_add(fragment_work);
        budget.samples = budget.samples.saturating_add(work);
        if budget.samples > MAX_SAMPLES {
            return Err("3D context exceeds the depth sample budget; use a smaller scale".into());
        }
        let mut pixels = Pixmap::new(width, height).ok_or("3D projection has no size")?;
        let mut hits = vec![0; size_in_pixels as usize];
        let mut fragments = Vec::with_capacity(textures.len());
        for y in 0..height {
            for x in 0..width {
                let point = region.min + v2((x as f32 + 0.5) * step.x, (y as f32 + 0.5) * step.y);
                for (index, texture) in textures.iter().enumerate() {
                    if let Some((depth, rgba)) = texture.sample(self.camera, point) {
                        fragments.push((depth, index, rgba));
                    }
                }
                if fragments.is_empty() {
                    continue;
                }
                // Coplanar artwork follows its 2D order. Actual depth wins everywhere else, including
                // on opposite sides of the intersection of two planes.
                fragments.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                let index = (y * width + x) as usize;
                let mut color = [0; 4];
                for &(_, _, foreground) in &fragments {
                    color = over(foreground, color);
                }
                pixels.data_mut()[4 * index..4 * index + 4].copy_from_slice(&color);
                if let Some((_, front, _)) = fragments.last() {
                    hits[index] = (*front + 1) as u8;
                }
                fragments.clear();
            }
        }
        Ok(Composited { bounds: region, pixels, hits, items: textures.iter().map(|texture| texture.item).collect() })
    }
}

enum Source {
    Raster(Pixmap),
    Svg(String),
}

impl Budget {
    fn charge_texture(&mut self, width: u32, height: u32) -> Result<(), String> {
        self.texture_pixels = self.texture_pixels.saturating_add(u64::from(width) * u64::from(height));
        if self.texture_pixels > MAX_TEXTURE_PIXELS {
            return Err("3D context exceeds the texture pixel budget; use a smaller scale".into());
        }
        Ok(())
    }
}

fn frame_has_no_paint(item: &Item) -> bool {
    item.style.fill.0[3] == 0 && (item.style.stroke.0[3] == 0 || item.style.stroke_width == 0.0)
        && item.paint.as_ref().is_none_or(|paint| paint.is_empty())
}

impl Texture {
    fn sample(&self, camera: Camera, point: V2) -> Option<(f32, [u8; 4])> {
        if !self.bounds.contains(point) || !self.clips.iter().all(|clip| clip.contains(camera, point)) {
            return None;
        }
        let (uv, depth) = self.plane.sample(camera, point)?;
        // ponytail: nearest filtering on the perspective warp; linear filtering when egui displays the result.
        let x = ((uv.x * self.pixels.width() as f32) as u32).min(self.pixels.width() - 1);
        let y = ((uv.y * self.pixels.height() as f32) as u32).min(self.pixels.height() - 1);
        let offset = (y * self.pixels.width() + x) as usize * 4;
        let rgba = std::array::from_fn(|c| (self.pixels.data()[offset + c] as f32 * self.opacity).round() as u8);
        (rgba[3] != 0).then_some((depth, rgba))
    }
}

fn over(foreground: [u8; 4], background: [u8; 4]) -> [u8; 4] {
    let remaining = 255 - u16::from(foreground[3]);
    std::array::from_fn(|c| foreground[c] + ((u16::from(background[c]) * remaining + 127) / 255) as u8)
}

fn dimensions(size: V2, scale: f32) -> (u32, u32) {
    ((size.x * scale).round().max(1.0) as u32, (size.y * scale).round().max(1.0) as u32)
}

fn sample_grid(bounds: Aabb, scale: f32) -> Aabb {
    let min = v2((bounds.min.x * scale).floor(), (bounds.min.y * scale).floor());
    let max = v2((bounds.max.x * scale).ceil(), (bounds.max.y * scale).ceil()).max(min + v2(1.0, 1.0));
    Aabb { min: min / scale, max: max / scale }
}

fn intersection(a: Aabb, b: Aabb) -> Aabb {
    Aabb { min: a.min.max(b.min), max: a.max.min(b.max) }
}

fn union(current: Option<Aabb>, next: Aabb) -> Aabb {
    current.map_or(next, |a| Aabb { min: a.min.min(next.min), max: a.max.max(next.max) })
}

/// Render a selection to PNG, using exactly the legacy renderer if no visible 3D context is selected.
pub fn design_png(
    doc: &Document,
    items: &[Id],
    read_asset: &ReadAsset<'_>,
    scale: f32,
) -> Result<(Png, Vec<SkippedItem>), String> {
    let scopes = Scopes::new(doc);
    let roots = scopes.selected_roots(doc, items);
    if roots.is_empty() {
        let flat = svg::export(doc, items, read_asset).map_err(|error| error.to_string())?;
        return Ok((png(&flat.svg, flat.size, scale)?, flat.skipped));
    }
    if roots.len() > MAX_CONTEXTS {
        return Err(format!("an export supports at most {MAX_CONTEXTS} 3D contexts"));
    }
    if items.iter().any(|id| scopes.root_of(*id).is_some_and(|root| root != *id)) {
        return Err("export the whole 3D context, not one of its nested layers".into());
    }
    if let [root] = items
        && roots.contains(root)
    {
        let scale = scale.clamp(MIN_SCALE, MAX_SCALE);
        let picture = Scene::new(doc, *root, &scopes)?.composite(read_asset, scale)?;
        let bytes = picture.pixels.encode_png().map_err(|error| format!("PNG encoding failed: {error}"))?;
        return Ok((Png { bytes, width: picture.pixels.width(), height: picture.pixels.height(), scale }, Vec::new()));
    }
    let mut pictures = HashMap::new();
    let mut total_pixels = 0;
    for root in doc.items.iter().map(|item| item.id).filter(|id| roots.contains(id)) {
        let picture = Scene::new(doc, root, &scopes)?.composite(read_asset, scale)?;
        total_pixels += u64::from(picture.pixels.width()) * u64::from(picture.pixels.height());
        if total_pixels > MAX_CONTEXT_PIXELS {
            return Err("3D contexts exceed the combined export pixel budget".into());
        }
        let png = picture.pixels.encode_png().map_err(|error| format!("PNG encoding failed: {error}"))?;
        pictures.insert(root, ProjectionPicture { bounds: picture.bounds, png });
    }
    let output = svg::export_raster(doc, items, read_asset, &pictures).map_err(|error| error.to_string())?;
    Ok((png(&output.svg, output.size, scale)?, output.skipped))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::projection::Projection;
    use fc_core::{Rgba, kinds::frame::Frame};

    #[test]
    fn projected_preview_and_export_match_depth_at_eight_pixels() {
        let mut doc = Document::default();
        let center = v2(320.0, 240.0);
        let root = doc.add_item(ItemKind::Frame(Frame::default()), center, v2(640.0, 480.0));
        let artboard = doc.item_mut(root).unwrap();
        artboard.style.fill = Rgba::TRANSPARENT;
        artboard.projection = Some(Projection { distance: Some(800.0), ..Projection::default() });
        let mut planes = Vec::new();
        for (color, angle) in [(Rgba::rgb(235, 64, 112), 38.0), (Rgba::rgb(36, 159, 214), -38.0)] {
            let id = doc.add_item(ItemKind::Rect { radius: 0.0 }, center, v2(300.0, 220.0));
            let item = doc.item_mut(id).unwrap();
            item.frame = Some(root);
            item.style.fill = color;
            item.projection = Some(Projection { rotation_y_deg: angle, ..Projection::default() });
            planes.push((id, color.0));
        }
        let preview = Scene::new(&doc, root, &Scopes::new(&doc)).unwrap().composite(&|_| None, 1.0).unwrap();
        let (export, skipped) = design_png(&doc, &[root], &|_| None, 1.0).unwrap();
        assert!(skipped.is_empty());
        let export = Pixmap::decode_png(&export.bytes).unwrap();
        for y in [165, 215, 260, 310] {
            for (x, (id, expected)) in [248, 392].into_iter().zip(&planes) {
                assert_eq!(preview.hit(v2(x as f32 + 0.5, y as f32 + 0.5)), Some(*id));
                let offset = 4 * (y * 640 + x);
                assert_eq!(&export.data()[offset..offset + 4], expected);
            }
        }
        assert_eq!(preview.pixels.data(), export.data());
        assert_eq!(&export.data()[0..4], &[0, 0, 0, 0]);
    }

    #[test]
    fn over_budget_context_refuses_to_render_instead_of_falling_back_to_2d() {
        let mut doc = Document::default();
        let id = doc.add_item(ItemKind::Rect { radius: 0.0 }, V2::ZERO, v2(3000.0, 3000.0));
        doc.item_mut(id).unwrap().projection = Some(Projection::default());
        let Err(error) = design_png(&doc, &[id], &|_| None, 1.0) else { panic!("render should exceed the budget") };
        assert!(error.contains("pixel budget"), "{error}");
    }

    #[test]
    fn projected_context_inside_a_translucent_2d_frame_is_rejected_by_both_paths() {
        let mut doc = Document::default();
        let frame = doc.add_item(ItemKind::Frame(Frame::default()), V2::ZERO, v2(160.0, 120.0));
        doc.item_mut(frame).unwrap().transform.opacity = 0.5;
        let layer = doc.add_item(ItemKind::Rect { radius: 0.0 }, V2::ZERO, v2(80.0, 60.0));
        let item = doc.item_mut(layer).unwrap();
        item.frame = Some(frame);
        item.projection = Some(Projection::default());

        let Err(preview) = Scene::new(&doc, layer, &Scopes::new(&doc)) else {
            panic!("preview must not ignore ancestor opacity");
        };
        let Err(export) = design_png(&doc, &[frame], &|_| None, 1.0) else {
            panic!("export must not disagree with the preview");
        };
        assert!(preview.contains("opacity to be 100%"), "{preview}");
        assert_eq!(preview, export);
    }

    #[test]
    fn flatten_places_the_whole_local_composite_at_the_containers_depth() {
        let mut doc = Document::default();
        let center = v2(60.0, 60.0);
        let root = doc.add_item(ItemKind::Frame(Frame::default()), center, v2(120.0, 120.0));
        let artboard = doc.item_mut(root).unwrap();
        artboard.style.fill = Rgba::TRANSPARENT;
        artboard.projection = Some(Projection::default());
        let container = doc.add_item(ItemKind::Frame(Frame::default()), center, v2(100.0, 100.0));
        let item = doc.item_mut(container).unwrap();
        item.frame = Some(root);
        item.style.fill = Rgba::TRANSPARENT;
        let child = doc.add_item(ItemKind::Rect { radius: 0.0 }, center, v2(80.0, 80.0));
        let item = doc.item_mut(child).unwrap();
        item.frame = Some(container);
        item.projection = Some(Projection { z: 10.0, ..Projection::default() });
        let neighbor = doc.add_item(ItemKind::Rect { radius: 0.0 }, center, v2(80.0, 80.0));
        let item = doc.item_mut(neighbor).unwrap();
        item.frame = Some(root);
        item.projection = Some(Projection { z: 5.0, ..Projection::default() });

        let front = |doc: &Document| {
            Scene::new(doc, root, &Scopes::new(doc)).unwrap().composite(&|_| None, 1.0).unwrap().hit(center)
        };
        assert_eq!(front(&doc), Some(child));
        doc.item_mut(container).unwrap().projection = Some(Projection { nested: NestedDepth::Flatten, ..Projection::default() });
        assert_eq!(front(&doc), Some(neighbor));
        doc.item_mut(neighbor).unwrap().is_hidden = true;
        assert_eq!(front(&doc), Some(container));
    }
}
