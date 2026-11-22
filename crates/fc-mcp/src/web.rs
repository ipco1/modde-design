//! Tools that reach the web: `url_add` (paste a URL onto a board), `bookmark_preview_fetch` and
//! `map_preview_fetch` (fetch a card's preview again). They download with fc-net, store pictures in the
//! project's assets, and apply ordinary commands, so every change undoes with the agent's turn.

use crate::Server;
use crate::media::card_size;
use fc_core::command::{Command, ItemCreate, ItemUpdate, Outcome};
use fc_core::kinds::bookmark::{is_image_url, kind_for_url};
use fc_core::kinds::{Bookmark, BookmarkCommand, MapCommand, Place};
use fc_core::{BoardId, Id, ItemKind, V2, project};
use fc_net::cards::{self, CardFetchError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Adds a URL to a board, like pasting it on the canvas or using "Add link…" in the canvas menu. A web page
/// becomes a link card with its preview (title, description, image, icon), a YouTube or Vimeo URL a web video
/// card, a Google Maps URL a map card with the place's name, coordinates and a map picture, and a URL that ends
/// in .png, .jpg, .gif or .webp an image card that shows where it came from. If the preview can't be fetched, the
/// card stays with the bare URL and `preview_error` says why.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct UrlAdd {
    pub board: BoardId,
    /// An `http` or `https` URL.
    pub url: String,
    /// Center of the new card. Default: right of the existing content.
    #[serde(default)]
    pub at: Option<V2>,
    /// Stack the new card in this wall (then `at` is ignored).
    #[serde(default)]
    pub wall: Option<Id>,
    /// Position inside `wall` (0 = top). Default: end.
    #[serde(default)]
    pub index: Option<usize>,
    /// Fetch the preview from the web (default true). `false` adds the bare card at once.
    #[serde(default = "yes")]
    pub fetch_preview: bool,
}

fn yes() -> bool {
    true
}

/// Fetches a card's preview from the web again, like "Refresh preview" in the inspector: a link card's title,
/// description, image and icon, or a map card's place and map picture. What the fetch doesn't find stays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PreviewFetch {
    pub board: BoardId,
    pub item: Id,
}

/// What `url_add` made.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct UrlAdded {
    items: Vec<Id>,
    /// "Link", "Web video", "Map" or "Image".
    kind: &'static str,
    /// Whether the preview was fetched and written into the card.
    is_preview_fetched: bool,
    /// Why the preview (or the image download) failed. The card is still there.
    #[serde(skip_serializing_if = "Option::is_none")]
    preview_error: Option<String>,
}

pub fn url_add(server: &mut Server, args: UrlAdd) -> Result<Value, String> {
    let url = args.url.trim().to_owned();
    if is_image_url(&url) && args.fetch_preview {
        match add_image(server, &args, &url) {
            Ok(item) => {
                let items = vec![item];
                let added = UrlAdded { items, kind: "Image", is_preview_fetched: true, preview_error: None };
                return crate::tools::to_json(added);
            }
            // Like the app: an image that can't be downloaded stays as a link to it.
            Err(AddError::Download(reason)) => return add_card(server, &args, &url, Some(reason)),
            Err(AddError::Refused(reason)) => return Err(reason),
        }
    }
    add_card(server, &args, &url, None)
}

pub fn bookmark_preview_fetch(server: &mut Server, args: PreviewFetch) -> Result<Value, String> {
    let bookmark = match read_kind(server, args.board, args.item)? {
        ItemKind::Bookmark(bookmark) => bookmark,
        other => return Err(format!("item {} is a {}, not a link card", args.item, other.label())),
    };
    let update = fetch_bookmark(server, args.board, args.item, &bookmark).map_err(|error| error.to_string())?;
    server.apply(update).and_then(crate::tools::to_json)
}

pub fn map_preview_fetch(server: &mut Server, args: PreviewFetch) -> Result<Value, String> {
    let place = match read_kind(server, args.board, args.item)? {
        ItemKind::Map(place) => place,
        other => return Err(format!("item {} is a {}, not a map", args.item, other.label())),
    };
    let update = fetch_map(server, args.board, args.item, &place).map_err(|error| error.to_string())?;
    server.apply(update).and_then(crate::tools::to_json)
}

