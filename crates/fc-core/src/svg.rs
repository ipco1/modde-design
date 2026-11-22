//! SVG files as images (DR5.5.8): an SVG is stored as a vector and drawn sharp at any zoom, but only after it is
//! sanitised, because an SVG is a document that can carry scripts, event handlers and links to other files.
//!
//! [`sanitize`] parses the file and writes a new one with only what draws a picture: SVG elements and their
//! presentation attributes. It drops scripts, `foreignObject`, animations, event attributes (`on…`), elements and
//! attributes of other namespaces, comments, processing instructions and the DTD, and every reference that leaves
//! the file (`href`s other than `#id` or an embedded raster image, CSS `url(…)` other than `url(#id)`,
//! `@import`). The import runs it before the file is hashed and stored, so `assets/` only holds clean SVGs.

use std::fmt::Write;

const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";
const XLINK_NAMESPACE: &str = "http://www.w3.org/1999/xlink";
const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";
/// The biggest SVG file accepted. Real illustrations stay far below; bigger ones are usually embedded photos.
pub const MAX_SVG_BYTES: usize = 16 * 1024 * 1024;
/// Most XML nodes an SVG may have, so a hostile file can't make parsing take minutes.
const MAX_NODES: u32 = 1_000_000;
/// Elements dropped with everything inside them: they run code, load other documents or animate.
const DROPPED_ELEMENTS: &[&str] = &[
    "script",
    "foreignObject",
    "iframe",
    "embed",
    "object",
    "audio",
    "video",
    "canvas",
    "handler",
    "listener",
    "animate",
    "animateMotion",
    "animateTransform",
    "animateColor",
    "set",
    "discard",
];
/// Embedded images an SVG may keep (`data:` URLs). An embedded SVG is refused, since it would need its own pass.
const ALLOWED_DATA_IMAGES: &[&str] = &["data:image/png", "data:image/jpeg", "data:image/jpg", "data:image/gif", "data:image/webp"];

/// Why an SVG was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgError(pub String);

impl std::fmt::Display for SvgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Whether the first bytes of a file look like an SVG: an `<svg` root, maybe after an XML declaration, comments
/// or a doctype. `head` may be a short prefix of the file.
pub fn looks_like_svg(head: &[u8]) -> bool {
    let text = String::from_utf8_lossy(head);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    text.starts_with("<svg") || (text.starts_with("<?xml") || text.starts_with("<!")) && text.contains("<svg")
}

/// A clean copy of `svg` (see the module doc), or why it can't be one.
pub fn sanitize(svg: &[u8]) -> Result<String, SvgError> {
    if svg.len() > MAX_SVG_BYTES {
        return Err(SvgError(format!("SVG is over {} MB", MAX_SVG_BYTES / (1024 * 1024))));
    }
    let text = std::str::from_utf8(svg).map_err(|_| SvgError("SVG is not UTF-8 text".into()))?;
    let options = parse_options();
    let doc = roxmltree::Document::parse_with_options(text, options)
        .map_err(|e| SvgError(format!("not a valid SVG: {e}")))?;
    let root = doc.root_element();
    if root.tag_name().name() != "svg" || !is_svg_namespace(root.tag_name().namespace()) {
        return Err(SvgError("the file's root element is not <svg>".into()));
    }
    let mut out = String::with_capacity(text.len());
    write_element(&mut out, root, true);
    Ok(out)
}

/// The picture's size in user units, from the root's `width` and `height` or else its `viewBox`.
pub fn size(svg: &str) -> Option<[f32; 2]> {
    let options = parse_options();
    let doc = roxmltree::Document::parse_with_options(svg, options).ok()?;
    let root = doc.root_element();
    let length = |name: &str| root.attribute(name).and_then(parse_length);
    if let (Some(width), Some(height)) = (length("width"), length("height")) {
        return Some([width, height]);
    }
    let view_box: Vec<f32> = root
        .attribute("viewBox")?
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse().ok())
        .collect();
    match view_box.as_slice() {
        [_, _, width, height] if *width > 0.0 && *height > 0.0 => Some([*width, *height]),
        _ => None,
    }
}

