//! Bookmark: a web link with its preview (DR5.4), or a YouTube or Vimeo video (DR5.4.4, DR5.8.1).
//!
//! Named bookmark because "link" is the arrow between items. The preview (title, description,
//! image, favicon) is fetched outside fc-core; this file only stores it. A video URL gets an
//! [`WebEmbed`] when the item is created or its URL changes.
// ponytail: web videos can't play inside egui; the card shows the thumbnail and opens the browser.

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
    /// The video behind a YouTube (`watch?v=`, `youtu.be/`, `shorts/`) or Vimeo URL.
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
            "youtube.com" | "m.youtube.com" => {
                if let Some(query) = path.strip_prefix("watch?") {
                    let value = query.split('&').find_map(|pair| pair.strip_prefix("v="))?;
                    return video_id(value).map(youtube);
                }
                path.strip_prefix("shorts/").and_then(video_id).map(youtube)
            }
            "youtu.be" => video_id(path).map(youtube),
            "vimeo.com" => {
                let id: String = path.chars().take_while(char::is_ascii_digit).collect();
                if id.is_empty() { None } else { Some(WebEmbed { provider: EmbedProvider::Vimeo, video_id: id }) }
            }
            _ => None,
        }
    }
}

/// Lowercase host of a web URL without `www.` and port.
fn host_of(url: &str) -> Option<String> {
    let after_scheme = url.trim().split_once("://")?.1;
    let authority = after_scheme.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?.split(':').next()?.to_ascii_lowercase();
    let host = host.strip_prefix("www.").map(str::to_owned).unwrap_or(host);
    if host.is_empty() { None } else { Some(host) }
}

/// Everything after the host's `/`.
fn path_of(url: &str) -> &str {
    let after_scheme = url.trim().split_once("://").map_or("", |(_, rest)| rest);
    after_scheme.split_once('/').map_or("", |(_, path)| path)
}

impl Bookmark {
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
            patch::set(&mut bookmark.title, &update.title);
            patch::set(&mut bookmark.description, &update.description);
            patch::set(&mut bookmark.image, &update.image);
            patch::set(&mut bookmark.favicon, &update.favicon);
            patch::set(&mut bookmark.shows_image, &update.shows_image);
            patch::set(&mut bookmark.shows_text, &update.shows_text);
            patch::set(&mut bookmark.aspect_ratio, &update.aspect_ratio);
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
}
