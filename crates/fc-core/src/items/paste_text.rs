//! Pasting text that came from another app (DR4.5.4): the text decides what the new item is.
//!
//! | Text | Item |
//! |:--|:--|
//! | a Google Maps link | map card with the place's name and coordinates when the link has them |
//! | any other `http`/`https` link (YouTube and Vimeo included) | link card (`Bookmark`); a video link gets its embed |
//! | Markdown (headings, lists, quotes, code, bold, links...) | a note with that formatting |
//! | anything else | a note with exactly that text (markup characters escaped) |
//!
//! File paths and images are pasted by the app's import (they become media or file cards), not here.

use crate::kinds::{Bookmark, GeoPoint, Place};
use crate::model::ItemKind;
use crate::richtext::{self, BlockKind, RichText, Span, SpanContent, TextSize};

/// The item a pasted text becomes.
pub fn kind_for_text(text: &str) -> ItemKind {
    let trimmed = text.trim();
    if is_single_web_url(trimmed) {
        if let Some(place) = place_from_maps_url(trimmed) {
            return ItemKind::Map(place);
        }
        return ItemKind::Bookmark(Bookmark::of_url(trimmed));
    }
    let note_text = if looks_like_markdown(text) { text.to_owned() } else { richtext::escape_plain(text) };
    ItemKind::Note { text: note_text }
}

fn is_single_web_url(text: &str) -> bool {
    let has_scheme = text.starts_with("http://") || text.starts_with("https://");
    has_scheme && !text.contains(char::is_whitespace) && text.len() > "https://".len()
}

/// Whether `text` uses Markdown on purpose: a block other than a body paragraph, or bold, strikethrough, inline
/// code or a link. Single `*` and `==` don't count, because plain text uses them too (`5*3*2`, `a==b`).
pub fn looks_like_markdown(text: &str) -> bool {
    let tree = RichText::parse(text);
    tree.blocks.iter().any(|block| match &block.kind {
        BlockKind::Paragraph { size: TextSize::Body, content } => content.iter().any(is_deliberate_markup),
        BlockKind::Paragraph { size: TextSize::Small, .. }
        | BlockKind::Heading { .. }
        | BlockKind::Quote { .. }
        | BlockKind::Callout { .. }
        | BlockKind::Bullet { .. }
        | BlockKind::Numbered { .. }
        | BlockKind::Check { .. }
        | BlockKind::Code { .. }
        | BlockKind::Divider
        | BlockKind::Toggle { .. }
        | BlockKind::Table(_) => true,
    })
}

fn is_deliberate_markup(span: &Span) -> bool {
    let style = &span.style;
    matches!(span.content, SpanContent::Code(_)) || style.is_bold || style.is_struck || style.link.is_some()
}

/// A place from a Google Maps link: `/maps/place/<name>/@<lat>,<lng>,<zoom>z`, `?q=<lat>,<lng>` or `?q=<name>`.
/// Short links (`maps.app.goo.gl`) only keep the URL; their place needs a fetch.
// ponytail: only the URL's own text is read; resolving short links and addresses waits for a geocoder.
pub fn place_from_maps_url(url: &str) -> Option<Place> {
    let after_scheme = url.split_once("://")?.1;
    let (host, path) = after_scheme.split_once('/').unwrap_or((after_scheme, ""));
    let host = host.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let is_maps_host = host == "maps.app.goo.gl" || (host == "goo.gl" && path.starts_with("maps"));
    let is_google_maps = (host.starts_with("google.") && path.starts_with("maps")) || host.starts_with("maps.google.");
    if !(is_maps_host || is_google_maps) {
        return None;
    }
    let mut place = Place { url: url.to_owned(), ..Place::default() };
    if let Some(rest) = path.split("place/").nth(1) {
        place.name = decode_query_text(rest.split('/').next().unwrap_or_default());
    }
    if let Some(at) = path.split('@').nth(1) {
        place.location = geo_point(at);
    }
    let query = path.split_once('?').map_or("", |(_, query)| query);
    let q = query.split('&').find_map(|pair| pair.strip_prefix("q=").or_else(|| pair.strip_prefix("query=")));
    if let Some(q) = q {
        match geo_point(q) {
            Some(point) => place.location = place.location.or(Some(point)),
            None if place.name.is_empty() => place.name = decode_query_text(q),
            None => {}
        }
    }
    Some(place)
}

/// `<lat>,<lng>` at the start of `text` (anything after a second comma is ignored), in range.
fn geo_point(text: &str) -> Option<GeoPoint> {
    let decoded = text.replace("%2C", ",").replace("%2c", ",");
    let mut parts = decoded.split(',');
    let latitude: f64 = parts.next()?.trim().parse().ok()?;
    let longitude: f64 = parts.next()?.trim().trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok()?;
    let is_in_range = (-90.0..=90.0).contains(&latitude) && (-180.0..=180.0).contains(&longitude);
    if is_in_range { Some(GeoPoint { latitude, longitude }) } else { None }
}

/// `+` and `%xx` decoded; invalid escapes stay as they are.
fn decode_query_text(text: &str) -> String {
    let spaced = text.replace('+', " ");
    let bytes = spaced.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = bytes.get(index + 1..index + 3).and_then(|hex| std::str::from_utf8(hex).ok());
        match (bytes[index], escaped.and_then(|hex| u8::from_str_radix(hex, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::EmbedProvider;

    #[test]
    fn plain_text_becomes_a_note_with_its_markup_characters_escaped() {
        let ItemKind::Note { text } = kind_for_text("5*3*2 and a==b") else { panic!("not a note") };
        assert_eq!(richtext::plain_text(&text), "5*3*2 and a==b");
    }

    #[test]
    fn markdown_becomes_a_note_that_keeps_its_formatting() {
        let source = "# Moodboard\n- fog\n- **bones**";
        assert_eq!(kind_for_text(source), ItemKind::Note { text: source.to_owned() });
        assert!(looks_like_markdown("see [the site](https://example.com)"));
        assert!(!looks_like_markdown("just *some* words"));
    }

    #[test]
    fn a_url_becomes_a_link_card_and_a_youtube_url_a_web_video() {
        let ItemKind::Bookmark(page) = kind_for_text(" https://example.com/haunted \n") else { panic!("not a bookmark") };
        assert_eq!((page.url.as_str(), page.domain.as_str()), ("https://example.com/haunted", "example.com"));
        let ItemKind::Bookmark(video) = kind_for_text("https://youtu.be/dQw4w9WgXcQ") else { panic!("not a bookmark") };
        assert_eq!(video.embed.map(|embed| embed.provider), Some(EmbedProvider::Youtube));
        assert!(matches!(kind_for_text("https://example.com and more"), ItemKind::Note { .. }));
    }

    #[test]
    fn a_google_maps_url_becomes_a_map_with_its_place_and_coordinates() {
        let url = "https://www.google.com/maps/place/Bran+Castle/@45.5149,25.3672,17z/data=!3m1";
        let ItemKind::Map(place) = kind_for_text(url) else { panic!("not a map") };
        assert_eq!(place.name, "Bran Castle");
        let location = place.location.unwrap();
        assert_eq!((location.latitude, location.longitude), (45.5149, 25.3672));
        let query = place_from_maps_url("https://maps.google.com/?q=Whitby%20Abbey").unwrap();
        assert_eq!((query.name.as_str(), query.location), ("Whitby Abbey", None));
        let short = place_from_maps_url("https://maps.app.goo.gl/abc123").unwrap();
        assert_eq!(short.url, "https://maps.app.goo.gl/abc123");
        assert!(place_from_maps_url("https://example.com/maps/place/x").is_none());
    }
}
