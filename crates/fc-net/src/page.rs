//! What a web page says about itself in its `<head>`: Open Graph and Twitter card tags, `<title>`, the description
//! and the icon (DR5.4.1). Also the oEmbed answer of a video site.
//!
//! The reader is a small tolerant scanner, not an HTML parser: it reads tags until `</head>` or `<body>`, skips
//! comments, scripts and styles, and never fails. A page with nothing usable gives an empty [`PagePreview`].

use serde::Deserialize;

/// Longest title kept (characters). Page titles past this are SEO noise; the card shows two lines anyway.
pub const MAX_TITLE_CHARS: usize = 300;
/// Longest description kept (characters).
pub const MAX_DESCRIPTION_CHARS: usize = 1000;
/// Longest character reference decoded, `&` and `;` included (bytes). `&#x10FFFF;` is 10; anything longer is text.
const MAX_ENTITY_BYTES: usize = 12;

/// What a page's head says about it. URLs are absolute `http`/`https`; empty fields weren't found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PagePreview {
    pub title: String,
    pub description: String,
    pub site_name: String,
    /// The preview picture (`og:image`, `twitter:image`).
    pub image_url: Option<String>,
    /// A small icon in a format the app can show (PNG, JPEG, GIF, WebP; not ICO or SVG).
    pub icon_url: Option<String>,
}

/// Reads the head of `html`, the page found at `page_url` (after redirects; relative links resolve against it).
pub fn parse(html: &str, page_url: &str) -> PagePreview {
    let tags = head_tags(html);
    let meta = |keys: &[&str]| -> Option<String> {
        keys.iter().find_map(|key| {
            tags.iter().find_map(|tag| {
                let is_meta = tag.name == "meta";
                let name = tag.attr("property").or_else(|| tag.attr("name"));
                let content = tag.attr("content").filter(|content| !content.trim().is_empty());
                if is_meta && name.is_some_and(|name| name.eq_ignore_ascii_case(key)) { content } else { None }
            })
        })
    };
    let title_tag = tags.iter().find(|tag| tag.name == "title").map(|tag| tag.text.as_str());
    let title = meta(&["og:title", "twitter:title"]).or(title_tag.map(str::to_owned)).unwrap_or_default();
    let description = meta(&["og:description", "twitter:description", "description"]).unwrap_or_default();
    let image = meta(&["og:image:secure_url", "og:image", "og:image:url", "twitter:image", "twitter:image:src"]);
    PagePreview {
        title: tidy(&title, MAX_TITLE_CHARS),
        description: tidy(&description, MAX_DESCRIPTION_CHARS),
        site_name: tidy(&meta(&["og:site_name"]).unwrap_or_default(), MAX_TITLE_CHARS),
        image_url: image.and_then(|href| resolve(page_url, &href)),
        icon_url: best_icon(&tags, page_url),
    }
}

/// What a video site's oEmbed endpoint answers (only the fields the card uses).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Oembed {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub provider_name: String,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
}

/// Reads an oEmbed JSON answer.
pub fn parse_oembed(json: &[u8]) -> Result<Oembed, String> {
    serde_json::from_slice(json).map_err(|error| format!("not an oEmbed answer: {error}"))
}

/// One tag of the head, with its attributes (names lowercase, values decoded) and, for `<title>`, its text.
#[derive(Debug, Default)]
struct Tag {
    name: String,
    attributes: Vec<(String, String)>,
    text: String,
}

impl Tag {
    fn attr(&self, name: &str) -> Option<String> {
        self.attributes.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone())
    }
}

