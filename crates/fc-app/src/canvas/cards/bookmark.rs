//! The link card (DR5.4) and the web video card (DR5.8.1), as `Card/Link` in `04 · Componentes Draft`: the preview
//! picture on top, then the site with its icon, the title and the description. The height follows what it shows;
//! the user sets the width. A double-click opens the link in the browser; a web video plays in the mini player
//! (`web/player.rs`) when this machine has one.
//!
//! While the preview is being fetched (`CardPaint::fetching`) the card is a skeleton (E-02). A link whose preview
//! came back empty shows the failed state (E-03): a warning line and the bare URL. A web video shows its thumbnail
//! with a play disc.
// ponytail: web videos can't play inside egui; the card shows the thumbnail and plays in a mini player window.

use super::web::{self, Picture, PictureState};
use super::{Card, CardPaint, CardView, DoubleClick};
use crate::canvas::menu::AddEntry;
use crate::canvas::paint::{card_surface, CARD_RADIUS, Fonts, Geo, card, radius, radius_top, skeleton};
use crate::icons::Icon;
use crate::theme;
use crate::web::{Purpose, WebRequest};
use eframe::egui::{self, Vec2, vec2};
use fc_core::kinds::{Bookmark, BookmarkCommand, bookmark::BookmarkUpdate};
use fc_core::{BoardId, Command, Item, ItemKind, V2, v2};
use crate::i18n::tr;

/// Context menu and toolbar entry: asks for a URL, which becomes the right card.
pub const ADD: &[AddEntry] = &[AddEntry {
    label: "Add link…",
    icon: Icon::Link,
    add: |app, point| crate::web::ask_url(app, point, Purpose::Link),
}];

/// Inner padding of the text area (world units).
const PAD: f32 = 12.0;
const TITLE_FONT: f32 = 14.0;
const DESCRIPTION_FONT: f32 = 13.0;
const SITE_FONT: f32 = 12.0;
const TITLE_ROWS: usize = 2;
const DESCRIPTION_ROWS: usize = 2;
/// Space between the title and the description, and under the site row (world units).
const TEXT_GAP: f32 = 4.0;
const SITE_GAP: f32 = 6.0;
/// Rows the bare URL of a failed preview takes.
const URL_ROWS: usize = 3;
/// Skeleton bars of a loading link: height, gap and widths as shares of the text width.
const SKELETON_BAR: f32 = 10.0;
const SKELETON_GAP: f32 = 8.0;
const SKELETON_WIDTHS: [f32; 3] = [0.4, 1.0, 0.8];
/// The site icon and the gap after it (world units).
const SITE_ICON: f32 = 14.0;
const SITE_ICON_GAP: f32 = 6.0;
/// Height / width of the picture area while its size is unknown (a video thumbnail's 16:9).
const DEFAULT_PICTURE_RATIO: f32 = 9.0 / 16.0;
/// The picture area keeps between a wide banner and a tall portrait, whatever the image is.
const MIN_PICTURE_RATIO: f32 = 0.25;
const MAX_PICTURE_RATIO: f32 = 1.5;
/// Play disc on a web video (world units).
const PLAY_DISC: f32 = 44.0;
const PLAY_ICON: f32 = 22.0;
/// The link icon on a picture that failed to load (world units).
const BROKEN_ICON: f32 = 24.0;

pub struct BookmarkCard;

