//! What a project holds besides its boards (spec §1.1): description, cover and status (DR1.3), its
//! colours (DR5.11, DR5.11.4), fonts (DR5.12) and labels (DR7.4), plus the workspace's people list.
//!
//! A project is a top-level board; its [`ProjectInfo`] lives on that board (`Board::project`).
//! Colour, font and label ids come from `Workspace::next_id`, so they are unique in the whole
//! workspace and an item keeps resolving them after its board moves to another project.
//! Colours and fonts are project resources so Design can turn them into styles later (§0.4.5).

use crate::assets::AssetId;
use crate::author::Stamp;
use crate::color::{Color16, ColorRef};
use crate::command::{CommandError, Outcome};
use crate::ids::{ColorId, FontId, LabelId, PersonId};
use crate::patch;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Font weights a font has when none are given (regular).
pub const DEFAULT_FONT_WEIGHTS: [u16; 1] = [400];
/// Styles one project font can carry as files (`ProjectFont::faces`): nine weights, upright and italic, plus room
/// for the odd 1 and 1000 of variable families.
pub const MAX_FONT_FACES: usize = 24;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectInfo {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Cover image (an asset in `assets/`). `None` = a thumbnail of the root board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<AssetId>,
    #[serde(default)]
    pub status: ProjectStatus,
    /// Filed under Home's Drafts section, independently of the workflow status.
    // ponytail: Drafts is workspace organization, not a private role or a separate on-disk format.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_draft: bool,
    /// Every colour of the project. Swatches point here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<ProjectColor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<ProjectFont>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<Label>,
    /// `#word` in rich text shows as a tag (DR6.10). Off by default, so `#` stays plain text.
    #[serde(default, skip_serializing_if = "is_false")]
    pub uses_hashtags: bool,
    /// Days a deleted thing stays in the trash before it goes for good (DR11.4.6). `None` = 30.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trash_retention_days: Option<u32>,
    /// Design variables (tokens) shared by the project's design spaces (`variables.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<crate::variables::Variable>,
    /// The variables' modes, in order; empty means `light`, `dark` (`variables::DEFAULT_MODES`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variable_modes: Vec<String>,
    /// Variable collections besides the default one, each with its own modes (`variables.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variable_collections: Vec<crate::variables::VariableCollection>,
    /// Text styles (`variables/text_styles.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub text_styles: Vec<crate::variables::TextStyle>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Project status (DR1.3). The order of the variants is the order of the dashboard's kanban columns and of a sort
/// by status.
// ponytail: new projects start as To-do (lead's judgment); the spec doesn't say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    Backlog,
    #[default]
    Todo,
    InProgress,
    Completed,
}

impl ProjectStatus {
    /// Every status, in workflow order.
    pub const ALL: [ProjectStatus; 4] =
        [ProjectStatus::Backlog, ProjectStatus::Todo, ProjectStatus::InProgress, ProjectStatus::Completed];

    /// The name the user reads (spec: "Backlog, To-Do, In Progress, Completed").
    pub fn label(self) -> &'static str {
        match self {
            ProjectStatus::Backlog => "Backlog",
            ProjectStatus::Todo => "To-do",
            ProjectStatus::InProgress => "In progress",
            ProjectStatus::Completed => "Completed",
        }
    }
}

/// A colour of the project (DR5.11): a swatch shows one; the palette shows those with `is_in_palette`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectColor {
    pub id: ColorId,
    pub name: String,
    pub value: Color16,
    /// Shown in every colour picker of the project (Brand colours, DR5.11.4).
    #[serde(default)]
    pub is_in_palette: bool,
}

/// A font of the project (DR5.12).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectFont {
    pub id: FontId,
    /// Family name, such as "Inter".
    pub family: String,
    pub source: FontSource,
    /// Weights the project uses, such as [400, 600].
    pub weights: Vec<u16>,
    /// Font files copied into the project's assets, one per style, so the project draws, renders and exports the
    /// same on any computer (`project_font_embed`). Empty: the font comes from its source on each computer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<FontFace>,
}

