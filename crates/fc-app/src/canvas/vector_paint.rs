//! Painting Design shapes (rectangles and ellipses with design paint, polygons, stars, pen paths, frames) from
//! their outline: any closed outline is filled through ear clipping (`fc_core::vector::triangulate`), so concave
//! paths and stars fill right, then the item's design paint (`fc_core::paint`) is drawn as egui can:
//!
//! - fills: the base colour, then each extra fill; gradients as a mesh with a colour per vertex, cut finer as the
//!   shape gets bigger on screen; angular gradients as flat wedges (`angular.rs`); image fills as textured meshes
//!   (fill, fit, crop, tile);
//! - stroke: inside, centre or outside the outline, dashes, round and square caps, round joins;
//! - drop and inner shadows as a few layers of the outline grown or shrunk across the blur;
//!
//! - background blur: a picture of what is behind the shape, blurred and cut to its outline, under its fills
//!   (`media/glass.rs` makes it on a worker thread, the way the SVG export does);
//! - layer blur and blend modes (D7.4, D9.2, D9.5): egui can't do either, so the shape is drawn as one picture made
//!   from the SVG export on a worker thread (`media/glass/layers.rs`, `layer_picture` here): the layer blurred, or
//!   what the layer changes over the items behind it. The picture replaces the shape's own drawing (fills, stroke,
//!   shadows, all of it are in it) once it is ready. Until then, and while a blended layer is being moved, the
//!   shape draws plainly, without the blur or the blend.
//!
//! ponytail: Bevel joins draw as miters. Inner shadows are clipped to the shape's box on screen, not to its outline.
//! A group's blend mode isn't drawn (a group draws nothing itself; its members draw plainly), and a blended layer
//! blends with the items behind it, not with the board's background (as the export has it).
//!
//! Only items that need it come here: a rectangle or ellipse without design paint keeps its one-shape fast path.

mod angular;

use super::cards::{CardPaint, CardView};
use crate::media::glass::layers::{LayerFrame, LayerRequest};
use crate::media::glass::{GlassFrame, GlassRequest};
use crate::theme::color;
use eframe::egui::{Color32, Mesh, Pos2, Rect, Shape, Stroke, TextureId, epaint, pos2, vec2};
use fc_core::paint::{
    EffectKind, Fill, FillKind, ImageFit, Paint, Shadow, StrokeAlign, StrokeCap, StrokeJoin, StrokeStyle, gradient_color,
    gradient_position,
};
use fc_core::vector::triangulate::triangulate;
use fc_core::{MediaKind, Transform, V2, v2};

/// Layers a blurred shadow is drawn with.
const SHADOW_LAYERS: usize = 6;
/// A gradient's mesh is cut until its triangles' sides are about this long on screen (screen points).
const GRADIENT_STEP: f32 = 24.0;
/// The most times a gradient's triangles are cut in four, and the most triangles a gradient mesh gets.
const MAX_SUBDIVISIONS: u32 = 5;
const MAX_GRADIENT_TRIANGLES: usize = 8_192;
/// The most tiles a tiled image fill draws.
const MAX_TILES: usize = 256;
/// Width of the line drawn round an opaque fill so its edge is smooth (egui meshes have no feathering; screen
/// points).
const EDGE_LINE: f32 = 1.0;
/// A turn sharper than this between two stroke segments gets a round join (radians).
const JOIN_MIN_TURN: f32 = 0.2;
/// Straight pieces a rounded corner of a per-side border is cut into.
const BORDER_ARC_STEPS: usize = 12;
/// A miter is grown at most this many times the offset when an outline is pushed in or out.
const MAX_MITER: f32 = 4.0;

/// Paints a shape from its outline in local space (centred on the item's position).
pub fn paint_shape(paint: &mut CardPaint<'_>, view: &CardView<'_>, local: &[V2], is_closed: bool) {
    if local.len() < 2 {
        return;
    }
    let shape = ScreenShape::new(paint, view.transform, local, is_closed);
    let design = view.item.paint.as_ref();
    let effects: Vec<&EffectKind> = design.map(|design| design.visible_effects().collect()).unwrap_or_default();
    let zoom = paint.cam.zoom;
    let has_glass = is_closed && effects.iter().any(|effect| matches!(effect, EffectKind::BackgroundBlur { .. }));
    if shape.layer_picture(paint, view, has_glass) {
        return;
    }
    for effect in &effects {
        if let EffectKind::DropShadow(shadow) = effect {
            shape.drop_shadow(paint, view, shadow, zoom);
        }
    }
    if is_closed {
        if has_glass {
            shape.glass(paint, view);
        }
        shape.fills(paint, view, design);
        for effect in &effects {
            if let EffectKind::InnerShadow(shadow) = effect {
                shape.inner_shadow(paint, view, shadow, zoom);
            }
        }
    }
    shape.stroke(paint, view, design);
}