impl Card for BookmarkCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Bookmark(bookmark) = &view.item.kind else { return None };
        let geo = view.geo;
        let size = view.transform.size;
        let is_fetching = paint.fetching.contains(&(paint.board, view.item.id));
        let is_hovered = paint.hovered == Some(view.item.id);
        card(paint.painter, geo, card_surface());

        let picture_height = picture_height(paint, bookmark, is_fetching, size.x);
        let shows_text = bookmark.shows_text || picture_height <= 0.0;
        if picture_height > 0.0 {
            let corner = CARD_RADIUS * geo.scale;
            let corners = if shows_text { radius_top(corner) } else { radius(corner) };
            let area = PictureArea { size: vec2(size.x, picture_height), corners };
            paint_picture_area(paint, geo, bookmark, &area, is_fetching, is_hovered);
        }
        if !shows_text {
            return resized(size, picture_height);
        }
        if !geo.shows_text(SITE_FONT) {
            return None;
        }
        let text_height = match TextState::of(bookmark, is_fetching) {
            TextState::Loading => paint_text_skeleton(paint, geo, picture_height),
            TextState::Failed => paint_failed_text(paint, geo, bookmark, picture_height),
            TextState::Preview => paint_text(paint, geo, bookmark, picture_height, is_hovered),
        };
        resized(size, picture_height + text_height)
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, _item: &Item, _local: V2, _size: V2) -> DoubleClick {
        DoubleClick::OpenLink
    }

    fn is_size_editable(&self) -> bool {
        false
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Bookmark(bookmark) = &item.kind else { return };
        let update = || BookmarkUpdate { board, item: item.id, ..Default::default() };
        let mut push = |update: BookmarkUpdate| edits.push(Command::Bookmark(BookmarkCommand::Update(update)));

        ui.label(tr("Link"));
        if let Some(url) = web::url_field(ui, item.id, &bookmark.url) {
            push(BookmarkUpdate { url: Some(url), ..update() });
            crate::web::request(ui.ctx(), WebRequest::Refresh { board, item: item.id });
        }
        let mut title = bookmark.title.clone();
        let title_field = egui::TextEdit::singleline(&mut title).hint_text(tr("Title")).desired_width(f32::INFINITY);
        if ui.add(title_field).changed() {
            push(BookmarkUpdate { title: Some(title), ..update() });
        }
        let mut description = bookmark.description.clone();
        let description_field = egui::TextEdit::multiline(&mut description)
            .hint_text(tr("Description"))
            .desired_rows(2)
            .desired_width(f32::INFINITY);
        if ui.add(description_field).changed() {
            push(BookmarkUpdate { description: Some(description), ..update() });
        }
        let mut shows_image = bookmark.shows_image;
        if ui.checkbox(&mut shows_image, tr("Show image")).changed() {
            push(BookmarkUpdate { shows_image: Some(shows_image), ..update() });
        }
        let mut shows_text = bookmark.shows_text;
        if ui.checkbox(&mut shows_text, tr("Show text")).changed() {
            push(BookmarkUpdate { shows_text: Some(shows_text), ..update() });
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Open")).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(&bookmark.url));
            }
            if ui.button(tr("Refresh preview")).clicked() {
                crate::web::request(ui.ctx(), WebRequest::Refresh { board, item: item.id });
            }
            if ui.button(tr("Choose image…")).clicked() {
                crate::web::request(ui.ctx(), WebRequest::ChooseImage { board, item: item.id });
            }
            if ui.add_enabled(bookmark.image.is_some(), egui::Button::new(tr("Remove image"))).clicked() {
                push(BookmarkUpdate { image: Some(None), ..update() });
            }
        });
    }
}

/// The card's height when the content asks for another one.
fn resized(size: V2, content_height: f32) -> Option<V2> {
    let height = web::snapped(content_height.max(PAD * 2.0 + SITE_ICON));
    if (height - size.y).abs() > 0.5 { Some(v2(size.x, height)) } else { None }
}

/// Height of the picture area for a card `width` wide: the user's ratio, else the image's, else 16:9 while a
/// preview or thumbnail is on its way. 0 when there is no picture to show.
fn picture_height(paint: &mut CardPaint<'_>, bookmark: &Bookmark, is_fetching: bool, width: f32) -> f32 {
    if !bookmark.shows_image {
        return 0.0;
    }
    let ratio = match (&bookmark.image, bookmark.aspect_ratio) {
        (Some(_), Some(width_over_height)) => 1.0 / width_over_height,
        (Some(asset), None) => match web::natural_size(paint, asset) {
            Some(natural) => natural.y / natural.x,
            None => DEFAULT_PICTURE_RATIO,
        },
        (None, _) if is_fetching || bookmark.embed.is_some() => DEFAULT_PICTURE_RATIO,
        (None, _) => return 0.0,
    };
    width * ratio.clamp(MIN_PICTURE_RATIO, MAX_PICTURE_RATIO)
}

