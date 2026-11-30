//! Tools for fonts: find one (`font_search`: the project's, the installed ones and every Google Fonts family),
//! copy one into the project (`project_font_embed`), and font cards (DR5.12): edit a card, add a font file to the
//! project, list the installed fonts.
//!
//! A font card shows a project font; create one with `project_font_create` (a system or library font) or
//! `font_import` (a font file), then `item_create` with `{"Font": {"font": <id>}}`. Text in Design needs none of
//! that: naming a family in `design_apply` or `item_style` downloads and copies it (`crate::fonts`).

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
use fc_core::project_info::FontFace;
use fc_fonts::catalogue::Category;
use fc_fonts::obtain::Carried;
use fc_fonts::search::{FontMatch, Section};
use fc_fonts::Style;

/// Families `font_system_list` returns when the call gives no `limit`.
const DEFAULT_LIST_LIMIT: usize = 50;
/// Families `font_search` returns when the call gives no `limit`, and at most.
const DEFAULT_SEARCH_LIMIT: usize = 30;
const MAX_SEARCH_LIMIT: usize = 200;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "font_search",
            desc: Desc::Hand(
                "Finds font families by name, like the search box of Design's font picker: the project's fonts, \
                 the ones installed on this computer and every Google Fonts family (about 1 960, no key needed), \
                 each listed once in that order with its category, styles and licence. Filter by `category` \
                 (sans, serif, display, handwriting, mono) or `section`. Any family found can go straight into \
                 `font_family` of `design_apply`, `item_style` or a text style: the server downloads it on first \
                 use and copies it into the project.",
            ),
            schema: || schemars::schema_for!(FontSearch),
            run: |server, args| {
                let args = parse::<FontSearch>(args)?;
                font_search(server, &args).and_then(to_json)
            },
        },
        Tool {
            name: "project_font_embed",
            desc: Desc::Hand(
                "Copies a font's files into the project so its text draws, renders and exports the same on any \
                 computer, like picking a font in Design's font picker. A Google Fonts family is downloaded (once, \
                 into the user's cache); an installed family is copied when its licence bits allow it, else the \
                 project only names it and the answer says why. `styles` default to the ones the board's text uses \
                 (else regular). Naming a family in `design_apply` or `item_style` does this on its own. Returns \
                 the project font in `fonts` and its copied `faces`.",
            ),
            schema: || schemars::schema_for!(FontEmbedArgs),
            run: |server, args| {
                let args = parse::<FontEmbedArgs>(args)?;
                font_embed(server, &args).and_then(to_json)
            },
        },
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
                 \"system\"}` to use it. `font_search` also finds Google Fonts.",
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
    /// It has italic faces too.
    pub has_italic: bool,
}

fn system_fonts(args: &SystemFontList) -> Vec<SystemFamily> {
    let query = args.query.as_deref().unwrap_or("").to_lowercase();
    let limit = args.limit.unwrap_or(DEFAULT_LIST_LIMIT);
    fc_fonts::installed::families()
        .iter()
        .filter(|family| family.family.to_lowercase().contains(&query))
        .take(limit)
        .map(|family| {
            let mut weights: Vec<u16> = family.styles.iter().map(|style| style.weight).collect();
            weights.sort_unstable();
            weights.dedup();
            let has_italic = family.styles.iter().any(|style| style.is_italic);
            SystemFamily { family: family.family.clone(), weights, has_italic }
        })
        .collect()
}

/// Arguments of `font_search`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FontSearch {
    /// Part of the family name, ignoring case. Default: every family.
    #[serde(default)]
    pub query: Option<String>,
    /// Only this kind of family. Installed families that aren't on Google Fonts have no category.
    #[serde(default)]
    pub category: Option<Category>,
    /// Only the project's fonts, the installed ones or Google Fonts.
    #[serde(default)]
    pub section: Option<Section>,
    /// Lists the fonts of this board's project too, first.
    #[serde(default)]
    pub board: Option<BoardId>,
    /// At most this many families (default 30, at most 200).
    #[serde(default)]
    pub limit: Option<usize>,
}

