//! Painting helpers shared by the cards and the overlays: the canvas palette, corner radii, fonts, and [`Geo`],
//! which maps an item's local box (world units from its top-left corner) to the screen.

use super::camera::Camera;
use crate::icons::{self, Icon};
use crate::theme::vec;
use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Vec2, epaint, pos2, text::LayoutJob, vec2,
};
use fc_core::Transform;
use std::sync::Arc;

// Canvas palette (isaac-dsgn: grey chrome, one blue accent). Text colours meet 4.5:1 on white, walls and the board.
// ponytail: theme.rs has no token for these yet; move them there with the theme owner.
pub const INK_2: Color32 = Color32::from_rgb(0x3F, 0x3F, 0x46);
/// Secondary text: 5.1:1 on the board, 5.6:1 on walls, 6:1 on white.
pub const MUTED: Color32 = Color32::from_rgb(0x63, 0x63, 0x6B);
pub const SKELETON: Color32 = Color32::from_rgb(0xE4, 0xE4, 0xE7);
pub const SKELETON_HI: Color32 = Color32::from_rgb(0xEF, 0xEF, 0xF1);
pub const LINK: Color32 = Color32::from_rgb(0xA1, 0xA1, 0xAA);
pub const WALL_BAR: Color32 = Color32::from_rgb(0x71, 0x71, 0x7A);
// ponytail: "Start" pill background is my choice (green = state, as in v3's `set` pills); its text is theme::success().
pub const START_BG: Color32 = Color32::from_rgb(0xDC, 0xFC, 0xE7);

/// Corner radius of a card (world units).
pub const CARD_RADIUS: f32 = 10.0;
/// Corner radius of a wall (world units).
pub const WALL_RADIUS: f32 = 14.0;
/// Text smaller than this on screen (points) is not drawn.
const MIN_TEXT_PX: f32 = 3.0;
/// Icons smaller than this on screen (points) are not drawn.
const MIN_ICON_PX: f32 = 6.0;

pub fn radius(px: f32) -> CornerRadius {
    CornerRadius::same(px.round().clamp(0.0, 255.0) as u8)
}

/// Rounds only the top corners.
pub fn radius_top(px: f32) -> CornerRadius {
    let rounded = px.round().clamp(0.0, 255.0) as u8;
    CornerRadius { nw: rounded, ne: rounded, sw: 0, se: 0 }
}

/// Colour between `a` (t = 0) and `b` (t = 1).
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// Font families for this frame. Uses a medium/semibold family if the theme registered one.
pub struct Fonts {
    strong: FontFamily,
}

impl Fonts {
    pub fn new(painter: &Painter) -> Self {
        // Families registered by theme.rs; falls back to the regular face.
        const CANDIDATES: [&str; 3] = ["Inter-SemiBold", "Inter-Medium", "semibold"];
        let families = painter.fonts(|fonts| fonts.families());
        let strong = families
            .into_iter()
            .find(|family| matches!(family, FontFamily::Name(name) if CANDIDATES.contains(&&**name)))
            .unwrap_or(FontFamily::Proportional);
        Fonts { strong }
    }

    pub fn regular(&self, size: f32) -> FontId {
        FontId::proportional(size)
    }

    pub fn strong(&self, size: f32) -> FontId {
        FontId::new(size, self.strong.clone())
    }
}

/// One line of card text: what, in which font (world-unit size) and colour.
pub struct Line<'a> {
    pub text: &'a str,
    pub font: FontId,
    pub color: Color32,
}

/// Which end of a line sits at the given x.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    End,
}

/// Screen-space geometry of one item: maps local points (from the box's top-left) through camera,
/// scale and rotation.
#[derive(Clone, Copy)]
pub struct Geo {
    pub center: Pos2,
    /// The item's size in world units.
    pub size: Vec2,
    /// Screen points per world unit (camera zoom × item scale).
    pub scale: f32,
    pub rotation: f32,
    pub opacity: f32,
}

impl Geo {
    pub fn new(cam: &Camera, rect: Rect, transform: &Transform) -> Self {
        Geo {
            center: cam.to_screen(rect, transform.pos),
            size: vec(transform.size),
            scale: cam.zoom * transform.scale,
            rotation: transform.rotation,
            opacity: transform.opacity,
        }
    }

    pub fn at(&self, local: Vec2) -> Pos2 {
        self.center + egui::emath::Rot2::from_angle(self.rotation) * ((local - self.size * 0.5) * self.scale)
    }

    /// Unrotated screen rect of a local sub-box; rotate it with `.with_angle(self.rotation)`.
    pub fn sub(&self, min: Vec2, size: Vec2) -> Rect {
        Rect::from_center_size(self.at(min + size * 0.5), size * self.scale)
    }

    pub fn full(&self) -> Rect {
        self.sub(Vec2::ZERO, self.size)
    }