/// Why an image URL didn't become an image card.
enum AddError {
    /// The download failed: fall back to a link card.
    Download(String),
    /// The board refused the card (it doesn't exist, the wall is wrong): report it.
    Refused(String),
}

fn add_image(server: &mut Server, args: &UrlAdd, url: &str) -> Result<Id, AddError> {
    // Check the target first, so a bad board doesn't leave a downloaded file behind for nothing.
    server.board_doc(args.board).map_err(AddError::Refused)?;
    let assets_dir = project::assets_dir(server.root());
    let downloaded = cards::download_media(&assets_dir, url);
    let (asset, origin) = downloaded.map_err(|error| AddError::Download(error.to_string()))?;
    let name = asset.original_name.clone();
    let create = ItemCreate {
        board: args.board,
        kind: ItemKind::Media { asset: asset.id.clone(), media: asset.kind },
        pos: placed(args),
        size: Some(card_size(&asset)),
        name: Some(name),
        wall: args.wall,
        index: args.index,
    };
    let item = created(server.apply(Command::ItemCreate(create))).map_err(AddError::Refused)?;
    let origin = ItemUpdate { board: args.board, item, origin: Some(Some(origin)), ..Default::default() };
    server.apply(Command::ItemUpdate(origin)).map_err(AddError::Refused)?;
    Ok(item)
}

fn add_card(server: &mut Server, args: &UrlAdd, url: &str, earlier_error: Option<String>) -> Result<Value, String> {
    let kind = kind_for_url(url).map_err(|error| error.to_string())?;
    let label = kind.label();
    let create = ItemCreate {
        board: args.board,
        kind: kind.clone(),
        pos: placed(args),
        size: None,
        name: None,
        wall: args.wall,
        index: args.index,
    };
    let item = created(server.apply(Command::ItemCreate(create)))?;
    let items = vec![item];
    let mut added = UrlAdded { items, kind: label, is_preview_fetched: false, preview_error: earlier_error };
    if !args.fetch_preview || added.preview_error.is_some() {
        return crate::tools::to_json(added);
    }
    let update = match &kind {
        ItemKind::Bookmark(bookmark) => fetch_bookmark(server, args.board, item, bookmark),
        ItemKind::Map(place) => fetch_map(server, args.board, item, place),
        _ => return crate::tools::to_json(added),
    };
    match update {
        Ok(update) => {
            server.apply(update)?;
            added.is_preview_fetched = true;
        }
        Err(error) => added.preview_error = Some(error.to_string()),
    }
    crate::tools::to_json(added)
}

fn fetch_bookmark(server: &Server, board: BoardId, item: Id, bookmark: &Bookmark) -> Result<Command, CardFetchError> {
    let update = cards::link_preview(&project::assets_dir(server.root()), board, item, bookmark)?;
    Ok(Command::Bookmark(BookmarkCommand::Update(update)))
}

fn fetch_map(server: &Server, board: BoardId, item: Id, place: &Place) -> Result<Command, CardFetchError> {
    let update = cards::map_preview(&project::assets_dir(server.root()), board, item, place)?;
    Ok(Command::Map(MapCommand::Update(update)))
}

/// `at`, unless the card goes into a wall.
fn placed(args: &UrlAdd) -> Option<V2> {
    if args.wall.is_some() { None } else { args.at }
}

fn created(outcome: Result<Outcome, String>) -> Result<Id, String> {
    outcome?.items.first().copied().ok_or_else(|| "the card wasn't created".to_owned())
}

fn read_kind(server: &mut Server, board: BoardId, item: Id) -> Result<ItemKind, String> {
    let (doc, _live) = server.board_doc(board)?;
    let found = doc.item(item).ok_or_else(|| format!("item {item} does not exist on board {board}"))?;
    Ok(found.kind.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_wins_over_a_position() {
        let args = UrlAdd {
            board: 1,
            url: "https://a.com".into(),
            at: Some(V2::ZERO),
            wall: Some(3),
            index: None,
            fetch_preview: true,
        };
        assert_eq!(placed(&args), None);
    }
}