/// The tags of the document's head, in order.
fn head_tags(html: &str) -> Vec<Tag> {
    let mut tags = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        if let Some(comment) = rest.strip_prefix("!--") {
            rest = comment.split_once("-->").map_or("", |(_, after)| after);
            continue;
        }
        let name_len = rest.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(rest.len());
        let name = rest[..name_len].to_ascii_lowercase();
        let Some(end) = tag_end(rest) else { break };
        let attributes = parse_attributes(&rest[name_len..end]);
        rest = &rest[(end + 1).min(rest.len())..];
        match name.as_str() {
            "/head" | "body" => break,
            "script" | "style" | "noscript" => rest = skip_past_close(rest, &name),
            "title" => {
                let (text, after) = text_until_close(rest, "title");
                tags.push(Tag { name, attributes, text: decode_entities(text) });
                rest = after;
            }
            "meta" | "link" => tags.push(Tag { name, attributes, text: String::new() }),
            _ => {}
        }
    }
    tags
}

/// Index of the `>` that ends the tag starting at `text`, ignoring `>` inside quoted values.
fn tag_end(text: &str) -> Option<usize> {
    let mut quote = None;
    for (index, c) in text.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), _) if c == open => quote = None,
            (None, '>') => return Some(index),
            _ => {}
        }
    }
    None
}

fn parse_attributes(text: &str) -> Vec<(String, String)> {
    let mut attributes = Vec::new();
    let mut rest = text.trim_start_matches(['/', ' ']);
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if rest.is_empty() {
            return attributes;
        }
        let key_len = rest.find(|c: char| c.is_whitespace() || c == '=' || c == '/').unwrap_or(rest.len());
        let key = rest[..key_len].to_ascii_lowercase();
        rest = rest[key_len..].trim_start();
        let Some(after_equals) = rest.strip_prefix('=') else {
            attributes.push((key, String::new()));
            continue;
        };
        let after_equals = after_equals.trim_start();
        let (value, after) = match after_equals.chars().next() {
            Some(quote @ ('"' | '\'')) => {
                let inner = &after_equals[1..];
                inner.split_once(quote).unwrap_or((inner, ""))
            }
            _ => {
                let len = after_equals.find(char::is_whitespace).unwrap_or(after_equals.len());
                (&after_equals[..len], &after_equals[len..])
            }
        };
        attributes.push((key, decode_entities(value)));
        rest = after;
    }
}

/// The text after a `<script>` or `<style>` up to its closing tag, skipped (it may contain `<meta` in strings).
fn skip_past_close<'a>(text: &'a str, name: &str) -> &'a str {
    text_until_close(text, name).1
}

/// The text before `</name>` and the text after it (case-insensitive).
fn text_until_close<'a>(text: &'a str, name: &str) -> (&'a str, &'a str) {
    let close = format!("</{name}");
    let found = text.as_bytes().windows(close.len()).position(|window| window.eq_ignore_ascii_case(close.as_bytes()));
    match found {
        Some(index) => {
            let after = &text[index..];
            let after = after.find('>').map_or("", |end| &after[end + 1..]);
            (&text[..index], after)
        }
        None => (text, ""),
    }
}

/// `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`, `&#39;`, `&nbsp;` and numeric references. Unknown ones stay.
pub fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        decoded.push_str(&rest[..start]);
        rest = &rest[start..];
        // Search the bytes, not a `str` slice: a cut at a fixed byte can land inside a character, while `;` is
        // ASCII, so its position is always a character boundary.
        let Some(end) = rest.bytes().take(MAX_ENTITY_BYTES).position(|byte| byte == b';') else {
            decoded.push('&');
            rest = &rest[1..];
            continue;
        };
        match entity(&rest[1..end]) {
            Some(c) => decoded.push(c),
            None => decoded.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    decoded.push_str(rest);
    decoded
}

fn entity(name: &str) -> Option<char> {
    let numeric = |digits: &str, radix| u32::from_str_radix(digits, radix).ok().and_then(char::from_u32);
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ => match name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
            Some(hex) => numeric(hex, 16),
            None => name.strip_prefix('#').and_then(|decimal| numeric(decimal, 10)),
        },
    }
}

