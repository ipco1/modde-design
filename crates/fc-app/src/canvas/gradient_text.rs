//! Text painted with fills (E1.5, CSS `background-clip: text`): a Design text label whose paint has fills draws them
//! over its glyphs, the way the SVG export does (`export/svg/paint.rs`, `write_text_fills`). egui draws a galley in
//! one colour, so each fill is a second mesh of the galley's glyph quads with the fill's colour at each corner:
//! a solid colour, a linear or radial gradient interpolated across each glyph, and an angular gradient flat on each
//! glyph (a colour can't turn round a point inside one quad). The label's own colour is drawn first, as in SVG.
//! Image fills have no text form and are left out.
//!
//! ponytail: the quads' texture coordinates are scaled with the font atlas size read now, as egui does when it
//! tessellates; if the atlas grows between this frame's layout and its tessellation, the text may flicker once.
//! Colour emoji take the tint too.

use super::cards::{CardPaint, CardView};
use crate::theme::color;
use eframe::egui::{Color32, Galley, Mesh, Pos2, TextureId, epaint};
use fc_core::paint::{FillKind, gradient_color, gradient_position};
use fc_core::{ItemKind, V2, v2};
use std::sync::Arc;

/// Vertices a glyph's quad has.
const QUAD_VERTICES: usize = 4;

/// Draws the item's fills over its text, when it is a text label with fills. `origin` is where the galley sits on
/// screen. A rotated card is left to the plain text (its fills would need the quads rotated too).
pub(super) fn overlay(paint: &CardPaint<'_>, view: &CardView<'_>, galley: &Arc<Galley>, origin: Pos2) {
    if !matches!(view.item.kind, ItemKind::Text { .. }) || view.geo.rotation != 0.0 {
        return;
    }
    let Some(design) = &view.item.paint else { return };
    let ctx = paint.painter.ctx();
    let font_texture_size = ctx.fonts(|fonts| fonts.font_image_size());
    let center = view.transform.pos;
    let size = view.transform.size;
    for fill in design.fills.iter().filter(|fill| fill.is_visible) {
        let opacity = view.geo.opacity * fill.opacity;
        let local = |screen: Pos2| {
            let world = paint.cam.to_world(paint.rect, screen);
            v2(world.x - center.x, world.y - center.y)
        };
        let shade_at = |screen: Pos2| shade(&fill.kind, size, local(screen), opacity);
        let is_flat_per_glyph = matches!(fill.kind, FillKind::Angular { .. });
        if let Some(mesh) = glyph_mesh(galley, origin, font_texture_size, &shade_at, is_flat_per_glyph) {
            paint.painter.add(mesh);
        }
    }
}

/// The colour of a fill at `local` (the item's box centred on 0, 0); transparent for an image.
fn shade(kind: &FillKind, size: V2, local: V2, opacity: f32) -> Color32 {
    match kind {
        FillKind::Solid { color: solid } => color(*solid, opacity),
        FillKind::Linear { stops, .. } | FillKind::Radial { stops } | FillKind::Angular { stops, .. } => {
            color(gradient_color(stops, gradient_position(kind, size, local)), opacity)
        }
        FillKind::Image { .. } => Color32::TRANSPARENT,
    }
}