impl ProjectFont {
    /// Whether the project carries this font's files, so it shows on a computer that doesn't have it installed.
    pub fn travels_with_project(&self) -> bool {
        !self.faces.is_empty() || matches!(self.source, FontSource::Uploaded { .. })
    }

    /// The copied face nearest `weight`, preferring the same slant.
    pub fn nearest_face(&self, weight: u16, is_italic: bool) -> Option<&FontFace> {
        self.faces.iter().min_by_key(|face| (face.is_italic != is_italic, face.weight.abs_diff(weight)))
    }
}

/// One style of a project font, copied into the project's assets.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FontFace {
    /// 1–1000, such as 400 for regular.
    pub weight: u16,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_italic: bool,
    /// The TTF or OTF file in `assets/` (`<hash>.ttf`).
    pub asset: AssetId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FontSource {
    /// Installed on this computer.
    System,
    /// From a font library, such as "google_fonts" ([`GOOGLE_FONTS`]).
    Library { provider: String },
    /// A font file the user added (an asset in `assets/`).
    Uploaded { asset: AssetId },
}

/// The provider name of Google Fonts in [`FontSource::Library`].
pub const GOOGLE_FONTS: &str = "google_fonts";

impl FontSource {
    /// A Google Fonts family.
    pub fn google_fonts() -> FontSource {
        FontSource::Library { provider: GOOGLE_FONTS.to_owned() }
    }
}

/// A coloured label for items (DR7.4). Data only for now: nothing creates or assigns labels yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Label {
    pub id: LabelId,
    pub name: String,
    pub color: ColorRef,
}

/// Someone who can be mentioned or assigned (DR6.7, DR8.3).
// ponytail: a local list with the computer's user only; real members come with accounts (DR10).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Person {
    pub id: PersonId,
    pub name: String,
}

/// The list every workspace starts with: the local user.
pub fn default_people() -> Vec<Person> {
    vec![Person { id: PersonId::LOCAL, name: "Me".into() }]
}

// ------------------------------------------------------------------ commands

/// Edits to a project: its fields, colours and fonts. Wrapped by `Command::Project` and serialized as
/// `{"type": "project", "op": "update", ...}`. The MCP tool of an op is `project_<op>` (`project_color_create`).
///
/// To add an edit: a variant here, its arm in [`apply`] and in [`ProjectCommand::board`], and its tool in
/// `fc-mcp/src/tools/project.rs`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ProjectCommand {
    Update(ProjectUpdate),
    ColorCreate(ProjectColorCreate),
    ColorUpdate(ProjectColorUpdate),
    FontCreate(ProjectFontCreate),
    FontEmbed(ProjectFontEmbed),
    Duplicate(ProjectDuplicate),
    /// A project from a project archive (DR14.4, `project_archive.rs`).
    Import(crate::project_archive::ProjectImport),
    /// A document outside any board, in the project's documents (DR5.3.8, `project_pages.rs`).
    PageCreate(crate::project_pages::ProjectPageCreate),
}

impl ProjectCommand {
    /// The project (or a board inside it) the command changes. A colour edit names only the colour, and a
    /// duplicate changes no existing project (the copy is stamped as created through the outcome).
    pub fn board(&self) -> Option<BoardId> {
        match self {
            ProjectCommand::Update(update) => Some(update.project),
            ProjectCommand::ColorCreate(create) => Some(create.project),
            ProjectCommand::ColorUpdate(_) => None,
            ProjectCommand::FontCreate(create) => Some(create.project),
            ProjectCommand::FontEmbed(embed) => Some(embed.project),
            ProjectCommand::Duplicate(_) => None,
            ProjectCommand::Import(_) => None,
            // The page goes on the project's hidden documents board, which the command may have to make first.
            ProjectCommand::PageCreate(_) => None,
        }
    }
}

