//! `tray_clip`: what the browser extension does (DR15.1), as a tool. A page, text selected on a page or a picture
//! goes into a board's Unsorted tray as a link card, a note or an image card, never onto the canvas. The pages and
//! pictures are fetched here, with fc-net (so the SSRF, time and size rules hold) and stored in the project's
//! `assets/`; the cards are then made by one `tray_add`, so a clip is one undo step and no frame draws the cards on
//! the canvas first.

use super::{Desc, Tool, parse, to_json};
use crate::Server;
use crate::media::card_size;
use fc_core::command::Command;
use fc_core::items::paste_text::kind_for_text;
use fc_core::kinds::bookmark::{Bookmark, BookmarkUpdate, kind_for_url};
use fc_core::origin::Origin;
use fc_core::tray::{self, TrayAdd, TrayCommand, TrayNewItem};
use fc_core::{BoardId, Id, ItemKind, project};
use fc_net::cards;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

/// Longest page title kept on a link card (characters).
const MAX_TITLE_CHARS: usize = 300;
/// Longest address or page name echoed back in a report (characters).
const MAX_ECHO_CHARS: usize = 120;

pub(super) fn tools() -> Vec<Tool> {
    vec![Tool {
        name: "tray_clip",
        desc: Desc::Schema("Clips pages, text and pictures into a board's tray."),
        schema: || schemars::schema_for!(TrayClipArgs),
        run: |server, args| clip(server, parse::<TrayClipArgs>(args)?),
    }]
}

/// Clips what you found on the web into a board's Unsorted tray, like the browser extension's "Save to Modde": a
/// page or link becomes a link card with its preview (a YouTube or Vimeo link a web video), text you selected becomes
/// a note that shows the page it came from, and a picture is downloaded into the project and becomes an image card
/// that shows its page. Nothing lands on the canvas: the user sorts the clips from the tray panel, or place them with
/// `tray_place`. A clip that can't be made (a picture that won't download, an address that isn't one) is listed in
/// `skipped` and the others are added, all as one undo step. At most 50 clips.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TrayClipArgs {
    /// The board whose tray receives the clips.
    pub board: BoardId,
    /// What to clip, in order.
    pub clips: Vec<Clip>,
    /// Fetch each page's preview from the web (title, description, image, icon). Default true. With `false` a link
    /// card is the address and the title you give, added at once.
    #[serde(default = "yes")]
    pub fetch_previews: bool,
}

fn yes() -> bool {
    true
}

/// One thing to clip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Clip {
    /// A page or any link: a link card.
    Page {
        /// An `http` or `https` address.
        url: String,
        /// The page's title, shown until the preview brings the real one (or when it can't be fetched).
        #[serde(default)]
        title: Option<String>,
    },
    /// Text selected on a page: a note.
    Text {
        text: String,
        /// The page it was selected on, shown on the note as "From example.com".
        #[serde(default)]
        page_url: Option<String>,
        /// The page's title, used as the note's name.
        #[serde(default)]
        page_title: Option<String>,
    },
    /// A picture on a page: downloaded (up to 200 MB) and made an image card.
    Image {
        /// Address of an image, GIF or video file. Addresses on this computer or the local network are refused.
        url: String,
        /// The page it is on, shown on the card as "From example.com". Default: the picture's own address.
        #[serde(default)]
        page_url: Option<String>,
    },
}

impl Clip {
    /// A few words for a report: "page https://…", "text", "image https://…".
    fn describe(&self) -> String {
        let cut = |text: &str| text.chars().take(MAX_ECHO_CHARS).collect::<String>();
        match self {
            Clip::Page { url, .. } => format!("page {}", cut(url)),
            Clip::Text { .. } => "text".to_owned(),
            Clip::Image { url, .. } => format!("image {}", cut(url)),
        }
    }
}

/// What `tray_clip` answers.
#[derive(Serialize)]
struct TrayClipped {
    /// The new tray items, in clip order. `tray_read` lists them.
    items: Vec<Id>,
    /// Clips that were not made, and why.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    skipped: Vec<ClipSkipped>,
    /// Previews that could not be fetched: those link cards keep the address and the title they were given.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    warnings: Vec<String>,
}

#[derive(Serialize)]
struct ClipSkipped {
    /// Position in `clips`, from 0.
    index: usize,
    what: String,
    reason: String,
}

/// A clip made into an item, with a note about its preview when that failed.
struct Made {
    item: TrayNewItem,
    warning: Option<String>,
}

