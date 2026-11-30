//! Downloads Google Fonts files on first use, and keeps them in the user's cache folder.
//!
//! One request to the CSS API (`https://fonts.googleapis.com/css2?family=<Family>:ital,wght@...`) names the
//! files of the styles asked for. It is sent with an old desktop browser's User-Agent ([`TRUETYPE_USER_AGENT`]),
//! for which Google answers with one whole TrueType file per style (`format('truetype')`) instead of WOFF2 split
//! by script: TTF is what egui, resvg and fc-core's text measurement read. Then each file comes from
//! `fonts.gstatic.com`. Every request goes through `fc_net` (public addresses only, time and size limits), and
//! the file URLs must be on `https://fonts.gstatic.com/`, so a tampered answer can't send us anywhere else.
//!
//! Files land in `<cache>/fonts/google/<family folder>/<weight>[-italic].ttf`; a style already there is not
//! downloaded again. Everything here blocks: call it from a worker thread.

use crate::Style;
use crate::catalogue::GoogleFamily;
use fc_core::kinds::font::MAX_FONT_FILE_BYTES;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The CSS API.
const CSS_API: &str = "https://fonts.googleapis.com/css2";
/// Where font files may come from.
const FILE_HOST: &str = "https://fonts.gstatic.com/";
/// Safari 5.0 on Windows 7: it predates WOFF, so Google serves it TrueType files.
pub const TRUETYPE_USER_AGENT: &str = "Mozilla/5.0 (Windows; U; Windows NT 6.1; en-US) AppleWebKit/533.20.25 \
     (KHTML, like Gecko) Version/5.0.4 Safari/533.20.27";
/// Largest CSS answer read. One family with all its styles is ~4 KB.
const MAX_CSS_BYTES: u64 = 256 * 1024;
/// Time for one request. A big family file (a few MB) on a slow line still fits.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// The folder inside the cache folder.
const CACHE_FOLDER: &str = "fonts/google";
/// Where preview files go: one tiny font per family, holding only the letters of its name.
const PREVIEW_FOLDER: &str = "fonts/google-previews";
/// Largest preview file read. A family name's letters take 2–10 KB; a script with big glyphs a bit more.
const MAX_PREVIEW_BYTES: u64 = 256 * 1024;

/// One downloaded (or cached) file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Downloaded {
    pub style: Style,
    pub path: PathBuf,
    pub bytes: Vec<u8>,
}

/// Why a download failed. The text is written for the user or the agent that asked.
#[derive(Debug, PartialEq, Eq)]
pub enum DownloadError {
    /// No cache folder: the environment names no home.
    NoCache,
    /// The network failed or Google answered with an error.
    Network(String),
    /// Google's answer wasn't what this code expects (no TrueType file for a style, a file somewhere else).
    Unexpected(String),
    /// The cache folder can't be written.
    Disk(String),
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DownloadError::NoCache => f.write_str("there is no cache folder to keep downloaded fonts in"),
            DownloadError::Network(reason) => write!(f, "couldn't download from Google Fonts: {reason}"),
            DownloadError::Unexpected(reason) => write!(f, "Google Fonts answered something unexpected: {reason}"),
            DownloadError::Disk(reason) => write!(f, "couldn't keep the downloaded font: {reason}"),
        }
    }
}

impl std::error::Error for DownloadError {}

/// The files of `styles` of `family` (each snapped to the nearest style the family has), from the cache when
/// they are there, else downloaded into it. The order follows `styles`, without repeats.
pub fn download(family: &GoogleFamily, styles: &[Style]) -> Result<Vec<Downloaded>, DownloadError> {
    let cache = crate::cache::cache_dir().ok_or(DownloadError::NoCache)?;
    download_into(&cache, family, styles)
}

