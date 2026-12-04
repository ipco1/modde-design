//! Tools for several items at once (`Command::Items`): creating many in one call, locking, copy and paste, pasting text and styles, synced
//! copies. `items_copy` is the read half of copy and paste: it returns the clip that `items_paste` takes.

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::items::clip::design::DesignPaste;
use fc_core::items::clip::design::properties::{PasteProperties, PropertyClip};
use crate::Server;
use crate::media::{MediaFile, MediaImport};
use fc_core::command::{self, Command, ItemCreate};
use fc_core::items::{
    Clip, ItemsCommand, ItemsCreate, ItemsLock, ItemsPaste, ItemsPasteStyle, ItemsPasteText, ItemsSync, ItemsSyncedCopy,
    ItemsUnsync,
};
use fc_core::place::{self, Side};
use fc_core::{BoardId, Id};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

/// What `item_create` adds to the command's own fields: place the item beside another one.
#[derive(Deserialize)]
struct Placement {
    #[serde(default)]
    near: Option<Id>,
    #[serde(default)]
    side: Option<Side>,
}

/// The sentence `item_create` adds to its description.
const NEAR_DESCRIPTION: &str = "Without `pos` the item goes right of the board's content; with `near` it goes \
    beside that item, in the first free spot (like Create next), and `items_create` places many items at once.";

/// The schema of `item_create`: the command's, plus `near` and `side`. They are not fields of the command (every
/// card creation in the app builds one by hand), so they are added to the schema and read apart.
pub(super) fn item_create_schema() -> schemars::Schema {
    let mut schema = serde_json::to_value(schemars::schema_for!(ItemCreate)).unwrap_or_default();
    let near = json!({
        "type": ["integer", "null"],
        "description": "Place the item beside this item, on `side`, in the first free spot (instead of `pos`). \
                        Not for an item going into a `wall`."
    });
    let side = json!({
        "type": ["string", "null"],
        "enum": ["right", "below", "left", "above", null],
        "description": "Which side of `near`: `right` (default), `below`, `left` or `above`."
    });
    if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        properties.insert("near".to_owned(), near);
        properties.insert("side".to_owned(), side);
    }
    if let Some(description) = schema.get("description").and_then(Value::as_str).map(str::to_owned) {
        schema["description"] = json!(format!("{description} {NEAR_DESCRIPTION}"));
    }
    serde_json::from_value(schema).unwrap_or_else(|_| schemars::schema_for!(ItemCreate))
}

/// `item_create`: one item, placed beside another when `near` is given.
pub(super) fn item_create(server: &mut Server, args: Value) -> Result<Value, String> {
    let placement = parse::<Placement>(args.clone())?;
    let mut create = parse::<ItemCreate>(args)?;
    match (placement.near, placement.side) {
        (None, Some(_)) => return Err("`side` says which side of `near`; pass `near` too".into()),
        (None, None) => {}
        (Some(near), side) => {
            if create.pos.is_some() || create.wall.is_some() {
                return Err("`near` places the item on the canvas by itself: don't pass `pos` or `wall` with it".into());
            }
            create.pos = Some(spot_near(server, &create, near, side.unwrap_or_default())?);
        }
    }
    server.apply(Command::ItemCreate(create)).and_then(to_json)
}
/// The centre of the first free spot for `create` beside the item `near`. The size is the one asked for, or the
/// kind's default.
// ponytail: a card that takes its size from its picture (media) can end up a different size than the default
// measured here, and may then touch its neighbour; ask for a `size` when that matters.
fn spot_near(server: &mut Server, create: &ItemCreate, near: Id, side: Side) -> Result<fc_core::V2, String> {
    let (doc, _) = server.board_doc(create.board)?;
    let Some(reference) = doc.item(near) else {
        return Err(format!("item {near} does not exist on board {}", create.board));
    };
    let size = create.size.unwrap_or_else(|| command::default_size(&create.kind));
    if !(size.x.is_finite() && size.y.is_finite() && size.x > 0.0 && size.y > 0.0) {
        return Err("size must be positive".into());
    }
    Ok(place::free_spot_near(&doc, doc.transform_at(reference, 0.0).aabb(), size, side))
}

/// Arguments of `items_copy`.
#[derive(Deserialize, JsonSchema)]
struct CopyArgs {
    board: BoardId,
    items: Vec<Id>,
}

