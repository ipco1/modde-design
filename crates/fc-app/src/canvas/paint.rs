//! Painting helpers shared by the cards and the overlays: the canvas palette, corner radii, fonts, and [`Geo`],
//! which maps an item's local box (world units from its top-left corner) to the screen.
//!
//! Card text drawn here (one line with [`Geo::galley`] and [`Geo::line_mid`], a wrapped block with
//! [`Geo::text_block`]) follows the rich text's zoom rules (`richtext::zoom`): where a line is cut with "…" and
//! where a block wraps are decided at the reference scale, so zooming never moves them, and the glyphs are laid out
//! at the settled zoom (sharp) or at the zoom step and scaled (smooth while the zoom moves).

use super::camera::Camera;
use crate::icons::{self, Icon};
use crate::richtext::cache::{self as rich_cache, scale_step, step_scale};
use crate::richtext::rows::{self, REFERENCE_SCALE, RowPlan, RowSnap};
use crate::theme::{self, vec};
use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, epaint, pos2,
    text::LayoutJob, vec2,
};
use fc_core::color::palette;
use fc_core::{Id, Rgba, Transform};
use std::sync::Arc;

// Canvas colours. Chrome on the canvas (card surfaces, hairlines, meta text, skeletons) reads the theme tokens, so
// it follows light and dark. Colours people chose (a note's colour, a line's colour) are stored as their light-theme
// value and painted through [`surface`] and [`ink`], which give a palette colour its dark variant in dark mode and
// keep the text readable on it. Custom colours paint as they are.

/// Corner radius of a card (world units): the pen's `radius/lg`.
pub const CARD_RADIUS: f32 = theme::RADIUS_LG as f32;
/// Corner radius of a wall (world units): the pen's `radius/lg`, like the cards stacked in it.
pub const WALL_RADIUS: f32 = theme::RADIUS_LG as f32;
/// Hairline around every card (screen points). It keeps cards apart from the board in dark mode, where shadows
/// barely show.
const CARD_HAIRLINE: f32 = 1.0;
/// The light theme's `shadow/sm` alpha (0x14), the unit the card shadow's layers are written in.
const LIGHT_SHADOW_ALPHA: f32 = 20.0;
/// Stored text colours that mean "the default ink": the ones `ItemKind::default_style` and the palette give new
/// items. On screen they become the theme's primary text, light or dark, whichever reads on the card.
const DEFAULT_INKS: [Rgba; 3] = [Rgba::rgb(24, 20, 32), Rgba::rgb(24, 24, 27), palette::LIGHT_TEXT];

/// The palette theme for content colours (notes, walls, lines, highlights): lives with the rich text look, which
/// the page editor shares.
pub use crate::richtext::look::content_theme;

/// What a stored card colour paints as in the active theme: a palette colour's dark variant in dark mode (white
/// notes become `bg/panel`), anything else as stored (`theme::content_surface`, which the colour picker shares).
pub use crate::theme::content_surface as surface;

/// The text colour for stored `text` on the painted `background`: the default ink becomes the theme's primary text
/// for that background; any other colour is moved until it reaches 4.5:1 on it.
pub fn ink(text: Rgba, background: Rgba) -> Rgba {
    let [red, green, blue, _] = text.0;
    let opaque = Rgba::rgb(red, green, blue);
    let [bg_red, bg_green, bg_blue, _] = background.0;
    let background = Rgba::rgb(bg_red, bg_green, bg_blue);
    if !DEFAULT_INKS.contains(&opaque) {
        return palette::readable(opaque, background);
    }
    let light_ink = rgba(theme::LIGHT.text_primary);
    let dark_ink = rgba(theme::DARK.text_primary);
    if palette::contrast(light_ink, background) >= palette::contrast(dark_ink, background) {
        light_ink
    } else {
        dark_ink
    }
}

/// Secondary text (meta, counts, hints) on a card of `background`: the theme's `text/secondary` on the card
/// surfaces it was made for, the primary ink faded toward the background on any other colour.
pub fn ink_secondary(background: Rgba) -> Color32 {
    let primary = ink(palette::LIGHT_TEXT, background);
    if primary == rgba(theme::text_primary()) {
        return theme::text_secondary();
    }
    let faded = palette::mix(primary, background, SECONDARY_FADE);
    theme::color(palette::readable(faded, background), 1.0)
}

/// How far secondary text on a coloured card moves from its primary ink toward the card colour.
const SECONDARY_FADE: f32 = 0.3;

