//! The fetches of a web import (I7.4): a page, the style sheets it links and the pictures it shows, ready for the
//! `import_layers` operation of `design_apply`. Shared by the app's fetch worker and the MCP server.
//!
//! [`prepare_html`] takes a URL, a piece of HTML or a local `.html` file and returns the operation with the pictures
//! already stored in the project's `assets/` (by their content hash, like any import), so the operation itself
//! touches neither the network nor the disk. Every download goes through [`fetch`](crate::fetch) (public addresses
//! only, size and time limits); a local page may read pictures and sheets next to it, and nothing outside its folder.
//! It blocks: call it from a worker thread.
//!
//! What can't be fetched is not an error: the page imports with a grey rectangle where a picture was, and the
//! failures are in [`Prepared::warnings`].

use crate::{FetchError, Limits, fetch, fetch_start};
use fc_core::MediaKind;
use fc_core::assets;
use fc_core::design_tree::apply::ImportLayersOp;
use fc_core::import_layers::{self, ImportedImage, LayerSource, SvgOptions, WebOptions, WebPage};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Most bytes of a page read.
const PAGE_MAX_BYTES: u64 = 8 * 1024 * 1024;
/// How long the page itself may take.
const PAGE_TIMEOUT: Duration = Duration::from_secs(20);
/// Most style sheets fetched, and the most bytes of each.
const MAX_SHEETS: usize = 8;
const SHEET_MAX_BYTES: u64 = 1024 * 1024;
/// Largest picture downloaded, and the most bytes of pictures in one import.
const IMAGE_MAX_BYTES: u64 = 20 * 1024 * 1024;
const TOTAL_IMAGE_BYTES: u64 = 150 * 1024 * 1024;
/// How long all the downloads of one import may take together; pictures after it are left out.
const IMPORT_BUDGET: Duration = Duration::from_secs(60);
/// The size given to a picture whose size couldn't be read.
const UNKNOWN_IMAGE_SIDE: f32 = 100.0;

/// Where the page comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum HtmlSource {
    /// An `http` or `https` address.
    Url(String),
    /// HTML text (pasted, or from an agent). `base_url` is what relative addresses are measured from.
    Text { html: String, base_url: Option<String> },
    /// A local file. Pictures and sheets next to it (in its folder) are read.
    File(PathBuf),
}

/// An import ready to apply.
#[derive(Clone, Debug, PartialEq)]
pub struct Prepared {
    /// Put it on a board with `parent`, `x` and `y` and send it as `DesignOp::ImportLayers`.
    pub op: ImportLayersOp,
    /// What was left out or approximated, and what couldn't be fetched.
    pub warnings: Vec<String>,
    /// Pictures that couldn't be fetched or stored.
    pub missing_images: usize,
}

/// Why a page couldn't be fetched at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebImportError(pub String);

impl std::fmt::Display for WebImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for WebImportError {}

impl From<FetchError> for WebImportError {
    fn from(error: FetchError) -> Self {
        WebImportError(error.to_string())
    }
}

/// An SVG document as an import: no fetch, but the same shape as a page (and its warnings).
pub fn prepare_svg(svg: &str, width: Option<f32>, height: Option<f32>) -> Result<Prepared, WebImportError> {
    let options = SvgOptions { width, height, ..SvgOptions::default() };
    let converted = import_layers::convert_svg(svg, &options).map_err(|error| WebImportError(error.0))?;
    let mut op = ImportLayersOp::new(LayerSource::Svg { svg: svg.to_owned() });
    op.width = width;
    op.height = height;
    Ok(Prepared { op, warnings: converted.warnings, missing_images: 0 })
}