/// DTDs are allowed because drawing programs write them; external entities are never resolved.
fn parse_options<'input>() -> roxmltree::ParsingOptions<'input> {
    roxmltree::ParsingOptions { allow_dtd: true, nodes_limit: MAX_NODES, ..Default::default() }
}

/// A length in px (or without a unit). Percentages and other units give `None`.
fn parse_length(value: &str) -> Option<f32> {
    let number = value.trim().strip_suffix("px").unwrap_or(value.trim());
    number.parse::<f32>().ok().filter(|length| length.is_finite() && *length > 0.0)
}

fn is_svg_namespace(namespace: Option<&str>) -> bool {
    matches!(namespace, None | Some(SVG_NAMESPACE))
}

fn write_element(out: &mut String, node: roxmltree::Node<'_, '_>, is_root: bool) {
    let name = node.tag_name().name();
    out.push('<');
    out.push_str(name);
    if is_root {
        let _ = write!(out, " xmlns=\"{SVG_NAMESPACE}\" xmlns:xlink=\"{XLINK_NAMESPACE}\"");
    }
    for attribute in node.attributes() {
        let Some(written_name) = kept_attribute(&attribute) else { continue };
        out.push(' ');
        out.push_str(&written_name);
        out.push_str("=\"");
        escape_into(out, attribute.value(), Escape::Attribute);
        out.push('"');
    }
    out.push('>');
    let is_style = name == "style";
    for child in node.children() {
        if child.is_element() {
            let child_name = child.tag_name().name();
            if is_svg_namespace(child.tag_name().namespace()) && !DROPPED_ELEMENTS.contains(&child_name) {
                write_element(out, child, false);
            }
        } else if let Some(text) = child.text().filter(|_| child.is_text()) {
            // A style sheet that reaches outside the file is dropped whole.
            if !(is_style && has_external_reference(text)) {
                escape_into(out, text, Escape::Text);
            }
        }
    }
    out.push_str("</");
    out.push_str(name);
    out.push('>');
}

/// The name to write an attribute under, or `None` to drop it.
fn kept_attribute(attribute: &roxmltree::Attribute<'_, '_>) -> Option<String> {
    let name = attribute.name();
    let value = attribute.value();
    if name.to_ascii_lowercase().starts_with("on") {
        return None;
    }
    let written = match attribute.namespace() {
        None => name.to_owned(),
        Some(XLINK_NAMESPACE) => format!("xlink:{name}"),
        Some(XML_NAMESPACE) => format!("xml:{name}"),
        Some(_) => return None,
    };
    if name == "href" && !is_inner_reference(value) {
        return None;
    }
    if has_external_reference(value) {
        return None;
    }
    Some(written)
}

/// An `href` that stays inside the file: `#id`, or an embedded raster image.
fn is_inner_reference(href: &str) -> bool {
    let href = href.trim();
    let lower = href.to_ascii_lowercase();
    href.starts_with('#') || ALLOWED_DATA_IMAGES.iter().any(|prefix| lower.starts_with(prefix))
}

