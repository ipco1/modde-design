//! Bookmark: a web link with its preview (DR5.4), or a YouTube or Vimeo video (DR5.4.4, DR5.8.1).
//!
//! Named bookmark because "link" is the arrow between items. The preview (title, description,
//! image, favicon) is fetched outside fc-core; this file only stores it. A video URL gets an
//! [`WebEmbed`] when the item is created or its URL changes.
// ponytail: web videos can't play inside egui; the app plays them in a mini player window or the browser.

use super::map::Place;
use super::{error, is_web_url, kind_command, kind_mut, wrong_kind};
use crate::assets::AssetId;
use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Bookmark {
    /// An `http` or `https` URL.
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// Preview image, downloaded into `assets/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<AssetId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favicon: Option<AssetId>,
    /// Host of `url` without `www.`, filled in from the URL.
    #[serde(default)]
    pub domain: String,
    #[serde(default = "yes")]
    pub shows_image: bool,
    #[serde(default = "yes")]
    pub shows_text: bool,
    /// Width / height of the preview area. `None` = the image's own ratio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect_ratio: Option<f32>,
    /// Set for YouTube and Vimeo URLs: the card is a web video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embed: Option<WebEmbed>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WebEmbed {
    pub provider: EmbedProvider,
    pub video_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EmbedProvider {
    Youtube,
    Vimeo,
}

impl WebEmbed {
    /// The video behind a YouTube (`watch?v=`, `youtu.be/`, `shorts/`, `embed/`) or Vimeo URL.
    pub fn detect(url: &str) -> Option<WebEmbed> {
        let host = host_of(url)?;
        let path = path_of(url);
        let id_chars = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        let video_id = |text: &str| -> Option<String> {
            let id: String = text.chars().take_while(|c| id_chars(*c)).collect();
            if id.is_empty() { None } else { Some(id) }
        };
        let youtube = |video_id: String| WebEmbed { provider: EmbedProvider::Youtube, video_id };
        match host.as_str() {
            "youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtube-nocookie.com" => {
                if let Some(query) = path.strip_prefix("watch?") {
                    let value = query.split('&').find_map(|pair| pair.strip_prefix("v="))?;
                    return video_id(value).map(youtube);
                }
                let after_prefix = path.strip_prefix("shorts/").or_else(|| path.strip_prefix("embed/"));
                after_prefix.or_else(|| path.strip_prefix("live/")).and_then(video_id).map(youtube)
            }
            "youtu.be" => video_id(path).map(youtube),
            "vimeo.com" | "player.vimeo.com" => {
                let digits = path.strip_prefix("video/").unwrap_or(path);
                let id: String = digits.chars().take_while(char::is_ascii_digit).collect();
                if id.is_empty() { None } else { Some(WebEmbed { provider: EmbedProvider::Vimeo, video_id: id }) }
            }
            _ => None,
        }
    }

    /// The provider's oEmbed endpoint for this video: it answers with the title, author and thumbnail as JSON.
    pub fn oembed_url(&self) -> String {
        match self.provider {
            EmbedProvider::Youtube => {
                let watch = format!("https://www.youtube.com/watch?v={}", self.video_id);
                format!("https://www.youtube.com/oembed?format=json&url={}", percent_encode(&watch))
            }
            EmbedProvider::Vimeo => {
                let page = format!("https://vimeo.com/{}", self.video_id);
                format!("https://vimeo.com/api/oembed.json?url={}", percent_encode(&page))
            }
        }
    }

    /// A thumbnail URL that needs no lookup (YouTube only); Vimeo's comes from [`WebEmbed::oembed_url`].
    pub fn thumbnail_url(&self) -> Option<String> {
        match self.provider {
            EmbedProvider::Youtube => Some(format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", self.video_id)),
            EmbedProvider::Vimeo => None,
        }
    }

    /// The page that plays the video in a small window (DR5.8.1): YouTube's watch page (its embed player refuses
    /// to play outside a web page that hosts it) and Vimeo's own player, which plays alone.
    pub fn player_url(&self) -> String {
        match self.provider {
            EmbedProvider::Youtube => format!("https://www.youtube.com/watch?v={}", self.video_id),
            EmbedProvider::Vimeo => format!("https://player.vimeo.com/video/{}?autoplay=1", self.video_id),
        }
    }

    /// The provider's name as people write it.
    pub fn provider_name(&self) -> &'static str {
        match self.provider {
            EmbedProvider::Youtube => "YouTube",
            EmbedProvider::Vimeo => "Vimeo",
        }
    }
}

/// `text` with everything but unreserved URL characters percent-encoded (for a URL inside a query).
pub fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Host of a web URL, lowercase, without `www.` and port; empty when there is none. Shown as the card's domain.
pub fn domain_of(url: &str) -> String {
    host_of(url).unwrap_or_default()
}

/// Lowercase host of a web URL without `www.` and port.
pub(super) fn host_of(url: &str) -> Option<String> {
    let after_scheme = url.trim().split_once("://")?.1;
    let authority = after_scheme.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?.split(':').next()?.to_ascii_lowercase();
    let host = host.strip_prefix("www.").map(str::to_owned).unwrap_or(host);
    if host.is_empty() { None } else { Some(host) }
}

/// Everything after the host's `/`.
pub(super) fn path_of(url: &str) -> &str {
    let after_scheme = url.trim().split_once("://").map_or("", |(_, rest)| rest);
    after_scheme.split_once('/').map_or("", |(_, path)| path)
}

/// File extensions of a URL that points straight at an image or GIF, which become an image card instead of a
/// link card (DR5.5.1).
const IMAGE_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// Whether `url` points straight at an image or GIF file (judged by the extension of its path).
pub fn is_image_url(url: &str) -> bool {
    let path = path_of(url).split(['?', '#']).next().unwrap_or_default();
    let Some((_, extension)) = path.rsplit_once('.') else { return false };
    let extension = extension.to_ascii_lowercase();
    IMAGE_EXTENSIONS.contains(&extension.as_str())
}

/// The card a pasted or typed URL becomes (DR5.4.4): a Google Maps URL is a map, anything else a link card (a
/// YouTube or Vimeo URL gets its video embed). Image URLs are the caller's to check first with [`is_image_url`],
/// because they need a download. Refuses URLs that aren't `http` or `https`.
pub fn kind_for_url(url: &str) -> Result<ItemKind, CommandError> {
    let url = url.trim();
    check_url(url)?;
    if let Some(place) = Place::from_maps_url(url) {
        return Ok(ItemKind::Map(place));
    }
    Ok(ItemKind::Bookmark(Bookmark::of_url(url)))
}

/// What a preview fetch found (DR5.4.1), with its images already stored as assets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FetchedPreview {
    pub title: String,
    pub description: String,
    pub image: Option<AssetId>,
    pub favicon: Option<AssetId>,
}