    pub fn fill(&self, painter: &Painter, min: Vec2, size: Vec2, corners: CornerRadius, fill: Color32) {
        let shape = epaint::RectShape::filled(self.sub(min, size), corners, fill.gamma_multiply(self.opacity));
        painter.add(shape.with_angle(self.rotation));
    }

    /// Is text of this world-unit size big enough on screen to draw?
    pub fn shows_text(&self, font: f32) -> bool {
        font * self.scale >= MIN_TEXT_PX
    }

    /// One line, cut with "…" at `max_width`. The font size is in world units; it is scaled with the zoom like
    /// everything else on the card.
    pub fn galley(
        &self,
        painter: &Painter,
        text: &str,
        mut font: FontId,
        color: Color32,
        max_width: f32,
    ) -> Arc<egui::Galley> {
        font.size *= self.scale;
        let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color.gamma_multiply(self.opacity));
        job.wrap = egui::text::TextWrapping {
            max_width: (max_width * self.scale).max(1.0),
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        painter.layout_job(job)
    }

    /// Paints one line vertically centred on local `at.y`, starting at `at.x` (or ending there with
    /// `Anchor::End`). Returns its width in world units.
    pub fn line_mid(&self, painter: &Painter, line: Line<'_>, at: Vec2, max_width: f32, anchor: Anchor) -> f32 {
        let galley = self.galley(painter, line.text, line.font, line.color, max_width);
        let size = galley.size() / self.scale;
        let x = match anchor {
            Anchor::Start => at.x,
            Anchor::End => at.x - size.x,
        };
        let shape = epaint::TextShape::new(self.at(vec2(x, at.y - size.y * 0.5)), galley, line.color);
        painter.add(shape.with_angle(self.rotation));
        size.x
    }

    /// Wrapped text at local `min`, `font` and `wrap_width` in world units. Returns the shape to paint and its size
    /// in world units, so a card can grow to fit the text even when it doesn't paint it.
    pub fn text_block(
        &self,
        painter: &Painter,
        text: &str,
        font: f32,
        wrap_width: f32,
        min: Vec2,
        color: Color32,
    ) -> (epaint::TextShape, Vec2) {
        let font = FontId::proportional(font * self.scale);
        let galley = painter.layout(text.to_owned(), font, color, wrap_width * self.scale);
        let size = galley.size() / self.scale;
        (epaint::TextShape::new(self.at(min), galley, color).with_angle(self.rotation), size)
    }

    pub fn icon(&self, painter: &Painter, icon: Icon, center: Vec2, size: f32, color: Color32) {
        if size * self.scale >= MIN_ICON_PX {
            let rect = Rect::from_center_size(self.at(center), Vec2::splat(size * self.scale));
            icons::paint(painter, rect, icon, color.gamma_multiply(self.opacity));
        }
    }
}

/// Soft card shadow (v3: white cards, r10, shadow only, no border).
pub fn card_shadow(painter: &Painter, geo: &Geo, corner_radius: f32) {
    let base = geo.full();
    // (offset down, blur, alpha) of the two shadow layers, in world units at 100 %.
    for (offset_y, blur, alpha) in [(1.0, 2.0, 18.0), (4.0, 14.0, 20.0)] {
        let rect = base.translate(vec2(0.0, offset_y * geo.scale));
        let color = Color32::from_black_alpha((alpha * geo.opacity) as u8);
        let shape = epaint::RectShape::filled(rect, radius(corner_radius * geo.scale), color)
            .with_blur_width(blur * geo.scale)
            .with_angle(geo.rotation);
        painter.add(shape);
    }
}

/// A white-style card: shadow plus a rounded fill.
pub fn card(painter: &Painter, geo: &Geo, fill: Color32) {
    card_shadow(painter, geo, CARD_RADIUS);
    geo.fill(painter, Vec2::ZERO, geo.size, radius(CARD_RADIUS * geo.scale), fill);
}

/// UV sub-rect that covers a `area`-shaped box with an image of `natural` size (CSS `object-fit: cover`).
pub fn cover_uv(natural: Vec2, area: Vec2) -> Rect {
    if natural.x <= 0.0 || natural.y <= 0.0 || area.x <= 0.0 || area.y <= 0.0 {
        return Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    }
    let (image_ratio, area_ratio) = (natural.x / natural.y, area.x / area.y);
    if image_ratio > area_ratio {
        let width = area_ratio / image_ratio;
        Rect::from_min_max(pos2(0.5 - width * 0.5, 0.0), pos2(0.5 + width * 0.5, 1.0))
    } else {
        let height = image_ratio / area_ratio;
        Rect::from_min_max(pos2(0.0, 0.5 - height * 0.5), pos2(1.0, 0.5 + height * 0.5))
    }
}
