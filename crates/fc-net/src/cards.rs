//! Fetches that fill in a card: a link card's preview (DR5.4.1), a map card's place and picture (DR5.10), and an
//! image or video downloaded from a URL (DR5.5.1). Shared by the app's fetch worker and the MCP server.
//!
//! Each function downloads with [`fetch`](crate::fetch) (so the SSRF, time and size rules hold), stores the
//! pictures in the project's `assets/` folder, and returns the fc-core command fields to apply. They block: call
//! them from a worker thread.

use crate::page::{self, Oembed, PagePreview};
use crate::tiles::{self, MapViewError};
use crate::{FetchError, Fetched, Limits, fetch, fetch_start, resolve};
use fc_core::assets::{self, AssetError, AssetId, ImportedAsset};
use fc_core::kinds::bookmark::{BookmarkUpdate, EmbedProvider, FetchedPreview, WebEmbed};
use fc_core::kinds::map::MapUpdate;
use fc_core::kinds::{Bookmark, Place};
use fc_core::origin::Origin;
use fc_core::video::WebFrame;
use fc_core::{BoardId, Id, MediaKind};
use std::path::Path;
use std::time::Duration;

/// How much of a web page is read: the `<head>` comes first and is rarely past the first few hundred KB.
const PAGE_MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Largest preview image or favicon downloaded.
const IMAGE_MAX_BYTES: u64 = 20 * 1024 * 1024;
/// An oEmbed answer is a small JSON object.
const OEMBED_MAX_BYTES: u64 = 256 * 1024;
/// Largest image, GIF or video added from a URL, and how long its download may take.
// ponytail: 200 MB / 2 min is a guess at "a long GIF or a short clip"; DR5.7.2 makes size limits a setting.
pub const MEDIA_MAX_BYTES: u64 = 200 * 1024 * 1024;
pub const MEDIA_TIMEOUT: Duration = Duration::from_secs(120);
/// Width asked of Vimeo for a video's cover picture (pixels): sharp on a card, a few hundred KB.
const VIMEO_FRAME_WIDTH: u32 = 1280;

/// Why a card couldn't be filled in. The `Display` text is written for the user or the agent that asked.
#[derive(Debug)]
pub enum CardFetchError {
    Fetch(FetchError),
    /// The URL's file is not an image, GIF or video.
    NotMedia(String),
    /// The download couldn't be stored in `assets/`.
    Asset(String),
    MapView(MapViewError),
    /// A map card with nothing to look up (no coordinates and no link).
    NoPlace,
    /// A web video's service has no picture of the still asked for, and why.
    NoStill(String),
}