/// A shape's outline in local space and on screen, and its triangles.
struct ScreenShape {
    local: Vec<V2>,
    screen: Vec<Pos2>,
    triangles: Vec<[usize; 3]>,
    is_closed: bool,
    transform: Transform,
}

impl ScreenShape {
    fn new(paint: &CardPaint<'_>, transform: &Transform, local: &[V2], is_closed: bool) -> Self {
        let screen =
            local.iter().map(|point| paint.cam.to_screen(paint.rect, transform.local_to_world(*point))).collect();
        let triangles = if is_closed { triangulate(local) } else { Vec::new() };
        ScreenShape { local: local.to_vec(), screen, triangles, is_closed, transform: *transform }
    }

    fn screen_bounds(&self) -> Rect {
        Rect::from_points(&self.screen)
    }

    /// A mesh of the shape's triangles over `points` (the outline, moved or grown), in one colour.
    fn solid_mesh(&self, points: &[Pos2], fill: Color32) -> Mesh {
        let mut mesh = Mesh::default();
        for point in points {
            mesh.colored_vertex(*point, fill);
        }
        for [a, b, c] in &self.triangles {
            mesh.add_triangle(*a as u32, *b as u32, *c as u32);
        }
        mesh
    }

    /// The blurred picture of what is behind the shape (background blur), under its fills. Nothing while it is made.
    fn glass(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) {
        let ctx = paint.painter.ctx().clone();
        let display_px = self.screen_bounds().size().max_elem() * ctx.pixels_per_point();
        let request = GlassRequest { board: paint.board, doc: paint.doc, item: view.item, display_px };
        let GlassFrame::Ready { texture, bounds } = paint.media.glasses.frame(&ctx, &request) else { return };
        let corners = [bounds.min, bounds.max].map(|world| paint.cam.to_screen(paint.rect, world));
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        paint.painter.image(texture, Rect::from_min_max(corners[0], corners[1]), uv, Color32::WHITE);
    }