/// Edits a project's description, cover or status (project settings, dashboard status menu).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectUpdate {
    /// The project (a top-level board).
    pub project: BoardId,
    #[serde(default)]
    pub description: Option<String>,
    /// Asset id of the cover image (from `media_import`). `null` removes the cover.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub cover: Option<Option<AssetId>>,
    #[serde(default)]
    pub status: Option<ProjectStatus>,
    /// `true` moves the project to Drafts; `false` moves it back without changing its id or contents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_draft: Option<bool>,
    /// Show `#word` in rich text as a tag (project settings, DR6.10).
    #[serde(default)]
    pub uses_hashtags: Option<bool>,
    /// Days deleted things stay in the project's trash, 1–3650 (the trash window's "Keep for"). Default 30.
    #[serde(default)]
    pub trash_retention_days: Option<u32>,
}

/// Adds a colour to a project (colour picker "add to project colours", creating a swatch).
/// Returns its id in `colors`; a swatch item then points at it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectColorCreate {
    /// The project, or any board inside it.
    pub project: BoardId,
    /// `#RRGGBB`, `#RGB` or `#RRGGBBAA`.
    pub hex: String,
    /// Default: a readable name for the colour, such as "Royal Blue" (DR5.11.1).
    #[serde(default)]
    pub name: Option<String>,
    /// Show it in every colour picker of the project (Brand colours).
    #[serde(default)]
    pub is_in_palette: bool,
}

/// Renames a project colour, changes its value or adds/removes it from the palette. Every swatch
/// showing it changes too.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectColorUpdate {
    pub color: ColorId,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub hex: Option<String>,
    #[serde(default)]
    pub is_in_palette: Option<bool>,
}

/// Adds a font to a project (font card "add font"). Returns its id in `fonts`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectFontCreate {
    /// The project, or any board inside it.
    pub project: BoardId,
    pub family: String,
    #[serde(default = "system_source")]
    pub source: FontSource,
    /// Default: [400].
    #[serde(default)]
    pub weights: Vec<u16>,
}

fn system_source() -> FontSource {
    FontSource::System
}

/// Copies styles of a font into the project, so its text draws, renders and exports the same on any computer
/// (picking a Google font or an installed one in Design's font picker does this on its own). The files must
/// already be in the project's `assets/`: the tool `project_font_embed` downloads a Google font or reads an
/// installed one and imports the files first. The project font of `family` gets the faces and their weights, and
/// a new one is made when the project has none; styles it already carries are kept, so sending the same faces
/// twice changes nothing. Returns the font in `fonts`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectFontEmbed {
    /// The project, or any board inside it.
    pub project: BoardId,
    pub family: String,
    /// Where the files came from. Used only when the project has no font of this family yet. Default: system.
    #[serde(default = "system_source")]
    pub source: FontSource,
    /// One file per style, at most `MAX_FONT_FACES`.
    pub faces: Vec<FontFace>,
}

/// Copies a whole project with its boards, items, colours, fonts and labels (dashboard or sidebar "Duplicate").
/// The copy goes right after the original and references the same asset files. It doesn't copy comment cards or
/// the undo history, and its synced copies stay in sync among themselves, not with the original. Returns the new
/// project first in `boards`, then the boards inside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectDuplicate {
    /// The project to copy (a top-level board).
    pub project: BoardId,
    /// Name of the copy. Default: the original's name followed by " copy".
    #[serde(default)]
    pub name: Option<String>,
}

// ------------------------------------------------------------------ apply

/// Applies a project command. On error nothing is changed.
pub(crate) fn apply(ws: &mut Workspace, command: &ProjectCommand, stamp: &Stamp) -> Result<Outcome, CommandError> {
    match command {
        ProjectCommand::Update(update) => project_update(ws, update),
        ProjectCommand::ColorCreate(create) => color_create(ws, create),
        ProjectCommand::ColorUpdate(update) => color_update(ws, update),
        ProjectCommand::FontCreate(create) => font_create(ws, create),
        ProjectCommand::FontEmbed(embed) => font_embed(ws, embed),
        ProjectCommand::Duplicate(duplicate) => project_duplicate(ws, duplicate),
        ProjectCommand::Import(import) => crate::project_archive::apply(ws, import),
        ProjectCommand::PageCreate(create) => crate::project_pages::create(ws, create, stamp),
    }
}