/// A page as an import, with its pictures stored in `assets_dir`. `width` is the window the page is laid out for.
pub fn prepare_html(assets_dir: &Path, source: HtmlSource, width: Option<f32>) -> Result<Prepared, WebImportError> {
    let started = Instant::now();
    let mut warnings = Vec::new();
    let (html, base_url, local_root) = load_page(source)?;
    if fc_core::svg::looks_like_svg(&html.as_bytes()[..html.len().min(512)]) {
        return prepare_svg(&html, width, None);
    }
    let sheets = load_sheets(&html, base_url.as_deref(), local_root.as_deref(), &mut warnings);
    let page = WebPage { html, stylesheets: sheets, base_url };
    let options = WebOptions { width };
    let first = import_layers::convert_html(&page, &options, &BTreeMap::new()).map_err(|error| WebImportError(error.0))?;
    // The first pass has no pictures, so its warnings about them are noise; the real ones come from the downloads.
    warnings.extend(first.warnings.into_iter().filter(|warning| !warning.contains("was not loaded")));
    let (assets, missing_images) = load_images(assets_dir, &first.images, local_root.as_deref(), started, &mut warnings);
    let mut op = ImportLayersOp::new(LayerSource::Html {
        html: page.html,
        stylesheets: page.stylesheets,
        base_url: page.base_url,
    });
    op.width = width;
    op.assets = assets;
    Ok(Prepared { op, warnings, missing_images })
}

/// The page's text, the address it is measured from, and the folder local files may be read from.
fn load_page(source: HtmlSource) -> Result<(String, Option<String>, Option<PathBuf>), WebImportError> {
    match source {
        HtmlSource::Text { html, base_url } => Ok((html, base_url, None)),
        HtmlSource::Url(url) => {
            let limits = Limits { timeout: PAGE_TIMEOUT, max_bytes: PAGE_MAX_BYTES, ..Limits::default() };
            let fetched = fetch_start(url.trim(), limits)?;
            let html = String::from_utf8_lossy(&fetched.body).into_owned();
            Ok((html, Some(fetched.url), None))
        }
        HtmlSource::File(path) => {
            let canonical = path.canonicalize().map_err(|error| WebImportError(format!("{}: {error}", path.display())))?;
            let length = std::fs::metadata(&canonical).map_err(|error| WebImportError(error.to_string()))?.len();
            if length > PAGE_MAX_BYTES {
                return Err(WebImportError(format!("{} is over {} MB", path.display(), PAGE_MAX_BYTES / (1024 * 1024))));
            }
            let bytes = std::fs::read(&canonical).map_err(|error| WebImportError(format!("{}: {error}", path.display())))?;
            let folder = canonical.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("/"));
            let slashed = folder.to_string_lossy().replace('\\', "/");
            let base_url = format!("file://{}{slashed}/", if slashed.starts_with('/') { "" } else { "/" });
            Ok((String::from_utf8_lossy(&bytes).into_owned(), Some(base_url), Some(folder)))
        }
    }
}

/// The text of the sheets the page links (at most [`MAX_SHEETS`]); one that can't be read is a warning.
fn load_sheets(html: &str, base_url: Option<&str>, local_root: Option<&Path>, warnings: &mut Vec<String>) -> Vec<String> {
    let mut sheets = Vec::new();
    for href in import_layers::stylesheet_links(html).into_iter().take(MAX_SHEETS) {
        let Some(url) = import_layers::resolve_url(base_url, &href) else { continue };
        match read_text(&url, local_root, SHEET_MAX_BYTES) {
            Ok(text) => sheets.push(text),
            Err(reason) => warnings.push(format!("style sheet {} was not loaded: {reason}", short(&url))),
        }
    }
    sheets
}

