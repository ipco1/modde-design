//! A picture of the map around a point, made from OpenStreetMap tiles (DR5.10's "view of the place").
//!
//! [`map_view`] fetches the 256 px tiles around the point at [`ZOOM`], pastes them into one image of
//! [`VIEW_WIDTH_PX`] × [`VIEW_HEIGHT_PX`] centred on the point, and returns it as PNG bytes. The card stores it
//! as an asset, so it shows offline and is fetched once per place, not per frame.
// ponytail: tile.openstreetmap.org allows light use by apps that name themselves (our User-Agent) and show
// "© OpenStreetMap" (the map card does). Switch to a tile provider with a key if usage grows.

use crate::{FetchError, Limits, fetch};
use image::{ImageFormat, RgbaImage};
use std::time::Duration;

/// Street level: a few blocks around the place.
pub const ZOOM: u8 = 15;
/// Side of one map tile (pixels).
const TILE_PX: u32 = 256;
/// The picture's size (pixels): 16:10, about twice a 280-unit card on a HiDPI screen.
pub const VIEW_WIDTH_PX: u32 = 512;
pub const VIEW_HEIGHT_PX: u32 = 320;
/// A tile is about 10–40 KB; anything near this is not a tile.
const TILE_MAX_BYTES: u64 = 1024 * 1024;
const TILE_TIMEOUT: Duration = Duration::from_secs(10);
/// Where tiles come from (`{z}/{x}/{y}`).
const TILE_URL: &str = "https://tile.openstreetmap.org";
/// Credit the map picture must show.
pub const ATTRIBUTION: &str = "© OpenStreetMap";

/// Why a map picture couldn't be made.
#[derive(Debug)]
pub enum MapViewError {
    Fetch(FetchError),
    /// A tile or the result wasn't a readable PNG.
    Image(String),
}

impl std::fmt::Display for MapViewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MapViewError::Fetch(error) => write!(f, "map tiles: {error}"),
            MapViewError::Image(reason) => write!(f, "map tiles: {reason}"),
        }
    }
}

impl std::error::Error for MapViewError {}

/// PNG bytes of the map around (`latitude`, `longitude`) in degrees, with the point in the middle. Blocks while
/// it fetches up to nine tiles; call it from a worker thread.
pub fn map_view(latitude: f64, longitude: f64) -> Result<Vec<u8>, MapViewError> {
    let center = world_pixel(latitude, longitude, ZOOM);
    let left = center.0 - f64::from(VIEW_WIDTH_PX) / 2.0;
    let top = center.1 - f64::from(VIEW_HEIGHT_PX) / 2.0;
    let mut view = RgbaImage::new(VIEW_WIDTH_PX, VIEW_HEIGHT_PX);
    for tile in tiles_covering(left, top) {
        let Some(tile_y) = tile.wrapped_y() else { continue };
        let url = format!("{TILE_URL}/{ZOOM}/{}/{tile_y}.png", tile.wrapped_x());
        let limits = Limits { timeout: TILE_TIMEOUT, max_bytes: TILE_MAX_BYTES, ..Limits::default() };
        let fetched = fetch(&url, limits).map_err(MapViewError::Fetch)?;
        let decoded = image::load_from_memory(&fetched.body).map_err(|error| MapViewError::Image(error.to_string()))?;
        let offset_x = (f64::from(tile.x) * f64::from(TILE_PX) - left).round() as i64;
        let offset_y = (f64::from(tile.y) * f64::from(TILE_PX) - top).round() as i64;
        image::imageops::overlay(&mut view, &decoded.to_rgba8(), offset_x, offset_y);
    }
    let mut png = std::io::Cursor::new(Vec::new());
    view.write_to(&mut png, ImageFormat::Png).map_err(|error| MapViewError::Image(error.to_string()))?;
    Ok(png.into_inner())
}

/// The point's position in pixels on the whole Web Mercator map at `zoom` (0, 0 is the north-west corner).
fn world_pixel(latitude: f64, longitude: f64, zoom: u8) -> (f64, f64) {
    let side = f64::from(TILE_PX) * f64::from(1_u32 << zoom);
    // Mercator stops at ±85.0511°, where the map is square.
    let latitude = latitude.clamp(-85.0511, 85.0511).to_radians();
    let x = (longitude + 180.0) / 360.0 * side;
    let y = (1.0 - latitude.tan().asinh() / std::f64::consts::PI) / 2.0 * side;
    (x, y)
}

/// One tile's grid position. `x` and `y` may be outside the map; see `wrapped_x` and `wrapped_y`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TileAt {
    x: i32,
    y: i32,
}

impl TileAt {
    /// Columns wrap around the date line.
    fn wrapped_x(self) -> i32 {
        self.x.rem_euclid(1 << ZOOM)
    }

    /// Rows past the poles don't exist (that part of the picture stays blank).
    fn wrapped_y(self) -> Option<i32> {
        if (0..1 << ZOOM).contains(&self.y) { Some(self.y) } else { None }
    }
}

/// The tiles that cover a view whose top-left corner is at world pixel (`left`, `top`).
fn tiles_covering(left: f64, top: f64) -> Vec<TileAt> {
    let tile = f64::from(TILE_PX);
    let first_x = (left / tile).floor() as i32;
    let last_x = ((left + f64::from(VIEW_WIDTH_PX) - 1.0) / tile).floor() as i32;
    let first_y = (top / tile).floor() as i32;
    let last_y = ((top + f64::from(VIEW_HEIGHT_PX) - 1.0) / tile).floor() as i32;
    let mut tiles = Vec::new();
    for y in first_y..=last_y {
        for x in first_x..=last_x {
            tiles.push(TileAt { x, y });
        }
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_origin_is_the_north_west_corner_and_the_equator_is_the_middle() {
        let side = 256.0 * 2_f64.powi(i32::from(ZOOM));
        let (x, y) = world_pixel(0.0, 0.0, ZOOM);
        assert!((x - side / 2.0).abs() < 1e-6 && (y - side / 2.0).abs() < 1e-6);
        let (x, _) = world_pixel(0.0, -180.0, ZOOM);
        assert!(x.abs() < 1e-6);
    }

    #[test]
    fn north_is_up_and_east_is_right() {
        let (london_x, london_y) = world_pixel(51.5, -0.12, ZOOM);
        let (cape_town_x, cape_town_y) = world_pixel(-33.9, 18.4, ZOOM);
        assert!(london_y < cape_town_y);
        assert!(london_x < cape_town_x);
    }

    #[test]
    fn a_view_needs_at_most_three_by_three_tiles() {
        let tiles = tiles_covering(1000.0, 1000.0);
        assert!(tiles.len() <= 9, "{tiles:?}");
        let aligned = tiles_covering(1024.0, 1024.0);
        assert_eq!(aligned.len(), 4, "512 × 320 at a tile corner is 2 × 2 tiles: {aligned:?}");
    }

    #[test]
    fn columns_wrap_and_rows_past_the_poles_are_skipped() {
        let west = TileAt { x: -1, y: -1 };
        assert_eq!(west.wrapped_x(), (1 << ZOOM) - 1);
        assert_eq!(west.wrapped_y(), None);
    }
}
