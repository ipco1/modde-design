//! `items_create` (DR16.5.2): a wall with its cards, a mood board of credited pictures, a mind map, one call and one
//! undo step. Besides every item kind, an entry can be a picture or a link fetched from the web.
//!
//! The core command ([`ItemsCreate`]) applies data and never touches the network. So the fetches happen here first,
//! several at a time and within a time budget, and the one command that follows carries everything: pictures
//! already stored in `assets/`, link cards with their preview written in, credits as `origin`. An entry that can't
//! be fetched is skipped with its reason and the rest is made; its place in the call's list is kept in `skipped`.
//! [`fetch`] does the fetching.

mod fetch;

use crate::Server;
use fc_core::assets;
use fc_core::command::{Command, Outcome, Skipped, SkippedPart};
use fc_core::gallery;
use fc_core::items::{ItemRef, ItemsCommand, ItemsCreate, NewItem, NewLayout, NewLink};
use fc_core::origin::Origin;
use fc_core::place::{self, Side};
use fc_core::{BoardId, ItemKind, V2, project, v2};
use fetch::{FETCH_BUDGET, Fetch, OUT_OF_TIME, WebItem, fetch_all, fetch_from_web};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::path::Path;

/// Entries of one call that come from the web. Each one is a download or a page fetch, so they are counted apart
/// from the 500 items a call may hold.
// ponytail: 40 is Storyflow's limit for one batch; with `FETCH_THREADS` at a time that is about seven rounds of
// downloads, which fits `FETCH_BUDGET`. Raise both together if a scenario needs more.
const MAX_WEB_ENTRIES: usize = 40;
/// How the core starts the refusal of a call that made nothing (`items/create.rs`).
const NOTHING_CREATED: &str = "nothing was created: ";

// ------------------------------------------------------------------ arguments

/// Adds many items to a board in one call, and the arrows between them: a wall with its cards, a mood board of
/// credited pictures, a mind map, a flow chart. One undo step. An item is any kind `item_create` takes (a note, a
/// wall, a to-do, a page, a table, a kanban, a swatch, a picture already in the project as `{"Media": {"asset":
/// "<file in assets/>", "media": "Image"}}`), or a picture or link fetched from the web, at most 40 per call:
/// `{"FromImageBank": {"image": "<id from image_bank_search>"}}` (credited to its author, source and licence) or
/// `{"FromUrl": {"url": "https://…"}}` (a picture address becomes an image card, a YouTube or Vimeo address a web
/// video, a Google Maps address a map, any other page a link card with its title, description and picture).
/// Items name themselves with a `key`, so later items can go into a wall made in the same call (`wall`) or sit
/// beside one (`near`, `side`), and `links` can join them. An item without `pos` or `wall` goes in the first free
/// spot beside the previous one, without overlapping anything. `layout` arranges the call's items afterwards:
/// `tree` for a mind map (give `center` the root), `flow` for a flow chart, `masonry` for pictures. A part that
/// fails (a download, a wrong key) is listed in `skipped` with its reason, counted in the call's own lists, and the
/// rest is made. The answer's `names` maps each key to its new id and `notes` says what could not be fetched.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
pub struct BatchCreate {
    pub board: BoardId,
    /// The items, created in this order (at most 500, and at most 40 from the web).
    pub items: Vec<BatchItem>,
    /// Arrows to draw once the items exist (at most 1000), between keys of this call or ids already on the board.
    #[serde(default)]
    pub links: Vec<NewLink>,
    /// Arrange the items of this call once they and their links exist.
    #[serde(default)]
    pub layout: Option<NewLayout>,
}

