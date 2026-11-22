//! Paints a board's icon (`fc_core::board_icon::ShownIcon`) wherever the board shows: its card, the breadcrumb,
//! the icon picker. A neutral board draws its icon in grey; a coloured board draws it on a chip of its colour, with
//! the icon or letters in the ink that contrasts with that colour (`palette::text_on`).

use super::library;
use crate::icons::{self, Icon};
use crate::media::{MediaCache, MediaFrame};
use crate::theme;
use eframe::egui::{self, Align2, Color32, Painter, Rect, Vec2, pos2};
use fc_core::board_icon::ShownIcon;
use fc_core::color::palette::text_on;
use fc_core::{BoardKind, MediaKind, Rgba};

/// Chip corner radius as a share of its side.
const CHIP_RADIUS_SHARE: f32 = 0.25;
/// The glyph inside a chip, as a share of the chip's side.
const CHIP_GLYPH_SHARE: f32 = 0.7;
/// Letter height of one or two initials, as a share of the icon's side; three or four letters are smaller.
const INITIALS_SHARE: f32 = 0.62;
const LONG_INITIALS_SHARE: f32 = 0.44;

/// How to paint one icon.
pub struct IconStyle {
    /// The board's colour, or `None` for a neutral board.
    pub accent: Option<Rgba>,
    /// Ink of a neutral icon.
    pub ink: Color32,
    /// 0–1, multiplied into every colour (a card fading in).
    pub opacity: f32,
}

/// Paints `shown` inside `rect` (screen points). Images come from the media cache, decoded near their size.
pub fn paint(painter: &Painter, media: &mut MediaCache, rect: Rect, shown: &ShownIcon, style: &IconStyle) {
    let side = rect.width().min(rect.height());
    if side <= 0.0 {
        return;
    }
    let square = Rect::from_center_size(rect.center(), Vec2::splat(side));
    if let ShownIcon::Image { asset } = shown {
        paint_image(painter, media, square, asset, style.opacity);
        return;
    }
    let (glyph_rect, ink) = match style.accent {
        Some(accent) => {
            let fill = theme::color(accent, style.opacity);
            painter.rect_filled(square, side * CHIP_RADIUS_SHARE, fill);
            let glyph = Rect::from_center_size(square.center(), Vec2::splat(side * CHIP_GLYPH_SHARE));
            (glyph, theme::color(text_on(accent), style.opacity))
        }
        None => (square, style.ink.gamma_multiply(style.opacity)),
    };
    match shown {
        ShownIcon::Library { name } => paint_library(painter, glyph_rect, name, ink),
        ShownIcon::Initials { text } => paint_initials(painter, glyph_rect, text, ink),
        ShownIcon::Kind { kind } => icons::paint(painter, glyph_rect, kind_icon(*kind), ink),
        ShownIcon::Image { .. } => {}
    }
}

/// The plain icon of a board or a folder.
pub fn kind_icon(kind: BoardKind) -> Icon {
    match kind {
        BoardKind::Board => Icon::SquaresFour,
        BoardKind::Folder => Icon::FolderSimple,
    }
}

/// A library SVG; a name the app has no SVG for (a file from a newer build) draws the board icon.
pub fn paint_library(painter: &Painter, rect: Rect, name: &str, ink: Color32) {
    match library::svg(name) {
        Some((key, svg)) => icons::paint_svg(painter, rect, key, svg, ink),
        None => icons::paint(painter, rect, Icon::SquaresFour, ink),
    }
}

fn paint_initials(painter: &Painter, rect: Rect, text: &str, ink: Color32) {
    let share = if text.chars().count() <= 2 { INITIALS_SHARE } else { LONG_INITIALS_SHARE };
    let font = theme::semibold(rect.height() * share);
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, ink);
}

/// An uploaded icon: the image cropped to a square with rounded corners; a skeleton while it loads.
fn paint_image(painter: &Painter, media: &mut MediaCache, rect: Rect, asset: &str, opacity: f32) {
    let kind = if asset.to_ascii_lowercase().ends_with(".gif") { MediaKind::Gif } else { MediaKind::Image };
    let display_px = rect.width() * painter.pixels_per_point();
    let corner = rect.width() * CHIP_RADIUS_SHARE;
    match media.frame_sized(painter.ctx(), asset, kind, false, false, display_px) {
        MediaFrame::Ready { texture, size } => {
            let uv = square_uv(size);
            let tint = Color32::WHITE.gamma_multiply(opacity);
            let shape = egui::epaint::RectShape::filled(rect, corner, tint).with_texture(texture, uv);
            painter.add(shape);
        }
        MediaFrame::Loading | MediaFrame::Failed(_) => {
            painter.rect_filled(rect, corner, theme::ACTIVE.gamma_multiply(opacity));
        }
    }
}

/// The centred square of an image of `natural` size, as a UV rect.
fn square_uv(natural: Vec2) -> Rect {
    if natural.x <= 0.0 || natural.y <= 0.0 {
        return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    let side = natural.x.min(natural.y);
    let half = Vec2::new(side / natural.x, side / natural.y) * 0.5;
    Rect::from_min_max(pos2(0.5 - half.x, 0.5 - half.y), pos2(0.5 + half.x, 0.5 + half.y))
}

/// Where a square icon of `side` sits centred at `center` (screen points).
pub fn icon_rect(center: egui::Pos2, side: f32) -> Rect {
    Rect::from_center_size(pos2(center.x, center.y), Vec2::splat(side))
}