    /// A blurred or blended layer as its picture (`media/glass/layers.rs`), over its background blur. `false` when
    /// the layer has neither, or its picture isn't ready (or is for another place): it draws plainly then.
    fn layer_picture(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>, has_glass: bool) -> bool {
        if fc_core::export::svg::layer::pass_of(view.item).is_none() {
            return false;
        }
        let ctx = paint.painter.ctx().clone();
        let display_px = self.screen_bounds().size().max_elem() * ctx.pixels_per_point();
        let request = LayerRequest {
            board: paint.board,
            doc: paint.doc,
            item: view.item,
            transform: view.transform,
            opacity: view.geo.opacity,
            display_px,
        };
        let LayerFrame::Ready { texture, corners, opacity } = paint.media.glasses.layers.frame(&ctx, &request)
        else {
            return false;
        };
        if has_glass {
            self.glass(paint, view);
        }
        let tint = Color32::WHITE.gamma_multiply(opacity);
        let uvs = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
        let mut mesh = Mesh::with_texture(texture);
        for (world, uv) in corners.into_iter().zip(uvs) {
            mesh.vertices.push(epaint::Vertex { pos: paint.cam.to_screen(paint.rect, world), uv, color: tint });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        paint.painter.add(mesh);
        true
    }

    fn drop_shadow(&self, paint: &CardPaint<'_>, view: &CardView<'_>, shadow: &Shadow, zoom: f32) {
        let offset = vec2(shadow.offset.x, shadow.offset.y) * zoom;
        let moved: Vec<Pos2> = self.screen.iter().map(|point| *point + offset).collect();
        let shadow_color = color(shadow.color, view.geo.opacity);
        if !self.is_closed {
            let width = view.item.style.stroke_width * view.geo.scale + 2.0 * shadow.spread * zoom;
            paint.painter.add(Shape::line(moved, Stroke::new(width.max(0.5), shadow_color)));
            return;
        }
        for (distance, layer_color) in blur_layers(shadow.spread * zoom, shadow.blur * zoom, shadow_color) {
            let grown = offset_outline(&moved, distance);
            paint.painter.add(self.solid_mesh(&grown, layer_color));
        }
    }

    fn inner_shadow(&self, paint: &CardPaint<'_>, view: &CardView<'_>, shadow: &Shadow, zoom: f32) {
        let offset = vec2(shadow.offset.x, shadow.offset.y) * zoom;
        let clip = self.screen_bounds().intersect(paint.painter.clip_rect());
        let painter = paint.painter.with_clip_rect(clip);
        let shadow_color = color(shadow.color, view.geo.opacity);
        let blur = (shadow.blur * zoom).max(1.0);
        let step = blur / SHADOW_LAYERS as f32;
        for layer in 0..SHADOW_LAYERS {
            let depth = shadow.spread * zoom + step * (layer as f32 + 0.5);
            let fade = 1.0 - layer as f32 / SHADOW_LAYERS as f32;
            let shrunk: Vec<Pos2> =
                offset_outline(&self.screen, -depth).into_iter().map(|point| point + offset).collect();
            painter.add(Shape::closed_line(shrunk, Stroke::new(step.max(1.0), shadow_color.gamma_multiply(fade))));
        }
    }

    /// The base fill, then each visible extra fill, bottom to top.
    fn fills(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>, design: Option<&Paint>) {
        let base = view.fill();
        if base.a() > 0 {
            self.draw_fill(paint, self.solid_mesh(&self.screen, base), base.a() == 255);
        }
        let Some(design) = design else { return };
        for fill in design.fills.iter().filter(|fill| fill.is_visible) {
            let opacity = view.geo.opacity * fill.opacity;
            let meshes = match &fill.kind {
                FillKind::Solid { color: solid } => vec![self.solid_mesh(&self.screen, color(*solid, opacity))],
                FillKind::Linear { stops, .. } | FillKind::Radial { stops } => {
                    vec![self.gradient_mesh(paint, fill, stops, opacity)]
                }
                FillKind::Angular { angle_degrees, stops } => {
                    vec![self.angular_mesh(paint, *angle_degrees, stops, opacity)]
                }
                FillKind::Image { asset, fit, scale } => self.image_meshes(paint, asset, *fit, *scale, opacity),
            };
            for mesh in meshes {
                self.draw_fill(paint, mesh, false);
            }
        }
    }

    /// Draws a fill mesh, with a line round it when the fill is opaque, for a smooth edge.
    fn draw_fill(&self, paint: &CardPaint<'_>, mesh: Mesh, is_opaque: bool) {
        let edge = mesh.vertices.first().map(|vertex| vertex.color);
        paint.painter.add(mesh);
        if let (true, Some(edge)) = (is_opaque, edge) {
            paint.painter.add(Shape::closed_line(self.screen.clone(), Stroke::new(EDGE_LINE, edge)));
        }
    }

    /// A gradient fill: the triangles cut evenly (so neighbours share their cut points and leave no cracks), a
    /// colour per vertex from the gradient at that point.
    fn gradient_mesh(
        &self,
        paint: &CardPaint<'_>,
        fill: &Fill,
        stops: &[fc_core::paint::GradientStop],
        opacity: f32,
    ) -> Mesh {
        let longest_side = self
            .triangles
            .iter()
            .flat_map(|[a, b, c]| [(*a, *b), (*b, *c), (*c, *a)])
            .map(|(a, b)| self.screen[a].distance(self.screen[b]))
            .fold(0.0, f32::max);
        let mut level = 0;
        while level < MAX_SUBDIVISIONS
            && longest_side / 2f32.powi(level as i32) > GRADIENT_STEP
            && self.triangles.len() * 4usize.pow(level + 1) <= MAX_GRADIENT_TRIANGLES
        {
            level += 1;
        }
        let size = self.transform.size;
        let shade = |local: V2| {
            let at = gradient_position(&fill.kind, size, local);
            color(gradient_color(stops, at), opacity)
        };
        let to_screen = |local: V2| paint.cam.to_screen(paint.rect, self.transform.local_to_world(local));
        let mut mesh = Mesh::default();
        for [a, b, c] in &self.triangles {
            subdivide(&mut mesh, [self.local[*a], self.local[*b], self.local[*c]], level, &shade, &to_screen);
        }
        mesh
    }

    /// An angular gradient fill: the triangles cut into flat-coloured wedges (`angular.rs`).
    fn angular_mesh(
        &self,
        paint: &CardPaint<'_>,
        start_degrees: f32,
        stops: &[fc_core::paint::GradientStop],
        opacity: f32,
    ) -> Mesh {
        let triangles: Vec<[V2; 3]> =
            self.triangles.iter().map(|[a, b, c]| [self.local[*a], self.local[*b], self.local[*c]]).collect();
        let to_screen = |local: V2| paint.cam.to_screen(paint.rect, self.transform.local_to_world(local));
        let mut mesh = Mesh::default();
        for piece in angular::pieces(&triangles, start_degrees, stops) {
            let first = mesh.vertices.len() as u32;
            let shade = color(piece.color, opacity);
            for point in &piece.points {
                mesh.colored_vertex(to_screen(*point), shade);
            }
            for corner in 1..piece.points.len() as u32 - 1 {
                mesh.add_triangle(first, first + corner, first + corner + 1);
            }
        }
        mesh
    }

    /// An image fill: the image laid in the box by `fit`, cut to the outline. Nothing while the image loads.
    fn image_meshes(
        &self,
        paint: &mut CardPaint<'_>,
        asset: &str,
        fit: ImageFit,
        scale: f32,
        opacity: f32,
    ) -> Vec<Mesh> {
        let ctx = paint.painter.ctx().clone();
        let box_size = self.transform.size;
        let display_px = self.screen_bounds().size().max_elem() * ctx.pixels_per_point();
        let frame = paint.media.still_sized(&ctx, asset, MediaKind::Image, display_px);
        let crate::media::MediaFrame::Ready { texture, size: natural } = frame else {
            if matches!(frame, crate::media::MediaFrame::Loading) {
                paint.is_loading = true;
            }
            return Vec::new();
        };
        let natural = v2(natural.x.max(1.0), natural.y.max(1.0));
        let half = box_size * 0.5;
        let tint = Color32::WHITE.gamma_multiply(opacity);
        let to_screen = |local: V2| paint.cam.to_screen(paint.rect, self.transform.local_to_world(local));
        let cover = (box_size.x / natural.x).max(box_size.y / natural.y);
        let contain = (box_size.x / natural.x).min(box_size.y / natural.y);
        let centred = |image: V2| (image * -0.5, image * 0.5);
        let tiles: Vec<(V2, V2)> = match fit {
            ImageFit::Fill => vec![centred(natural * cover)],
            ImageFit::Fit => vec![centred(natural * contain)],
            ImageFit::Crop => vec![centred(natural * scale)],
            ImageFit::Tile => tile_grid(half, natural * scale),
        };
        let needs_cut = !matches!(fit, ImageFit::Fill);
        tiles
            .into_iter()
            .filter_map(|(min, max)| {
                let region = if needs_cut { clip_to_box(&self.local, min, max) } else { self.local.clone() };
                textured_mesh(&region, min, max, texture, tint, &to_screen)
            })
            .collect()
    }

    /// The strokes, bottom first, each its own line at its own weight: a later one covers the ones before it, so a
    /// wider stroke under a narrower one shows its excess. Position, dashes, caps and joins are shared.
    fn stroke(&self, paint: &CardPaint<'_>, view: &CardView<'_>, design: Option<&Paint>) {
        let default_style = StrokeStyle::default();
        let style = design.map_or(&default_style, |design| &design.stroke);
        if let Some(sides) = style.sides {
            // ponytail: a border with a width per side is one solid ring in the first stroke's colour; strokes over
            // it aren't drawn (the SVG export leaves them out too).
            if let Some(first) = fc_core::paint::strokes(view.item).next() {
                self.border(paint, view, sides, view.stroke_of(first).color);
            }
            return;
        }
        let align = style.align.unwrap_or(fc_core::vector::default_align(&view.item.kind));
        for layer in fc_core::paint::strokes(view.item) {
            self.stroke_layer(paint, view, (style, align), view.stroke_of(layer));
        }
    }

    fn stroke_layer(
        &self,
        paint: &CardPaint<'_>,
        view: &CardView<'_>,
        (style, align): (&StrokeStyle, StrokeAlign),
        stroke: Stroke,
    ) {
        let shift = match (self.is_closed, align) {
            (true, StrokeAlign::Inside) => -stroke.width * 0.5,
            (true, StrokeAlign::Outside) => stroke.width * 0.5,
            _ => 0.0,
        };
        let line = if shift == 0.0 { self.screen.clone() } else { offset_outline(&self.screen, shift) };
        let mut closed_line = line.clone();
        if self.is_closed {
            closed_line.push(line[0]);
        }
        let dashes: Vec<f32> = style.dashes.iter().map(|dash| dash * view.geo.scale).collect();
        let pieces =
            if dashes.iter().any(|dash| *dash > 0.0) { dash_line(&closed_line, &dashes) } else { vec![closed_line] };
        for piece in pieces {
            stroke_piece(paint, &piece, stroke, style, self.is_closed && style.dashes.is_empty());
        }
    }
}

impl ScreenShape {
    /// A border with a width per side: the ring between the box's outline and the outline moved in by each side's
    /// width, as a strip of quads between points that match. Solid, inside the box; dashes, caps and joins don't
    /// apply to it.
    fn border(&self, paint: &CardPaint<'_>, view: &CardView<'_>, sides: fc_core::paint::SideWidths, ink: Color32) {
        let radii = fc_core::corners::radii_of(view.item);
        let (outer, inner) = fc_core::corners::border_ring(self.transform.size, radii, sides);
        let to_screen = |local: V2| paint.cam.to_screen(paint.rect, self.transform.local_to_world(local));
        let outer: Vec<Pos2> = outer.sample(BORDER_ARC_STEPS).into_iter().map(to_screen).collect();
        let inner: Vec<Pos2> = inner.sample(BORDER_ARC_STEPS).into_iter().map(to_screen).collect();
        let mut mesh = Mesh::default();
        for point in outer.iter().chain(&inner) {
            mesh.colored_vertex(*point, ink);
        }
        let count = outer.len() as u32;
        for index in 0..count {
            let next = (index + 1) % count;
            mesh.add_triangle(index, next, count + index);
            mesh.add_triangle(next, count + next, count + index);
        }
        paint.painter.add(mesh);
    }
}

/// The layers of a blurred shadow: how far each grows the outline (screen points) and its colour.
fn blur_layers(spread: f32, blur: f32, shadow_color: Color32) -> Vec<(f32, Color32)> {
    if blur <= 0.5 {
        return vec![(spread, shadow_color)];
    }
    let share = 1.0 / SHADOW_LAYERS as f32;
    let alpha = f32::from(shadow_color.a()) / 255.0;
    let layer_alpha = 1.0 - (1.0 - alpha).powf(share);
    let layer_color = shadow_color.gamma_multiply(layer_alpha / alpha.max(1e-3));
    (0..SHADOW_LAYERS)
        .map(|layer| {
            let distance = spread - blur * 0.5 + blur * layer as f32 / (SHADOW_LAYERS - 1) as f32;
            (distance, layer_color)
        })
        .collect()
}

/// The closed outline pushed out by `distance` (in when negative), each corner along its mitered normal.
fn offset_outline(points: &[Pos2], distance: f32) -> Vec<Pos2> {
    let count = points.len();
    if count < 3 || distance == 0.0 {
        return points.to_vec();
    }
    let area: f32 = (0..count)
        .map(|index| {
            let (a, b) = (points[index], points[(index + 1) % count]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    let outward = if area >= 0.0 { 1.0 } else { -1.0 };
    let normal = |a: Pos2, b: Pos2| {
        let direction = (b - a).normalized();
        vec2(direction.y, -direction.x) * outward
    };
    (0..count)
        .map(|index| {
            let previous = points[(index + count - 1) % count];
            let current = points[index];
            let next = points[(index + 1) % count];
            let before = normal(previous, current);
            let after = normal(current, next);
            let mut corner = before + after;
            if corner.length() < 1e-4 {
                corner = after;
            }
            let corner = corner.normalized();
            let reach = (distance / corner.dot(after).max(1.0 / MAX_MITER))
                .clamp(-distance.abs() * MAX_MITER, distance.abs() * MAX_MITER);
            current + corner * reach
        })
        .collect()
}

/// Adds `triangle` to `mesh`, cut in four `level` times, each vertex shaded by `shade` at its local point.
fn subdivide(
    mesh: &mut Mesh,
    triangle: [V2; 3],
    level: u32,
    shade: &dyn Fn(V2) -> Color32,
    to_screen: &dyn Fn(V2) -> Pos2,
) {
    if level == 0 {
        let first = mesh.vertices.len() as u32;
        for corner in triangle {
            mesh.colored_vertex(to_screen(corner), shade(corner));
        }
        mesh.add_triangle(first, first + 1, first + 2);
        return;
    }
    let [a, b, c] = triangle;
    let (ab, bc, ca) = ((a + b) * 0.5, (b + c) * 0.5, (c + a) * 0.5);
    for part in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
        subdivide(mesh, part, level - 1, shade, to_screen);
    }
}

/// Tiles of `tile` size from the box's top-left corner that cover a box of half size `half`, at most
/// [`MAX_TILES`] (the tiles grow when there would be more).
fn tile_grid(half: V2, tile: V2) -> Vec<(V2, V2)> {
    let mut tile = v2(tile.x.max(1.0), tile.y.max(1.0));
    let size = half * 2.0;
    while (size.x / tile.x).ceil() * (size.y / tile.y).ceil() > MAX_TILES as f32 {
        tile = tile * 2.0;
    }
    let columns = (size.x / tile.x).ceil() as usize;
    let rows = (size.y / tile.y).ceil() as usize;
    let origin = half * -1.0;
    let mut tiles = Vec::with_capacity(columns * rows);
    for row in 0..rows {
        for column in 0..columns {
            let min = origin + v2(tile.x * column as f32, tile.y * row as f32);
            tiles.push((min, min + tile));
        }
    }
    tiles
}

/// One side of a clip box: whether a point is inside it (point, box min, box max), and where a segment crosses it
/// (from, to, box min, box max).
type ClipEdge = (fn(V2, V2, V2) -> bool, fn(V2, V2, V2, V2) -> V2);

/// The part of the polygon inside the box `min`..`max` (Sutherland–Hodgman; a concave polygon may come back with
/// zero-width bridges, which fill as nothing).
fn clip_to_box(polygon: &[V2], min: V2, max: V2) -> Vec<V2> {
    let edges: [ClipEdge; 4] = [
        (|p, min, _| p.x >= min.x, |a, b, min, _| cut_x(a, b, min.x)),
        (|p, _, max| p.x <= max.x, |a, b, _, max| cut_x(a, b, max.x)),
        (|p, min, _| p.y >= min.y, |a, b, min, _| cut_y(a, b, min.y)),
        (|p, _, max| p.y <= max.y, |a, b, _, max| cut_y(a, b, max.y)),
    ];
    let mut output = polygon.to_vec();
    for (is_inside, cut) in edges {
        let input = std::mem::take(&mut output);
        let count = input.len();
        for index in 0..count {
            let current = input[index];
            let previous = input[(index + count - 1) % count];
            let (is_current_in, is_previous_in) = (is_inside(current, min, max), is_inside(previous, min, max));
            if is_current_in {
                if !is_previous_in {
                    output.push(cut(previous, current, min, max));
                }
                output.push(current);
            } else if is_previous_in {
                output.push(cut(previous, current, min, max));
            }
        }
    }
    output
}

fn cut_x(a: V2, b: V2, x: f32) -> V2 {
    let t = (x - a.x) / (b.x - a.x);
    v2(x, a.y + (b.y - a.y) * t)
}

fn cut_y(a: V2, b: V2, y: f32) -> V2 {
    let t = (y - a.y) / (b.y - a.y);
    v2(a.x + (b.x - a.x) * t, y)
}

/// A mesh of the polygon showing `texture` laid over the box `min`..`max`, or `None` when nothing is left.
fn textured_mesh(
    region: &[V2],
    min: V2,
    max: V2,
    texture: TextureId,
    tint: Color32,
    to_screen: &dyn Fn(V2) -> Pos2,
) -> Option<Mesh> {
    if region.len() < 3 {
        return None;
    }
    let span = max - min;
    let mut mesh = Mesh::with_texture(texture);
    for point in region {
        let uv = pos2((point.x - min.x) / span.x.max(1e-3), (point.y - min.y) / span.y.max(1e-3));
        mesh.vertices.push(epaint::Vertex { pos: to_screen(*point), uv, color: tint });
    }
    for [a, b, c] in triangulate(region) {
        mesh.add_triangle(a as u32, b as u32, c as u32);
    }
    Some(mesh)
}

/// The polyline cut into dashes along the pattern (dash, gap, dash, ...; an odd pattern repeats twice, as in SVG).
fn dash_line(line: &[Pos2], pattern: &[f32]) -> Vec<Vec<Pos2>> {
    let mut pattern = pattern.to_vec();
    if pattern.len() % 2 == 1 {
        pattern.extend_from_within(..);
    }
    let mut pieces = Vec::new();
    let mut current: Vec<Pos2> = Vec::new();
    let mut slot = 0;
    let mut left = pattern[0].max(0.5);
    let mut is_dash = true;
    for pair in line.windows(2) {
        let (mut from, to) = (pair[0], pair[1]);
        let mut length = from.distance(to);
        while length > 0.0 {
            let step = left.min(length);
            let point = from + (to - from).normalized() * step;
            if is_dash {
                if current.is_empty() {
                    current.push(from);
                }
                current.push(point);
            }
            length -= step;
            left -= step;
            from = point;
            if left <= 1e-4 {
                if is_dash && current.len() >= 2 {
                    pieces.push(std::mem::take(&mut current));
                }
                current.clear();
                is_dash = !is_dash;
                slot = (slot + 1) % pattern.len();
                left = pattern[slot].max(0.5);
            }
        }
    }
    if current.len() >= 2 {
        pieces.push(current);
    }
    pieces
}

/// One run of the stroke with its caps and round joins.
fn stroke_piece(
    paint: &CardPaint<'_>,
    piece: &[Pos2],
    stroke: Stroke,
    style: &fc_core::paint::StrokeStyle,
    is_loop: bool,
) {
    if piece.len() < 2 {
        return;
    }
    let half = stroke.width * 0.5;
    let mut points = piece.to_vec();
    if !is_loop && style.cap == StrokeCap::Square {
        let last = points.len() - 1;
        let start = (points[0] - points[1]).normalized();
        let end = (points[last] - points[last - 1]).normalized();
        points[0] += start * half;
        points[last] += end * half;
    }
    if is_loop {
        points.pop();
        paint.painter.add(Shape::closed_line(points.clone(), stroke));
    } else {
        paint.painter.add(Shape::line(points.clone(), stroke));
    }
    if !is_loop && style.cap == StrokeCap::Round {
        for end in [points[0], points[points.len() - 1]] {
            paint.painter.circle_filled(end, half, stroke.color);
        }
    }
    if style.join == StrokeJoin::Round {
        let count = points.len();
        for index in 0..count {
            let is_end = !is_loop && (index == 0 || index == count - 1);
            if is_end {
                continue;
            }
            let previous = points[(index + count - 1) % count];
            let next = points[(index + 1) % count];
            let turn = (points[index] - previous).normalized().dot((next - points[index]).normalized());
            if turn.acos() > JOIN_MIN_TURN {
                paint.painter.circle_filled(points[index], half, stroke.color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dashed_line_alternates_dashes_and_gaps() {
        let line = [pos2(0.0, 0.0), pos2(100.0, 0.0)];
        let pieces = dash_line(&line, &[10.0, 5.0]);
        assert_eq!(pieces.len(), 7);
        assert_eq!(pieces[1][0], pos2(15.0, 0.0));
    }

    #[test]
    fn an_outline_grows_out_and_shrinks_in() {
        let square = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0), pos2(0.0, 10.0)];
        assert!(offset_outline(&square, 2.0)[0].distance(pos2(-2.0, -2.0)) < 1e-4);
        assert!(offset_outline(&square, -2.0)[2].distance(pos2(8.0, 8.0)) < 1e-4);
    }

    #[test]
    fn clipping_keeps_the_part_inside_the_box() {
        let square = [v2(-10.0, -10.0), v2(10.0, -10.0), v2(10.0, 10.0), v2(-10.0, 10.0)];
        let clipped = clip_to_box(&square, v2(0.0, 0.0), v2(20.0, 20.0));
        let area = fc_core::vector::triangulate::signed_area(&clipped).abs() * 0.5;
        assert!((area - 100.0).abs() < 1e-3);
        assert_eq!(tile_grid(v2(50.0, 50.0), v2(10.0, 10.0)).len(), 100);
    }
}