fn clip(server: &mut Server, args: TrayClipArgs) -> Result<Value, String> {
    if args.clips.is_empty() {
        return Err("nothing to clip: `clips` is empty".to_owned());
    }
    if args.clips.len() > tray::MAX_ADD_ITEMS {
        return Err(format!("one call clips at most {} things", tray::MAX_ADD_ITEMS));
    }
    // Check the board first, so a bad target doesn't download pages and pictures for nothing.
    server.board_doc(args.board)?;
    let assets_dir = project::assets_dir(server.root());
    let mut items = Vec::new();
    let mut skipped = Vec::new();
    let mut warnings = Vec::new();
    for (index, one) in args.clips.iter().enumerate() {
        let made = make_item(&assets_dir, args.board, one, args.fetch_previews)
            .and_then(|made| tray::check_new_item(&made.item).map(|()| made).map_err(|error| error.0));
        match made {
            Ok(made) => {
                warnings.extend(made.warning);
                items.push(made.item);
            }
            Err(reason) => skipped.push(ClipSkipped { index, what: one.describe(), reason }),
        }
    }
    if items.is_empty() {
        let reasons: Vec<String> = skipped.iter().map(|one| format!("{}: {}", one.what, one.reason)).collect();
        return Err(format!("nothing was clipped: {}", reasons.join("; ")));
    }
    let outcome = server.apply(Command::Tray(TrayCommand::Add(TrayAdd { board: args.board, items })))?;
    to_json(TrayClipped { items: outcome.items, skipped, warnings })
}

fn make_item(assets_dir: &Path, board: BoardId, clip: &Clip, fetch_previews: bool) -> Result<Made, String> {
    match clip {
        Clip::Page { url, title } => page_item(assets_dir, board, url, title.as_deref(), fetch_previews),
        Clip::Text { text, page_url, page_title } => text_item(text, page_url.as_deref(), page_title.as_deref()),
        Clip::Image { url, page_url } => image_item(assets_dir, url, page_url.as_deref()),
    }
}

/// A link card (or a map, for a Google Maps address) with the page's own title and, when `fetch_previews`, the
/// preview the web gives.
fn page_item(
    assets_dir: &Path,
    board: BoardId,
    url: &str,
    title: Option<&str>,
    fetch_previews: bool,
) -> Result<Made, String> {
    let mut kind = kind_for_url(url.trim()).map_err(|error| error.to_string())?;
    let mut warning = None;
    if let ItemKind::Bookmark(bookmark) = &mut kind {
        if let Some(title) = title.map(str::trim).filter(|title| !title.is_empty()) {
            bookmark.title = title.chars().take(MAX_TITLE_CHARS).collect();
        }
        if fetch_previews {
            // The item id is only the update's addressee: the preview is written into the card before it exists.
            match cards::link_preview(assets_dir, board, 0, bookmark) {
                Ok(update) => fill_preview(bookmark, update),
                Err(error) => warning = Some(format!("no preview for {}: {error}", bookmark.url)),
            }
        }
    }
    Ok(Made { item: TrayNewItem { kind, name: None, size: None, origin: None }, warning })
}

/// Writes a fetched preview into a link card; what the fetch didn't find stays.
fn fill_preview(bookmark: &mut Bookmark, update: BookmarkUpdate) {
    fc_core::patch::set(&mut bookmark.title, &update.title);
    fc_core::patch::set(&mut bookmark.description, &update.description);
    fc_core::patch::set(&mut bookmark.image, &update.image);
    fc_core::patch::set(&mut bookmark.favicon, &update.favicon);
}

/// A note of the selected text (Markdown when it is Markdown, else the text exactly), crediting its page.
fn text_item(text: &str, page_url: Option<&str>, page_title: Option<&str>) -> Result<Made, String> {
    if text.trim().is_empty() {
        return Err("the text is empty".to_owned());
    }
    let origin = page_url.map(page_origin).transpose()?;
    let name = page_title.map(str::trim).filter(|title| !title.is_empty()).map(str::to_owned);
    let item = TrayNewItem { kind: kind_for_text(text), name, size: None, origin };
    Ok(Made { item, warning: None })
}

/// An image card of the downloaded file, crediting `page_url` or, without one, the file's own address.
fn image_item(assets_dir: &Path, url: &str, page_url: Option<&str>) -> Result<Made, String> {
    // The page is checked before the download, so a bad one doesn't leave a file behind for nothing.
    let page_origin = page_url.map(page_origin).transpose()?;
    let (asset, file_origin) = cards::download_media(assets_dir, url.trim()).map_err(|error| error.to_string())?;
    let item = TrayNewItem {
        kind: ItemKind::Media { asset: asset.id.clone(), media: asset.kind },
        name: Some(asset.original_name.clone()),
        size: Some(card_size(&asset)),
        origin: Some(page_origin.unwrap_or(file_origin)),
    };
    Ok(Made { item, warning: None })
}

/// The credit for something taken from the page at `url`.
fn page_origin(url: &str) -> Result<Origin, String> {
    Origin::of_url(url).checked().map_err(|error| error.0)
}