/// [`download`] with the cache folder given.
pub fn download_into(cache: &Path, family: &GoogleFamily, styles: &[Style]) -> Result<Vec<Downloaded>, DownloadError> {
    let mut wanted: Vec<Style> = Vec::new();
    for style in styles {
        let nearest = family.nearest(*style);
        if !wanted.contains(&nearest) {
            wanted.push(nearest);
        }
    }
    let folder = cache.join(CACHE_FOLDER).join(folder_name(&family.family));
    let mut found = Vec::new();
    let mut missing = Vec::new();
    for style in &wanted {
        match read_cached(&folder, *style) {
            Some(downloaded) => found.push(downloaded),
            None => missing.push(*style),
        }
    }
    if !missing.is_empty() {
        let css = fetch_css(&family.family, &missing)?;
        let faces = parse_css(&css);
        for style in &missing {
            let face = faces.iter().find(|face| face.style == *style).ok_or_else(|| {
                DownloadError::Unexpected(format!("no TrueType file for {} {}", family.family, describe(*style)))
            })?;
            let bytes = fetch_file(&face.url)?;
            let path = file_path(&folder, *style);
            crate::cache::write_atomically(&path, &bytes).map_err(|error| DownloadError::Disk(error.to_string()))?;
            found.push(Downloaded { style: *style, path, bytes });
        }
    }
    found.sort_by_key(|downloaded| wanted.iter().position(|style| *style == downloaded.style));
    Ok(found)
}

/// A small font with only the letters of the family's own name, in its regular style (or the nearest), for the
/// font picker to write each name in its own face. Google's CSS API makes it (`&text=`): a few KB instead of the
/// whole family. Cached like the full files.
pub fn download_preview(family: &GoogleFamily) -> Result<Vec<u8>, DownloadError> {
    let cache = crate::cache::cache_dir().ok_or(DownloadError::NoCache)?;
    let path = cache.join(PREVIEW_FOLDER).join(format!("{}.ttf", folder_name(&family.family)));
    if let Ok(bytes) = std::fs::read(&path)
        && is_font(&bytes)
    {
        return Ok(bytes);
    }
    let style = family.nearest(Style::upright(crate::REGULAR));
    let url = format!("{}&text={}", css_url(&family.family, &[style]), encode_text(&family.family));
    let limits = fc_net::Limits { timeout: REQUEST_TIMEOUT, max_bytes: MAX_CSS_BYTES, max_redirects: 3 };
    let fetched =
        fc_net::fetch_as(&url, limits, TRUETYPE_USER_AGENT).map_err(|error| DownloadError::Network(error.to_string()))?;
    let css = String::from_utf8(fetched.body)
        .map_err(|_| DownloadError::Unexpected("the CSS isn't UTF-8 text".to_owned()))?;
    let face = parse_css(&css).into_iter().next().ok_or_else(|| {
        DownloadError::Unexpected(format!("no TrueType preview for {}", family.family))
    })?;
    let bytes = fetch_file_within(&face.url, MAX_PREVIEW_BYTES)?;
    crate::cache::write_atomically(&path, &bytes).map_err(|error| DownloadError::Disk(error.to_string()))?;
    Ok(bytes)
}

