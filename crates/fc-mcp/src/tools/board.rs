//! Tools for a board as a whole (`Command::Board`): its settings, moving items to another board, duplicating it,
//! plus `board_info` (what its card shows) and `board_icon_upload` (an image as its icon).

use super::{Desc, Tool, kind_tool, parse, to_json};
use crate::Server;
use crate::media::{MediaFile, expand_tilde};
use fc_core::assets::{self, AssetError, ImportedAsset};
use fc_core::board::{BoardCommand, BoardDuplicate, BoardMoveItems};
use fc_core::board_icon::IconChoices;
use fc_core::board_info::BoardInfo;
use fc_core::board_settings::{BoardUpdate, CardIcon};
use fc_core::command::Command;
use fc_core::query::{self, BoardView};
use fc_core::remote::Request;
use fc_core::{BoardId, MediaKind, project};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("board_update", Board, BoardCommand::Update, BoardUpdate),
        kind_tool!("board_move_items", Board, BoardCommand::MoveItems, BoardMoveItems),
        kind_tool!("board_card_remove", Board, BoardCommand::CardRemove, fc_core::space_card::BoardCardRemove),
        kind_tool!("board_copy_items", Board, BoardCommand::CopyItems, fc_core::space_card::BoardCopyItems),
        kind_tool!("board_duplicate", Board, BoardCommand::Duplicate, BoardDuplicate),
        Tool {
            name: "board_info",
            desc: Desc::Hand(
                "Reads what a board's card and breadcrumb show: its name, the icon shown (an automatic icon is \
                 already picked from the name), its colour, a summary of what it holds by sort (\"1 board, 7 cards, \
                 1 doc\") and its stable link (fc://board/<id>/<slug>).",
            ),
            schema: || schemars::schema_for!(BoardInfoArgs),
            run: |s, args| board_info(s, parse::<BoardInfoArgs>(args)?.board),
        },
        Tool {
            name: "board_icon_suggest",
            desc: Desc::Schema("Lists the icons the board's icon picker offers."),
            schema: || schemars::schema_for!(BoardIconSuggest),
            run: |s, args| icon_suggest(s, parse::<BoardIconSuggest>(args)?),
        },
        Tool {
            name: "board_icon_upload",
            desc: Desc::Schema("Uses an image as a board's icon."),
            schema: || schemars::schema_for!(BoardIconUpload),
            run: |s, args| icon_upload(s, parse::<BoardIconUpload>(args)?),
        },
    ]
}

/// MCP tool name of a board command.
pub(super) fn tool_name(cmd: &BoardCommand) -> &'static str {
    match cmd {
        BoardCommand::Update(_) => "board_update",
        BoardCommand::MoveItems(_) => "board_move_items",
        BoardCommand::Duplicate(_) => "board_duplicate",
        BoardCommand::CardRemove(_) => "board_card_remove",
        BoardCommand::CopyItems(_) => "board_copy_items",
    }
}

/// Uses an image as a board's icon, like "Upload image" in the board's icon picker. The image is copied into the
/// project's assets; the icon shows it cropped to a square. Returns the new asset's id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardIconUpload {
    pub board: BoardId,
    /// `{"path": "/abs/icon.png"}` or `{"base64": "...", "name": "icon.png"}`. Images and GIFs only.
    pub file: MediaFile,
}

/// Lists what the board's icon picker offers: icons suggested by the board's name (the first is the automatic
/// icon), icons for each word of the name, letters and numbers from the name, and the results of a free search.
/// Set one with `board_update` (`icon: {"type": "library", "name": ...}` or `{"type": "initials", "text": ...}`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardIconSuggest {
    pub board: BoardId,
    /// Words to search the icon library for, like the picker's search field.
    #[serde(default)]
    pub search: String,
}

#[derive(Serialize)]
struct Uploaded {
    asset: String,
}

/// Reads what a board's card and breadcrumb show: its name, icon, colour, a summary of what it holds and its
/// stable link.
#[derive(Deserialize, JsonSchema)]
struct BoardInfoArgs {
    board: BoardId,
}

/// `board_info`: one board read (live from the app, or from disk), summarised.
fn board_info(server: &mut Server, board: BoardId) -> Result<Value, String> {
    let view = server.query(&Request::Read { board }, |ws| {
        query::board_read(ws, board).ok_or_else(|| format!("board {board} does not exist")).and_then(to_json)
    })?;
    let view: BoardView = serde_json::from_value(view).map_err(|e| format!("unexpected board read: {e}"))?;
    to_json(BoardInfo::of(&view))
}

/// `board_icon_suggest`: the picker's lists for the board's current name.
fn icon_suggest(server: &mut Server, request: BoardIconSuggest) -> Result<Value, String> {
    let board = request.board;
    let view = server.query(&Request::Read { board }, |ws| {
        query::board_read(ws, board).ok_or_else(|| format!("board {board} does not exist")).and_then(to_json)
    })?;
    let view: BoardView = serde_json::from_value(view).map_err(|e| format!("unexpected board read: {e}"))?;
    to_json(IconChoices::of(&view.name, &request.search))
}

fn icon_upload(server: &mut Server, upload: BoardIconUpload) -> Result<Value, String> {
    // Check the board first, so a bad id doesn't leave a copied file behind for nothing.
    server.query(&Request::Read { board: upload.board }, |ws| match ws.board(upload.board) {
        Some(_) => Ok(Value::Null),
        None => Err(format!("board {} does not exist", upload.board)),
    })?;
    let assets_dir = project::assets_dir(server.root());
    let imported = import(&assets_dir, &upload.file)?;
    if imported.kind == MediaKind::Video {
        return Err("a board icon must be an image or a GIF, not a video".into());
    }
    let icon = CardIcon::Image { asset: imported.id.clone() };
    let update = BoardUpdate { board: upload.board, icon: Some(icon), ..Default::default() };
    server.apply(Command::Board(BoardCommand::Update(update)))?;
    to_json(Uploaded { asset: imported.id })
}

fn import(assets_dir: &std::path::Path, file: &MediaFile) -> Result<ImportedAsset, String> {
    let imported = match file {
        MediaFile::Path { path } => assets::import_file(assets_dir, &expand_tilde(path)),
        MediaFile::Bytes { base64, name, ext } => {
            let bytes = crate::base64::decode(base64)?;
            let from_name = std::path::Path::new(name).extension().map(|e| e.to_string_lossy().into_owned());
            let hint = ext.clone().or(from_name).unwrap_or_default();
            assets::import_bytes(assets_dir, &bytes, &hint, name)
        }
        MediaFile::Url { url } => {
            let (asset, _origin) = fc_net::cards::download_media(assets_dir, url.trim()).map_err(|e| e.to_string())?;
            return Ok(asset);
        }
    };
    imported.map_err(|error| match error {
        AssetError::Unsupported(_) => "not an image or a GIF".to_owned(),
        AssetError::Io(error) => error.to_string(),
        too_large @ AssetError::TooLarge { .. } => too_large.to_string(),
    })
}