#[derive(Deserialize, JsonSchema)]
struct CopyProperties {
    board: BoardId,
    item: Id,
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("items_create", Items, ItemsCommand::Create, ItemsCreate),
        kind_tool!("items_lock", Items, ItemsCommand::Lock, ItemsLock),
        Tool {
            name: "items_copy",
            desc: Desc::Hand(
                "Copies items like Ctrl+C: returns a clip with the items, the cards of copied walls, the drawings \
                 stuck to them and the links between them. Pass it to `items_paste` to paste them on any board; for \
                 a cut, call `items_delete` after copying. Board cards are left out. Changes nothing.",
            ),
            schema: || schemars::schema_for!(CopyArgs),
            run: |server, args| {
                let args = parse::<CopyArgs>(args)?;
                let (doc, _) = server.board_doc(args.board)?;
                if let Some(missing) = args.items.iter().find(|id| doc.item(**id).is_none()) {
                    return Err(format!("item {missing} does not exist on board {}", args.board));
                }
                to_json(Clip::copy(&doc, &args.items))
            },
        },
        kind_tool!("items_paste", Items, ItemsCommand::Paste, ItemsPaste),
        Tool {
            name: "items_paste_text",
            desc: Desc::Hand(
                "Pastes text copied in another app, like Ctrl+V: a Google Maps link becomes a map card, any other web \
                 link a link card, Markdown a formatted note and other text a note with exactly that text. SVG markup \
                 (text that is an `<svg>` document) becomes an SVG image card, sanitised, the same card an imported \
                 .svg file makes; on a design space, pasted SVG or HTML becomes editable layers (see design_import). Answers the new item ids in `items`.",
            ),
            schema: || schemars::schema_for!(ItemsPasteText),
            run: |server, args| {
                let paste = parse::<ItemsPasteText>(args)?;
                // On a design space, pasted SVG or HTML becomes layers (I7.3); on a Draft board SVG stays a card.
                let is_layers = fc_core::import_layers::sniff_paste(&paste.text).is_some();
                if is_layers && super::design_import_layers::is_design_board(server, paste.board) {
                    return super::design_import_layers::paste_as_layers(server, paste.board, &paste.text, paste.at);
                }
                match fc_core::svg::pasted_svg(&paste.text) {
                    Some(markup) => paste_svg(server, &paste, markup),
                    None => server.apply(Command::Items(ItemsCommand::PasteText(paste))).and_then(to_json),
                }
            },
        },
        kind_tool!("items_paste_style", Items, ItemsCommand::PasteStyle, ItemsPasteStyle),
        kind_tool!("items_design_paste", Items, ItemsCommand::DesignPaste, DesignPaste),
        kind_tool!("items_paste_properties", Items, ItemsCommand::PasteProperties, PasteProperties),
        Tool {
            name: "items_copy_properties",
            desc: Desc::Hand("Copy a Design layer's properties as a payload for items_paste_properties. No OS clipboard access."),
            schema: || schemars::schema_for!(CopyProperties),
            run: |server, args| {
                let args = parse::<CopyProperties>(args)?;
                let (doc, _) = server.board_doc(args.board)?;
                to_json(PropertyClip::copy(&doc, args.item).map_err(|error| error.to_string())?)
            },
        },
        kind_tool!("items_synced_copy", Items, ItemsCommand::SyncedCopy, ItemsSyncedCopy),
        kind_tool!("items_unsync", Items, ItemsCommand::Unsync, ItemsUnsync),
        kind_tool!("items_sync", Items, ItemsCommand::Sync, ItemsSync),
    ]
}

/// Pasted SVG markup goes through `media_import`, so it is sanitised and stored exactly as an SVG file is.
fn paste_svg(server: &mut Server, paste: &ItemsPasteText, markup: &str) -> Result<serde_json::Value, String> {
    let file = MediaFile::Bytes {
        base64: crate::base64::encode(markup.as_bytes()),
        name: PASTED_SVG_NAME.to_owned(),
        ext: Some("svg".to_owned()),
    };
    let import = MediaImport { board: paste.board, files: vec![file], at: paste.at, wall: None, index: None };
    let answer = crate::media::run(server, import)?;
    Ok(serde_json::json!({ "items": answer["items"] }))
}

/// The name of the card a pasted SVG makes.
const PASTED_SVG_NAME: &str = "Pasted SVG.svg";

/// MCP tool name of an items command.
pub(super) fn tool_name(cmd: &ItemsCommand) -> &'static str {
    match cmd {
        ItemsCommand::Create(_) => "items_create",
        ItemsCommand::Lock(_) => "items_lock",
        ItemsCommand::Paste(_) => "items_paste",
        ItemsCommand::PasteText(_) => "items_paste_text",
        ItemsCommand::PasteStyle(_) => "items_paste_style",
        ItemsCommand::DesignPaste(_) => "items_design_paste",
        ItemsCommand::PasteProperties(_) => "items_paste_properties",
        ItemsCommand::SyncedCopy(_) => "items_synced_copy",
        ItemsCommand::Unsync(_) => "items_unsync",
        ItemsCommand::Sync(_) => "items_sync",
    }
}
