//! The template commands (DR9): save a board as a template, apply a template, rename or delete a saved one, and
//! the suggestion setting.
//!
//! [`TemplateCommand`] is wrapped by `Command::Template` and serialized as `{"type": "template", "op": "apply",
//! ...}`. The MCP tool of an op is `template_<op>` (`template_apply`); tools are in `fc-mcp/src/tools/template.rs`.

use super::capture::{SampleRule, capture};
use super::place::{Placement, place};
use super::{SharedContent, Template, TemplateCategory, TemplateRef, content_of};
use crate::author::Stamp;
use crate::command::{CommandError, Outcome};
use crate::ids::TemplateId;
use crate::math::V2;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Characters a template's name keeps at most.
const MAX_NAME_CHARS: usize = 120;
/// Characters a template's description keeps at most.
const MAX_DESCRIPTION_CHARS: usize = 2_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TemplateCommand {
    Save(TemplateSave),
    Apply(TemplateApply),
    Update(TemplateUpdate),
    Delete(TemplateDelete),
    SuggestionsSet(TemplateSuggestionsSet),
}

impl TemplateCommand {
    /// The board the command changes: only applying a template changes one. Saving reads its board.
    pub fn board(&self) -> Option<BoardId> {
        match self {
            TemplateCommand::Apply(apply) => Some(apply.board),
            TemplateCommand::Save(_)
            | TemplateCommand::Update(_)
            | TemplateCommand::Delete(_)
            | TemplateCommand::SuggestionsSet(_) => None,
        }
    }
}

fn yes() -> bool {
    true
}

/// Saves a board as one of your templates (board settings "Save as template", DR9.3). The template is a copy:
/// later edits to the board don't change it. Comment cards, reactions and who-made-what stay out. Returns the new
/// template's id in `templates`; apply it with `template_apply`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateSave {
    pub board: BoardId,
    /// Default: the board's name.
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: String,
    /// Default: `other`.
    #[serde(default)]
    pub category: Option<TemplateCategory>,
    /// Also save every board inside it, with their content. Default `true`; `false` leaves the board cards out.
    #[serde(default = "yes")]
    pub includes_sub_boards: bool,
    /// Mark the cards that hold content (notes, images, tasks...) as sample content, so the template can be
    /// applied with only its structure: walls, headings, shapes, board cards and guide steps. Default `false`.
    #[serde(default)]
    pub marks_sample: bool,
}

/// Applies a template to a board (the template library's "Use template", a new project or board from a template).
/// The template's content lands on the board like a paste, its sub-boards become boards inside it, and the
/// colours, fonts and labels it uses join the board's project (equal ones are reused). On an empty board the
/// content keeps the template's layout and the board takes the template's settings (background, grid, icon).
/// Returns the new items (on `board`), links, boards, colours and fonts. List templates with `template_list`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateApply {
    pub template: TemplateRef,
    pub board: BoardId,
    /// Center of the template's content on the board (world units). Default: the template's own layout on an
    /// empty board, else right of the existing content.
    #[serde(default)]
    pub at: Option<V2>,
    /// Keep the sample content (DR9.1.3). `false` leaves only the structure and the help texts. Default `true`.
    #[serde(default = "yes")]
    pub keeps_sample: bool,
}

/// Renames one of your templates, or changes its description or category (the library's template menu).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateUpdate {
    pub template: TemplateId,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<TemplateCategory>,
}

/// Deletes one of your templates (the library's template menu). Boards made from it stay as they are. System
/// templates can't be deleted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateDelete {
    pub template: TemplateId,
}

/// Turns template suggestions on new, empty boards on or off (DR9.1.4; the suggestions' "Don't suggest").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateSuggestionsSet {
    pub is_on: bool,
}

/// Applies a template command made at `stamp`. On error nothing is changed.
pub(crate) fn apply(ws: &mut Workspace, command: &TemplateCommand, stamp: &Stamp) -> Result<Outcome, CommandError> {
    match command {
        TemplateCommand::Save(save) => self::save(ws, save, stamp),
        TemplateCommand::Apply(apply) => {
            let Some(content) = content_of(ws, apply.template) else {
                return Err(missing(apply.template));
            };
            let placement = Placement { board: apply.board, at: apply.at, keeps_sample: apply.keeps_sample };
            place(ws, &content, placement, stamp)
        }
        TemplateCommand::Update(update) => self::update(ws, update),
        TemplateCommand::Delete(delete) => {
            let before = ws.templates.templates.len();
            ws.templates.templates.retain(|template| template.id != delete.template);
            if ws.templates.templates.len() == before {
                return Err(missing(TemplateRef::User(delete.template)));
            }
            Ok(Outcome::default())
        }
        TemplateCommand::SuggestionsSet(set) => {
            ws.templates.suggests_templates = set.is_on;
            Ok(Outcome::default())
        }
    }
}

fn save(ws: &mut Workspace, save: &TemplateSave, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let sample_rule = if save.marks_sample { SampleRule::Content } else { SampleRule::Nothing };
    let content = capture(ws, save.board, save.includes_sub_boards, sample_rule)?;
    let board_name = ws.board(save.board).map(|board| board.name.clone()).unwrap_or_default();
    let name = save.name.as_deref().map(str::trim).filter(|name| !name.is_empty()).unwrap_or(&board_name);
    let id = TemplateId(ws.alloc_id());
    let template = Template {
        id,
        name: clipped(name, MAX_NAME_CHARS),
        description: clipped(&save.description, MAX_DESCRIPTION_CHARS),
        category: save.category.unwrap_or_default(),
        created: Some(stamp.clone()),
        content: SharedContent(Arc::new(content)),
    };
    ws.templates.templates.push(template);
    Ok(Outcome { templates: vec![id], ..Default::default() })
}

fn update(ws: &mut Workspace, update: &TemplateUpdate) -> Result<Outcome, CommandError> {
    let found = ws.templates.templates.iter_mut().find(|template| template.id == update.template);
    let Some(template) = found else { return Err(missing(TemplateRef::User(update.template))) };
    if let Some(name) = update.name.as_deref().map(str::trim) {
        if name.is_empty() {
            return Err(CommandError("a template needs a name".into()));
        }
        template.name = clipped(name, MAX_NAME_CHARS);
    }
    if let Some(description) = &update.description {
        template.description = clipped(description, MAX_DESCRIPTION_CHARS);
    }
    if let Some(category) = update.category {
        template.category = category;
    }
    Ok(Outcome::default())
}

/// `text` cut to `max` characters. Longer names and descriptions are cut without an error, since nothing reads
/// past that length.
fn clipped(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn missing(template: TemplateRef) -> CommandError {
    match template {
        TemplateRef::User(id) => CommandError(format!("template {id} does not exist; list them with template_list")),
        TemplateRef::System(system) => CommandError(format!("system template {system:?} does not exist")),
    }
}
