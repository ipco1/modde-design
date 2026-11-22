//! Tools for font cards (DR5.12): edit a card, add a font file to the project, list the installed fonts.
//!
//! A font card shows a project font; create one with `project_font_create` (a system or library font) or
//! `font_import` (a font file), then `item_create` with `{"Font": {"font": <id>}}`.

use super::{Desc, Tool, kind_tool, parse, to_json};
use crate::Server;
use crate::media::expand_tilde;
use fc_core::command::{Command, ItemCreate};
use fc_core::kinds::font::{self, FontSample, FontSampleUpdate};
use fc_core::kinds::FontCommand;
use fc_core::project_info::{FontSource, ProjectCommand, ProjectFontCreate};
use fc_core::{BoardId, ItemKind, V2, project};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Families `font_system_list` returns when the call gives no `limit`.
const DEFAULT_LIST_LIMIT: usize = 50;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("font_update", Font, FontCommand::Update, FontSampleUpdate),
        Tool {
            name: "font_import",
            desc: Desc::Hand(
                "Adds a font file (TTF, OTF or TTC) to the project and puts a font card for it on a board, like \
                 choosing \"Upload font…\" in the canvas menu. The file is copied into the project's assets; its \
                 family and weight are read from the file. Returns the new font in `fonts` and the card in `items`.",
            ),
            schema: || schemars::schema_for!(FontImport),
            run: |server, args| {
                let args = parse::<FontImport>(args)?;
                font_import(server, &args).and_then(to_json)
            },
        },
        Tool {
            name: "font_system_list",
            desc: Desc::Hand(
                "Lists the font families installed on this computer with their weights, like the font card's \
                 \"Add a system font\" search. Pass a family to `project_font_create` with `source: {\"type\": \
                 \"system\"}` to use it.",
            ),
            schema: || schemars::schema_for!(SystemFontList),
            run: |_server, args| {
                let args = parse::<SystemFontList>(args)?;
                to_json(serde_json::json!({ "families": system_fonts(&args) }))
            },
        },
    ]
}

/// MCP tool name of a font command.
pub(super) fn tool_name(cmd: &FontCommand) -> &'static str {
    match cmd {
        FontCommand::Update(_) => "font_update",
    }
}

/// Arguments of `font_import`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FontImport {
    pub board: BoardId,
    /// `{"path": "/abs/font.ttf"}` or `{"base64": "...", "name": "font.ttf"}`.
    pub file: FontFile,
    /// Center of the new card. Default: right of the existing content.
    #[serde(default)]
    pub at: Option<V2>,
    /// Text the card writes in the font. Default: a pangram.
    #[serde(default)]
    pub sample: Option<String>,
}

/// A font file on this machine, or its bytes as base64.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum FontFile {
    Path {
        /// Path of a TTF, OTF or TTC file (absolute or `~/…`).
        path: String,
    },
    Bytes {
        /// File content as base64 (a `data:` URL is accepted too).
        base64: String,
        /// Original file name.
        name: String,
    },
}

/// What `font_import` created.
#[derive(Serialize)]
struct Imported {
    fonts: Vec<fc_core::ids::FontId>,
    items: Vec<fc_core::Id>,
    family: String,
    weight: u16,
}

fn font_import(server: &mut Server, args: &FontImport) -> Result<Imported, String> {
    let bytes = match &args.file {
        FontFile::Path { path } => std::fs::read(expand_tilde(path)).map_err(|e| format!("{path}: {e}"))?,
        FontFile::Bytes { base64, .. } => crate::base64::decode(base64)?,
    };
    let (family, weight) = family_and_weight(&bytes).ok_or("the file has no readable font family name")?;
    // Check the board first, so a bad call doesn't leave a copied file behind for nothing.
    server.board_doc(args.board)?;
    let asset = font::import_font_bytes(&project::assets_dir(server.root()), &bytes).map_err(|e| e.to_string())?;
    let create = ProjectFontCreate {
        project: args.board,
        family: family.clone(),
        source: FontSource::Uploaded { asset },
        weights: vec![weight],
    };
    let fonts = server.apply(Command::Project(ProjectCommand::FontCreate(create)))?.fonts;
    let font = *fonts.first().ok_or("the app did not return the new font")?;
    let sample = FontSample { font, sample: args.sample.clone().unwrap_or_default(), weights: Vec::new() };
    let card = ItemCreate {
        board: args.board,
        kind: ItemKind::Font(sample),
        pos: args.at,
        size: None,
        name: Some(family.clone()),
        wall: None,
        index: None,
    };
    let items = server.apply(Command::ItemCreate(card))?.items;
    Ok(Imported { fonts, items, family, weight })
}

/// The family name and weight of the first face in a font file, read from its name and OS/2 tables.
pub fn family_and_weight(bytes: &[u8]) -> Option<(String, u16)> {
    let mut database = fontdb::Database::new();
    database.load_font_data(bytes.to_vec());
    let face = database.faces().next()?;
    let family = face.families.first()?.0.trim().to_owned();
    if family.is_empty() {
        return None;
    }
    Some((family, face.weight.0))
}

/// Arguments of `font_system_list`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SystemFontList {
    /// Only families whose name contains this (case-insensitive).
    #[serde(default)]
    pub query: Option<String>,
    /// At most this many families, alphabetical. Default 50.
    #[serde(default)]
    pub limit: Option<usize>,
}

/// An installed font family and the weights it has.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SystemFamily {
    pub family: String,
    pub weights: Vec<u16>,
}

fn system_fonts(args: &SystemFontList) -> Vec<SystemFamily> {
    let mut database = fontdb::Database::new();
    database.load_system_fonts();
    let query = args.query.as_deref().unwrap_or("").to_lowercase();
    let mut families: BTreeMap<String, Vec<u16>> = BTreeMap::new();
    for face in database.faces() {
        let Some((family, _)) = face.families.first() else { continue };
        if !family.to_lowercase().contains(&query) {
            continue;
        }
        families.entry(family.clone()).or_default().push(face.weight.0);
    }
    let limit = args.limit.unwrap_or(DEFAULT_LIST_LIMIT);
    families
        .into_iter()
        .take(limit)
        .map(|(family, mut weights)| {
            weights.sort_unstable();
            weights.dedup();
            SystemFamily { family, weights }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTER: &[u8] = include_bytes!("../../../fc-app/assets/fonts/Inter-SemiBold.ttf");

    #[test]
    fn a_font_file_gives_its_family_and_weight() {
        assert_eq!(family_and_weight(INTER), Some(("Inter".to_owned(), 600)));
        assert_eq!(family_and_weight(b"not a font"), None);
    }
}
