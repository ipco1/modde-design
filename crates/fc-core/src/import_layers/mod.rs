//! Import as Design layers: a web page (I7.4), an SVG file (C12.1) and whatever another tool pasted (I7.3) become
//! layers of a design space instead of one card.
//!
//! Everything here is pure: text in, a tree of [`NodeSpec`]s out (the tree `design_apply` takes), no network and no
//! disk. The fetching of a page, its style sheets and its pictures is `fc_net::web_import`; the model change is the
//! `import_layers` operation of `design_apply` (`design_tree/apply/import_layers.rs`), which inserts the tree and
//! turns the path placeholders into paths.
//!
//! - [`convert_html`] reads HTML and CSS (`html`, `css`, `style`, `values`, `web`): block boxes are frames, flex and
//!   grid are auto layout, text is text layers, `<img>` and `url()` are images.
//! - [`convert_svg`] reads an SVG (`svg`, `path`): shapes, bezier paths, text, gradients, groups.
//! - [`LayerTree`] is the neutral result: any other reader (Figma, Sketch) can build one and hand it to the same
//!   operation as `LayerSource::Tree`.
//! - [`sniff_paste`] says what a pasted text is.
//!
//! A path layer is a [`NodeType::Rect`] with a key in the tree, and [`LayerTree::paths`] holds the points that replace
//! its shape (`design_apply` can't draw paths itself). Points are measured from the rectangle's top-left corner.

mod css;
mod html;
mod path;
mod style;
mod svg;
#[cfg(test)]
mod tests;
mod values;
mod web;

use crate::design_tree::NodeSpec;
use crate::model::{PathPoint, Rgba};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Most layers one import makes (the operation's own cap is 5 000 per call, and path layers count).
pub const MAX_LAYERS: usize = 4_000;
/// Biggest page read.
pub const MAX_HTML_BYTES: usize = 8 * 1024 * 1024;
/// Most bytes a `data:` image address may decode to.
pub const MAX_DATA_IMAGE_BYTES: usize = 16 * 1024 * 1024;

/// Why an import was refused. The text is for the person or agent that asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportError(pub String);

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ImportError {}

/// The points of a path layer, from its rectangle's top-left corner, and whether it is closed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PathShape {
    pub points: Vec<PathPoint>,
    pub closed: bool,
}

/// A neutral tree of layers: what `design_apply` inserts, plus the paths its rectangles with keys become.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayerTree {
    pub root: NodeSpec,
    /// By the key of the rectangle they replace.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub paths: BTreeMap<String, PathShape>,
}

/// What to import.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
#[expect(clippy::large_enum_variant, reason = "one source per import; a box would only move the bytes")]
pub enum LayerSource {
    /// A web page: its HTML, the text of its style sheets (the `<style>` blocks are read from the HTML), and the
    /// address relative links and pictures are measured from.
    Html {
        html: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        stylesheets: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base_url: Option<String>,
    },
    /// An SVG document.
    Svg { svg: String },
    /// A tree another reader made.
    Tree(LayerTree),
}

/// A downloaded picture, by the address the page uses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImportedImage {
    /// An asset id (from `media_import`, or what the fetch stored).
    pub asset: String,
    /// The picture's size in pixels.
    pub width: f32,
    pub height: f32,
}

/// A page to import.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebPage {
    pub html: String,
    /// The text of the sheets the page links, in order.
    pub stylesheets: Vec<String>,
    pub base_url: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WebOptions {
    /// The width of the window the page is laid out for (CSS px). Default 1280.
    pub width: Option<f32>,
}

/// How an SVG is made into layers.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgOptions {
    /// The frame's size. One of them keeps the file's proportions; neither is the file's own size.
    pub width: Option<f32>,
    pub height: Option<f32>,
    /// What `currentColor` is.
    pub current_color: Rgba,
    /// A prefix for the keys of the path rectangles, so two trees in one call don't share one.
    pub key_prefix: String,
    /// The frame's name. Default: the file's `<title>`, else "SVG".
    pub name: Option<String>,
}

impl Default for SvgOptions {
    fn default() -> Self {
        SvgOptions { width: None, height: None, current_color: Rgba::rgb(0, 0, 0), key_prefix: "svg_".to_owned(), name: None }
    }
}

/// An import's result.
#[derive(Clone, Debug, PartialEq)]
pub struct Converted {
    pub tree: LayerTree,
    /// The picture addresses the page asks for (resolved), so the caller can fetch them.
    pub images: Vec<String>,
    /// What was left out or approximated.
    pub warnings: Vec<String>,
}

/// A page as layers. `assets` are the pictures already downloaded, by the address [`Converted::images`] named: a
/// first call with none says what to fetch.
pub fn convert_html(
    page: &WebPage,
    options: &WebOptions,
    assets: &BTreeMap<String, ImportedImage>,
) -> Result<Converted, ImportError> {
    web::convert(page, options, assets)
}

/// An SVG document as layers.
pub fn convert_svg(svg: &str, options: &SvgOptions) -> Result<Converted, ImportError> {
    svg::convert(svg, options)
}

/// The `href`s of the style sheets a page links, as written (resolve them with [`resolve_url`]).
pub fn stylesheet_links(html: &str) -> Vec<String> {
    web::stylesheet_links(html)
}