/// The surface of a card that has no colour of its own (file, link, map, font...): `bg/panel`.
pub fn card_surface() -> Color32 {
    theme::bg_panel()
}

/// A skeleton block (E-02): the shape of what is loading, flat grey, in the active theme. Flat like the kit's
/// `widgets::paint_skeleton`, so nothing moves and reduced motion needs no special case. Failed and empty picture
/// areas use the same grey.
pub fn skeleton() -> Color32 {
    // `bg/pressed`, the grey of `widgets::skeleton_color`, flattened onto the card surface.
    flatten(theme::bg_pressed(), theme::bg_panel())
}

/// The green behind a done date, a complete count or a "Start" pill (pen `highlight/green`, behind
/// `text-color/green`).
pub fn success_fill() -> Color32 {
    theme::highlight_green()
}

/// Text on [`success_fill`]: the pen's green, darkened or lightened until it reaches 4.5:1 on the chip (the pen pair
/// is 4.3:1 in light).
pub fn success_text() -> Color32 {
    readable_on(theme::text_color_green(), success_fill())
}

/// The pink behind an overdue date (pen `highlight/pink`, behind `text-color/red`).
pub fn overdue_fill() -> Color32 {
    theme::highlight_pink()
}

/// Text on [`overdue_fill`], moved to 4.5:1 on the chip like [`success_text`].
pub fn overdue_text() -> Color32 {
    readable_on(theme::text_color_red(), overdue_fill())
}

fn readable_on(text: Color32, background: Color32) -> Color32 {
    theme::color(palette::readable(rgba(text), rgba(background)), 1.0)
}

/// A neutral chip (a date that is neither done nor late, an assignee): `bg/hover` on the card.
pub fn chip_fill() -> Color32 {
    theme::bg_hover()
}

/// The dark disc or pill drawn over a picture (play button, GIF badge, stack count): the dark theme's scrim in both
/// themes, because it sits on the picture, not on the board.
pub fn scrim() -> Color32 {
    theme::DARK.overlay_scrim
}

/// Text and icons on a [`scrim`].
pub fn on_scrim() -> Color32 {
    theme::DARK.text_primary
}

/// The white of selection handles and other knobs drawn on top of everything (white in both themes).
pub fn knob_fill() -> Color32 {
    theme::LIGHT.bg_panel
}

/// A translucent overlay (`bg/pressed`, `bg/hover`) flattened onto an opaque surface.
pub fn flatten(overlay: Color32, surface: Color32) -> Color32 {
    let alpha = f32::from(overlay.a()) / 255.0;
    if alpha <= 0.0 {
        return surface;
    }
    let unmultiplied = |channel: u8| (f32::from(channel) / alpha).min(255.0);
    let mix = |over: u8, under: u8| (unmultiplied(over) * alpha + f32::from(under) * (1.0 - alpha)).round() as u8;
    Color32::from_rgb(mix(overlay.r(), surface.r()), mix(overlay.g(), surface.g()), mix(overlay.b(), surface.b()))
}

fn rgba(color: Color32) -> Rgba {
    Rgba::rgb(color.r(), color.g(), color.b())
}

/// The narrowest a cut line can be (world units): a line given no room still shows its "…".
const MIN_LINE_WIDTH: f32 = 0.1;
/// Text smaller than this on screen (points) is not drawn.
const MIN_TEXT_PX: f32 = 3.0;
/// Icons smaller than this on screen (points) are not drawn.
const MIN_ICON_PX: f32 = 6.0;

pub fn radius(px: f32) -> CornerRadius {
    CornerRadius::same(px.round().clamp(0.0, 255.0) as u8)
}

/// The corners of a Design box at the zoom: each radius is fitted to the box (`size`, world units) and scaled.
pub fn corner_radius(radii: fc_core::corners::CornerRadii, size: fc_core::V2, scale: f32) -> CornerRadius {
    let fitted = radii.fitted(size);
    let on_screen = |world: f32| (world * scale).round().clamp(0.0, 255.0) as u8;
    CornerRadius {
        nw: on_screen(fitted.top_left),
        ne: on_screen(fitted.top_right),
        se: on_screen(fitted.bottom_right),
        sw: on_screen(fitted.bottom_left),
    }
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

/// Whether a painted line marks the words a search looked for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SearchMarks {
    Off,
    Words,
}