/// Whitespace collapsed to single spaces, cut at `max_chars` with "…".
fn tidy(text: &str, max_chars: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_chars {
        return collapsed;
    }
    let mut cut: String = collapsed.chars().take(max_chars - 1).collect();
    cut.push('…');
    cut
}

/// Icon formats the app can decode. ICO and SVG favicons are skipped.
const ICON_EXTENSIONS: [&str; 5] = [".png", ".jpg", ".jpeg", ".gif", ".webp"];

/// The best icon the page links to: an Apple touch icon (a large PNG) first, then any icon in a format we can
/// show.
fn best_icon(tags: &[Tag], page_url: &str) -> Option<String> {
    let icons: Vec<(String, String)> = tags
        .iter()
        .filter(|tag| tag.name == "link")
        .filter_map(|tag| Some((tag.attr("rel")?.to_ascii_lowercase(), tag.attr("href")?)))
        .collect();
    let is_showable = |href: &str| {
        let path = href.split(['?', '#']).next().unwrap_or_default().to_ascii_lowercase();
        ICON_EXTENSIONS.iter().any(|extension| path.ends_with(extension))
    };
    let pick = |is_wanted: &dyn Fn(&str) -> bool| {
        let found = icons.iter().find(|(rel, href)| is_wanted(rel) && is_showable(href));
        found.and_then(|(_, href)| resolve(page_url, href))
    };
    let is_touch_icon = |rel: &str| rel.contains("apple-touch-icon");
    let is_icon = |rel: &str| rel.split_whitespace().any(|word| word == "icon");
    pick(&is_touch_icon).or_else(|| pick(&is_icon))
}