/// What a pasted text is, for the Design paste (I7.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pasted {
    /// An SVG document: what "Copy as SVG" gives in Figma, Sketch, Illustrator and Inkscape.
    Svg,
    /// HTML markup: copied from a browser's inspector, or from another design tool's "Copy as HTML/CSS".
    Html,
    /// Figma's own clipboard (a binary payload in an HTML comment). It can't be read here; "Copy as SVG" can.
    FigmaBinary,
}

/// Whether pasted `text` is something that becomes layers. `None` for anything else, which stays a note or a card.
pub fn sniff_paste(text: &str) -> Option<Pasted> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_HTML_BYTES {
        return None;
    }
    if crate::svg::pasted_svg(trimmed).is_some() {
        return Some(Pasted::Svg);
    }
    if trimmed.contains("(figmeta)") || trimmed.contains("(figma)") {
        return Some(Pasted::FigmaBinary);
    }
    if !trimmed.starts_with('<') || !trimmed.ends_with('>') {
        return None;
    }
    const PAGE_TAGS: &[&str] = &[
        "html", "body", "div", "section", "article", "main", "header", "footer", "nav", "aside", "ul", "ol", "table",
        "form", "p", "h1", "h2", "h3", "h4", "h5", "h6", "span", "a", "button", "img", "label", "li",
    ];
    let document = html::parse(trimmed);
    let mut has_page_tag = false;
    document.root.descendants(&mut |element| has_page_tag |= PAGE_TAGS.contains(&element.tag.as_str()));
    has_page_tag.then_some(Pasted::Html)
}

/// A picture address as an absolute `http`, `https` or `file` URL, or a `data:image/` URL kept as it is. `href` is as
/// the page wrote it; `base` is the page's own address. `None` for anything else (`javascript:`, `blob:`, `#anchor`,
/// a relative address with no base).
pub fn resolve_url(base: Option<&str>, href: &str) -> Option<String> {
    let href = href.trim();
    if href.is_empty() || href.starts_with('#') {
        return None;
    }
    let lower = href.to_ascii_lowercase();
    if lower.starts_with("data:") {
        return lower.starts_with("data:image/").then(|| href.to_owned());
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(without_fragment(href).to_owned());
    }
    let before_path = href.split(['/', '?', '#']).next().unwrap_or("");
    if before_path.contains(':') {
        return None;
    }
    let base = without_fragment(base?);
    let scheme_end = base.find("://")?;
    let scheme = &base[..scheme_end];
    if !matches!(scheme, "http" | "https" | "file") {
        return None;
    }
    let after_scheme = &base[scheme_end + 3..];
    let authority_end = after_scheme.find(['/', '?']).unwrap_or(after_scheme.len());
    let origin = &base[..scheme_end + 3 + authority_end];
    let base_path = after_scheme[authority_end..].split('?').next().unwrap_or("");
    if href.starts_with("//") {
        return Some(format!("{scheme}:{}", without_fragment(href)));
    }
    let href = without_fragment(href);
    if href.starts_with('/') {
        return Some(format!("{origin}{}", normalize_path(href)));
    }
    let directory = match base_path.rfind('/') {
        Some(slash) => &base_path[..=slash],
        None => "/",
    };
    Some(format!("{origin}{}", normalize_path(&format!("{directory}{href}"))))
}

fn without_fragment(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
}

/// `/a/b/../c/./d.png?x=1` as `/a/c/d.png?x=1`; `..` never goes above the root.
fn normalize_path(path: &str) -> String {
    let (path_only, query) = match path.find('?') {
        Some(at) => (&path[..at], &path[at..]),
        None => (path, ""),
    };
    let mut segments: Vec<&str> = Vec::new();
    for segment in path_only.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    let mut normalized = format!("/{}", segments.join("/"));
    if path_only.ends_with('/') && normalized != "/" {
        normalized.push('/');
    }
    format!("{normalized}{query}")
}

/// The bytes of a `data:` URL (base64 or percent-encoded), at most [`MAX_DATA_IMAGE_BYTES`].
pub fn data_url_bytes(url: &str) -> Option<Vec<u8>> {
    let rest = url.trim().strip_prefix("data:").or_else(|| url.trim().strip_prefix("DATA:"))?;
    let (header, body) = rest.split_once(',')?;
    let is_base64 = header.to_ascii_lowercase().ends_with(";base64");
    let bytes = if is_base64 { decode_base64(body)? } else { percent_decode(body) };
    (bytes.len() <= MAX_DATA_IMAGE_BYTES).then_some(bytes)
}

fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && let Some(pair) = bytes.get(index + 1..index + 3)
            && let Ok(hex) = std::str::from_utf8(pair)
            && let Ok(value) = u8::from_str_radix(hex, 16)
        {
            out.push(value);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    out
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 3);
    let (mut accumulator, mut bits) = (0u32, 0u32);
    let mut is_padded = false;
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => {
                is_padded = true;
                continue;
            }
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return None,
        };
        if is_padded {
            return None;
        }
        accumulator = (accumulator << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((accumulator >> bits) as u8);
            accumulator &= (1 << bits) - 1;
        }
        if out.len() > MAX_DATA_IMAGE_BYTES {
            return None;
        }
    }
    Some(out)
}