fn project_duplicate(ws: &mut Workspace, duplicate: &ProjectDuplicate) -> Result<Outcome, CommandError> {
    let Some(original) = ws.board(duplicate.project).filter(|_| ws.projects.contains(&duplicate.project)) else {
        return Err(CommandError(format!("board {} is not a project", duplicate.project)));
    };
    let name = match duplicate.name.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => format!("{} copy", original.name),
    };
    let boards = crate::project_copy::duplicate_project(ws, duplicate.project, &name)
        .map_err(|e| CommandError(format!("could not copy project {}: {e}", duplicate.project)))?;
    Ok(Outcome { boards, ..Default::default() })
}

fn project_update(ws: &mut Workspace, update: &ProjectUpdate) -> Result<Outcome, CommandError> {
    crate::trash::check_retention(update.trash_retention_days)?;
    let is_project = ws.projects.contains(&update.project);
    let info = ws.project_info_mut(update.project).filter(|_| is_project);
    let Some(info) = info else {
        return Err(CommandError(format!("board {} is not a project", update.project)));
    };
    patch::set(&mut info.description, &update.description);
    patch::set(&mut info.cover, &update.cover);
    patch::set(&mut info.status, &update.status);
    patch::set(&mut info.is_draft, &update.is_draft);
    patch::set(&mut info.uses_hashtags, &update.uses_hashtags);
    if let Some(days) = update.trash_retention_days {
        info.trash_retention_days = Some(days);
    }
    Ok(Outcome::default())
}

fn color_create(ws: &mut Workspace, create: &ProjectColorCreate) -> Result<Outcome, CommandError> {
    let value = parse_hex(&create.hex)?;
    let project = ws.project_of(create.project);
    if ws.board(project).is_none() {
        return Err(CommandError(format!("board {} does not exist", create.project)));
    }
    let id = ColorId(ws.alloc_id());
    let automatic_name = || crate::color::names::readable_name(value).to_owned();
    let name = create.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(automatic_name);
    let color = ProjectColor { id, name, value, is_in_palette: create.is_in_palette };
    ws.project_info_mut(project).expect("project checked above").colors.push(color);
    Ok(Outcome { colors: vec![id], ..Default::default() })
}

fn color_update(ws: &mut Workspace, update: &ProjectColorUpdate) -> Result<Outcome, CommandError> {
    let value = update.hex.as_deref().map(parse_hex).transpose()?;
    let Some(color) = ws.color_mut(update.color) else {
        return Err(CommandError(format!("colour {} does not exist", update.color)));
    };
    patch::set(&mut color.name, &update.name);
    patch::set(&mut color.value, &value);
    patch::set(&mut color.is_in_palette, &update.is_in_palette);
    Ok(Outcome::default())
}

fn font_create(ws: &mut Workspace, create: &ProjectFontCreate) -> Result<Outcome, CommandError> {
    let family = create.family.trim();
    if family.is_empty() {
        return Err(CommandError("a font needs a family name".into()));
    }
    let project = ws.project_of(create.project);
    if ws.board(project).is_none() {
        return Err(CommandError(format!("board {} does not exist", create.project)));
    }
    let id = FontId(ws.alloc_id());
    let weights = if create.weights.is_empty() { DEFAULT_FONT_WEIGHTS.to_vec() } else { create.weights.clone() };
    let font = ProjectFont { id, family: family.to_owned(), source: create.source.clone(), weights, faces: Vec::new() };
    ws.project_info_mut(project).expect("project checked above").fonts.push(font);
    Ok(Outcome { fonts: vec![id], ..Default::default() })
}