/// The picture area's box and corners.
struct PictureArea {
    size: Vec2,
    corners: egui::CornerRadius,
}

fn paint_picture_area(
    paint: &mut CardPaint<'_>,
    geo: &Geo,
    bookmark: &Bookmark,
    area: &PictureArea,
    is_fetching: bool,
    is_hovered: bool,
) {
    let state = match &bookmark.image {
        Some(asset) => {
            let picture = Picture { asset, min: Vec2::ZERO, size: area.size, corners: area.corners };
            web::paint_picture(paint, geo, &picture, is_hovered)
        }
        None if is_fetching => PictureState::Loading,
        None => PictureState::Failed,
    };
    let painter = paint.painter;
    match state {
        PictureState::Shown => {}
        PictureState::Loading => {
            geo.fill(painter, Vec2::ZERO, area.size, area.corners, skeleton());
            paint.is_loading = true;
        }
        PictureState::Failed => {
            geo.fill(painter, Vec2::ZERO, area.size, area.corners, skeleton());
            if bookmark.embed.is_none() {
                geo.icon(painter, Icon::Link, area.size * 0.5, BROKEN_ICON, theme::text_secondary());
            }
        }
    }
    if bookmark.embed.is_some() {
        let center = area.size * 0.5;
        let disc = Vec2::splat(PLAY_DISC);
        let disc_color = crate::canvas::paint::scrim();
        geo.fill(painter, center - disc * 0.5, disc, radius(PLAY_DISC * 0.5 * geo.scale), disc_color);
        geo.icon(painter, Icon::Play, center, PLAY_ICON, crate::canvas::paint::on_scrim());
    }
}

/// What the text area shows.
enum TextState {
    /// The preview is on its way and nothing is known yet: skeleton bars (E-02).
    Loading,
    /// The page gave nothing to show: a warning and the bare URL (E-03).
    Failed,
    Preview,
}

impl TextState {
    fn of(bookmark: &Bookmark, is_fetching: bool) -> Self {
        let has_preview = !bookmark.title.is_empty() || !bookmark.description.is_empty() || bookmark.image.is_some();
        if has_preview || bookmark.embed.is_some() {
            return TextState::Preview;
        }
        if is_fetching { TextState::Loading } else { TextState::Failed }
    }
}

/// Paints the site row, the title and the description under the picture. Returns the text area's height (world
/// units).
fn paint_text(paint: &mut CardPaint<'_>, geo: &Geo, bookmark: &Bookmark, top: f32, is_hovered: bool) -> f32 {
    let width = geo.size.x - PAD * 2.0;
    let mut y = top + PAD;
    paint_site_row(paint, geo, bookmark, y, is_hovered);
    y += SITE_ICON + SITE_GAP;
    let painter = paint.painter;
    let fonts: &Fonts = paint.fonts;
    let title_font = fonts.strong(TITLE_FONT);
    let title = web::wrapped(
        painter,
        geo,
        bookmark.shown_title(),
        title_font,
        theme::text_primary(),
        width,
        TITLE_ROWS,
    );
    let title_height = web::height_of(&title, geo);
    crate::search::paint_card_words(painter, geo, &title, geo.at(vec2(PAD, y)));
    web::paint_galley(painter, geo, title, vec2(PAD, y));
    y += title_height;
    if !bookmark.description.is_empty() {
        let font = fonts.regular(DESCRIPTION_FONT);
        let secondary = theme::text_secondary();
        let description = web::wrapped(painter, geo, &bookmark.description, font, secondary, width, DESCRIPTION_ROWS);
        y += TEXT_GAP;
        let description_height = web::height_of(&description, geo);
        crate::search::paint_card_words(painter, geo, &description, geo.at(vec2(PAD, y)));
        web::paint_galley(painter, geo, description, vec2(PAD, y));
        y += description_height;
    }
    y + PAD - top
}