/// Plain card text (a title, a caption, a link card's description): what, in which font and colour, and how it
/// wraps, the font size and the widths in world units.
pub struct PlainText<'a> {
    pub text: &'a str,
    pub font: FontId,
    pub color: Color32,
    pub wrap: egui::text::TextWrapping,
    /// A `\n` in the text starts a new row.
    pub breaks_on_newline: bool,
}

/// The rows `galley` shows, each ending in a line break but the last: the characters a wrapped and cut text keeps
/// ("…" included), with its wraps made explicit.
fn shown_rows(galley: &egui::Galley) -> String {
    let mut shown = String::new();
    for (index, row) in galley.rows.iter().enumerate() {
        if index > 0 {
            shown.push('\n');
        }
        shown.extend(row.glyphs.iter().map(|glyph| glyph.chr));
    }
    shown
}

/// One line or block of card text laid out for the zoom.
pub struct ZoomedText {
    /// Laid out at the settled zoom or at its zoom step.
    galley: Arc<egui::Galley>,
    /// Screen points per point of `galley`: 1 at the settled zoom, within 2 % of 1 at a step.
    factor: f32,
    is_settled: bool,
    /// The text's size at the reference scale (world units): the same at every zoom.
    pub reference_size: Vec2,
}

impl ZoomedText {
    fn is_as_laid_out(&self) -> bool {
        self.is_settled && (self.factor - 1.0).abs() < 1e-4
    }

    /// The galley in screen points, for callers that paint it themselves (egui rounds its origin to the pixel).
    pub fn into_screen(self) -> Arc<egui::Galley> {
        if self.is_as_laid_out() {
            return self.galley;
        }
        Arc::new(rows::scaled(&self.galley, self.factor, Vec2::ZERO))
    }

    /// The galley in screen points, painted with its top-left corner at `origin` (returned, on a whole pixel when
    /// it was scaled: the rest of the offset goes inside the rows, so moving text doesn't step a pixel at a time).
    pub fn placed(self, painter: &Painter, origin: Pos2, rotation: f32) -> (Arc<egui::Galley>, Pos2) {
        if self.is_as_laid_out() {
            return (self.galley, origin);
        }
        let pixels_per_point = painter.ctx().pixels_per_point();
        let round = |value: f32| (value * pixels_per_point).round() / pixels_per_point;
        let on_pixel = if rotation == 0.0 { pos2(round(origin.x), round(origin.y)) } else { origin };
        let scaled = rows::scaled(&self.galley, self.factor, origin - on_pixel);
        (Arc::new(scaled), on_pixel)
    }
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
    /// The item whose words a search marks in what this `Geo` paints: lines drawn with [`Geo::content_line_mid`] and
    /// rich text that calls `search::paint_card_words`. `None`: nothing is marked (the canvas sets it only for the
    /// cards a search matched).
    pub marked_item: Option<Id>,
}

