//! Drawing and inspector helpers shared by the web cards (link card `bookmark.rs`, map card `map.rs`): wrapped
//! text that the card measures to size itself, a picture from the assets, and the URL field.

use super::CardPaint;
use crate::canvas::paint::{Geo, PlainText};
use crate::media::MediaFrame;
use eframe::egui::{self, Color32, CornerRadius, FontId, Galley, Painter, Vec2, epaint, text::TextWrapping};
use fc_core::{Id, MediaKind};
use std::sync::Arc;

/// Wrapped text of at most `max_rows` lines (the last one cut with "…"). `font.size` and `width` are world units;
/// the galley is in screen points at the zoom, so its size divided by `geo.scale` is its size in world units, the
/// same at every zoom.
pub fn wrapped(
    painter: &Painter,
    geo: &Geo,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
    max_rows: usize,
) -> Arc<Galley> {
    // Wrapped and cut at the reference scale, so zooming never moves a wrap or the "…" (`Geo::zoomed_plain`).
    let wrap = TextWrapping { max_width: width, max_rows, break_anywhere: false, overflow_character: Some('…') };
    let color = color.gamma_multiply(geo.opacity);
    let plain = PlainText { text, font, color, wrap, breaks_on_newline: true };
    geo.zoomed_plain(painter, &plain).into_screen()
}

/// The galley's height in world units.
pub fn height_of(galley: &Galley, geo: &Geo) -> f32 {
    galley.size().y / geo.scale
}

/// Paints a galley with its top-left corner at local `min` (world units from the card's top-left corner).
pub fn paint_galley(painter: &Painter, geo: &Geo, galley: Arc<Galley>, min: Vec2) {
    let shape = epaint::TextShape::new(geo.at(min), galley, Color32::PLACEHOLDER);
    painter.add(shape.with_angle(geo.rotation));
}

/// A picture asset drawn into a local box, covering it. Returns what the media cache had for it.
pub struct Picture<'a> {
    pub asset: &'a str,
    pub min: Vec2,
    pub size: Vec2,
    pub corners: CornerRadius,
}

/// How a picture stands this frame.
pub enum PictureState {
    Shown,
    Loading,
    Failed,
}

/// Draws `picture` from the media cache, decoded near the size it covers on screen. Leaves loading and failed
/// pictures undrawn for the card to fill.
pub fn paint_picture(paint: &mut CardPaint<'_>, geo: &Geo, picture: &Picture<'_>, is_hovered: bool) -> PictureState {
    let painter = paint.painter;
    let display_px = picture.size.max_elem() * geo.scale * painter.ctx().pixels_per_point();
    let kind = picture_kind(picture.asset);
    let frame = paint.media.frame_sized(painter.ctx(), picture.asset, kind, false, is_hovered, display_px);
    match frame {
        MediaFrame::Ready { texture, size } => {
            let tint = Color32::WHITE.gamma_multiply(geo.opacity);
            let uv = crate::canvas::paint::cover_uv(size, picture.size);
            let shape = epaint::RectShape::filled(geo.sub(picture.min, picture.size), picture.corners, tint)
                .with_texture(texture, uv)
                .with_angle(geo.rotation);
            painter.add(shape);
            PictureState::Shown
        }
        MediaFrame::Loading => {
            paint.is_loading = true;
            PictureState::Loading
        }
        MediaFrame::Failed(_) => PictureState::Failed,
    }
}

/// The natural size of a picture asset, once the media cache knows it.
pub fn natural_size(paint: &mut CardPaint<'_>, asset: &str) -> Option<Vec2> {
    paint.media.natural_size(asset, picture_kind(asset)).filter(|size| size.x > 0.0 && size.y > 0.0)
}

/// GIF previews animate like GIF cards; everything else is a still image.
fn picture_kind(asset: &str) -> MediaKind {
    if asset.to_ascii_lowercase().ends_with(".gif") { MediaKind::Gif } else { MediaKind::Image }
}

/// A one-line URL field for the inspector. The typed text is kept while the field has focus, and returned when
/// the user presses Enter or leaves it with a different web address; anything else goes back to `current`.
pub fn url_field(ui: &mut egui::Ui, item: Id, current: &str) -> Option<String> {
    let key = ui.make_persistent_id(("web-url-field", item));
    let typed = ui.data(|data| data.get_temp::<String>(key));
    let mut text = typed.unwrap_or_else(|| current.to_owned());
    let field = egui::TextEdit::singleline(&mut text).hint_text("https://…").desired_width(f32::INFINITY);
    let response = ui.add(field);
    if response.lost_focus() {
        ui.data_mut(|data| data.remove::<String>(key));
        let text = text.trim();
        let is_new = text != current && crate::web::looks_like_url(text);
        return if is_new { Some(text.to_owned()) } else { None };
    }
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(key, text));
    }
    None
}

/// A content height snapped to the 4-unit grid, so text metrics that vary a hair with the zoom don't resize the
/// card (and re-stack its wall) every frame.
pub fn snapped(height: f32) -> f32 {
    (height / HEIGHT_GRID).ceil() * HEIGHT_GRID
}

const HEIGHT_GRID: f32 = 4.0;