/// Three grey bars where the site, title and description will be. Returns the text area's height.
fn paint_text_skeleton(paint: &mut CardPaint<'_>, geo: &Geo, top: f32) -> f32 {
    paint.is_loading = true;
    let width = geo.size.x - PAD * 2.0;
    let corners = radius(f32::from(crate::theme::RADIUS_SM) * geo.scale);
    let mut y = top + PAD;
    for share in SKELETON_WIDTHS {
        geo.fill(paint.painter, vec2(PAD, y), vec2(width * share, SKELETON_BAR), corners, skeleton());
        y += SKELETON_BAR + SKELETON_GAP;
    }
    y - SKELETON_GAP + PAD - top
}

/// "Couldn't load the preview" with a warning icon, and the URL in the link colour. Returns the text area's height.
fn paint_failed_text(paint: &mut CardPaint<'_>, geo: &Geo, bookmark: &Bookmark, top: f32) -> f32 {
    let painter = paint.painter;
    let width = geo.size.x - PAD * 2.0;
    let mut y = top + PAD;
    geo.icon(painter, Icon::Warning, vec2(PAD + SITE_ICON * 0.5, y + SITE_ICON * 0.5), SITE_ICON, theme::warning());
    let text_left = PAD + SITE_ICON + SITE_ICON_GAP;
    let font = paint.fonts.regular(SITE_FONT);
    let notice = "Couldn't load the preview";
    let galley = web::wrapped(painter, geo, notice, font, theme::text_secondary(), geo.size.x - text_left - PAD, 1);
    let notice_top = y + (SITE_ICON - web::height_of(&galley, geo)) * 0.5;
    web::paint_galley(painter, geo, galley, vec2(text_left, notice_top));
    y += SITE_ICON + SITE_GAP;
    let font = paint.fonts.regular(DESCRIPTION_FONT);
    let url = web::wrapped(painter, geo, &bookmark.url, font, theme::accent_text(), width, URL_ROWS);
    let url_height = web::height_of(&url, geo);
    web::paint_galley(painter, geo, url, vec2(PAD, y));
    y += url_height;
    y + PAD - top
}

/// The site's icon (or a globe) and its name: the domain, or the video provider.
fn paint_site_row(paint: &mut CardPaint<'_>, geo: &Geo, bookmark: &Bookmark, top: f32, is_hovered: bool) {
    let icon_min = vec2(PAD, top);
    let icon_size = Vec2::splat(SITE_ICON);
    let favicon_state = bookmark.favicon.as_deref().map(|asset| {
        let corners = radius(2.0 * geo.scale);
        let picture = Picture { asset, min: icon_min, size: icon_size, corners };
        web::paint_picture(paint, geo, &picture, is_hovered)
    });
    let painter = paint.painter;
    if !matches!(favicon_state, Some(PictureState::Shown)) {
        geo.icon(painter, Icon::Globe, icon_min + icon_size * 0.5, SITE_ICON, theme::text_secondary());
    }
    let site = match &bookmark.embed {
        Some(embed) => embed.provider_name(),
        None => bookmark.domain.as_str(),
    };
    let text_left = PAD + SITE_ICON + SITE_ICON_GAP;
    let font = paint.fonts.regular(SITE_FONT);
    let galley = web::wrapped(painter, geo, site, font, theme::text_secondary(), geo.size.x - text_left - PAD, 1);
    let text_top = top + (SITE_ICON - web::height_of(&galley, geo)) * 0.5;
    web::paint_galley(painter, geo, galley, vec2(text_left, text_top));
}
