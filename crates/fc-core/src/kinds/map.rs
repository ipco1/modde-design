//! Map: a place from a maps link, with its name, address, coordinates and a picture of the map around it (DR5.10).
//!
//! A Google Maps URL is read here ([`Place::from_maps_url`]): the place name from `/place/<name>`, the
//! coordinates from the `!3d…!4d…` data (the place itself) or `@lat,lng` (the map's center), a search from
//! `?q=` or `/search/`. Short links (`maps.app.goo.gl`) carry nothing until they are followed, which needs the
//! network: fc-net resolves them and the result is read again here.
// ponytail: no live map inside egui; the card shows a stored picture of the map and opens the link in the browser.

use super::bookmark::{host_of, path_of};
use super::{error, is_web_url, kind_command, kind_mut, wrong_kind};
use crate::assets::AssetId;
use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Place {
    /// The maps link (`http` or `https`). Empty when the place was typed in.
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub address: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<GeoPoint>,
    /// A picture of the map around `location` (an image asset), fetched by the app or `map_preview_fetch`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<AssetId>,
}

/// WGS 84 coordinates in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GeoPoint {
    /// −90 to 90.
    pub latitude: f64,
    /// −180 to 180.
    pub longitude: f64,
}

impl GeoPoint {
    /// `"41.403600, 2.174400"`: six decimals is about 10 cm, more than any map shows.
    pub fn shown(&self) -> String {
        format!("{:.6}, {:.6}", self.latitude, self.longitude)
    }
}

impl Place {
    pub(super) fn check(&self) -> Result<(), CommandError> {
        check_url(&self.url)?;
        check_location(self.location)
    }

    /// Checks a new map card and fills in what its URL says and the creator left empty.
    pub(super) fn prepare_new(&mut self) -> Result<(), CommandError> {
        self.url = self.url.trim().to_owned();
        self.check()?;
        if let Some(parsed) = Place::from_maps_url(&self.url) {
            self.fill_from(parsed, Fill::EmptyFields);
        }
        Ok(())
    }

    /// The place a Google Maps URL points at, or `None` when `url` isn't one. A short link
    /// (`maps.app.goo.gl/…`) gives a place with only its URL, until it is resolved.
    pub fn from_maps_url(url: &str) -> Option<Place> {
        let url = url.trim();
        let host = host_of(url)?;
        if host == "consent.google.com" {
            // The cookie-consent page Google puts in front of a link carries the real URL in `continue`.
            let next = percent_decode(query_param(url, "continue")?);
            return Place::from_maps_url(&next);
        }
        let path = path_of(url);
        if is_short_link(&host, path) {
            return Some(Place { url: url.to_owned(), ..Default::default() });
        }
        if !is_google_maps(&host, path) {
            return None;
        }
        let mut place = Place { url: url.to_owned(), ..Default::default() };
        read_path(&mut place, path.split(['?', '#']).next().unwrap_or_default());
        for key in ["q", "query", "destination"] {
            if let Some(value) = query_param(url, key) {
                read_label(&mut place, &percent_decode(value));
            }
        }
        for key in ["ll", "center"] {
            if let Some(point) = query_param(url, key).and_then(|value| parse_point(&percent_decode(value))) {
                place.location = Some(point);
            }
        }
        Some(place)
    }

    /// Whether `url` is a short maps link that must be followed before it says anything.
    pub fn is_short_link(url: &str) -> bool {
        host_of(url).is_some_and(|host| is_short_link(&host, path_of(url)))
    }

    /// The link to open: the maps URL, or a search for the coordinates or the name.
    pub fn link(&self) -> Option<String> {
        if !self.url.is_empty() {
            return Some(self.url.clone());
        }
        let query = match (self.location, self.name.is_empty()) {
            (Some(point), _) => format!("{},{}", point.latitude, point.longitude),
            (None, false) => self.name.replace(' ', "+"),
            (None, true) => return None,
        };
        Some(format!("https://www.google.com/maps/search/?api=1&query={query}"))
    }

