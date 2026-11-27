//! The built-in image bank (DR15.4): free images found through [Openverse](https://openverse.org), the open
//! search over Flickr, Wikimedia Commons, museums and other Creative Commons and public domain collections. Its API
//! needs no key, so the bank works from the first run, for the app and for an agent alike.
//!
//! [`search`] reads one page of results, [`image`] reads one image again by its id (so a credit always comes from
//! Openverse, never from the caller), and [`download`] stores the picture in `assets/` with its credit as the
//! item's [`Origin`]: author, source and licence, and the picture's page. Every request goes through
//! [`fetch`](crate::fetch), so the SSRF, time and size rules hold. They block: call them from a worker thread.

use crate::cards::{self, CardFetchError};
use crate::{FetchError, Limits, fetch};
use fc_core::assets::ImportedAsset;
use fc_core::kinds::bookmark::percent_encode;
use fc_core::origin::Origin;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Openverse's image endpoint.
const API: &str = "https://api.openverse.org/v1/images/";
/// Results per page. Openverse allows up to 20 per page without a key.
pub const PAGE_SIZE: u32 = 20;
/// Highest page asked for. Openverse refuses deep pages without a key (240 results at most).
pub const MAX_PAGE: u32 = 12;
/// Longest search text sent (characters); longer text is refused.
pub const MAX_QUERY_CHARS: usize = 200;
/// A page of results is a few dozen KB of JSON.
const ANSWER_MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Openverse thumbnails are small JPEGs (about 50 KB).
const THUMBNAIL_MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Longest image id accepted. Openverse ids are UUIDs (36 characters).
const MAX_ID_LEN: usize = 64;

/// One image in the bank, with what its credit needs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BankImage {
    /// Openverse's id for the image: give it to `image_bank_add`.
    pub id: String,
    pub title: String,
    /// The picture itself, full size.
    pub url: String,
    /// A small preview (about 600 px), served by Openverse.
    pub thumbnail: String,
    /// The picture's page on its source site (Flickr, Wikimedia Commons...).
    pub page_url: String,
    /// Who made it. Empty when the source doesn't say.
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_url: Option<String>,
    /// The source collection as people write it: "Flickr", "Wikimedia Commons".
    pub source: String,
    /// The licence as people write it: "CC BY 2.0", "CC0 1.0", "Public Domain Mark 1.0".
    pub license: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

impl BankImage {
    /// The credit the image's card keeps: author, "<source> via Openverse", licence, and the picture's page.
    pub fn origin(&self) -> Origin {
        let page_url = if self.page_url.is_empty() { self.url.clone() } else { self.page_url.clone() };
        Origin {
            url: page_url,
            author: self.author.clone(),
            site: format!("{} via Openverse", self.source),
            author_url: self.author_url.clone(),
            license: self.license.clone(),
        }
    }
}

/// One page of search results.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BankPage {
    pub query: String,
    /// 1 for the first page.
    pub page: u32,
    /// Pages there are for this search (at most [`MAX_PAGE`] can be read).
    pub page_count: u32,
    /// Images found in total.
    pub result_count: u32,
    pub images: Vec<BankImage>,
}

/// Why a bank request failed. The `Display` text is written for the user or the agent that asked.
#[derive(Debug)]
pub enum BankError {
    /// An empty or too long search, a page out of range, an id that isn't one.
    BadRequest(String),
    Fetch(FetchError),
    /// Openverse answered with something that isn't its JSON.
    BadAnswer(String),
}

impl std::fmt::Display for BankError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BankError::BadRequest(reason) => f.write_str(reason),
            BankError::Fetch(error) => write!(f, "the image bank couldn't be reached: {error}"),
            BankError::BadAnswer(reason) => write!(f, "the image bank answered something unexpected: {reason}"),
        }
    }
}

impl std::error::Error for BankError {}