impl BookmarkUpdate {
    /// Writes a fetched preview into a link card. What the fetch didn't find keeps its current value, so a
    /// refresh never wipes a title or image the user chose.
    pub fn from_preview(board: BoardId, item: Id, preview: FetchedPreview) -> BookmarkUpdate {
        let non_empty = |text: String| if text.is_empty() { None } else { Some(text) };
        BookmarkUpdate {
            board,
            item,
            title: non_empty(preview.title),
            description: non_empty(preview.description),
            image: preview.image.map(Some),
            favicon: preview.favicon.map(Some),
            ..Default::default()
        }
    }
}

impl Bookmark {
    /// This link card with a fetched preview written into it, for a card made with its preview already fetched.
    /// What the fetch didn't find keeps its value, as for `bookmark_preview_fetch`.
    pub fn with_preview(mut self, preview: FetchedPreview) -> Bookmark {
        // The ids only say which card a command edits; this one has no card yet.
        BookmarkUpdate::from_preview(0, 0, preview).set_fields(&mut self);
        self
    }

    /// The title to show: the fetched or edited title, or the URL when there is none.
    pub fn shown_title(&self) -> &str {
        if self.title.is_empty() { &self.url } else { &self.title }
    }
    /// A bookmark of `url` with nothing fetched yet.
    pub fn of_url(url: &str) -> Bookmark {
        let mut bookmark = Bookmark {
            url: url.trim().to_owned(),
            title: String::new(),
            description: String::new(),
            image: None,
            favicon: None,
            domain: String::new(),
            shows_image: true,
            shows_text: true,
            aspect_ratio: None,
            embed: None,
        };
        bookmark.url_changed();
        bookmark
    }