impl Geo {
    pub fn new(cam: &Camera, rect: Rect, transform: &Transform) -> Self {
        Geo {
            center: cam.to_screen(rect, transform.pos),
            size: vec(transform.size),
            scale: cam.zoom * transform.scale,
            rotation: transform.rotation,
            opacity: transform.opacity,
            marked_item: None,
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

    /// One line, cut with "…" at `max_width`, in screen points. The font size and the width are in world units;
    /// they are scaled with the zoom like everything else on the card, and where the line is cut doesn't change
    /// with the zoom.
    pub fn galley(
        &self,
        painter: &Painter,
        text: &str,
        font: FontId,
        color: Color32,
        max_width: f32,
    ) -> Arc<egui::Galley> {
        self.zoomed_line(painter, text, font, color, max_width).into_screen()
    }

    /// The scale card text is laid out at this frame: the zoom once it has settled, else its zoom step.
    fn layout_scale(&self, painter: &Painter) -> (f32, bool) {
        let is_settled = rich_cache::is_settled(painter.ctx(), self.scale);
        let scale = if is_settled { self.scale } else { step_scale(scale_step(self.scale)) };
        (scale, is_settled)
    }

    /// One line for the zoom (see [`Geo::galley`]): cut at the reference scale, laid out with no wrap at the
    /// layout scale.
    fn zoomed_line(&self, painter: &Painter, text: &str, font: FontId, color: Color32, max_width: f32) -> ZoomedText {
        let wrap = egui::text::TextWrapping {
            max_width: max_width.max(MIN_LINE_WIDTH),
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        let plain = PlainText { text, font, color: color.gamma_multiply(self.opacity), wrap, breaks_on_newline: false };
        self.zoomed_plain(painter, &plain)
    }

    /// Plain text for the zoom: wrapped (and cut) at the reference scale, where its size is in world units; then
    /// the rows it shows, each a paragraph, laid out with no wrap at the layout scale and put where the reference
    /// rows are. So the same characters show on the same rows at every zoom.
    pub fn zoomed_plain(&self, painter: &Painter, plain: &PlainText<'_>) -> ZoomedText {
        let text = plain.text.to_owned();
        let mut reference = LayoutJob::simple(text, plain.font.clone(), plain.color, plain.wrap.max_width);
        reference.wrap = plain.wrap.clone();
        reference.break_on_newline = plain.breaks_on_newline;
        let reference = painter.layout_job(reference);
        let (scale, is_settled) = self.layout_scale(painter);
        let font = FontId { size: plain.font.size * scale, ..plain.font.clone() };
        let mut job = LayoutJob::simple(shown_rows(&reference), font, plain.color, f32::INFINITY);
        job.break_on_newline = plain.breaks_on_newline || reference.rows.len() > 1;
        // The rows go where the reference has them, and the text is as tall as the reference at every zoom.
        let mut pinned = (*painter.layout_job(job)).clone();
        let snap = if is_settled { RowSnap::ToPixels } else { RowSnap::Exact };
        let plan = RowPlan::positions_of(&reference, REFERENCE_SCALE);
        rows::pin(&mut pinned, &plan, scale, painter.ctx().pixels_per_point(), snap);
        let reference_size = reference.size();
        ZoomedText { galley: Arc::new(pinned), factor: self.scale / scale, is_settled, reference_size }
    }

    /// Paints one line vertically centred on local `at.y`, starting at `at.x` (or ending there with
    /// `Anchor::End`). Returns its width in world units.
    pub fn line_mid(&self, painter: &Painter, line: Line<'_>, at: Vec2, max_width: f32, anchor: Anchor) -> f32 {
        self.paint_line(painter, line, at, max_width, anchor, SearchMarks::Off)
    }

    /// [`Geo::line_mid`] for a line that is the card's own words (a title, a name): when a search matched the card
    /// ([`Geo::marked_item`]), the words it looked for are marked behind the line. Lines of chrome (counts, times,
    /// hints) use `line_mid`, which never marks, so a search for "min" doesn't mark "5 min ago".
    pub fn content_line_mid(&self, painter: &Painter, line: Line<'_>, at: Vec2, max_width: f32, anchor: Anchor) -> f32 {
        self.paint_line(painter, line, at, max_width, anchor, SearchMarks::Words)
    }

    fn paint_line(
        &self,
        painter: &Painter,
        line: Line<'_>,
        at: Vec2,
        max_width: f32,
        anchor: Anchor,
        marks: SearchMarks,
    ) -> f32 {
        let zoomed = self.zoomed_line(painter, line.text, line.font, line.color, max_width);
        let size = zoomed.galley.size() * zoomed.factor / self.scale;
        let x = match anchor {
            Anchor::Start => at.x,
            Anchor::End => at.x - size.x,
        };
        let (galley, origin) = zoomed.placed(painter, self.at(vec2(x, at.y - size.y * 0.5)), self.rotation);
        if marks == SearchMarks::Words {
            crate::search::paint_card_words(painter, self, &galley, origin);
        }
        let shape = epaint::TextShape::new(origin, galley, line.color);
        painter.add(shape.with_angle(self.rotation));
        size.x
    }

    /// Wrapped text at local `min`, `font` and `wrap_width` in world units. Returns the shape to paint and its size
    /// in world units, so a card can grow to fit the text even when it doesn't paint it. The text wraps where it
    /// does at the reference scale, whatever the zoom.
    pub fn text_block(
        &self,
        painter: &Painter,
        text: &str,
        font: f32,
        wrap_width: f32,
        min: Vec2,
        color: Color32,
    ) -> (epaint::TextShape, Vec2) {
        let wrap = egui::text::TextWrapping::wrap_at_width(wrap_width);
        let plain = PlainText { text, font: FontId::proportional(font), color, wrap, breaks_on_newline: true };
        let zoomed = self.zoomed_plain(painter, &plain);
        let size = zoomed.reference_size;
        let (galley, origin) = zoomed.placed(painter, self.at(min), self.rotation);
        (epaint::TextShape::new(origin, galley, color).with_angle(self.rotation), size)
    }

    pub fn icon(&self, painter: &Painter, icon: Icon, center: Vec2, size: f32, color: Color32) {
        if size * self.scale >= MIN_ICON_PX {
            let rect = Rect::from_center_size(self.at(center), Vec2::splat(size * self.scale));
            icons::paint(painter, rect, icon, color.gamma_multiply(self.opacity));
        }
    }
}

/// Soft card shadow (`04 · Componentes Draft`, Card/Note default): two layers, stronger in dark mode so it still
/// reads on the dark board.
pub fn card_shadow(painter: &Painter, geo: &Geo, corner_radius: f32) {
    let base = geo.full();
    let shadow = theme::palette().shadow_sm;
    // (offset down, blur, alpha) of the two shadow layers, in world units at 100 % and light-theme alpha; each is
    // the theme's `shadow/sm` scaled by its share of the light one, so dark mode's stronger shadow keeps the shape.
    for (offset_y, blur, alpha) in [(1.0, 2.0, 14.0), (2.0, 8.0, 12.0)] {
        let rect = base.translate(vec2(0.0, offset_y * geo.scale));
        let color = shadow.gamma_multiply((alpha / LIGHT_SHADOW_ALPHA * geo.opacity).min(1.0));
        let shape = epaint::RectShape::filled(rect, radius(corner_radius * geo.scale), color)
            .with_blur_width(blur * geo.scale)
            .with_angle(geo.rotation);
        painter.add(shape);
    }
}

/// A card: shadow, a rounded fill and the hairline around it.
pub fn card(painter: &Painter, geo: &Geo, fill: Color32) {
    card_shadow(painter, geo, CARD_RADIUS);
    let corners = radius(CARD_RADIUS * geo.scale);
    let stroke = Stroke::new(CARD_HAIRLINE, theme::border_subtle().gamma_multiply(geo.opacity));
    let shape = epaint::RectShape::new(
        geo.full(),
        corners,
        fill.gamma_multiply(geo.opacity),
        stroke,
        StrokeKind::Inside,
    );
    painter.add(shape.with_angle(geo.rotation));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeMode;

    /// Runs `check` with the app in `mode`, then puts light mode back.
    fn in_mode(mode: ThemeMode, check: impl FnOnce()) {
        let ctx = egui::Context::default();
        theme::set_mode(&ctx, mode);
        check();
        theme::set_mode(&ctx, ThemeMode::Light);
    }

    #[test]
    fn a_white_note_paints_as_the_panel_in_dark_mode_and_custom_colours_stay() {
        let white = Rgba::rgb(0xFF, 0xFF, 0xFF);
        let custom = Rgba::rgb(1, 2, 3);
        in_mode(ThemeMode::Light, || assert_eq!(surface(white), white));
        in_mode(ThemeMode::Dark, || {
            assert_eq!(surface(white), rgba(theme::DARK.bg_panel));
            assert_eq!(surface(custom), custom);
            let transparent = Rgba([255, 255, 255, 0]);
            assert_eq!(surface(transparent), transparent, "a transparent note stays transparent");
        });
    }

    #[test]
    fn the_default_ink_becomes_the_theme_text_that_reads_on_the_card() {
        let default_ink = Rgba::rgb(24, 20, 32);
        assert_eq!(ink(default_ink, Rgba::rgb(0xFF, 0xFF, 0xFF)), rgba(theme::LIGHT.text_primary));
        assert_eq!(ink(default_ink, rgba(theme::DARK.bg_panel)), rgba(theme::DARK.text_primary));
    }

    #[test]
    fn a_chosen_text_colour_is_kept_or_made_readable_on_its_card() {
        let red = Rgba::rgb(0xC6, 0x28, 0x28);
        let white = Rgba::rgb(0xFF, 0xFF, 0xFF);
        assert_eq!(ink(red, white), red, "already 4.5:1 on white");
        let dark_card = rgba(theme::DARK.bg_panel);
        assert!(palette::contrast(ink(red, dark_card), dark_card) >= palette::MIN_TEXT_CONTRAST);
    }

    #[test]
    fn state_chip_text_reads_on_its_chip_in_both_themes() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            in_mode(mode, || {
                for (text, fill) in [(success_text(), success_fill()), (overdue_text(), overdue_fill())] {
                    assert!(palette::contrast(rgba(text), rgba(fill)) >= palette::MIN_TEXT_CONTRAST, "{mode:?}");
                }
            });
        }
    }
}