    fn fill_from(&mut self, parsed: Place, fill: Fill) {
        let overwrite = fill == Fill::AllFound;
        if !parsed.name.is_empty() && (overwrite || self.name.is_empty()) {
            self.name = parsed.name;
        }
        if !parsed.address.is_empty() && (overwrite || self.address.is_empty()) {
            self.address = parsed.address;
        }
        if parsed.location.is_some() && (overwrite || self.location.is_none()) {
            self.location = parsed.location;
        }
    }
}

/// Which fields [`Place::fill_from`] writes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fill {
    /// Only fields that are empty (a new card: what the creator typed wins).
    EmptyFields,
    /// Every field the URL has (the URL changed).
    AllFound,
}

/// `maps.app.goo.gl/…` or `goo.gl/maps/…`.
fn is_short_link(host: &str, path: &str) -> bool {
    host == "maps.app.goo.gl" || (host == "goo.gl" && path.starts_with("maps"))
}

/// `google.<tld>/maps…` or `maps.google.<tld>/…`, where the TLD is a country or generic one (`com`, `es`,
/// `co.uk`), so `google.example.org` is not taken for Google.
fn is_google_maps(host: &str, path: &str) -> bool {
    let is_maps_host = host.starts_with("maps.");
    let Some(tld) = host.strip_prefix("maps.").unwrap_or(host).strip_prefix("google.") else { return false };
    let labels: Vec<&str> = tld.split('.').collect();
    let is_tld = labels.len() <= 2 && labels.iter().all(|label| (2..=3).contains(&label.len()));
    is_tld && (is_maps_host || path.starts_with("maps"))
}

/// Reads `/maps/place/<label>/@lat,lng,zoom/data=…!3d<lat>!4d<lng>` and `/maps/search/<label>`.
fn read_path(place: &mut Place, path: &str) {
    let segments: Vec<&str> = path.split('/').collect();
    for (index, segment) in segments.iter().enumerate() {
        let next = segments.get(index + 1).copied().unwrap_or_default();
        match *segment {
            "place" | "search" => read_label(place, &percent_decode(next)),
            _ if segment.starts_with('@') => {
                if place.location.is_none() {
                    place.location = parse_point(&segment[1..]);
                }
            }
            _ if segment.starts_with("data=") => {
                // The data's coordinates are the place itself; `@` is only where the map was centred.
                if let Some(point) = data_point(segment) {
                    place.location = Some(point);
                }
            }
            _ => {}
        }
    }
}

/// A place label is coordinates, or a name with an optional address after the first comma
/// ("Sagrada Família, Carrer de Mallorca, 401").
fn read_label(place: &mut Place, label: &str) {
    let label = label.trim();
    if label.is_empty() {
        return;
    }
    if let Some(point) = parse_point(label) {
        place.location = Some(point);
        return;
    }
    match label.split_once(',') {
        Some((name, address)) => {
            place.name = name.trim().to_owned();
            place.address = address.trim().to_owned();
        }
        None => place.name = label.to_owned(),
    }
}

/// `"41.40,2.17"` or `"41.40, 2.17,17z"`: the first two numbers, when they are on Earth.
fn parse_point(text: &str) -> Option<GeoPoint> {
    let mut numbers = text.split(',').map(str::trim);
    let latitude: f64 = numbers.next()?.parse().ok()?;
    let longitude: f64 = numbers.next()?.parse().ok()?;
    let point = GeoPoint { latitude, longitude };
    if check_location(Some(point)).is_ok() { Some(point) } else { None }
}

/// The `!3d<lat>!4d<lng>` pair inside a Google Maps `data=` segment.
fn data_point(data: &str) -> Option<GeoPoint> {
    let number_after = |marker: &str| -> Option<f64> {
        let start = data.find(marker)? + marker.len();
        let is_number_char = |c: &char| c.is_ascii_digit() || matches!(c, '-' | '.');
        let digits: String = data[start..].chars().take_while(is_number_char).collect();
        digits.parse().ok()
    };
    parse_point(&format!("{},{}", number_after("!3d")?, number_after("!4d")?))
}

