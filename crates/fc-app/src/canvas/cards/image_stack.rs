//! Image stack card (DR5.6): the top image with two sheets fanned behind it and a count badge. A double-click
//! opens the stack as a gallery in the large viewer (`image_viewer.rs`), where its images can be reordered or
//! taken out. "Stack images" and "Unstack" are in the selection menu (`canvas/image_menu.rs`).
//!
//! This file's `ADD` entry also opens the project gallery (DR5.5.2), to place an image that is already in the
//! project.

use super::media::{Picture, PictureBox, Playback, paint_picture};
use super::{Card, CardPaint, CardView, DoubleClick};
use crate::widgets::TooltipExt;
use crate::canvas::menu::AddEntry;
use crate::canvas::paint::{Anchor, CARD_RADIUS, Geo, Line, card, card_shadow, card_surface, on_scrim, radius, scrim};
use crate::theme;
use crate::icons::Icon;
use crate::image_viewer::{self, Target, ViewerRequest};
use eframe::egui::{self, Vec2, vec2};
use fc_core::kinds::image::shown_aspect;
use fc_core::kinds::{ImageStackSplit, StackImage};
use fc_core::{BoardId, Command, Item, ItemKind, V2, v2};
use crate::i18n::{tr, trf};

/// Context menu entries: an image from the project gallery, placed at the clicked point.
pub const ADD: &[AddEntry] = &[AddEntry {
    label: "Image from the project…",
    icon: Icon::Images,
    add: image_viewer::open_gallery,
}];

/// How far each sheet behind the top image is fanned out (world units).
const SHEET_OFFSET: f32 = 6.0;
/// Sheets drawn behind the top image.
const SHEETS: usize = 2;
/// Count badge in the bottom-right corner (world units).
const BADGE_INSET: f32 = 8.0;
const BADGE_HEIGHT: f32 = 20.0;
const BADGE_PAD: f32 = 6.0;
const BADGE_ICON: f32 = 12.0;
const BADGE_FONT: f32 = 11.0;
const BADGE_GAP: f32 = 4.0;
/// Badges are hidden below this camera × item scale.
const MIN_BADGE_SCALE: f32 = 0.35;

pub struct ImageStackCard;

impl Card for ImageStackCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::ImageStack(stack) = &view.item.kind else { return None };
        let top = stack.images.first()?;
        let geo = view.geo;
        let fan = SHEET_OFFSET * SHEETS as f32;
        // Back to front: the last sheet sits highest and furthest right; the top image is at the bottom left.
        for sheet in (1..=SHEETS).rev() {
            let offset = SHEET_OFFSET * sheet as f32;
            let sheet_geo = sub_geo(geo, vec2(offset, fan - offset), geo.size - Vec2::splat(fan));
            card(paint.painter, &sheet_geo, card_surface());
        }
        let top_geo = sub_geo(geo, vec2(0.0, fan), geo.size - Vec2::splat(fan));
        card_shadow(paint.painter, &top_geo, CARD_RADIUS);
        let picture = Picture { asset: &top.asset, media: top.media, edits: top.image.as_ref() };
        let place = PictureBox { min: Vec2::ZERO, size: top_geo.size, corners: radius(CARD_RADIUS * geo.scale) };
        let is_drawn = paint_picture(paint, &top_geo, &picture, place, Playback::default()).is_some();
        if is_drawn && geo.scale >= MIN_BADGE_SCALE {
            count_badge(paint, &top_geo, stack.images.len());
        }
        aspect_fit(paint, view.item, top)
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn keeps_aspect(&self) -> bool {
        true
    }

    fn double_click(&self, _item: &Item, _local: V2, _size: V2) -> DoubleClick {
        DoubleClick::OpenViewer
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::ImageStack(stack) = &item.kind else { return };
        ui.label(trf("{} images", &[&stack.images.len()]));
        ui.horizontal(|ui| {
            if ui.button(tr("Open gallery")).clicked() {
                image_viewer::request(ui.ctx(), ViewerRequest::Open(Target { board, item: item.id, index: 0 }));
            }
            if ui.button(tr("Unstack")).tooltip("Split into separate image cards").clicked() {
                edits.push(Command::ImageStackSplit(ImageStackSplit { board, item: item.id }));
            }
        });
    }
}

/// The geometry of a local box inside `geo` (world units from its top-left), for painting a card inside a card.
fn sub_geo(geo: &Geo, min: Vec2, size: Vec2) -> Geo {
    Geo { center: geo.at(min + size * 0.5), size, ..*geo }
}

/// A dark tag with the stack icon and the number of images (`Card/ImageStack`).
fn count_badge(paint: &CardPaint<'_>, geo: &Geo, count: usize) {
    let painter = paint.painter;
    let text = count.to_string();
    let font = paint.fonts.strong(BADGE_FONT);
    let galley = geo.galley(painter, &text, font.clone(), on_scrim(), geo.size.x);
    let width = BADGE_PAD * 2.0 + BADGE_ICON + BADGE_GAP + galley.size().x / geo.scale;
    let min = vec2(geo.size.x - BADGE_INSET - width, geo.size.y - BADGE_INSET - BADGE_HEIGHT);
    let corners = radius(f32::from(theme::RADIUS_SM) * geo.scale);
    geo.fill(painter, min, vec2(width, BADGE_HEIGHT), corners, scrim());
    let middle = min.y + BADGE_HEIGHT * 0.5;
    geo.icon(painter, Icon::Stack, vec2(min.x + BADGE_PAD + BADGE_ICON * 0.5, middle), BADGE_ICON, on_scrim());
    let line = Line { text: &text, font, color: on_scrim() };
    let at = vec2(min.x + BADGE_PAD + BADGE_ICON + BADGE_GAP, middle);
    geo.line_mid(painter, line, at, width, Anchor::Start);
}

/// The card's size once the top image's size is known, the first time only: the top image keeps its shape and
/// the sheets add their fan.
fn aspect_fit(paint: &mut CardPaint<'_>, item: &Item, top: &StackImage) -> Option<V2> {
    let key = (paint.board, item.id);
    if paint.sized_media.contains(&key) {
        return None;
    }
    let picture = Picture { asset: &top.asset, media: top.media, edits: top.image.as_ref() };
    let natural = paint.media.natural_size(&picture.cache_key(), top.media);
    let natural = natural.filter(|natural| natural.x > 0.0 && natural.y > 0.0)?;
    paint.sized_media.insert(key);
    let fan = SHEET_OFFSET * SHEETS as f32;
    let size = item.transform.size;
    let aspect = shown_aspect([natural.x as u32, natural.y as u32], picture.crop());
    let height = (size.x - fan).max(1.0) / aspect + fan;
    if (height - size.y).abs() > 1.0 { Some(v2(size.x, height)) } else { None }
}