fn font_embed(ws: &mut Workspace, embed: &ProjectFontEmbed) -> Result<Outcome, CommandError> {
    let family = crate::typeface::check_family(&embed.family)?
        .ok_or_else(|| CommandError("a font needs a family name".into()))?;
    check_faces(&embed.faces)?;
    let project = ws.project_of(embed.project);
    if ws.board(project).is_none() {
        return Err(CommandError(format!("board {} does not exist", embed.project)));
    }
    let existing = ws.project_info(project).fonts.iter().position(|font| font.family.eq_ignore_ascii_case(&family));
    // Count the styles the font would end with first, so a refusal changes nothing.
    let mut styles: Vec<(u16, bool)> = match existing {
        Some(index) => ws.project_info(project).fonts[index].faces.iter().map(|face| (face.weight, face.is_italic)).collect(),
        None => Vec::new(),
    };
    for face in &embed.faces {
        if !styles.contains(&(face.weight, face.is_italic)) {
            styles.push((face.weight, face.is_italic));
        }
    }
    if styles.len() > MAX_FONT_FACES {
        return Err(CommandError(format!("a font carries at most {MAX_FONT_FACES} styles")));
    }
    let index = match existing {
        Some(index) => index,
        None => {
            let id = FontId(ws.alloc_id());
            let font = ProjectFont {
                id,
                family,
                source: embed.source.clone(),
                weights: Vec::new(),
                faces: Vec::new(),
            };
            let fonts = &mut ws.project_info_mut(project).expect("project checked above").fonts;
            fonts.push(font);
            fonts.len() - 1
        }
    };
    let font = &mut ws.project_info_mut(project).expect("project checked above").fonts[index];
    for face in &embed.faces {
        let has_style = font.faces.iter().any(|known| known.weight == face.weight && known.is_italic == face.is_italic);
        if !has_style {
            font.faces.push(face.clone());
        }
        if !font.weights.contains(&face.weight) {
            font.weights.push(face.weight);
        }
    }
    font.faces.sort_by_key(|face| (face.is_italic, face.weight));
    font.weights.sort_unstable();
    Ok(Outcome { fonts: vec![font.id], ..Default::default() })
}

/// The faces of a `project_font_embed`: at least one, at most [`MAX_FONT_FACES`], each with a weight in range and
/// an asset id that names a file in `assets/`.
fn check_faces(faces: &[FontFace]) -> Result<(), CommandError> {
    if faces.is_empty() {
        return Err(CommandError("give at least one face to copy into the project".into()));
    }
    if faces.len() > MAX_FONT_FACES {
        return Err(CommandError(format!("a font carries at most {MAX_FONT_FACES} styles")));
    }
    for face in faces {
        if !crate::kinds::font::WEIGHT_RANGE.contains(&face.weight) {
            return Err(CommandError(format!("weight {} is outside 1–1000", face.weight)));
        }
        if !crate::assets::is_asset_id(&face.asset) {
            return Err(CommandError(format!("`{}` is not an asset id", face.asset)));
        }
    }
    Ok(())
}