    pub(super) fn prepare_new(&mut self) -> Result<(), CommandError> {
        check_url(&self.url)?;
        check_ratio(self.aspect_ratio)?;
        let embed = self.embed.take();
        self.url_changed();
        // An embed the creator chose wins over the detected one.
        self.embed = embed.or(self.embed.take());
        Ok(())
    }

    fn url_changed(&mut self) {
        self.domain = host_of(&self.url).unwrap_or_default();
        self.embed = WebEmbed::detect(&self.url);
    }
}

fn check_url(url: &str) -> Result<(), CommandError> {
    if is_web_url(url) { Ok(()) } else { error(format!("`{url}` is not an http or https URL")) }
}

fn check_ratio(ratio: Option<f32>) -> Result<(), CommandError> {
    match ratio {
        Some(ratio) if !(ratio.is_finite() && ratio > 0.0) => error("aspect_ratio must be a positive number"),
        _ => Ok(()),
    }
}

kind_command!(
    /// Edits a bookmark.
    BookmarkCommand { Update(BookmarkUpdate) }
);

/// Edits a link card: its URL, the fetched preview, and what the card shows (DR5.4.2). Changing the
/// URL refreshes the domain and the video embed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BookmarkUpdate {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    /// Asset id of the preview image. `null` removes it.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub image: Option<Option<AssetId>>,
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub favicon: Option<Option<AssetId>>,
    #[serde(default)]
    pub shows_image: Option<bool>,
    #[serde(default)]
    pub shows_text: Option<bool>,
    /// `null` = the image's own ratio.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub aspect_ratio: Option<Option<f32>>,
}

impl BookmarkUpdate {
    /// Writes what this update sets, apart from the URL, into `bookmark`: the preview and what the card shows. A
    /// field the update leaves out keeps its value.
    fn set_fields(&self, bookmark: &mut Bookmark) {
        patch::set(&mut bookmark.title, &self.title);
        patch::set(&mut bookmark.description, &self.description);
        patch::set(&mut bookmark.image, &self.image);
        patch::set(&mut bookmark.favicon, &self.favicon);
        patch::set(&mut bookmark.shows_image, &self.shows_image);
        patch::set(&mut bookmark.shows_text, &self.shows_text);
        patch::set(&mut bookmark.aspect_ratio, &self.aspect_ratio);
    }
}