/// What `font_search` found.
#[derive(Serialize)]
struct FontsFound {
    families: Vec<FontMatch>,
    /// How many families each section has in all, before the query.
    installed_families: usize,
    google_fonts_families: usize,
    project_fonts: usize,
    /// Where downloaded Google Fonts files are kept on this computer.
    #[serde(skip_serializing_if = "Option::is_none")]
    download_cache: Option<String>,
}

fn font_search(server: &mut Server, args: &FontSearch) -> Result<FontsFound, String> {
    // At most once a day, a newer list of Google families replaces the built-in one for later searches.
    fc_fonts::catalogue::refresh_in_background(|| {});
    let project_fonts = match args.board {
        Some(board) => crate::fonts::board_view(server, board)?.project.fonts,
        None => Vec::new(),
    };
    let limit = args.limit.unwrap_or(DEFAULT_SEARCH_LIMIT).clamp(1, MAX_SEARCH_LIMIT);
    let query = fc_fonts::search::Query {
        text: args.query.as_deref().unwrap_or(""),
        category: args.category,
        section: args.section,
        limit,
    };
    let installed = fc_fonts::installed::families();
    let catalogue = fc_fonts::catalogue::catalogue();
    let families = fc_fonts::search::search(&query, &project_fonts, installed, &catalogue);
    Ok(FontsFound {
        families,
        installed_families: installed.len(),
        google_fonts_families: catalogue.len(),
        project_fonts: project_fonts.len(),
        download_cache: fc_fonts::google::cache_folder().map(|folder| folder.display().to_string()),
    })
}

/// Arguments of `project_font_embed`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FontEmbedArgs {
    /// The project, or any board inside it.
    pub board: BoardId,
    /// Such as "Playfair Display": a Google Fonts family or one installed here (`font_search`).
    pub family: String,
    /// The styles to copy, such as `[{"weight": 400}, {"weight": 700, "is_italic": true}]`; each becomes the
    /// nearest style the family has. Default: the styles the board's text uses in this family, else regular.
    #[serde(default)]
    pub styles: Vec<Style>,
}

/// What `project_font_embed` did.
#[derive(Serialize)]
struct FontEmbedded {
    /// The project font, when the files were copied.
    fonts: Vec<fc_core::ids::FontId>,
    family: String,
    copied: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    faces: Vec<FontFace>,
    /// Why the project only names the font, when it wasn't copied.
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

fn font_embed(server: &mut Server, args: &FontEmbedArgs) -> Result<FontEmbedded, String> {
    let family = fc_core::typeface::check_family(&args.family)
        .map_err(|error| error.to_string())?
        .ok_or("give the family to copy, such as \"Playfair Display\"")?;
    if args.styles.len() > fc_core::project_info::MAX_FONT_FACES {
        return Err(format!("copy at most {} styles at once", fc_core::project_info::MAX_FONT_FACES));
    }
    // Check the board first, so a bad call downloads and copies nothing.
    let view = crate::fonts::board_view(server, args.board)?;
    let styles = if args.styles.is_empty() { styles_used(&view, &family) } else { args.styles.clone() };
    let assets_dir = project::assets_dir(server.root());
    match fc_fonts::obtain::carry(&assets_dir, args.board, &family, &styles)? {
        Carried::Copied(embed) => {
            let faces = embed.faces.clone();
            let family = embed.family.clone();
            let fonts = server.apply(Command::Project(ProjectCommand::FontEmbed(embed)))?.fonts;
            Ok(FontEmbedded { fonts, family, copied: true, faces, reason: None })
        }
        Carried::Named { family, reason } => {
            Ok(FontEmbedded { fonts: Vec::new(), family, copied: false, faces: Vec::new(), reason: Some(reason) })
        }
    }
}

/// The styles the board's text and the project's text styles use in `family`, else regular.
fn styles_used(view: &fc_core::query::BoardView, family: &str) -> Vec<Style> {
    let used = crate::fonts::families_used(view);
    match used.get(&family.to_lowercase()) {
        Some((_, styles)) => styles.iter().copied().collect(),
        None => vec![Style::upright(fc_fonts::REGULAR)],
    }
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