/// Text for the CSS API's `text=`: every character percent-encoded as UTF-8, except letters and digits.
fn encode_text(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Whether every style in `styles` (snapped to the family's) is in the cache already, so using it needs no network.
pub fn is_cached(family: &GoogleFamily, styles: &[Style]) -> bool {
    let Some(cache) = crate::cache::cache_dir() else { return false };
    let folder = cache.join(CACHE_FOLDER).join(folder_name(&family.family));
    styles.iter().all(|style| file_path(&folder, family.nearest(*style)).is_file())
}

/// The cache folder Google Fonts files go to, for reports.
pub fn cache_folder() -> Option<PathBuf> {
    crate::cache::cache_dir().map(|cache| cache.join(CACHE_FOLDER))
}

fn read_cached(folder: &Path, style: Style) -> Option<Downloaded> {
    let path = file_path(folder, style);
    let bytes = std::fs::read(&path).ok()?;
    // A truncated or foreign file in the cache is downloaded again.
    if !is_font(&bytes) {
        return None;
    }
    Some(Downloaded { style, path, bytes })
}

fn file_path(folder: &Path, style: Style) -> PathBuf {
    let slant = if style.is_italic { "-italic" } else { "" };
    folder.join(format!("{}{slant}.ttf", style.weight))
}

/// A family's folder name: lower case letters and digits only, as google/fonts names its folders.
fn folder_name(family: &str) -> String {
    family.chars().filter(char::is_ascii_alphanumeric).map(|character| character.to_ascii_lowercase()).collect()
}

fn describe(style: Style) -> String {
    let slant = if style.is_italic { " italic" } else { "" };
    format!("{}{slant}", style.weight)
}

/// The CSS API URL for `styles` of `family`. Google wants the tuples sorted (upright first, then by weight).
pub fn css_url(family: &str, styles: &[Style]) -> String {
    let mut sorted: Vec<Style> = styles.to_vec();
    sorted.sort_by_key(|style| (style.is_italic, style.weight));
    sorted.dedup();
    let tuples: Vec<String> =
        sorted.iter().map(|style| format!("{},{}", u8::from(style.is_italic), style.weight)).collect();
    format!("{CSS_API}?family={}:ital,wght@{}", encode_family(family), tuples.join(";"))
}

/// A family name in a URL query: spaces as `+`, letters and digits as they are, anything else percent-encoded.
fn encode_family(family: &str) -> String {
    let mut encoded = String::new();
    for byte in family.bytes() {
        match byte {
            b' ' => encoded.push('+'),
            byte if byte.is_ascii_alphanumeric() || byte == b'-' => encoded.push(char::from(byte)),
            byte => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

fn fetch_css(family: &str, styles: &[Style]) -> Result<String, DownloadError> {
    let limits = fc_net::Limits { timeout: REQUEST_TIMEOUT, max_bytes: MAX_CSS_BYTES, max_redirects: 3 };
    let fetched = fc_net::fetch_as(&css_url(family, styles), limits, TRUETYPE_USER_AGENT)
        .map_err(|error| DownloadError::Network(error.to_string()))?;
    String::from_utf8(fetched.body).map_err(|_| DownloadError::Unexpected("the CSS isn't UTF-8 text".to_owned()))
}

fn fetch_file(url: &str) -> Result<Vec<u8>, DownloadError> {
    fetch_file_within(url, u64::try_from(MAX_FONT_FILE_BYTES).unwrap_or(u64::MAX))
}

/// A font file from [`FILE_HOST`], at most `max_bytes`.
fn fetch_file_within(url: &str, max_bytes: u64) -> Result<Vec<u8>, DownloadError> {
    if !url.starts_with(FILE_HOST) {
        return Err(DownloadError::Unexpected(format!("a font file outside {FILE_HOST}: {url}")));
    }
    let limits = fc_net::Limits { timeout: REQUEST_TIMEOUT, max_bytes, max_redirects: 3 };
    let fetched = fc_net::fetch_as(url, limits, TRUETYPE_USER_AGENT)
        .map_err(|error| DownloadError::Network(error.to_string()))?;
    if !is_font(&fetched.body) {
        return Err(DownloadError::Unexpected(format!("{url} is not a TrueType or OpenType font")));
    }
    Ok(fetched.body)
}

/// Whether `bytes` parse as a font face.
fn is_font(bytes: &[u8]) -> bool {
    ttf_parser::Face::parse(bytes, 0).is_ok()
}

/// One `@font-face` of the CSS API's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssFace {
    pub style: Style,
    pub url: String,
}

/// The TrueType faces in a CSS API answer. Blocks that aren't TrueType, or miss a weight or a URL, are skipped.
pub fn parse_css(css: &str) -> Vec<CssFace> {
    let mut faces = Vec::new();
    for block in css.split("@font-face").skip(1) {
        let Some(body) = block.split('}').next() else { continue };
        if !body.contains("format('truetype')") {
            continue;
        }
        let is_italic = declaration(body, "font-style").is_some_and(|value| value == "italic");
        let Some(weight) = declaration(body, "font-weight").and_then(|value| value.parse::<u16>().ok()) else {
            continue;
        };
        let Some(url) = declaration(body, "src").and_then(source_url) else { continue };
        faces.push(CssFace { style: Style { weight, is_italic }, url: url.to_owned() });
    }
    faces
}

/// The value of `name: value;` in a CSS block, trimmed.
fn declaration<'a>(body: &'a str, name: &str) -> Option<&'a str> {
    body.split(';').find_map(|line| {
        let (key, value) = line.split_once(':')?;
        if key.trim() == name { Some(value.trim()) } else { None }
    })
}

/// The URL inside `url(...)` of a `src` value.
fn source_url(src: &str) -> Option<&str> {
    let start = src.find("url(")? + "url(".len();
    let rest = src.get(start..)?;
    let end = rest.find(')')?;
    let url = rest.get(..end)?.trim().trim_matches(['\'', '"']);
    if url.is_empty() { None } else { Some(url) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::catalogue;

    const ANSWER: &str = "@font-face {
  font-family: 'Playfair Display';
  font-style: italic;
  font-weight: 400;
  src: url(https://fonts.gstatic.com/s/playfairdisplay/v40/italic.ttf) format('truetype');
}
@font-face {
  font-family: 'Playfair Display';
  font-style: normal;
  font-weight: 700;
  src: url(https://fonts.gstatic.com/s/playfairdisplay/v40/bold.ttf) format('truetype');
}
@font-face {
  font-family: 'Playfair Display';
  font-style: normal;
  font-weight: 400;
  src: url(https://fonts.gstatic.com/s/playfairdisplay/v40/regular.woff2) format('woff2');
}
";

    #[test]
    fn the_css_url_sorts_the_styles_and_encodes_the_family() {
        let styles = [Style::new(400, true), Style::upright(700), Style::upright(400), Style::upright(700)];
        assert_eq!(
            css_url("Playfair Display", &styles),
            "https://fonts.googleapis.com/css2?family=Playfair+Display:ital,wght@0,400;0,700;1,400"
        );
        assert_eq!(encode_family("M PLUS 1p"), "M+PLUS+1p");
        assert_eq!(encode_family("A&B=C"), "A%26B%3DC");
        assert_eq!(encode_text("Noto Sans É"), "Noto%20Sans%20%C3%89");
    }

    #[test]
    fn the_css_answer_gives_each_truetype_style_and_its_url() {
        let faces = parse_css(ANSWER);
        assert_eq!(faces.len(), 2, "the WOFF2 block is skipped");
        assert_eq!(faces[0].style, Style::new(400, true));
        assert_eq!(faces[0].url, "https://fonts.gstatic.com/s/playfairdisplay/v40/italic.ttf");
        assert_eq!(faces[1].style, Style::upright(700));
    }

    #[test]
    fn a_broken_css_answer_gives_no_faces_and_no_panic() {
        for css in ["", "@font-face", "@font-face { src: url(", "@font-face { font-weight: x; }", "}}}{{{", "é@font-faceé"] {
            assert!(parse_css(css).is_empty(), "{css}");
        }
    }

    #[test]
    fn a_font_file_url_outside_gstatic_is_refused_before_any_request() {
        let error = fetch_file("https://example.com/font.ttf").unwrap_err();
        assert!(matches!(error, DownloadError::Unexpected(_)), "{error}");
    }

    #[test]
    fn cached_files_are_used_without_the_network_and_broken_ones_are_not() {
        let cache = tempfile::tempdir().unwrap();
        let catalogue = catalogue();
        let family = catalogue.find("Playfair Display").unwrap();
        let folder = cache.path().join(CACHE_FOLDER).join("playfairdisplay");
        let inter: &[u8] = fc_core::text_metrics::BUNDLED_FACES[0].2;
        crate::cache::write_atomically(&file_path(&folder, Style::upright(400)), inter).unwrap();
        // 420 snaps to 400, which is cached: no request.
        let found = download_into(cache.path(), family, &[Style::upright(420), Style::upright(400)]).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].style, Style::upright(400));
        crate::cache::write_atomically(&file_path(&folder, Style::upright(700)), b"half a font").unwrap();
        assert!(read_cached(&folder, Style::upright(700)).is_none());
    }

    #[test]
    #[ignore = "network: downloads a preview of Lora from Google Fonts"]
    fn a_preview_holds_the_letters_of_the_family_name_in_a_few_kilobytes() {
        let catalogue = catalogue();
        let bytes = download_preview(catalogue.find("Lora").unwrap()).unwrap();
        assert!(bytes.len() < 20_000, "{} bytes", bytes.len());
        let face = ttf_parser::Face::parse(&bytes, 0).unwrap();
        assert!(face.glyph_index('L').is_some());
    }

    #[test]
    #[ignore = "network: downloads Playfair Display from Google Fonts"]
    fn a_google_family_downloads_as_truetype_into_the_cache() {
        let cache = tempfile::tempdir().unwrap();
        let catalogue = catalogue();
        let family = catalogue.find("Playfair Display").unwrap();
        let started = std::time::Instant::now();
        let styles = [Style::upright(400), Style::upright(700), Style::new(400, true)];
        let found = download_into(cache.path(), family, &styles).unwrap();
        eprintln!("downloaded {} files in {:?}", found.len(), started.elapsed());
        assert_eq!(found.len(), 3);
        for downloaded in &found {
            assert!(downloaded.path.is_file());
            let face = ttf_parser::Face::parse(&downloaded.bytes, 0).unwrap();
            assert_eq!(face.is_italic(), downloaded.style.is_italic);
        }
    }
}