fn read_text(url: &str, local_root: Option<&Path>, max_bytes: u64) -> Result<String, String> {
    let bytes = read_bytes(url, local_root, max_bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The bytes at `url`: a `data:` address, a public `http(s)` one, or a file inside `local_root`.
fn read_bytes(url: &str, local_root: Option<&Path>, max_bytes: u64) -> Result<Vec<u8>, String> {
    if url.to_ascii_lowercase().starts_with("data:") {
        return import_layers::data_url_bytes(url).ok_or_else(|| "the embedded data can't be read".to_owned());
    }
    if let Some(rest) = url.strip_prefix("file://") {
        let root = local_root.ok_or("a local file can only be read by a page that is itself a local file")?;
        return read_local(rest, root, max_bytes);
    }
    let limits = Limits { max_bytes, ..Limits::default() };
    fetch(url, limits).map(|fetched| fetched.body).map_err(|error| error.to_string())
}

/// A file inside `root`; anything that resolves outside it (`..`, a link) is refused.
fn read_local(url_path: &str, root: &Path, max_bytes: u64) -> Result<Vec<u8>, String> {
    let decoded = percent_decode(url_path);
    #[cfg(windows)]
    let decoded = decoded.trim_start_matches('/').to_owned();
    let path = PathBuf::from(decoded);
    let canonical = path.canonicalize().map_err(|error| error.to_string())?;
    let canonical_root = root.canonicalize().map_err(|error| error.to_string())?;
    if !canonical.starts_with(&canonical_root) {
        return Err("the file is outside the page's folder".to_owned());
    }
    let length = std::fs::metadata(&canonical).map_err(|error| error.to_string())?.len();
    if length > max_bytes {
        return Err(format!("the file is over {} MB", max_bytes / (1024 * 1024)));
    }
    std::fs::read(&canonical).map_err(|error| error.to_string())
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes.get(index + 1..index + 3).and_then(|pair| std::str::from_utf8(pair).ok());
        match (bytes[index], hex.and_then(|hex| u8::from_str_radix(hex, 16).ok())) {
            (b'%', Some(value)) => {
                out.push(value);
                index += 3;
            }
            (byte, _) => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Stores the pictures at `urls` in `assets_dir`. Returns what was stored by address, and how many weren't.
fn load_images(
    assets_dir: &Path,
    urls: &[String],
    local_root: Option<&Path>,
    started: Instant,
    warnings: &mut Vec<String>,
) -> (BTreeMap<String, ImportedImage>, usize) {
    let mut stored = BTreeMap::new();
    let mut missing = 0;
    let mut total_bytes = 0u64;
    for url in urls {
        if started.elapsed() > IMPORT_BUDGET || total_bytes > TOTAL_IMAGE_BYTES {
            missing += 1;
            continue;
        }
        let bytes = match read_bytes(url, local_root, IMAGE_MAX_BYTES) {
            Ok(bytes) => bytes,
            Err(reason) => {
                missing += 1;
                warnings.push(format!("image {} was not loaded: {reason}", short(url)));
                continue;
            }
        };
        total_bytes += bytes.len() as u64;
        let name = file_name(url);
        match assets::import_bytes(assets_dir, &bytes, "", &name) {
            Ok(asset) if matches!(asset.kind, MediaKind::Image | MediaKind::Gif) => {
                let (width, height) = asset.size.map_or((UNKNOWN_IMAGE_SIDE, UNKNOWN_IMAGE_SIDE), |(w, h)| (w as f32, h as f32));
                stored.insert(url.clone(), ImportedImage { asset: asset.id, width, height });
            }
            Ok(_) => {
                missing += 1;
                warnings.push(format!("{} is not a picture and was not loaded", short(url)));
            }
            Err(error) => {
                missing += 1;
                warnings.push(format!("image {} was not loaded: {error}", short(url)));
            }
        }
    }
    if missing > 0 {
        warnings.push(format!("{missing} pictures could not be loaded; grey rectangles stand in"));
    }
    (stored, missing)
}

/// The last part of the URL's path, for a stored file's default caption.
fn file_name(url: &str) -> String {
    if url.starts_with("data:") {
        return "embedded image".to_owned();
    }
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    let last = without_query.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    if last.is_empty() { "image".to_owned() } else { last.to_owned() }
}

fn short(url: &str) -> String {
    if url.starts_with("data:") {
        return "(embedded)".to_owned();
    }
    let cut: String = url.chars().take(70).collect();
    if cut.len() < url.len() { format!("{cut}…") } else { cut }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1×1 PNG.
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
        0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49,
        0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xFF, 0xFF, 0x3F, 0x00, 0x05, 0xFE, 0x02, 0xFE, 0xDC, 0xCC, 0x59, 0xE7,
        0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    fn temp_folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("fc-net-web-import-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_page_on_this_computer_is_refused_before_anything_is_downloaded() {
        let folder = temp_folder("refused");
        let error = prepare_html(&folder.join("assets"), HtmlSource::Url("http://127.0.0.1:9/".into()), None).unwrap_err();
        assert!(error.0.contains("local network") || error.0.contains("this computer"), "{error}");
        assert!(!folder.join("assets").exists(), "nothing was written");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_local_page_reads_its_sheet_and_its_pictures_and_nothing_outside_its_folder() {
        let site = temp_folder("site");
        std::fs::create_dir_all(site.join("img")).unwrap();
        std::fs::write(site.join("img").join("dot.png"), PNG).unwrap();
        std::fs::write(site.join("site.css"), ".box { background: #123456; padding: 8px }").unwrap();
        let secret = site.parent().unwrap().join(format!("fc-net-secret-{}.png", std::process::id()));
        std::fs::write(&secret, PNG).unwrap();
        let page = format!(
            "<link rel=stylesheet href=site.css><div class=box><img src='img/dot.png'><img src='../{}'><img src='/etc/hostname'></div>",
            secret.file_name().unwrap().to_string_lossy()
        );
        std::fs::write(site.join("index.html"), page).unwrap();
        let assets = site.join("project-assets");
        let prepared = prepare_html(&assets, HtmlSource::File(site.join("index.html")), Some(800.0)).unwrap();
        let LayerSource::Html { stylesheets, base_url, .. } = &prepared.op.source else { panic!("a page") };
        assert_eq!(stylesheets.len(), 1);
        assert!(base_url.as_deref().is_some_and(|base| base.starts_with("file://")));
        assert_eq!(prepared.op.assets.len(), 1, "only the picture inside the folder");
        assert_eq!(prepared.missing_images, 2);
        assert!(prepared.warnings.iter().any(|warning| warning.contains("outside the page's folder")), "{:?}", prepared.warnings);
        let image = prepared.op.assets.values().next().unwrap();
        assert_eq!((image.width, image.height), (1.0, 1.0));
        assert!(assets.join(&image.asset).exists());
        assert_eq!(prepared.op.width, Some(800.0));
        let _ = std::fs::remove_dir_all(&site);
        let _ = std::fs::remove_file(&secret);
    }

    #[test]
    fn pasted_html_with_an_embedded_picture_stores_it_and_svg_text_needs_no_fetch() {
        let folder = temp_folder("pasted");
        let data = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4//8/AwAI/AL+3MxZ5wAAAABJRU5ErkJggg==";
        let html = format!("<div><img src=\"{data}\" width=20 height=20></div>");
        let prepared = prepare_html(&folder, HtmlSource::Text { html, base_url: None }, None).unwrap();
        assert_eq!(prepared.op.assets.len(), 1);
        assert_eq!(prepared.missing_images, 0);
        let svg = prepare_html(&folder, HtmlSource::Text { html: "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 4 4'><rect width='4' height='4'/></svg>".into(), base_url: None }, None).unwrap();
        assert!(matches!(svg.op.source, LayerSource::Svg { .. }), "an SVG answered for a page is imported as an SVG");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn percent_encoded_paths_and_names_read_back() {
        assert_eq!(percent_decode("/a%20b/c%2Fd.png"), "/a b/c/d.png");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(file_name("https://x.test/a/b.png?v=1"), "b.png");
        assert_eq!(file_name("data:image/png;base64,AA"), "embedded image");
    }
}
