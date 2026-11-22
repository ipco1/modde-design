//! Where an item's content came from (DR5.5 "origin"): the web page or file it was taken from, and who made it.
//!
//! An image added from a URL keeps that URL here, so the card can say "From example.com" and open the source
//! (DR5.5.1, DR5.5.9). Items the user uploaded have no origin.

use crate::command::CommandError;
use crate::kinds::is_web_url;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Longest author or site name kept (characters); longer ones are cut.
const MAX_NAME_CHARS: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Origin {
    /// The page or file the content was taken from (`http` or `https`).
    pub url: String,
    /// Who made it, when known (a photographer on an image bank). Empty when unknown.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    /// The site's name or host, shown as "From …" (`example.com`, `Pexels`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub site: String,
}

impl Origin {
    /// The origin of content downloaded from `url`, named after its host.
    pub fn of_url(url: &str) -> Origin {
        let url = url.trim().to_owned();
        let site = crate::kinds::bookmark::domain_of(&url);
        Origin { url, author: String::new(), site }
    }

    /// Refuses a URL that isn't `http` or `https`, and cuts overlong names.
    pub fn checked(&self) -> Result<Origin, CommandError> {
        if !is_web_url(&self.url) {
            return Err(CommandError(format!("origin url `{}` is not an http or https URL", self.url)));
        }
        Ok(Origin {
            url: self.url.trim().to_owned(),
            author: self.author.chars().take(MAX_NAME_CHARS).collect(),
            site: self.site.chars().take(MAX_NAME_CHARS).collect(),
        })
    }

    /// "From example.com" or "Ana Ruiz · Pexels": the attribution line a card shows.
    pub fn attribution(&self) -> String {
        match (self.author.is_empty(), self.site.is_empty()) {
            (false, false) => format!("{} · {}", self.author, self.site),
            (false, true) => self.author.clone(),
            (true, false) => format!("From {}", self.site),
            (true, true) => format!("From {}", self.url),
        }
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
        let named = Origin { url: "https://pexels.com/p/1".into(), author: "Ana".into(), site: "Pexels".into() };
        assert_eq!(named.checked().unwrap().attribution(), "Ana · Pexels");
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