/// One item of `items_create`: what to make, and where.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
pub struct BatchItem {
    /// A name for this item within the call, used by later `wall`, `near`, `links` and `layout` entries, and
    /// returned in `names`. Each key once.
    #[serde(default)]
    pub key: Option<String>,
    /// What to make: an item kind such as `{"Note": {"text": "…"}}`, or a picture or link from the web.
    pub kind: BatchKind,
    /// Center of the item. Leave out to place it automatically (see `near`).
    #[serde(default)]
    pub pos: Option<V2>,
    /// Default depends on the kind (e.g. note 220×120, wall 288×120); a picture takes its own proportions.
    #[serde(default)]
    pub size: Option<V2>,
    #[serde(default)]
    pub name: Option<String>,
    /// Stack the item in this wall: an existing wall's id or the key of a wall made earlier in this call.
    #[serde(default)]
    pub wall: Option<ItemRef>,
    /// Position inside `wall` (0 = top). Default: end.
    #[serde(default)]
    pub index: Option<usize>,
    /// Without `pos` or `wall`: the item to place this one beside (an id, or the key of an earlier item).
    #[serde(default)]
    pub near: Option<ItemRef>,
    /// Which side of `near` (or of the previous placed item). Default: right.
    #[serde(default)]
    pub side: Side,
    /// Text under the item. Every kind has one.
    #[serde(default)]
    pub caption: Option<String>,
    /// Where the item's content came from. Not for an entry from the web, which takes its credit from the web.
    #[serde(default)]
    pub origin: Option<Origin>,
}

impl BatchItem {
    /// The core entry that makes `kind` with this entry's placement and details.
    fn with_kind(&self, kind: ItemKind) -> NewItem {
        NewItem {
            key: self.key.clone(),
            kind,
            pos: self.pos,
            size: self.size,
            name: self.name.clone(),
            wall: self.wall.clone(),
            index: self.index,
            near: self.near.clone(),
            side: self.side,
            caption: self.caption.clone(),
            origin: self.origin.clone(),
        }
    }
}

/// What an item of `items_create` is made of: any item kind, or a picture or link fetched from the web.
#[derive(Clone, Debug, JsonSchema)]
#[serde(untagged)]
#[expect(clippy::large_enum_variant, reason = "one per entry of a call, dropped when it ends; boxing buys nothing")]
pub enum BatchKind {
    Web(WebKind),
    Item(ItemKind),
}

/// A picture or link to fetch while the call runs.
#[derive(Clone, Debug, PartialEq, Deserialize, JsonSchema)]
pub enum WebKind {
    /// What `url_add` does with an address: a URL of a picture (png, jpg, gif, webp) becomes an image card that
    /// shows where it came from, a YouTube or Vimeo URL a web video, a Google Maps URL a map, and any other web page
    /// a link card with its title, description and picture. Only an address the user or a tool gave you.
    FromUrl { url: String },
    /// What `image_bank_add` does: a free image of the image bank, by the `id` `image_bank_search` gave, becomes an
    /// image card credited to its author, source and licence.
    FromImageBank { image: String },
}

impl WebKind {
    /// The names the two kinds go by in JSON, which tell them from an item kind before either is read.
    const NAMES: [&'static str; 2] = ["FromUrl", "FromImageBank"];
}

impl<'de> Deserialize<'de> for BatchKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        // Read as JSON first: told by its name, a kind that is wrong says what is wrong with it, where an untagged
        // enum would only say that it matched nothing.
        let value = Value::deserialize(deserializer)?;
        let names_a_web_kind = value
            .as_object()
            .is_some_and(|object| object.keys().any(|name| WebKind::NAMES.contains(&name.as_str())));
        if names_a_web_kind {
            return serde_json::from_value(value)
                .map(BatchKind::Web)
                .map_err(D::Error::custom);
        }
        serde_json::from_value(value)
            .map(BatchKind::Item)
            .map_err(D::Error::custom)
    }
}

// ------------------------------------------------------------------ the call

/// What the call makes of one entry, once what needs no network has been checked.
#[expect(clippy::large_enum_variant, reason = "at most 500 per call, dropped when it ends; boxing buys nothing")]
enum Step<'a> {
    /// A core entry, ready.
    Ready(NewItem),
    /// A picture or link to fetch.
    Fetch { entry: &'a BatchItem, web: &'a WebKind },
    /// Not made, and why.
    Refused(String),
}

pub fn run(server: &mut Server, args: BatchCreate) -> Result<Value, String> {
    run_with(server, args, &fetch_from_web)
}

