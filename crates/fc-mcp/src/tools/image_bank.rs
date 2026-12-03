//! The image bank (DR15.4): `image_bank_search` finds free images on Openverse (read-only), and `image_bank_add`
//! puts one on a board with its credit, like the image bank window in the app (toolbar More → "Image bank…").
//!
//! Adding is the same path as an image URL (`url_add`): fc-net downloads the picture into the project's assets,
//! then two ordinary commands place it (`item_create`) and credit it (`item_update` with `origin`), so it undoes
//! with the agent's turn. The download can't live inside a `Command`, because applying a command never touches
//! the network (code-style §8.2). The credit is read again from Openverse by the image's id, so an agent can't
//! attach a made-up author or licence to a picture.

use super::{Desc, Tool, parse};
use crate::Server;
use crate::media::card_size;
use fc_core::command::{Command, ItemCreate, ItemUpdate};
use fc_core::{BoardId, Id, ItemKind, V2, project};
use fc_net::image_bank::{self, BankFilters, BankImage, Orientation};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Searches the built-in image bank for free images (Creative Commons and public domain, through Openverse), like
/// typing in the image bank window. Returns one page of up to 20 images, each with its id, title, picture and
/// thumbnail URLs, author, source and licence. `commercial_use` and `orientation` filter like the window's. Add one
/// to a board with `image_bank_add`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageBankSearch {
    /// What to look for, in any language Openverse indexes ("haunted house", "fog lighthouse"). At most 200
    /// characters.
    pub query: String,
    /// Page of results, 1 to 12. Default 1.
    #[serde(default = "first_page")]
    pub page: u32,
    /// Only images whose licence allows commercial use (no NonCommercial term), like the window's "Commercial use"
    /// box. Default false.
    #[serde(default)]
    pub commercial_use: bool,
    /// Only pictures of this shape, like the window's shape buttons. Default: any shape.
    #[serde(default)]
    pub orientation: Option<BankOrientation>,
}

/// The shape of a picture, for image_bank_search.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BankOrientation {
    /// Wider than tall.
    Landscape,
    /// Taller than wide.
    Portrait,
    /// About as wide as tall.
    Square,
}

impl From<BankOrientation> for Orientation {
    fn from(orientation: BankOrientation) -> Orientation {
        match orientation {
            BankOrientation::Landscape => Orientation::Landscape,
            BankOrientation::Portrait => Orientation::Portrait,
            BankOrientation::Square => Orientation::Square,
        }
    }
}

fn first_page() -> u32 {
    1
}

/// Adds an image from the image bank to a board, like clicking a result in the image bank window: the picture is
/// downloaded into the project, placed as an image card and credited (author, source, licence, and the picture's
/// page as the card's origin).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageBankAdd {
    pub board: BoardId,
    /// The image's `id` from `image_bank_search`.
    pub image: String,
    /// Center of the new card. Default: right of the existing content.
    #[serde(default)]
    pub at: Option<V2>,
    /// Stack the new card in this wall (then `at` is ignored).
    #[serde(default)]
    pub wall: Option<Id>,
    /// Position inside `wall` (0 = top). Default: end.
    #[serde(default)]
    pub index: Option<usize>,
}

/// What `image_bank_add` made.
#[derive(Serialize)]
struct BankAdded {
    items: Vec<Id>,
    /// The credit line the card shows ("Ana · Flickr via Openverse · CC BY 2.0").
    attribution: String,
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "image_bank_search",
            desc: Desc::Schema("Searches the built-in image bank for free images."),
            schema: || schemars::schema_for!(ImageBankSearch),
            run: |_server, args| search(parse::<ImageBankSearch>(args)?),
        },
        Tool {
            name: "image_bank_add",
            desc: Desc::Schema("Adds an image from the image bank to a board, with its credit."),
            schema: || schemars::schema_for!(ImageBankAdd),
            run: |server, args| add(server, parse::<ImageBankAdd>(args)?),
        },
    ]
}

fn search(args: ImageBankSearch) -> Result<Value, String> {
    let filters = BankFilters { commercial_use: args.commercial_use, orientation: args.orientation.map(Orientation::from) };
    let page = image_bank::search(&args.query, &filters, args.page).map_err(|error| error.to_string())?;
    super::to_json(page)
}

fn add(server: &mut Server, args: ImageBankAdd) -> Result<Value, String> {
    // Check the target first, so a bad board doesn't download anything for nothing.
    server.board_doc(args.board)?;
    let image = image_bank::image(&args.image).map_err(|error| error.to_string())?;
    let item = place(server, &args, &image)?;
    super::to_json(BankAdded { items: vec![item], attribution: image.origin().attribution() })
}

fn place(server: &mut Server, args: &ImageBankAdd, image: &BankImage) -> Result<Id, String> {
    let assets_dir = project::assets_dir(server.root());
    let (asset, origin) = image_bank::download(&assets_dir, image).map_err(|error| error.to_string())?;
    let name = if image.title.is_empty() { asset.original_name.clone() } else { image.title.clone() };
    let create = ItemCreate {
        board: args.board,
        kind: ItemKind::Media { asset: asset.id.clone(), media: asset.kind },
        pos: if args.wall.is_some() { None } else { args.at },
        size: Some(card_size(&asset)),
        name: Some(name),
        wall: args.wall,
        index: args.index,
    };
    let outcome = server.apply(Command::ItemCreate(create))?;
    let item = outcome.items.first().copied().ok_or("the card wasn't created")?;
    let credit = ItemUpdate { board: args.board, item, origin: Some(Some(origin)), ..Default::default() };
    server.apply(Command::ItemUpdate(credit))?;
    Ok(item)
}