fn parse_hex(hex: &str) -> Result<Color16, CommandError> {
    Color16::from_hex(hex).ok_or_else(|| CommandError(format!("`{hex}` is not a colour; use #RRGGBB")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Rgba;

    #[test]
    fn colours_get_workspace_unique_ids_and_default_to_a_readable_name() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let create = ProjectColorCreate { project, hex: "#2563eb".into(), name: None, is_in_palette: true };
        let first = color_create(&mut ws, &create).unwrap().colors[0];
        let second = color_create(&mut ws, &create).unwrap().colors[0];
        assert_ne!(first, second);
        let color = ws.color(first).unwrap();
        assert_eq!((color.name.as_str(), Rgba::from(color.value)), ("Royal Blue", Rgba::rgb(0x25, 0x63, 0xEB)));
        assert!(color_create(&mut ws, &ProjectColorCreate { hex: "blue".into(), ..create }).is_err());
    }

    #[test]
    fn project_update_only_accepts_projects_and_null_clears_the_cover() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let child = ws.add_child(project, "Cellar", Default::default(), Default::default()).unwrap();
        let set_cover = ProjectUpdate { project, cover: Some(Some("a.png".into())), ..Default::default() };
        project_update(&mut ws, &set_cover).unwrap();
        assert_eq!(ws.project_info(project).cover.as_deref(), Some("a.png"));
        project_update(&mut ws, &ProjectUpdate { project, cover: Some(None), ..Default::default() }).unwrap();
        assert_eq!(ws.project_info(project).cover, None);
        assert!(project_update(&mut ws, &ProjectUpdate { project: child, ..Default::default() }).is_err());
    }

    fn face(weight: u16, is_italic: bool, asset: &str) -> FontFace {
        FontFace { weight, is_italic, asset: asset.into() }
    }

    fn embed(project: BoardId, faces: Vec<FontFace>) -> ProjectFontEmbed {
        ProjectFontEmbed { project, family: "Playfair Display".into(), source: FontSource::google_fonts(), faces }
    }

    #[test]
    fn embedding_a_font_makes_one_project_font_and_merges_new_styles_into_it() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let first = font_embed(&mut ws, &embed(project, vec![face(400, false, "a.ttf")])).unwrap().fonts[0];
        let again = embed(project, vec![face(400, false, "a.ttf"), face(700, false, "b.ttf"), face(400, true, "c.ttf")]);
        let second = font_embed(&mut ws, &again).unwrap().fonts[0];
        assert_eq!(first, second, "the same family is one project font");
        let font = &ws.project_info(project).fonts[0];
        assert_eq!(font.source, FontSource::google_fonts());
        assert_eq!(font.weights, [400, 700]);
        let styles: Vec<(u16, bool)> = font.faces.iter().map(|face| (face.weight, face.is_italic)).collect();
        assert_eq!(styles, [(400, false), (700, false), (400, true)]);
        assert!(font.travels_with_project());
        assert_eq!(font.nearest_face(600, false).unwrap().asset, "b.ttf");
        assert_eq!(font.nearest_face(700, true).unwrap().asset, "c.ttf");
    }

    #[test]
    fn embedding_the_same_faces_twice_changes_nothing() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let faces = vec![face(400, false, "a.ttf")];
        font_embed(&mut ws, &embed(project, faces.clone())).unwrap();
        let before = ws.project_info(project).clone();
        font_embed(&mut ws, &embed(project, faces)).unwrap();
        assert_eq!(ws.project_info(project), &before);
    }

    #[test]
    fn a_bad_embed_is_refused_and_changes_nothing() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        assert!(font_embed(&mut ws, &embed(project, Vec::new())).is_err(), "no faces");
        assert!(font_embed(&mut ws, &embed(project, vec![face(400, false, "../workspace.json")])).is_err());
        assert!(font_embed(&mut ws, &embed(project, vec![face(0, false, "a.ttf")])).is_err());
        assert!(font_embed(&mut ws, &ProjectFontEmbed { family: " ".into(), ..embed(project, vec![face(400, false, "a.ttf")]) }).is_err());
        let too_many: Vec<FontFace> = (1..=MAX_FONT_FACES as u16 + 1).map(|step| face(step * 10, false, "a.ttf")).collect();
        assert!(font_embed(&mut ws, &embed(project, too_many)).is_err());
        assert!(ws.project_info(project).fonts.is_empty());
    }

    #[test]
    fn a_project_font_saved_without_faces_still_loads() {
        let json = r#"{"id": 3, "family": "Fraunces", "source": {"type": "system"}, "weights": [400]}"#;
        let font: ProjectFont = serde_json::from_str(json).unwrap();
        assert!(font.faces.is_empty() && !font.travels_with_project());
        assert!(!serde_json::to_string(&font).unwrap().contains("faces"), "no empty list is written");
    }

    #[test]
    fn duplicating_a_project_names_and_stamps_the_copy_and_refuses_inner_boards() {
        use crate::author::{Author, Stamp};
        use crate::command::{Command, apply};
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let child = ws.add_child(project, "Cellar", Default::default(), Default::default()).unwrap();
        let agent = Stamp::new(Author::Agent { client: "kiro".into() }, 7);
        let duplicate = |project| Command::Project(ProjectCommand::Duplicate(ProjectDuplicate { project, name: None }));

        let outcome = apply(&mut ws, &duplicate(project), &agent).unwrap();

        assert_eq!(outcome.boards.len(), 2, "the project and its board");
        let copy = ws.board(outcome.boards[0]).unwrap();
        assert_eq!(copy.name, "Manor copy");
        assert_eq!(copy.created, Some(agent.clone()), "the copy belongs to whoever duplicated it");
        assert_eq!(ws.board(project).unwrap().changed, None, "the original doesn't change");
        assert!(apply(&mut ws, &duplicate(child), &agent).is_err());
    }
}
