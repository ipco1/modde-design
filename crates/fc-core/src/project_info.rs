//! What a project holds besides its boards (spec §1.1): description, cover and status (DR1.3), its
//! colours (DR5.11, DR5.11.4), fonts (DR5.12) and labels (DR7.4), plus the workspace's people list.
//!
//! A project is a top-level board; its [`ProjectInfo`] lives on that board (`Board::project`).
//! Colour, font and label ids come from `Workspace::next_id`, so they are unique in the whole
//! workspace and an item keeps resolving them after its board moves to another project.
//! Colours and fonts are project resources so Design can turn them into styles later (§0.4.5).

use crate::assets::AssetId;
use crate::color::{Color16, ColorRef};
use crate::command::{CommandError, Outcome};
use crate::ids::{ColorId, FontId, LabelId, PersonId};
use crate::patch;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Font weights a font has when none are given (regular).
pub const DEFAULT_FONT_WEIGHTS: [u16; 1] = [400];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectInfo {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Cover image (an asset in `assets/`). `None` = a thumbnail of the root board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<AssetId>,
    #[serde(default)]
    pub status: ProjectStatus,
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
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FontSource {
    /// Installed on this computer.
    System,
    /// From a font library, such as "google_fonts".
    Library { provider: String },
    /// A font file the user added (an asset in `assets/`).
    Uploaded { asset: AssetId },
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
    Duplicate(ProjectDuplicate),
    /// A project from a project archive (DR14.4, `project_archive.rs`).
    Import(crate::project_archive::ProjectImport),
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
            ProjectCommand::Duplicate(_) => None,
            ProjectCommand::Import(_) => None,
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
pub(crate) fn apply(ws: &mut Workspace, command: &ProjectCommand) -> Result<Outcome, CommandError> {
    match command {
        ProjectCommand::Update(update) => project_update(ws, update),
        ProjectCommand::ColorCreate(create) => color_create(ws, create),
        ProjectCommand::ColorUpdate(update) => color_update(ws, update),
        ProjectCommand::FontCreate(create) => font_create(ws, create),
        ProjectCommand::Duplicate(duplicate) => project_duplicate(ws, duplicate),
        ProjectCommand::Import(import) => crate::project_archive::apply(ws, import),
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
    let font = ProjectFont { id, family: family.to_owned(), source: create.source.clone(), weights };
    ws.project_info_mut(project).expect("project checked above").fonts.push(font);
    Ok(Outcome { fonts: vec![id], ..Default::default() })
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