impl std::fmt::Display for CardFetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CardFetchError::Fetch(error) => error.fmt(f),
            CardFetchError::NotMedia(url) => write!(f, "{url} is not an image, GIF or video"),
            CardFetchError::Asset(reason) => write!(f, "couldn't store the download: {reason}"),
            CardFetchError::MapView(error) => error.fmt(f),
            CardFetchError::NoPlace => f.write_str("the map has no link or coordinates to look up"),
            CardFetchError::NoStill(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for CardFetchError {}

impl CardFetchError {
    /// Whether the card's fetch never got an answer (see [`FetchError::is_unreachable`]).
    pub fn is_unreachable(&self) -> bool {
        match self {
            CardFetchError::Fetch(error) => error.is_unreachable(),
            CardFetchError::NotMedia(_)
            | CardFetchError::Asset(_)
            | CardFetchError::MapView(_)
            | CardFetchError::NoPlace
            | CardFetchError::NoStill(_) => false,
        }
    }
}

impl From<FetchError> for CardFetchError {
    fn from(error: FetchError) -> Self {
        CardFetchError::Fetch(error)
    }
}

/// The preview of a link card: for a web video its oEmbed title, channel and thumbnail; for a page its Open Graph
/// title, description, image and icon; for a URL that is itself an image, that image. What isn't found is left
/// out of the update, so the card keeps it. An unreachable page is an error and the card stays a bare URL.
pub fn link_preview(
    assets_dir: &Path,
    board: BoardId,
    item: Id,
    bookmark: &Bookmark,
) -> Result<BookmarkUpdate, CardFetchError> {
    let preview = fetch_link_preview(assets_dir, bookmark)?;
    Ok(BookmarkUpdate::from_preview(board, item, preview))
}

/// What [`link_preview`] finds, before it becomes an update of one card: for a card that doesn't exist yet, whose
/// bookmark takes the preview as it is made.
pub fn fetch_link_preview(assets_dir: &Path, bookmark: &Bookmark) -> Result<FetchedPreview, CardFetchError> {
    let found = match &bookmark.embed {
        Some(embed) => match fetch_oembed(&embed.oembed_url()) {
            Ok(oembed) => video_preview(oembed, embed.thumbnail_url()),
            // Without oEmbed (rate-limited, private video), the page and the known thumbnail still work.
            Err(_) => page_preview(&bookmark.url, embed.thumbnail_url())?,
        },
        None => page_preview(&bookmark.url, None)?,
    };
    let image = found.image.as_ref().and_then(|download| store_picture(assets_dir, download));
    let favicon = found.favicon_url.as_deref().and_then(|url| download_picture(assets_dir, url));
    Ok(FetchedPreview { title: found.title, description: found.description, image, favicon })
}

/// The map card's place, filled in: a short link is followed and read, and the map around the coordinates is
/// stored as a picture. Fields already set stay, except the picture, which is made again.
pub fn map_preview(assets_dir: &Path, board: BoardId, item: Id, place: &Place) -> Result<MapUpdate, CardFetchError> {
    let mut update = MapUpdate { board, item, ..Default::default() };
    let mut location = place.location;
    let mut has_found_text = false;
    if Place::is_short_link(&place.url) {
        let full_url = resolve(&place.url, Limits::default())?;
        if let Some(found) = Place::from_maps_url(&full_url) {
            update.name = fill_empty(&place.name, found.name);
            update.address = fill_empty(&place.address, found.address);
            has_found_text = update.name.is_some() || update.address.is_some();
            if location.is_none() && found.location.is_some() {
                location = found.location;
                update.location = Some(location);
            }
        }
    }
    let Some(point) = location else {
        return if has_found_text { Ok(update) } else { Err(CardFetchError::NoPlace) };
    };
    let png = tiles::map_view(point.latitude, point.longitude).map_err(CardFetchError::MapView)?;
    let stored = assets::import_bytes(assets_dir, &png, "png", "map.png").map_err(asset_error)?;
    update.view = Some(Some(stored.id));
    Ok(update)
}

/// `found` when `current` is empty and `found` isn't: a fetch fills in, it doesn't overwrite.
fn fill_empty(current: &str, found: String) -> Option<String> {
    if current.is_empty() && !found.is_empty() { Some(found) } else { None }
}

/// Downloads the image, GIF or video at `url` into `assets/`, with the URL as its origin (the card shows
/// "From <site>").
pub fn download_media(assets_dir: &Path, url: &str) -> Result<(ImportedAsset, Origin), CardFetchError> {
    let limits = Limits { timeout: MEDIA_TIMEOUT, max_bytes: MEDIA_MAX_BYTES, ..Limits::default() };
    download_media_with(assets_dir, url, limits)
}

/// [`download_media`] within `limits` instead of [`MEDIA_MAX_BYTES`] and [`MEDIA_TIMEOUT`]: for a call that
/// downloads many pictures at once, which holds each one in memory and answers within a time budget.
pub fn download_media_with(
    assets_dir: &Path,
    url: &str,
    limits: Limits,
) -> Result<(ImportedAsset, Origin), CardFetchError> {
    let fetched = fetch(url, limits)?;
    let name = file_name(url);
    let hint = extension_hint(&fetched, url);
    let imported = assets::import_bytes(assets_dir, &fetched.body, &hint, &name).map_err(|error| match error {
        AssetError::Unsupported(_) => CardFetchError::NotMedia(url.to_owned()),
        AssetError::Io(error) => CardFetchError::Asset(error.to_string()),
        too_large @ AssetError::TooLarge { .. } => CardFetchError::Asset(too_large.to_string()),
    })?;
    Ok((imported, Origin::of_url(url)))
}

/// Downloads still `frame` of the web video `embed` into `assets/` (DR5.8.3): YouTube's picture of it (the HD one
/// when the video has one, else the 480×360 one), or Vimeo's cover from its oEmbed answer. Only the services'
/// public picture addresses are fetched, never the video.
pub fn web_video_frame(assets_dir: &Path, embed: &WebEmbed, frame: WebFrame) -> Result<ImportedAsset, CardFetchError> {
    if !WebFrame::offered_by(embed).contains(&frame) {
        return Err(CardFetchError::NoStill(format!("{} gives only a cover picture", embed.provider_name())));
    }
    let urls = match embed.provider {
        EmbedProvider::Youtube => frame.youtube_urls(embed),
        EmbedProvider::Vimeo => {
            let endpoint = format!("{}&width={VIMEO_FRAME_WIDTH}", embed.oembed_url());
            fetch_oembed(&endpoint)?.thumbnail_url.into_iter().collect()
        }
    };
    let mut last_error = CardFetchError::NoStill(format!("{} has no picture of this video", embed.provider_name()));
    for url in urls {
        let limits = Limits { max_bytes: IMAGE_MAX_BYTES, ..Limits::default() };
        // The HD still is missing for videos that aren't HD (404): the next address is the fallback.
        let fetched = match fetch(&url, limits) {
            Ok(fetched) => fetched,
            Err(error) => {
                last_error = error.into();
                continue;
            }
        };
        let imported = assets::import_bytes(assets_dir, &fetched.body, "jpg", &file_name(&url)).map_err(asset_error)?;
        if imported.kind == MediaKind::Image {
            return Ok(imported);
        }
        last_error = CardFetchError::NotMedia(url);
    }
    Err(last_error)
}

/// What a page or video site said, before its pictures are stored.
struct Found {
    title: String,
    description: String,
    image: Option<Download>,
    favicon_url: Option<String>,
}

/// A picture already in memory (the page itself was an image), or one to download.
enum Download {
    Bytes { url: String, body: Vec<u8> },
    Url(String),
}

fn fetch_oembed(endpoint: &str) -> Result<Oembed, CardFetchError> {
    let limits = Limits { max_bytes: OEMBED_MAX_BYTES, ..Limits::default() };
    let fetched = fetch(endpoint, limits)?;
    page::parse_oembed(&fetched.body).map_err(|reason| CardFetchError::Fetch(FetchError::Network(reason)))
}

fn video_preview(oembed: Oembed, known_thumbnail: Option<String>) -> Found {
    let thumbnail = oembed.thumbnail_url.or(known_thumbnail);
    let image = thumbnail.map(Download::Url);
    Found { title: oembed.title, description: oembed.author_name, image, favicon_url: None }
}

fn page_preview(url: &str, fallback_image: Option<String>) -> Result<Found, CardFetchError> {
    let limits = Limits { max_bytes: PAGE_MAX_BYTES, ..Limits::default() };
    let fetched = fetch_start(url, limits)?;
    if is_image(&fetched) {
        // The link is a picture: it is its own preview. A long one was cut at the page limit, so fetch it whole.
        let is_cut = fetched.body.len() as u64 >= PAGE_MAX_BYTES;
        let image = match is_cut {
            true => Download::Url(url.to_owned()),
            false => Download::Bytes { url: fetched.url, body: fetched.body },
        };
        return Ok(Found { title: file_name(url), description: String::new(), image: Some(image), favicon_url: None });
    }
    let html = String::from_utf8_lossy(&fetched.body);
    let PagePreview { title, description, site_name, image_url, icon_url } = page::parse(&html, &fetched.url);
    let title = if title.is_empty() { site_name } else { title };
    let image = image_url.or(fallback_image).map(Download::Url);
    Ok(Found { title, description, image, favicon_url: icon_url })
}

fn is_image(fetched: &Fetched) -> bool {
    fetched.content_type.as_deref().is_some_and(|content_type| content_type.trim_start().starts_with("image/"))
}

/// Stores a preview picture. A picture that can't be fetched or isn't an image is dropped: the card shows its
/// text without it.
fn store_picture(assets_dir: &Path, download: &Download) -> Option<AssetId> {
    match download {
        Download::Bytes { url, body } => store_image_bytes(assets_dir, url, body),
        Download::Url(url) => download_picture(assets_dir, url),
    }
}

fn download_picture(assets_dir: &Path, url: &str) -> Option<AssetId> {
    let limits = Limits { max_bytes: IMAGE_MAX_BYTES, ..Limits::default() };
    let fetched = fetch(url, limits).ok()?;
    store_image_bytes(assets_dir, url, &fetched.body)
}

fn store_image_bytes(assets_dir: &Path, url: &str, body: &[u8]) -> Option<AssetId> {
    let imported = assets::import_bytes(assets_dir, body, "", &file_name(url)).ok()?;
    match imported.kind {
        MediaKind::Image | MediaKind::Gif => Some(imported.id),
        MediaKind::Video => None,
    }
}

fn asset_error(error: AssetError) -> CardFetchError {
    CardFetchError::Asset(error.to_string())
}

/// The last part of the URL's path (`tabby.jpg`), or the host when the path is empty.
fn file_name(url: &str) -> String {
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    let after_scheme = without_query.split_once("://").map_or(without_query, |(_, rest)| rest);
    let last = after_scheme.trim_end_matches('/').rsplit('/').next().unwrap_or(after_scheme);
    if last.is_empty() { "download".to_owned() } else { last.to_owned() }
}

/// An extension for `assets::import_bytes` when the file's magic bytes don't say (they usually do).
fn extension_hint(fetched: &Fetched, url: &str) -> String {
    let from_type = match fetched.content_type.as_deref().map(|value| value.split(';').next().unwrap_or("").trim()) {
        Some("image/png") => Some("png"),
        Some("image/jpeg") => Some("jpg"),
        Some("image/gif") => Some("gif"),
        Some("image/webp") => Some("webp"),
        Some("video/mp4") => Some("mp4"),
        Some("video/webm") => Some("webm"),
        Some("video/quicktime") => Some("mov"),
        _ => None,
    };
    let from_name = || file_name(url).rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase());
    from_type.map(str::to_owned).or_else(from_name).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_is_named_after_the_end_of_its_path() {
        assert_eq!(file_name("https://a.com/cats/tabby.jpg?w=1"), "tabby.jpg");
        assert_eq!(file_name("https://a.com/"), "a.com");
        assert_eq!(file_name("https://a.com/dir/"), "dir");
    }

    #[test]
    fn the_content_type_names_the_extension_before_the_url_does() {
        let fetched = |content_type: &str| Fetched {
            url: String::new(),
            status: 200,
            content_type: Some(content_type.to_owned()),
            body: Vec::new(),
        };
        assert_eq!(extension_hint(&fetched("image/jpeg; charset=binary"), "https://a.com/x.png"), "jpg");
        assert_eq!(extension_hint(&fetched("application/octet-stream"), "https://a.com/x.GIF"), "gif");
    }

    #[test]
    fn a_media_url_on_this_computer_is_refused_before_any_download() {
        let dir = std::env::temp_dir().join(format!("fc-net-cards-{}", std::process::id()));
        let error = download_media(&dir, "http://127.0.0.1:9/cat.png").unwrap_err();
        assert!(matches!(error, CardFetchError::Fetch(FetchError::BlockedAddress(_))), "{error}");
        assert!(!dir.exists(), "nothing was written");
    }

    #[test]
    fn a_map_without_link_or_coordinates_has_nothing_to_look_up() {
        let dir = std::env::temp_dir();
        let place = Place { name: "Somewhere".into(), ..Default::default() };
        assert!(matches!(map_preview(&dir, 1, 2, &place), Err(CardFetchError::NoPlace)));
    }

    #[test]
    fn a_vimeo_video_has_no_still_but_its_cover_and_nothing_is_fetched_for_one() {
        let dir = std::env::temp_dir().join(format!("fc-net-still-{}", std::process::id()));
        let vimeo = WebEmbed { provider: EmbedProvider::Vimeo, video_id: "42".into() };
        let error = web_video_frame(&dir, &vimeo, WebFrame::Middle).unwrap_err();
        assert!(matches!(error, CardFetchError::NoStill(_)), "{error}");
        let broken = WebEmbed { provider: EmbedProvider::Youtube, video_id: "../x".into() };
        assert!(matches!(web_video_frame(&dir, &broken, WebFrame::Cover), Err(CardFetchError::NoStill(_))));
        assert!(!dir.exists(), "nothing was written");
    }

    /// Real fetches, for a manual check: `cargo test -p fc-net -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the internet"]
    fn real_stills_of_a_youtube_and_a_vimeo_video() {
        let dir = tempfile_dir("stills");
        let youtube = WebEmbed { provider: EmbedProvider::Youtube, video_id: "dQw4w9WgXcQ".into() };
        for frame in WebFrame::ALL {
            let still = web_video_frame(&dir, &youtube, frame).unwrap();
            println!("youtube {frame:?}: {:?}", still.size);
            assert_eq!(still.kind, MediaKind::Image);
        }
        let vimeo = WebEmbed { provider: EmbedProvider::Vimeo, video_id: "76979871".into() };
        let cover = web_video_frame(&dir, &vimeo, WebFrame::Cover).unwrap();
        println!("vimeo cover: {:?}", cover.size);
    }

    /// Real fetches, for a manual check: `cargo test -p fc-net -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the internet"]
    fn real_previews_of_a_page_a_video_a_map_and_an_image() {
        let dir = tempfile_dir("real");
        let page = Bookmark::of_url("https://github.com/rust-lang/rust");
        let update = link_preview(&dir, 1, 2, &page).unwrap();
        println!("page: {update:?}");
        assert!(update.title.is_some());
        let video = Bookmark::of_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        let update = link_preview(&dir, 1, 2, &video).unwrap();
        println!("video: {update:?}");
        assert!(update.title.is_some() && update.image.is_some());
        let place = Place::from_maps_url("https://www.google.com/maps/place/Big+Ben/@51.5007,-0.1246,17z").unwrap();
        let update = map_preview(&dir, 1, 2, &place).unwrap();
        println!("map: {update:?}");
        assert!(update.view.is_some());
        let (image, origin) = download_media(&dir, "https://www.rust-lang.org/static/images/rust-logo-blk.svg")
            .map(Some)
            .unwrap_or_else(|error| {
                println!("svg refused as expected: {error}");
                None
            })
            .unzip();
        println!("svg: {image:?} {origin:?}");
        let (image, origin) = download_media(&dir, "https://upload.wikimedia.org/wikipedia/commons/4/47/PNG_transparency_demonstration_1.png").unwrap();
        println!("png: {image:?} {origin:?}");
        assert_eq!(image.kind, MediaKind::Image);
    }

    fn tempfile_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("fc-net-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}