/// One page of free images that match `query` (page 1 first).
pub fn search(query: &str, page: u32) -> Result<BankPage, BankError> {
    let url = search_url(query, page)?;
    let fetched = fetch(&url, answer_limits()).map_err(BankError::Fetch)?;
    parse_page(&fetched.body, query.trim(), page)
}

/// The image with Openverse id `id`, read again from Openverse.
pub fn image(id: &str) -> Result<BankImage, BankError> {
    let id = checked_id(id)?;
    let fetched = fetch(&format!("{API}{id}/"), answer_limits()).map_err(BankError::Fetch)?;
    let raw: RawImage = serde_json::from_slice(&fetched.body).map_err(|e| BankError::BadAnswer(e.to_string()))?;
    raw.into_image().ok_or_else(|| BankError::BadAnswer(format!("image {id} has no picture")))
}

/// The thumbnail's bytes (a small JPEG), for the bank's result grid.
pub fn thumbnail(image: &BankImage) -> Result<Vec<u8>, FetchError> {
    let limits = Limits { max_bytes: THUMBNAIL_MAX_BYTES, ..Limits::default() };
    fetch(&image.thumbnail, limits).map(|fetched| fetched.body)
}

/// Downloads the full picture into `assets/` and returns it with its credit ([`BankImage::origin`]).
pub fn download(assets_dir: &Path, image: &BankImage) -> Result<(ImportedAsset, Origin), CardFetchError> {
    let (asset, _url_origin) = cards::download_media(assets_dir, &image.url)?;
    Ok((asset, image.origin()))
}

fn answer_limits() -> Limits {
    Limits { max_bytes: ANSWER_MAX_BYTES, ..Limits::default() }
}

fn search_url(query: &str, page: u32) -> Result<String, BankError> {
    let query = query.trim();
    if query.is_empty() {
        return Err(BankError::BadRequest("type what to search for".into()));
    }
    if query.chars().count() > MAX_QUERY_CHARS {
        return Err(BankError::BadRequest(format!("a search is at most {MAX_QUERY_CHARS} characters")));
    }
    if !(1..=MAX_PAGE).contains(&page) {
        return Err(BankError::BadRequest(format!("page must be between 1 and {MAX_PAGE}")));
    }
    let encoded = percent_encode(query);
    Ok(format!("{API}?q={encoded}&page={page}&page_size={PAGE_SIZE}&mature=false"))
}

fn checked_id(id: &str) -> Result<&str, BankError> {
    let id = id.trim();
    let is_id_char = |c: char| c.is_ascii_hexdigit() || c == '-';
    if id.is_empty() || id.len() > MAX_ID_LEN || !id.chars().all(is_id_char) {
        return Err(BankError::BadRequest(format!("`{id}` is not an image bank id; take one from image_bank_search")));
    }
    Ok(id)
}

/// Openverse's answer for a search.
#[derive(Deserialize)]
struct RawPage {
    #[serde(default)]
    result_count: u32,
    #[serde(default)]
    page_count: u32,
    #[serde(default)]
    results: Vec<RawImage>,
}

/// One result as Openverse sends it. Every field may be missing or null.
#[derive(Deserialize)]
struct RawImage {
    id: Option<String>,
    title: Option<String>,
    url: Option<String>,
    thumbnail: Option<String>,
    foreign_landing_url: Option<String>,
    creator: Option<String>,
    creator_url: Option<String>,
    source: Option<String>,
    provider: Option<String>,
    license: Option<String>,
    license_version: Option<String>,
    license_url: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
}

