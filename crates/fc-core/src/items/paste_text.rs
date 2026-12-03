//! Pasting text that came from another app (DR4.5.4): the text decides what the new item is.
//!
//! | Text | Item |
//! |:--|:--|
//! | a Google Maps link | map card with the place's name and coordinates when the link has them |
//! | any other `http`/`https` link (YouTube and Vimeo included) | link card (`Bookmark`); a video link gets its embed |
//! | Markdown (headings, lists, quotes, code, bold, links...) | a note with that formatting |
//! | anything else | a note with exactly that text (markup characters escaped) |
//!
//! File paths and images are pasted by the app's import (they become media or file cards), not here. Links are read
//! by `kinds::bookmark::kind_for_url`, the same reader a typed URL and `url_add` use. In the app a pasted link goes
//! through `web::add_url`, which also fetches its preview and downloads image links.
//!
//! Whole documents from outside (a dropped Markdown or Word file, a PDF's text) become pages in [`document`].

pub mod document;
mod docx;
pub mod notion;

use crate::kinds::bookmark::kind_for_url;
use crate::model::ItemKind;
use crate::richtext::{self, BlockKind, RichText, Span, SpanContent, TextSize};

/// The item a pasted text becomes.
pub fn kind_for_text(text: &str) -> ItemKind {
    let trimmed = text.trim();
    if is_single_web_url(trimmed)
        && let Ok(kind) = kind_for_url(trimmed)
    {
        return kind;
    }
    let note_text = if looks_like_markdown(text) { text.to_owned() } else { richtext::escape_plain(text) };
    ItemKind::Note { text: note_text }
}

/// One web address and nothing else (no spaces, so a sentence that starts with a URL stays a note).
fn is_single_web_url(text: &str) -> bool {
    !text.contains(char::is_whitespace) && crate::kinds::is_web_url(text)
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
        | BlockKind::Table(_)
        | BlockKind::Video { .. } => true,
    })
}

fn is_deliberate_markup(span: &Span) -> bool {
    let style = &span.style;
    matches!(span.content, SpanContent::Code(_)) || style.is_bold || style.is_struck || style.link.is_some()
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
        let ItemKind::Map(query) = kind_for_text("https://maps.google.com/?q=Whitby%20Abbey") else { panic!("not a map") };
        assert_eq!((query.name.as_str(), query.location), ("Whitby Abbey", None));
        let ItemKind::Map(short) = kind_for_text("https://maps.app.goo.gl/abc123") else { panic!("not a map") };
        assert_eq!(short.url, "https://maps.app.goo.gl/abc123");
        assert!(matches!(kind_for_text("https://example.com/maps/place/x"), ItemKind::Bookmark(_)));
    }
}