/// Whether CSS or an attribute value points outside the file: `url(…)` other than `url(#id)`, `@import`, or a
/// script URL.
fn has_external_reference(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    if lower.contains("@import") || lower.contains("javascript:") || lower.contains("expression(") {
        return true;
    }
    lower.match_indices("url(").any(|(start, _)| {
        let inside = lower[start + 4..].trim_start().trim_start_matches(['\'', '"']);
        !inside.starts_with('#')
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Escape {
    Text,
    Attribute,
}

fn escape_into(out: &mut String, text: &str, escape: Escape) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if escape == Escape::Attribute => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLEAN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10"><rect width="20" height="10" fill="url(#g)"/></svg>"##;

    #[test]
    fn a_clean_svg_keeps_its_drawing() {
        let out = sanitize(CLEAN.as_bytes()).unwrap();
        assert!(out.contains(r##"<rect width="20" height="10" fill="url(#g)">"##), "{out}");
        assert_eq!(size(&out), Some([20.0, 10.0]));
    }

    #[test]
    fn scripts_events_and_foreign_content_are_dropped() {
        let hostile = r#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)">
            <script>alert(2)</script>
            <foreignObject><div xmlns="http://www.w3.org/1999/xhtml">hi</div></foreignObject>
            <circle r="4" onclick="alert(3)" OnMouseOver="x()"/>
            <set attributeName="href" to="javascript:alert(4)"/>
        </svg>"#;
        let out = sanitize(hostile.as_bytes()).unwrap();
        for bad in ["alert", "script", "foreignObject", "onclick", "OnMouseOver", "<set", "<div"] {
            assert!(!out.contains(bad), "{bad} survived: {out}");
        }
        assert!(out.contains(r#"<circle r="4">"#), "{out}");
    }

    #[test]
    fn references_outside_the_file_are_dropped() {
        let hostile = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">
            <style>@import url(https://evil.example/x.css); rect { fill: red }</style>
            <image href="file:///etc/passwd" width="1" height="1"/>
            <image xlink:href="https://evil.example/track.png" width="1" height="1"/>
            <image href="data:image/png;base64,AAAA" width="1" height="1"/>
            <image href="data:image/svg+xml;base64,AAAA" width="1" height="1"/>
            <use href="#shape"/>
            <rect style="fill: url('https://evil.example/p')" filter="url( #blur )"/>
        </svg>"##;
        let out = sanitize(hostile.as_bytes()).unwrap();
        for bad in ["evil.example", "passwd", "@import", "svg+xml"] {
            assert!(!out.contains(bad), "{bad} survived: {out}");
        }
        assert!(out.contains("data:image/png;base64,AAAA"), "{out}");
        assert!(out.contains(r##"<use href="#shape">"##), "{out}");
        assert!(out.contains(r##"filter="url( #blur )""##), "{out}");
    }

    #[test]
    fn text_is_escaped_and_entities_do_not_explode() {
        let text = r#"<svg xmlns="http://www.w3.org/2000/svg"><text>a &lt; b &amp; "c"</text></svg>"#;
        let out = sanitize(text.as_bytes()).unwrap();
        assert!(out.contains(r#"<text>a &lt; b &amp; "c"</text>"#), "{out}");
        let laughs = r#"<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;"><!ENTITY d "&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;"><!ENTITY e "&d;&d;&d;&d;&d;&d;&d;&d;&d;&d;"><!ENTITY f "&e;&e;&e;&e;&e;&e;&e;&e;&e;&e;"><!ENTITY g "&f;&f;&f;&f;&f;&f;&f;&f;&f;&f;"><!ENTITY h "&g;&g;&g;&g;&g;&g;&g;&g;&g;&g;">]><svg xmlns="http://www.w3.org/2000/svg"><text>&h;</text></svg>"#;
        assert!(sanitize(laughs.as_bytes()).is_err(), "roxmltree refuses runaway entity expansion");
    }

    #[test]
    fn only_svg_files_pass() {
        assert!(sanitize(b"<html><body/></html>").is_err());
        assert!(sanitize(b"not xml").is_err());
        assert!(looks_like_svg(b"  <svg xmlns="));
        assert!(looks_like_svg(b"<?xml version=\"1.0\"?>\n<svg"));
        assert!(!looks_like_svg(b"<html>"));
        assert_eq!(size(r#"<svg width="64px" height="32"/>"#), Some([64.0, 32.0]));
        assert_eq!(size(r#"<svg width="100%" height="100%" viewBox="0 0 4 3"/>"#), Some([4.0, 3.0]));
    }
}
