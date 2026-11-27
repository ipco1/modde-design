//! Where an item's content came from (DR5.5 "origin", DR5.5.9 attribution): the web page or file it was taken from,
//! the site or image bank, and who made it. It is one field on every item (`Item::origin`), so images, frames
//! grabbed from a web video, link cards and anything else downloaded share one credit line and one "Open source".
//!
//! An image added from a URL keeps that URL here, so the card can say "From example.com" and open the source
//! (DR5.5.1). A credit typed in the image inspector (an image bank, its photographer) is the same field. Items the
//! user uploaded have no origin. Set it over MCP with `item_update` (`origin`).

use crate::command::CommandError;
use crate::kinds::is_web_url;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Longest author or site name kept (characters); longer ones are cut.
const MAX_NAME_CHARS: usize = 200;
/// Longest URL accepted (bytes).
const MAX_URL_LEN: usize = 2048;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Origin {
    /// The page or file the content was taken from (`http` or `https`). May be empty when `site` or `author` says
    /// where it came from (an image bank credit without the picture's page).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// Who made it, when known (a photographer on an image bank). Empty when unknown.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    /// The site's name or host, shown as "From …" (`example.com`, `Pexels`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub site: String,
    /// The author's page (`http` or `https`), linked when there is no `url`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_url: Option<String>,
    /// The licence it is shared under, as people write it (`CC BY 2.0`, `CC0 1.0`), added to the credit line.
    /// Empty when unknown or not needed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub license: String,
}

impl Origin {
    /// The origin of content downloaded from `url`, named after its host.
    pub fn of_url(url: &str) -> Origin {
        let url = url.trim().to_owned();
        let site = crate::kinds::bookmark::domain_of(&url);
        Origin { url, site, ..Origin::default() }
    }

    /// Refuses URLs that aren't `http` or `https` and an origin that names nothing, and cuts overlong names.
    pub fn checked(&self) -> Result<Origin, CommandError> {
        let url = self.url.trim();
        let author_url = self.author_url.as_deref().map(str::trim).filter(|link| !link.is_empty());
        for link in [Some(url).filter(|url| !url.is_empty()), author_url].into_iter().flatten() {
            if link.len() > MAX_URL_LEN || !is_web_url(link) {
                return Err(CommandError(format!("origin url `{link}` is not an http or https URL")));
            }
        }
        if url.is_empty() && self.site.trim().is_empty() && self.author.trim().is_empty() {
            return Err(CommandError("an origin needs a url, a site or an author".into()));
        }
        Ok(Origin {
            url: url.to_owned(),
            author: self.author.trim().chars().take(MAX_NAME_CHARS).collect(),
            site: self.site.trim().chars().take(MAX_NAME_CHARS).collect(),
            author_url: author_url.map(str::to_owned),
            license: self.license.trim().chars().take(MAX_NAME_CHARS).collect(),
        })
    }

    /// "From example.com", "Ana Ruiz · Pexels" or "Ana Ruiz · Flickr · CC BY 2.0": the attribution line a card
    /// shows.
    pub fn attribution(&self) -> String {
        let credit = match (self.author.is_empty(), self.site.is_empty()) {
            (false, false) => format!("{} · {}", self.author, self.site),
            (false, true) => self.author.clone(),
            (true, false) => format!("From {}", self.site),
            (true, true) => format!("From {}", self.url),
        };
        if self.license.is_empty() { credit } else { format!("{credit} · {}", self.license) }
    }

    /// The web page the credit opens: the source itself, else the author's page.
    pub fn link(&self) -> Option<&str> {
        let url = Some(self.url.as_str()).filter(|url| !url.is_empty());
        url.or(self.author_url.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_origin_from_a_url_is_named_after_its_host() {
        let origin = Origin::of_url(" https://www.Example.com/cat.png ");
        assert_eq!(origin.url, "https://www.Example.com/cat.png");
        assert_eq!(origin.attribution(), "From example.com");
    }

    #[test]
    fn an_origin_must_point_at_the_web() {
        let origin = Origin { url: "file:///etc/passwd".into(), ..Default::default() };
        assert!(origin.checked().is_err());
        let named = Origin {
            url: "https://pexels.com/p/1".into(),
            author: "Ana".into(),
            site: "Pexels".into(),
            ..Default::default()
        };
        assert_eq!(named.checked().unwrap().attribution(), "Ana · Pexels");
    }

    #[test]
    fn a_bank_credit_without_the_picture_page_links_the_author() {
        let credit = Origin {
            author: "Ana".into(),
            site: "Pexels".into(),
            author_url: Some("https://pexels.com/@ana".into()),
            ..Default::default()
        };
        let checked = credit.checked().unwrap();
        assert_eq!(checked.link(), Some("https://pexels.com/@ana"));
        assert!(Origin::default().checked().is_err(), "an origin names something");
        let bad_author_page = Origin { author_url: Some("file:///x".into()), ..credit };
        assert!(bad_author_page.checked().is_err());
    }

    #[test]
    fn item_update_sets_and_clears_an_origin_and_refuses_a_bad_one() {
        use crate::command::{self, Command, ItemCreate, ItemUpdate};
        use crate::{Author, ItemKind, MediaKind, Stamp, Workspace};
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let stamp = Stamp::new(Author::User, 1);
        let kind = ItemKind::Media { asset: "a.png".into(), media: MediaKind::Image };
        let create = ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None };
        let item = command::apply(&mut ws, &Command::ItemCreate(create), &stamp).unwrap().items[0];
        let origin_of = |ws: &Workspace| ws.board(board).unwrap().doc.item(item).unwrap().origin.clone();

        let set = ItemUpdate { board, item, origin: Some(Some(Origin::of_url("https://a.com/x.png"))), ..Default::default() };
        command::apply(&mut ws, &Command::ItemUpdate(set), &stamp).unwrap();
        assert_eq!(origin_of(&ws).map(|origin| origin.site), Some("a.com".into()));

        let bad = Origin { url: "javascript:x".into(), ..Default::default() };
        let refused = ItemUpdate { board, item, origin: Some(Some(bad)), ..Default::default() };
        assert!(command::apply(&mut ws, &Command::ItemUpdate(refused), &stamp).is_err());

        let clear = ItemUpdate { board, item, origin: Some(None), ..Default::default() };
        command::apply(&mut ws, &Command::ItemUpdate(clear), &stamp).unwrap();
        assert_eq!(origin_of(&ws), None);
    }
}