/// The raw (still percent-encoded) value of `key` in the URL's query.
fn query_param<'a>(url: &'a str, key: &str) -> Option<&'a str> {
    let query = url.split_once('?')?.1.split('#').next()?;
    query.split('&').find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
}

/// Decodes `%XX` escapes and `+` (a space in Google's URLs). Invalid escapes stay as they are.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        let escaped = bytes.get(index + 1..index + 3).and_then(|hex| std::str::from_utf8(hex).ok());
        let escaped = escaped.and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (byte, escaped) {
            (b'%', Some(value)) => {
                decoded.push(value);
                index += 3;
            }
            (b'+', _) => {
                decoded.push(b' ');
                index += 1;
            }
            _ => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn check_url(url: &str) -> Result<(), CommandError> {
    if url.is_empty() || is_web_url(url) { Ok(()) } else { error(format!("`{url}` is not an http or https URL")) }
}

fn check_location(location: Option<GeoPoint>) -> Result<(), CommandError> {
    let Some(point) = location else { return Ok(()) };
    if (-90.0..=90.0).contains(&point.latitude) && (-180.0..=180.0).contains(&point.longitude) {
        Ok(())
    } else {
        error("latitude must be −90..90 and longitude −180..180")
    }
}

kind_command!(
    /// Edits a map card.
    MapCommand { Update(MapUpdate) }
);

/// Edits a map card: link, name, address, coordinates or the map picture (the inspector's Content section). A
/// new Google Maps link also fills in the name, address and coordinates it carries, unless this update sets them.
/// New coordinates drop the map picture unless this update sets one (`map_preview_fetch` makes a new one).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MapUpdate {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
    /// `null` removes the coordinates.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub location: Option<Option<GeoPoint>>,
    /// Asset id of the map picture. `null` removes it.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub view: Option<Option<AssetId>>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &MapCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let place = match kind_mut(doc, item)? {
        ItemKind::Map(place) => place,
        other => return Err(wrong_kind(item, "map", other)),
    };
    match cmd {
        MapCommand::Update(update) => {
            let url = update.url.as_deref().map(str::trim);
            check_url(url.unwrap_or_default())?;
            check_location(update.location.flatten())?;
            let location_before = place.location;
            if let Some(url) = url
                && url != place.url
            {
                place.url = url.to_owned();
                if let Some(parsed) = Place::from_maps_url(url) {
                    place.fill_from(parsed, Fill::AllFound);
                }
            }
            patch::set(&mut place.name, &update.name);
            patch::set(&mut place.address, &update.address);
            patch::set(&mut place.location, &update.location);
            if place.location != location_before {
                place.view = None;
            }
            patch::set(&mut place.view, &update.view);
        }
    }
    Ok(Outcome::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(latitude: f64, longitude: f64) -> Option<GeoPoint> {
        Some(GeoPoint { latitude, longitude })
    }

    #[test]
    fn coordinates_must_be_on_earth() {
        let place = |latitude| Place { location: Some(GeoPoint { latitude, longitude: 2.0 }), ..Default::default() };
        assert!(place(41.4).check().is_ok());
        assert!(place(91.0).check().is_err());
    }

    #[test]
    fn a_place_link_gives_the_name_and_the_place_coordinates_over_the_map_center() {
        let url = "https://www.google.com/maps/place/Sagrada+Fam%C3%ADlia/@41.4036299,2.1721671,17z/\
                   data=!3m1!4b1!4m6!3m5!1s0x12a4a2dcd83dfb93:0x9bd8aac21bc3c950!8m2!3d41.4036299!4d2.1743558";
        let place = Place::from_maps_url(url).unwrap();
        assert_eq!(place.name, "Sagrada Família");
        assert_eq!(place.location, point(41.4036299, 2.1743558));
        assert_eq!(place.url, url);
    }

    #[test]
    fn a_place_label_with_commas_is_a_name_and_an_address() {
        let url = "https://www.google.es/maps/place/Casa+Batll%C3%B3,+Passeig+de+Gr%C3%A0cia,+43,+Barcelona/@41.39,2.16,17z";
        let place = Place::from_maps_url(url).unwrap();
        assert_eq!(place.name, "Casa Batlló");
        assert_eq!(place.address, "Passeig de Gràcia, 43, Barcelona");
        assert_eq!(place.location, point(41.39, 2.16));
    }

    #[test]
    fn searches_and_query_links_are_read_too() {
        let search = Place::from_maps_url("https://www.google.com/maps/search/?api=1&query=47.5951518,-122.3316393");
        assert_eq!(search.unwrap().location, point(47.5951518, -122.3316393));
        let by_name = Place::from_maps_url("https://maps.google.com/?q=Highgate+Cemetery").unwrap();
        assert_eq!((by_name.name.as_str(), by_name.location), ("Highgate Cemetery", None));
        let centered = Place::from_maps_url("https://www.google.co.uk/maps/@51.5,-0.12,15z").unwrap();
        assert_eq!(centered.location, point(51.5, -0.12));
    }

    #[test]
    fn short_links_are_maps_with_only_their_url() {
        let place = Place::from_maps_url("https://maps.app.goo.gl/AbC123").unwrap();
        assert_eq!(place, Place { url: "https://maps.app.goo.gl/AbC123".into(), ..Default::default() });
        assert!(Place::is_short_link("https://goo.gl/maps/xyz"));
        assert!(!Place::is_short_link("https://goo.gl/other"));
    }

    #[test]
    fn the_consent_page_in_front_of_a_link_is_skipped() {
        let url = "https://consent.google.com/m?continue=https://www.google.com/maps/place/Big%2BBen/%4051.5,-0.12,17z&gl=GB";
        let place = Place::from_maps_url(url).unwrap();
        assert_eq!(place.name, "Big Ben");
        assert_eq!(place.url, "https://www.google.com/maps/place/Big+Ben/@51.5,-0.12,17z");
    }

    #[test]
    fn other_sites_are_not_maps() {
        assert_eq!(Place::from_maps_url("https://example.com/maps/place/x"), None);
        assert_eq!(Place::from_maps_url("https://google.example.org/maps/place/x"), None);
        assert_eq!(Place::from_maps_url("https://www.google.com/search?q=maps"), None);
    }

    #[test]
    fn a_new_map_card_fills_in_what_its_url_says_without_overwriting_the_creator() {
        let mut place = Place {
            url: "https://www.google.com/maps/place/Big+Ben/@51.5,-0.12,17z".into(),
            name: "The tower".into(),
            ..Default::default()
        };
        place.prepare_new().unwrap();
        assert_eq!(place.name, "The tower");
        assert_eq!(place.location, point(51.5, -0.12));
    }

    #[test]
    fn the_link_to_open_falls_back_to_a_search() {
        let typed = Place { location: point(1.5, 2.5), ..Default::default() };
        assert_eq!(typed.link().as_deref(), Some("https://www.google.com/maps/search/?api=1&query=1.5,2.5"));
        assert_eq!(Place::default().link(), None);
    }

    #[test]
    fn new_coordinates_drop_the_old_map_picture() {
        let mut doc = Document::default();
        let place = Place { location: point(1.0, 2.0), view: Some("map.png".into()), ..Default::default() };
        let id = doc.add_item(ItemKind::Map(place), crate::V2::ZERO, crate::v2(280.0, 200.0));
        let moved = MapUpdate { board: 0, item: id, location: Some(point(3.0, 4.0)), ..Default::default() };
        apply(&mut doc, &MapCommand::Update(moved)).unwrap();
        let ItemKind::Map(place) = &doc.item(id).unwrap().kind else { panic!() };
        assert_eq!(place.view, None);
        let url = "https://www.google.com/maps/place/Big+Ben/@51.5,-0.12,17z".to_owned();
        let relinked = MapUpdate { board: 0, item: id, url: Some(url), ..Default::default() };
        apply(&mut doc, &MapCommand::Update(relinked)).unwrap();
        let ItemKind::Map(place) = &doc.item(id).unwrap().kind else { panic!() };
        assert_eq!((place.name.as_str(), place.location), ("Big Ben", point(51.5, -0.12)));
    }
}