impl RawImage {
    /// The image, or `None` when it has no id or no web address for the picture.
    fn into_image(self) -> Option<BankImage> {
        let id = self.id.filter(|id| checked_id(id).is_ok())?;
        let url = self.url.filter(|url| fc_core::kinds::is_web_url(url))?;
        let web = |link: Option<String>| link.filter(|link| fc_core::kinds::is_web_url(link));
        let source = self.source.or(self.provider).unwrap_or_default();
        Some(BankImage {
            thumbnail: web(self.thumbnail).unwrap_or_else(|| format!("{API}{id}/thumb/")),
            id,
            title: self.title.unwrap_or_default(),
            url,
            page_url: web(self.foreign_landing_url).unwrap_or_default(),
            author: self.creator.unwrap_or_default(),
            author_url: web(self.creator_url),
            source: source_name(&source),
            license: license_name(self.license.as_deref().unwrap_or(""), self.license_version.as_deref()),
            license_url: web(self.license_url),
            width: self.width,
            height: self.height,
        })
    }
}

fn parse_page(body: &[u8], query: &str, page: u32) -> Result<BankPage, BankError> {
    let raw: RawPage = serde_json::from_slice(body).map_err(|error| BankError::BadAnswer(error.to_string()))?;
    let images = raw.results.into_iter().filter_map(RawImage::into_image).collect();
    let page_count = raw.page_count.min(MAX_PAGE);
    Ok(BankPage { query: query.to_owned(), page, page_count, result_count: raw.result_count, images })
}

/// "Flickr", "Wikimedia Commons": a source id as people write it. Unknown ones get their first letter capitalised.
fn source_name(source: &str) -> String {
    match source {
        "flickr" => "Flickr".into(),
        "wikimedia" => "Wikimedia Commons".into(),
        "met" => "The Met".into(),
        "smithsonian" => "Smithsonian".into(),
        "nasa" => "NASA".into(),
        "stocksnap" => "StockSnap".into(),
        "rawpixel" => "rawpixel".into(),
        "" => "Openverse".into(),
        other => {
            let spaced = other.replace('_', " ");
            let mut letters = spaced.chars();
            letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
        }
    }
}