pub(crate) fn apply(doc: &mut Document, cmd: &BookmarkCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let bookmark = match kind_mut(doc, item)? {
        ItemKind::Bookmark(bookmark) => bookmark,
        other => return Err(wrong_kind(item, "link card", other)),
    };
    match cmd {
        BookmarkCommand::Update(update) => {
            if let Some(url) = &update.url {
                check_url(url)?;
            }
            check_ratio(update.aspect_ratio.flatten())?;
            if let Some(url) = &update.url {
                bookmark.url = url.trim().to_owned();
                bookmark.url_changed();
            }
            update.set_fields(bookmark);
        }
    }
    Ok(Outcome::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_urls_become_embeds() {
        let youtube = |id: &str| Some(WebEmbed { provider: EmbedProvider::Youtube, video_id: id.into() });
        assert_eq!(WebEmbed::detect("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=1"), youtube("dQw4w9WgXcQ"));
        assert_eq!(WebEmbed::detect("https://youtu.be/dQw4w9WgXcQ?si=x"), youtube("dQw4w9WgXcQ"));
        assert_eq!(WebEmbed::detect("https://youtube.com/shorts/abc_123"), youtube("abc_123"));
        let vimeo = WebEmbed::detect("https://vimeo.com/76979871");
        assert_eq!(vimeo, Some(WebEmbed { provider: EmbedProvider::Vimeo, video_id: "76979871".into() }));
        assert_eq!(WebEmbed::detect("https://example.com/watch?v=1"), None);
    }

    #[test]
    fn a_new_bookmark_gets_its_domain_and_refuses_other_schemes() {
        let mut bookmark = Bookmark::of_url("https://www.Example.com:8080/a?b");
        assert_eq!(bookmark.domain, "example.com");
        bookmark.url = "javascript:alert(1)".into();
        assert!(bookmark.prepare_new().is_err());
    }

    #[test]
    fn more_youtube_and_vimeo_url_shapes_are_videos() {
        let youtube = |id: &str| Some(WebEmbed { provider: EmbedProvider::Youtube, video_id: id.into() });
        assert_eq!(WebEmbed::detect("https://www.youtube.com/embed/abc123?rel=0"), youtube("abc123"));
        assert_eq!(WebEmbed::detect("https://youtube.com/live/xyz"), youtube("xyz"));
        let vimeo = Some(WebEmbed { provider: EmbedProvider::Vimeo, video_id: "42".into() });
        assert_eq!(WebEmbed::detect("https://player.vimeo.com/video/42?h=1"), vimeo);
    }

    #[test]
    fn video_embeds_know_their_oembed_endpoint_and_thumbnail() {
        let youtube = WebEmbed { provider: EmbedProvider::Youtube, video_id: "dQw4w9WgXcQ".into() };
        assert_eq!(
            youtube.oembed_url(),
            "https://www.youtube.com/oembed?format=json&url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DdQw4w9WgXcQ"
        );
        assert_eq!(youtube.thumbnail_url().as_deref(), Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"));
        let vimeo = WebEmbed { provider: EmbedProvider::Vimeo, video_id: "76979871".into() };
        assert_eq!(vimeo.oembed_url(), "https://vimeo.com/api/oembed.json?url=https%3A%2F%2Fvimeo.com%2F76979871");
        assert_eq!(vimeo.thumbnail_url(), None);
    }

    #[test]
    fn a_web_video_plays_from_youtube_s_watch_page_or_vimeo_s_own_player() {
        let youtube = WebEmbed { provider: EmbedProvider::Youtube, video_id: "dQw4w9WgXcQ".into() };
        assert_eq!(youtube.player_url(), "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        let vimeo = WebEmbed { provider: EmbedProvider::Vimeo, video_id: "42".into() };
        assert_eq!(vimeo.player_url(), "https://player.vimeo.com/video/42?autoplay=1");
    }

    #[test]
    fn a_url_becomes_a_map_a_web_video_or_a_link_card() {
        let maps = kind_for_url("https://www.google.com/maps/place/Sagrada+Fam%C3%ADlia/@41.40,2.17,17z").unwrap();
        assert!(matches!(maps, ItemKind::Map(place) if place.name == "Sagrada Família"));
        let video = kind_for_url(" https://youtu.be/dQw4w9WgXcQ ").unwrap();
        assert!(matches!(video, ItemKind::Bookmark(Bookmark { embed: Some(_), .. })));
        let page = kind_for_url("https://example.com/post").unwrap();
        assert!(matches!(page, ItemKind::Bookmark(Bookmark { embed: None, ref domain, .. }) if domain == "example.com"));
        assert!(kind_for_url("ftp://example.com").is_err());
    }

    #[test]
    fn image_urls_are_told_apart_by_their_extension() {
        assert!(is_image_url("https://example.com/cats/tabby.JPG?w=800"));
        assert!(is_image_url("https://example.com/loop.gif#t"));
        assert!(!is_image_url("https://example.com/post.html"));
        assert!(!is_image_url("https://example.com/"));
        assert!(!is_image_url("https://png.example.com/page"));
    }

    #[test]
    fn a_preview_fills_only_what_it_found() {
        let found = FetchedPreview { title: "Manor".into(), image: Some("a.png".into()), ..Default::default() };
        let update = BookmarkUpdate::from_preview(1, 2, found);
        assert_eq!(update.title.as_deref(), Some("Manor"));
        assert_eq!(update.description, None, "an empty description keeps the current one");
        assert_eq!(update.image, Some(Some("a.png".into())));
        assert_eq!(update.favicon, None);
    }

    #[test]
    fn a_fetched_preview_is_written_into_a_bookmark_that_has_no_card_yet() {
        let mut bookmark = Bookmark::of_url("https://example.com/a");
        bookmark.description = "kept".into();
        let found = FetchedPreview { title: "Manor".into(), image: Some("a.png".into()), ..Default::default() };
        let bookmark = bookmark.with_preview(found);
        assert_eq!((bookmark.title.as_str(), bookmark.description.as_str()), ("Manor", "kept"));
        assert_eq!(bookmark.image.as_deref(), Some("a.png"));
        assert_eq!(bookmark.favicon, None);
    }

    #[test]
    fn a_link_card_without_a_title_shows_its_url() {
        let mut bookmark = Bookmark::of_url("https://example.com/a");
        assert_eq!(bookmark.shown_title(), "https://example.com/a");
        bookmark.title = "A".into();
        assert_eq!(bookmark.shown_title(), "A");
    }
}
