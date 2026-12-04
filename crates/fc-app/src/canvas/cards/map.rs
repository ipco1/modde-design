//! The map card (DR5.10): a picture of the map around the place with a pin in the middle, then the place's
//! name, address and coordinates. The height follows what it shows; a double-click opens the place in the
//! browser.
// ponytail: no live map inside egui; the picture is a stored image of OpenStreetMap tiles (fc-net `tiles`).

use super::web::{self, Picture, PictureState};
use super::{Card, CardPaint, CardView, DoubleClick};
use crate::canvas::menu::AddEntry;
use crate::canvas::paint::{card_surface, CARD_RADIUS, Geo, card, radius, radius_top, skeleton};
use crate::icons::Icon;
use crate::theme;
use crate::web::{Purpose, WebRequest};
use eframe::egui::{self, Vec2, vec2};
use fc_core::kinds::map::MapUpdate;
use fc_core::kinds::{GeoPoint, MapCommand, Place};
use fc_core::{BoardId, Command, Item, ItemKind, V2, v2};
use crate::i18n::tr;

/// Context menu and toolbar entry: asks for a Google Maps link.
pub const ADD: &[AddEntry] = &[AddEntry {
    label: "Add map…",
    icon: Icon::MapTrifold,
    add: |app, point| crate::web::ask_url(app, point, Purpose::Map),
}];

/// Inner padding of the text area (world units).
const PAD: f32 = 12.0;
const NAME_FONT: f32 = 13.0;
const ADDRESS_FONT: f32 = 12.0;
const COORDINATES_FONT: f32 = 11.0;
const ADDRESS_ROWS: usize = 2;
const TEXT_GAP: f32 = 4.0;
/// Height / width of the map picture: the 512 × 320 view fc-net makes.
const MAP_RATIO: f32 = fc_net::tiles::VIEW_HEIGHT_PX as f32 / fc_net::tiles::VIEW_WIDTH_PX as f32;
/// The pin in the middle of the map, on a red disc (world units).
const PIN_DISC: f32 = 28.0;
const PIN_ICON: f32 = 20.0;
/// The map icon of a map without a picture (world units).
const EMPTY_ICON: f32 = 28.0;
/// The OpenStreetMap credit in the picture's corner (world units).
const CREDIT_FONT: f32 = 9.0;
const CREDIT_PAD: f32 = 4.0;
const CREDIT_INSET: f32 = 6.0;
const CREDIT_PILL_OPACITY: f32 = 0.86;
/// Coordinates step of the inspector's drag fields, in degrees (about 10 m).
const COORDINATE_STEP: f64 = 0.0001;

pub struct MapCard;

impl Card for MapCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Map(place) = &view.item.kind else { return None };
        let geo = view.geo;
        let size = view.transform.size;
        let is_fetching = paint.fetching.contains(&(paint.board, view.item.id));
        let is_hovered = paint.hovered == Some(view.item.id);
        card(paint.painter, geo, card_surface());
        let picture_size = vec2(size.x, size.x * MAP_RATIO);
        paint_map(paint, geo, place, picture_size, is_fetching, is_hovered);
        if !geo.shows_text(COORDINATES_FONT) {
            return None;
        }
        let text_height = paint_text(paint, geo, place, picture_size.y);
        let height = web::snapped(picture_size.y + text_height);
        if (height - size.y).abs() > 0.5 { Some(v2(size.x, height)) } else { None }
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
        let ItemKind::Map(place) = &item.kind else { return };
        let update = || MapUpdate { board, item: item.id, ..Default::default() };
        let mut push = |update: MapUpdate| edits.push(Command::Map(MapCommand::Update(update)));

        ui.label(tr("Maps link"));
        if let Some(url) = web::url_field(ui, item.id, &place.url) {
            push(MapUpdate { url: Some(url), ..update() });
            crate::web::request(ui.ctx(), WebRequest::Refresh { board, item: item.id });
        }
        let mut name = place.name.clone();
        if ui.add(egui::TextEdit::singleline(&mut name).hint_text(tr("Name")).desired_width(f32::INFINITY)).changed() {
            push(MapUpdate { name: Some(name), ..update() });
        }
        let mut address = place.address.clone();
        let address_field =
            egui::TextEdit::singleline(&mut address).hint_text(tr("Address")).desired_width(f32::INFINITY);
        if ui.add(address_field).changed() {
            push(MapUpdate { address: Some(address), ..update() });
        }
        if let Some(location) = place.location
            && let Some(moved) = coordinates_fields(ui, location)
        {
            push(MapUpdate { location: Some(Some(moved)), ..update() });
        }
        ui.horizontal_wrapped(|ui| {
            if let Some(link) = place.link()
                && ui.button(tr("Open in Maps")).clicked()
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(link));
            }
            if ui.button(tr("Refresh map")).clicked() {
                crate::web::request(ui.ctx(), WebRequest::Refresh { board, item: item.id });
            }
        });
    }
}

/// Latitude and longitude drag fields. Returns the new point when one changed.
fn coordinates_fields(ui: &mut egui::Ui, location: GeoPoint) -> Option<GeoPoint> {
    let mut moved = location;
    let mut is_changed = false;
    ui.horizontal(|ui| {
        let latitude = egui::DragValue::new(&mut moved.latitude).range(-90.0..=90.0).speed(COORDINATE_STEP);
        is_changed |= crate::widgets::drag_value(ui, latitude.prefix("Lat ").max_decimals(6), 96.0).changed();
        let longitude = egui::DragValue::new(&mut moved.longitude).range(-180.0..=180.0).speed(COORDINATE_STEP);
        is_changed |= crate::widgets::drag_value(ui, longitude.prefix("Lng ").max_decimals(6), 96.0).changed();
    });
    if is_changed { Some(moved) } else { None }
}