/// `href` made absolute against `base`. `None` for anything that isn't `http` or `https` (`data:`,
/// `javascript:`).
pub fn resolve(base: &str, href: &str) -> Option<String> {
    let href = href.trim();
    let lower = href.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(href.to_owned());
    }
    let (scheme, after_scheme) = base.split_once("://")?;
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
        return None;
    }
    if let Some(network_path) = href.strip_prefix("//") {
        return Some(format!("{scheme}://{network_path}"));
    }
    let first_slash = href.find('/').unwrap_or(usize::MAX);
    if href.find(':').is_some_and(|colon| colon < first_slash) {
        return None; // another scheme, such as `data:` or `javascript:`
    }
    let authority_end = after_scheme.find(['/', '?', '#']).unwrap_or(after_scheme.len());
    let origin = format!("{scheme}://{}", &after_scheme[..authority_end]);
    if href.starts_with('/') {
        return Some(format!("{origin}{href}"));
    }
    let path = after_scheme[authority_end..].split(['?', '#']).next().unwrap_or_default();
    let directory = path.rsplit_once('/').map_or("", |(directory, _)| directory);
    Some(format!("{origin}{directory}/{href}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<!doctype html>
<html><head>
  <meta charset="utf-8">
  <title>Fallback title</title>
  <!-- <meta property="og:title" content="commented out"> -->
  <script>var x = '<meta property="og:title" content="in a script">';</script>
  <meta property="og:title" content="Gone Home: a house that tells the story" />
  <meta name="description" content="A plain description">
  <meta property="og:description" content="Fullbright&#39;s game &amp; its   house">
  <meta property="og:image" content="/img/hall.jpg?w=1200">
  <meta property=og:site_name content=Gamedeveloper>
  <link rel="icon" href="/favicon.ico">
  <link rel="icon" type="image/png" href="icons/32.png">
</head><body><meta property="og:image" content="https://late.example/body.png"></body></html>"#;

    #[test]
    fn open_graph_tags_win_and_relative_links_become_absolute() {
        let preview = parse(PAGE, "https://www.gamedeveloper.com/design/gone-home?ref=x");
        assert_eq!(preview.title, "Gone Home: a house that tells the story");
        assert_eq!(preview.description, "Fullbright's game & its house");
        assert_eq!(preview.site_name, "Gamedeveloper");
        assert_eq!(preview.image_url.as_deref(), Some("https://www.gamedeveloper.com/img/hall.jpg?w=1200"));
        assert_eq!(preview.icon_url.as_deref(), Some("https://www.gamedeveloper.com/design/icons/32.png"));
    }

    #[test]
    fn a_page_without_open_graph_falls_back_to_its_title_and_description() {
        let html = "<HTML><HEAD><TITLE>  The   Manor </TITLE><META NAME='Description' CONTENT='Boo'></HEAD>";
        let preview = parse(html, "http://example.com");
        assert_eq!((preview.title.as_str(), preview.description.as_str()), ("The Manor", "Boo"));
        assert_eq!(preview.image_url, None);
    }

    #[test]
    fn broken_or_empty_html_gives_an_empty_preview() {
        assert_eq!(parse("", "https://a.com"), PagePreview::default());
        assert_eq!(parse("<meta content=\"unterminated", "https://a.com"), PagePreview::default());
        assert_eq!(parse("not html at all", "https://a.com"), PagePreview::default());
    }

    #[test]
    fn apple_touch_icons_come_first_and_ico_files_are_skipped() {
        let html = r#"<link rel="shortcut icon" href="/favicon.ico"><link rel="apple-touch-icon" href="/touch.png">"#;
        assert_eq!(parse(html, "https://a.com/x").icon_url.as_deref(), Some("https://a.com/touch.png"));
        let only_ico = r#"<link rel="icon" href="/favicon.ico">"#;
        assert_eq!(parse(only_ico, "https://a.com/x").icon_url, None);
    }

    #[test]
    fn links_resolve_against_the_page() {
        let base = "https://a.com/blog/post.html?x=1";
        assert_eq!(resolve(base, "//cdn.a.com/i.png").as_deref(), Some("https://cdn.a.com/i.png"));
        assert_eq!(resolve(base, "/i.png").as_deref(), Some("https://a.com/i.png"));
        assert_eq!(resolve(base, "i.png").as_deref(), Some("https://a.com/blog/i.png"));
        assert_eq!(resolve("https://a.com", "i.png").as_deref(), Some("https://a.com/i.png"));
        assert_eq!(resolve(base, "data:image/png;base64,AAAA"), None);
        assert_eq!(resolve(base, "javascript:alert(1)"), None);
    }

    #[test]
    fn long_titles_are_cut() {
        let html = format!("<title>{}</title>", "a".repeat(MAX_TITLE_CHARS + 50));
        let title = parse(&html, "https://a.com").title;
        assert_eq!(title.chars().count(), MAX_TITLE_CHARS);
        assert!(title.ends_with('…'));
    }

    #[test]
    fn an_oembed_answer_gives_the_title_and_thumbnail() {
        let json = br#"{"title":"Haunted","author_name":"Ana","provider_name":"Vimeo","thumbnail_url":"https://i.vimeocdn.com/1.jpg","width":640}"#;
        let oembed = parse_oembed(json).unwrap();
        assert_eq!(oembed.title, "Haunted");
        assert_eq!(oembed.thumbnail_url.as_deref(), Some("https://i.vimeocdn.com/1.jpg"));
        assert!(parse_oembed(b"<html>").is_err());
    }

    #[test]
    fn an_ampersand_before_multi_byte_text_never_panics_and_keeps_the_text() {
        // Every distance from the `&` to a 2-, 3- and 4-byte character, across the reference length limit.
        for wide in ["é", "日", "👻"] {
            for letters in 0..2 * MAX_ENTITY_BYTES {
                let text = format!("&{}{wide}; and more", "a".repeat(letters));
                assert_eq!(decode_entities(&text), text, "{letters} letters before {wide}");
                let page = format!(r#"<head><title>{text}</title><meta name="description" content="{text}"></head>"#);
                let preview = parse(&page, "https://example.com/");
                assert_eq!(preview.title, text);
            }
        }
        assert_eq!(decode_entities("caf&eacute;s &amp; té&#233;"), "caf&eacute;s & téé");
    }
}