/// The galley's glyph quads as one mesh, each vertex coloured by `shade` at its screen position (or, with
/// `is_flat_per_glyph`, each glyph in the colour at its centre). `None` when the galley has no glyphs.
fn glyph_mesh(
    galley: &Galley,
    origin: Pos2,
    font_texture_size: [usize; 2],
    shade: &dyn Fn(Pos2) -> Color32,
    is_flat_per_glyph: bool,
) -> Option<Mesh> {
    let uv_scale = epaint::vec2(1.0 / font_texture_size[0] as f32, 1.0 / font_texture_size[1] as f32);
    let mut mesh = Mesh::with_texture(TextureId::default());
    for row in &galley.rows {
        let source = &row.visuals.mesh;
        let first = mesh.vertices.len();
        let offset = row.pos.to_vec2();
        for vertex in &source.vertices {
            let pos = origin + offset + vertex.pos.to_vec2();
            let uv = (vertex.uv.to_vec2() * uv_scale).to_pos2();
            mesh.vertices.push(epaint::Vertex { pos, uv, color: vertex.color });
        }
        let glyphs = row.visuals.glyph_vertex_range.clone();
        let glyph_vertices = first + glyphs.start..(first + glyphs.end).min(mesh.vertices.len());
        for vertex in &mut mesh.vertices[glyph_vertices.clone()] {
            vertex.color = shade(vertex.pos);
        }
        if is_flat_per_glyph {
            for quad in mesh.vertices[glyph_vertices].chunks_mut(QUAD_VERTICES) {
                let sum = quad.iter().fold(epaint::Vec2::ZERO, |sum, vertex| sum + vertex.pos.to_vec2());
                let flat = shade((sum / quad.len() as f32).to_pos2());
                quad.iter_mut().for_each(|vertex| vertex.color = flat);
            }
        }
        // Only the triangles of glyphs: a row's mesh also holds its backgrounds and strike-throughs.
        let is_glyph = |index: u32| glyphs.contains(&(index as usize));
        for triangle in source.indices.as_chunks::<3>().0 {
            if triangle.iter().all(|index| is_glyph(*index)) {
                mesh.indices.extend(triangle.iter().map(|index| index + first as u32));
            }
        }
    }
    (!mesh.indices.is_empty()).then_some(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, FontId, pos2};

    fn galley(text: &str) -> Arc<Galley> {
        let ctx = egui::Context::default();
        let mut found = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            found = Some(ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(32.0), Color32::WHITE));
        });
        output.textures_delta.clear();
        found.expect("laid out")
    }

    #[test]
    fn a_linear_gradient_colours_each_glyph_by_where_it_is_along_the_text() {
        let galley = galley("Hello");
        let kind = FillKind::Linear {
            angle_degrees: 0.0,
            stops: vec![
                fc_core::paint::GradientStop::new(0.0, fc_core::Rgba::rgb(255, 0, 0)),
                fc_core::paint::GradientStop::new(1.0, fc_core::Rgba::rgb(0, 0, 255)),
            ],
        };
        let width = galley.size().x;
        let size = v2(width, galley.size().y);
        let shade_at = |screen: Pos2| shade(&kind, size, v2(screen.x - width / 2.0, 0.0), 1.0);
        let mesh = glyph_mesh(&galley, pos2(0.0, 0.0), [256, 256], &shade_at, false).expect("glyphs");
        assert_eq!(mesh.vertices.len() % QUAD_VERTICES, 0);
        let first = mesh.vertices.first().unwrap().color;
        let last = mesh.vertices.last().unwrap().color;
        assert!(first.r() > first.b(), "the start is red: {first:?}");
        assert!(last.b() > last.r(), "the end is blue: {last:?}");
    }

    #[test]
    fn an_angular_gradient_is_flat_on_each_glyph_and_an_image_fill_draws_nothing() {
        let galley = galley("Hi");
        let stops = vec![
            fc_core::paint::GradientStop::new(0.0, fc_core::Rgba::rgb(255, 0, 0)),
            fc_core::paint::GradientStop::new(1.0, fc_core::Rgba::rgb(0, 0, 255)),
        ];
        let kind = FillKind::Angular { angle_degrees: 0.0, stops };
        let size = v2(galley.size().x, galley.size().y);
        let shade_at = |screen: Pos2| shade(&kind, size, v2(screen.x - size.x / 2.0, screen.y - size.y / 2.0), 1.0);
        let mesh = glyph_mesh(&galley, pos2(0.0, 0.0), [256, 256], &shade_at, true).expect("glyphs");
        for quad in mesh.vertices.chunks(QUAD_VERTICES) {
            assert!(quad.iter().all(|vertex| vertex.color == quad[0].color), "one colour per glyph");
        }
        let image = FillKind::Image { asset: "a".repeat(64), fit: fc_core::paint::ImageFit::Fill, scale: 1.0 };
        assert_eq!(shade(&image, size, v2(0.0, 0.0), 1.0), Color32::TRANSPARENT);
    }
}