fn run_with(server: &mut Server, args: BatchCreate, fetch: Fetch<'_>) -> Result<Value, String> {
    let web_count = args
        .items
        .iter()
        .filter(|entry| matches!(entry.kind, BatchKind::Web(_)))
        .count();
    if web_count > MAX_WEB_ENTRIES {
        let message =
            format!("one call fetches at most {MAX_WEB_ENTRIES} pictures and links; send the rest in another call");
        return Err(message);
    }
    if web_count > 0 {
        // Nothing is downloaded for a board that isn't there.
        server.board_doc(args.board)?;
    }
    let assets_dir = project::assets_dir(server.root());
    let steps = plan(&args.items, &assets_dir);
    let jobs: Vec<&WebKind> = steps
        .iter()
        .filter_map(|step| match step {
            Step::Fetch { web, .. } => Some(*web),
            Step::Ready(_) | Step::Refused(_) => None,
        })
        .collect();
    let fetched = fetch_all(&jobs, &assets_dir, fetch, FETCH_BUDGET);
    let made = assemble(&args.items, steps, fetched);
    let has_nothing_to_send = made.items.is_empty() && args.links.is_empty() && !args.items.is_empty();
    if has_nothing_to_send {
        return Err(format!("nothing was created: {}", describe_all(&made.skipped)));
    }
    let create = ItemsCreate {
        board: args.board,
        items: made.items,
        links: args.links,
        layout: args.layout,
    };
    let command = Command::Items(ItemsCommand::Create(create));
    let mut outcome = server
        .apply(command)
        .map_err(|error| refused_call(&error, &made.positions, &made.skipped))?;
    merge_skipped(&mut outcome, made.skipped, &made.positions);
    outcome.notes.extend(made.notes);
    crate::tools::to_json(outcome)
}

/// Decides, entry by entry, what needs the web and what can go to the core as it is. A picture already in the
/// project is checked to be there and sized from its file, so the card isn't a broken or distorted one.
fn plan<'a>(entries: &'a [BatchItem], assets_dir: &Path) -> Vec<Step<'a>> {
    entries.iter().map(|entry| plan_entry(entry, assets_dir)).collect()
}

fn plan_entry<'a>(entry: &'a BatchItem, assets_dir: &Path) -> Step<'a> {
    match &entry.kind {
        BatchKind::Item(ItemKind::Media { asset, media }) => match check_asset(assets_dir, asset) {
            Ok(pixels) => {
                let mut item = entry.with_kind(ItemKind::Media {
                    asset: asset.clone(),
                    media: *media,
                });
                item.size = item.size.or_else(|| Some(place::media_card_size(pixels, *media)));
                Step::Ready(item)
            }
            Err(reason) => Step::Refused(reason),
        },
        BatchKind::Item(kind) => Step::Ready(entry.with_kind(kind.clone())),
        BatchKind::Web(_) if entry.origin.is_some() => {
            Step::Refused("an entry from the web takes its credit from the web: leave out `origin`".to_owned())
        }
        BatchKind::Web(web) => Step::Fetch { entry, web },
    }
}

/// The pixel size of the picture `asset` names, if its file is in the project; an error saying what to do if not.
fn check_asset(assets_dir: &Path, asset: &str) -> Result<Option<V2>, String> {
    if !assets::is_asset_id(asset) {
        return Err(format!(
            "`{asset}` is not an asset id: use the file name media_import gave the picture"
        ));
    }
    if !assets::asset_path(assets_dir, asset).is_file() {
        return Err(format!(
            "asset `{asset}` is not in this project: add the file first (media_import)"
        ));
    }
    Ok(gallery::source_size(assets_dir, asset).map(|[width, height]| v2(width as f32, height as f32)))
}

// ------------------------------------------------------------------ putting it together

/// The core entries of a call, and what the call already knows went wrong.
struct Made {
    items: Vec<NewItem>,
    /// For each of `items`, its place in the call's own list (an entry that was skipped leaves a gap).
    positions: Vec<usize>,
    skipped: Vec<Skipped>,
    notes: Vec<String>,
}