/// "CC BY-NC-SA 2.0", "CC0 1.0", "Public Domain Mark 1.0" from Openverse's licence code and version.
fn license_name(code: &str, version: Option<&str>) -> String {
    let name = match code {
        "" => return String::new(),
        "cc0" => "CC0".to_owned(),
        "pdm" => "Public Domain Mark".to_owned(),
        other => format!("CC {}", other.to_ascii_uppercase()),
    };
    match version.filter(|version| !version.is_empty()) {
        Some(version) => format!("{name} {version}"),
        None => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{
        "result_count": 240, "page_count": 120, "page_size": 2, "page": 1,
        "results": [
            {"id": "64258c79-bfea-48be-a29e-4b84d48fd16f", "title": "Indooroopilly haunted house",
             "foreign_landing_url": "https://www.flickr.com/photos/67953162@N00/927551160",
             "url": "https://live.staticflickr.com/1174/927551160_4874107f77_b.jpg",
             "creator": "Leonard J Matthews", "creator_url": "https://www.flickr.com/photos/67953162@N00",
             "license": "by-nc-sa", "license_version": "2.0",
             "license_url": "https://creativecommons.org/licenses/by-nc-sa/2.0/",
             "provider": "flickr", "source": "flickr", "height": 820, "width": 1024,
             "thumbnail": "https://api.openverse.org/v1/images/64258c79-bfea-48be-a29e-4b84d48fd16f/thumb/"},
            {"id": "aa", "title": null, "url": "file:///etc/passwd", "license": "cc0"},
            {"id": "bb", "url": "https://upload.wikimedia.org/x.png", "source": "wikimedia", "license": "cc0",
             "license_version": "1.0", "creator": null}
        ]
    }"#;

    #[test]
    fn a_search_page_keeps_the_images_with_a_web_picture_and_names_source_and_licence() {
        let page = parse_page(ANSWER.as_bytes(), "haunted house", 1).unwrap();
        assert_eq!(page.result_count, 240);
        assert_eq!(page.page_count, MAX_PAGE, "deep pages can't be read without a key");
        assert_eq!(page.images.len(), 2, "the file:// picture is dropped");
        let first = &page.images[0];
        assert_eq!(first.source, "Flickr");
        assert_eq!(first.license, "CC BY-NC-SA 2.0");
        assert_eq!(first.width, Some(1024));
        let second = &page.images[1];
        assert_eq!((second.source.as_str(), second.license.as_str()), ("Wikimedia Commons", "CC0 1.0"));
        assert_eq!(second.thumbnail, format!("{API}bb/thumb/"), "a missing thumbnail is Openverse's own");
        assert!(second.author.is_empty());
    }

    #[test]
    fn a_bank_image_s_credit_names_author_source_licence_and_page() {
        let page = parse_page(ANSWER.as_bytes(), "haunted house", 1).unwrap();
        let origin = page.images[0].origin();
        assert_eq!(origin.attribution(), "Leonard J Matthews · Flickr via Openverse · CC BY-NC-SA 2.0");
        assert_eq!(origin.link(), Some("https://www.flickr.com/photos/67953162@N00/927551160"));
        assert!(origin.checked().is_ok(), "the credit passes the origin's own checks");
        let without_page = page.images[1].origin();
        assert_eq!(without_page.url, "https://upload.wikimedia.org/x.png", "the picture is the page then");
    }

    #[test]
    fn bad_searches_and_ids_are_refused_before_any_request() {
        assert!(matches!(search("   ", 1), Err(BankError::BadRequest(_))));
        assert!(matches!(search(&"é".repeat(MAX_QUERY_CHARS + 1), 1), Err(BankError::BadRequest(_))));
        assert!(matches!(search("cat", 0), Err(BankError::BadRequest(_))));
        assert!(matches!(search("cat", MAX_PAGE + 1), Err(BankError::BadRequest(_))));
        assert!(matches!(image("../../etc"), Err(BankError::BadRequest(_))));
        assert!(matches!(image(""), Err(BankError::BadRequest(_))));
    }

    #[test]
    fn a_search_is_sent_percent_encoded() {
        let url = search_url(" haunted house & fog ", 2).unwrap();
        assert_eq!(url, format!("{API}?q=haunted%20house%20%26%20fog&page=2&page_size={PAGE_SIZE}&mature=false"));
    }

    #[test]
    fn an_answer_that_isnt_openverse_json_is_an_error_not_a_panic() {
        for body in ["", "<html>", "{\"results\": 3}", "\u{0}\u{1}"] {
            assert!(matches!(parse_page(body.as_bytes(), "x", 1), Err(BankError::BadAnswer(_))), "{body:?}");
        }
        assert!(parse_page(b"{}", "x", 1).unwrap().images.is_empty(), "no results is an empty page");
    }

    #[test]
    fn licence_and_source_names_read_as_people_write_them() {
        assert_eq!(license_name("by", Some("4.0")), "CC BY 4.0");
        assert_eq!(license_name("pdm", Some("1.0")), "Public Domain Mark 1.0");
        assert_eq!(license_name("by-sa", None), "CC BY-SA");
        assert_eq!(license_name("", Some("1.0")), "");
        assert_eq!(source_name("brooklyn_museum"), "Brooklyn museum");
        assert_eq!(source_name(""), "Openverse");
    }

    /// Real search and download, for a manual check: `cargo test -p fc-net image_bank -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the internet"]
    fn a_real_search_finds_images_and_one_downloads_with_its_credit() {
        let page = search("haunted house", 1).unwrap();
        println!("{} results, {} pages", page.result_count, page.page_count);
        assert!(!page.images.is_empty());
        let again = image(&page.images[0].id).unwrap();
        assert_eq!(again.url, page.images[0].url);
        let thumb = thumbnail(&again).unwrap();
        assert!(!thumb.is_empty());
        let dir = std::env::temp_dir().join(format!("fc-net-bank-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (asset, origin) = download(&dir, &again).unwrap();
        println!("{asset:?} {}", origin.attribution());
    }
}