/// The map picture with its pin and credit, a skeleton while it is fetched, or a grey block with a map icon.
fn paint_map(paint: &mut CardPaint<'_>, geo: &Geo, place: &Place, size: Vec2, is_fetching: bool, is_hovered: bool) {
    let corners = radius_top(CARD_RADIUS * geo.scale);
    let state = match &place.view {
        Some(asset) => web::paint_picture(paint, geo, &Picture { asset, min: Vec2::ZERO, size, corners }, is_hovered),
        None if is_fetching => PictureState::Loading,
        None => PictureState::Failed,
    };
    let painter = paint.painter;
    match state {
        PictureState::Shown => {
            paint_pin(painter, geo, size * 0.5);
            paint_credit(paint, geo, size);
        }
        PictureState::Loading => {
            geo.fill(painter, Vec2::ZERO, size, corners, skeleton());
            paint.is_loading = true;
        }
        PictureState::Failed => {
            // E-03: the place stays readable under it; the picture area says the map didn't come.
            geo.fill(painter, Vec2::ZERO, size, corners, skeleton());
            let shows_message = geo.shows_text(ADDRESS_FONT);
            let icon_lift = if shows_message { EMPTY_ICON * 0.4 } else { 0.0 };
            geo.icon(painter, Icon::MapTrifold, size * 0.5 - vec2(0.0, icon_lift), EMPTY_ICON, theme::icon_secondary());
            if shows_message {
                let font = paint.fonts.regular(ADDRESS_FONT);
                let notice = web::wrapped(
                    painter,
                    geo,
                    "Map picture unavailable",
                    font,
                    theme::text_secondary(),
                    size.x,
                    1,
                );
                let notice_size = notice.size() / geo.scale;
                let min = vec2((size.x - notice_size.x) * 0.5, size.y * 0.5 + EMPTY_ICON * 0.3);
                web::paint_galley(painter, geo, notice, min);
            }
        }
    }
}

/// A white pin on a red disc (`Card/Map`). Red marks the place, as on every map (content colour, not chrome).
fn paint_pin(painter: &egui::Painter, geo: &Geo, center: Vec2) {
    let disc = Vec2::splat(PIN_DISC);
    geo.fill(painter, center - disc * 0.5, disc, radius(PIN_DISC * 0.5 * geo.scale), theme::LIGHT.danger);
    geo.icon(painter, Icon::MapPin, center, PIN_ICON, theme::LIGHT.text_on_accent);
}

/// "© OpenStreetMap" on a white pill in the picture's bottom-right corner (the tile licence asks for it).
fn paint_credit(paint: &CardPaint<'_>, geo: &Geo, picture: Vec2) {
    if !geo.shows_text(CREDIT_FONT) {
        return;
    }
    let painter = paint.painter;
    let font = paint.fonts.regular(CREDIT_FONT);
    // The pill sits on the map picture, so it keeps the light theme's colours in both themes.
    let ink = theme::LIGHT.text_secondary;
    let galley = web::wrapped(painter, geo, fc_net::tiles::ATTRIBUTION, font, ink, picture.x, 1);
    let text = galley.size() / geo.scale;
    let pill = text + Vec2::splat(CREDIT_PAD * 2.0) * vec2(1.0, 0.5);
    let min = picture - pill - Vec2::splat(CREDIT_INSET);
    let background = theme::LIGHT.bg_panel.gamma_multiply(CREDIT_PILL_OPACITY);
    geo.fill(painter, min, pill, radius(pill.y * 0.5 * geo.scale), background);
    web::paint_galley(painter, geo, galley, min + vec2(CREDIT_PAD, CREDIT_PAD * 0.5));
}

/// The name (or "Map"), the address and the coordinates. Returns the text area's height (world units).
fn paint_text(paint: &CardPaint<'_>, geo: &Geo, place: &Place, top: f32) -> f32 {
    let painter = paint.painter;
    let width = geo.size.x - PAD * 2.0;
    let mut y = top + PAD;
    let name = if place.name.is_empty() { "Map" } else { place.name.as_str() };
    let name_galley = web::wrapped(painter, geo, name, paint.fonts.strong(NAME_FONT), theme::text_primary(), width, 2);
    let name_height = web::height_of(&name_galley, geo);
    web::paint_galley(painter, geo, name_galley, vec2(PAD, y));
    y += name_height;
    let font = paint.fonts.regular(ADDRESS_FONT);
    if !place.address.is_empty() {
        let address = web::wrapped(painter, geo, &place.address, font, theme::text_secondary(), width, ADDRESS_ROWS);
        y += TEXT_GAP;
        let address_height = web::height_of(&address, geo);
        web::paint_galley(painter, geo, address, vec2(PAD, y));
        y += address_height;
    }
    if let Some(location) = place.location {
        let font = paint.fonts.regular(COORDINATES_FONT);
        let coordinates = web::wrapped(painter, geo, &location.shown(), font, theme::text_secondary(), width, 1);
        y += TEXT_GAP;
        let coordinates_height = web::height_of(&coordinates, geo);
        web::paint_galley(painter, geo, coordinates, vec2(PAD, y));
        y += coordinates_height;
    }
    y + PAD - top
}