/// Turns each step of `entries` into a core entry, using what the fetches found, and lists the entries that were
/// refused.
fn assemble(entries: &[BatchItem], steps: Vec<Step<'_>>, fetched: Vec<Result<WebItem, String>>) -> Made {
    let mut made = Made {
        items: Vec::new(),
        positions: Vec::new(),
        skipped: Vec::new(),
        notes: Vec::new(),
    };
    let mut results = fetched.into_iter();
    for (position, (entry, step)) in entries.iter().zip(steps).enumerate() {
        let made_entry = match step {
            Step::Ready(item) => Ok((item, None)),
            Step::Refused(reason) => Err(reason),
            Step::Fetch { entry, .. } => match results.next() {
                Some(Ok(web_item)) => Ok(from_web_item(entry, web_item)),
                Some(Err(reason)) => Err(reason),
                None => Err(OUT_OF_TIME.to_owned()),
            },
        };
        match made_entry {
            Ok((item, note)) => {
                made.items.push(item);
                made.positions.push(position);
                made.notes.extend(note.map(|note| format!("item {position}: {note}")));
            }
            Err(reason) => {
                let key = entry.key.clone();
                made.skipped.push(Skipped {
                    part: SkippedPart::Item,
                    index: position,
                    key,
                    reason,
                });
            }
        }
    }
    made
}

/// The core entry for a fetched picture or card, and the note about what could not be fetched.
fn from_web_item(entry: &BatchItem, web_item: WebItem) -> (NewItem, Option<String>) {
    match web_item {
        WebItem::Picture { asset, origin, name } => {
            let mut item = entry.with_kind(ItemKind::Media {
                asset: asset.id.clone(),
                media: asset.kind,
            });
            item.size = item.size.or_else(|| Some(asset.card_size()));
            item.name = item.name.or(Some(name));
            item.origin = Some(origin);
            (item, None)
        }
        WebItem::Card { kind, note } => (entry.with_kind(kind), note),
    }
}

/// `outcome.skipped` counts entries among the ones the core got; the agent counts them in its own list.
fn merge_skipped(outcome: &mut Outcome, own: Vec<Skipped>, positions: &[usize]) {
    for skipped in &mut outcome.skipped {
        if skipped.part == SkippedPart::Item {
            skipped.index = positions.get(skipped.index).copied().unwrap_or(skipped.index);
        }
    }
    outcome.skipped.extend(own);
    let order = |skipped: &Skipped| {
        let part = match skipped.part {
            SkippedPart::Item => 0,
            SkippedPart::Link => 1,
            SkippedPart::Layout => 2,
        };
        (part, skipped.index)
    };
    outcome.skipped.sort_by_key(order);
}

/// What went wrong with the entries the call refused, one `item N: reason` each.
fn describe_all(skipped: &[Skipped]) -> String {
    let pieces: Vec<String> = skipped
        .iter()
        .map(|part| format!("item {}: {}", part.index, part.reason))
        .collect();
    pieces.join("; ")
}

/// The core's refusal of a whole call ("nothing was created: item 0: …; link 1: …"), with its item numbers turned
/// back into places in the call's own list and the entries refused before it ran added.
fn refused_call(message: &str, positions: &[usize], own: &[Skipped]) -> String {
    let Some(reasons) = message.strip_prefix(NOTHING_CREATED) else {
        return message.to_owned();
    };
    let renumber = |piece: &str| -> String {
        let Some(rest) = piece.strip_prefix("item ") else {
            return piece.to_owned();
        };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let Some(original) = digits.parse::<usize>().ok().and_then(|index| positions.get(index)) else {
            return piece.to_owned();
        };
        format!("item {original}{}", &rest[digits.len()..])
    };
    let mut pieces: Vec<String> = reasons.split("; ").map(renumber).collect();
    if !own.is_empty() {
        pieces.push(describe_all(own));
    }
    format!("{NOTHING_CREATED}{}", pieces.join("; "))
}

#[cfg(test)]
mod tests;
