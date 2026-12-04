//! Templates and guides (DR9): boards saved to start new boards from.
//!
//! A template is a serialised board (DR9.2): the board's items, walls, links and, when asked, its sub-boards, plus
//! the project colours, fonts and labels its items point at. Some items are marked as sample content, so the user
//! can apply the template without them (DR9.1.3): the structure and the help texts stay, the examples go.
//!
//! - The system library ([`system`]) is a fixed set of templates built in code, one per [`SystemTemplate`].
//! - The user's own templates (DR9.3, "Save as template") live in the workspace ([`TemplateLibrary`]), so every
//!   project in the folder can use them, the app and fc-mcp see the same ones, and saving one is an undo step.
//! - Applying a template ([`place`]) works like a paste: fresh ids, every reference rewritten, the root board's
//!   content on the target board and the sub-boards as new boards inside it.
//! - Guides (DR9.4) are templates whose cards are step cards (`kinds::guide`).
//!
//! [`TemplateCommand`] is wrapped by `Command::Template` (tools `template_<op>`); [`query`] holds the read side
//! (`template_list`, `template_read`, `template_suggest`, `guide_read`).

pub mod capture;
pub mod command;
pub mod place;
pub mod query;
pub mod suggest;
pub mod system;
#[cfg(test)]
mod tests;

pub use command::{TemplateApply, TemplateCommand, TemplateDelete, TemplateSave, TemplateSuggestionsSet, TemplateUpdate};
pub use system::SystemTemplate;

use crate::author::Stamp;
use crate::board_settings::BoardSettings;
use crate::ids::TemplateId;
use crate::model::{Document, Id};
use crate::project_info::{Label, ProjectColor, ProjectFont};
use crate::variables::{TextStyle, Variable};
use crate::workspace::{BoardId, BoardKind, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::Arc;

/// Cards a template can hold in all its boards together. Saving a bigger board is refused.
/// ponytail: 5 000 cards of ~1 KB each is ~5 MB per template in memory; the content is shared between undo
/// snapshots (`SharedContent`), so it is paid once per saved template, not per snapshot.
pub const MAX_TEMPLATE_ITEMS: usize = 5_000;
/// Boards a template can hold (its root and the sub-boards under it).
pub const MAX_TEMPLATE_BOARDS: usize = 200;

/// The user's templates, stored with the workspace.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TemplateLibrary {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub templates: Vec<Template>,
    /// Suggest templates on a new, empty board (DR9.1.4). Off in the suggestions' "Don't suggest" button.
    #[serde(default = "is_on")]
    pub suggests_templates: bool,
}

fn is_on() -> bool {
    true
}

impl Default for TemplateLibrary {
    fn default() -> Self {
        TemplateLibrary { templates: Vec::new(), suggests_templates: true }
    }
}

impl TemplateLibrary {
    /// Nothing to save: no templates and the default setting.
    pub fn is_default(&self) -> bool {
        self.templates.is_empty() && self.suggests_templates
    }

    pub fn get(&self, id: TemplateId) -> Option<&Template> {
        self.templates.iter().find(|template| template.id == id)
    }
}

/// A template the user saved from one of their boards (DR9.3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub id: TemplateId,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default)]
    pub category: TemplateCategory,
    /// Who saved it and when.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<Stamp>,
    pub content: SharedContent,
}

/// Groups of the template library (DR9.1.1), a short list taken from Milanote's catalogue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TemplateCategory {
    Moodboards,
    Briefs,
    Storyboards,
    Planning,
    Writing,
    /// Business models, personas, journeys and pitches.
    Strategy,
    /// Character sheets and style guides.
    Design,
    /// Step-by-step guides (DR9.4).
    Guides,
    #[default]
    Other,
}

impl TemplateCategory {
    pub const ALL: [TemplateCategory; 9] = [
        TemplateCategory::Moodboards,
        TemplateCategory::Briefs,
        TemplateCategory::Storyboards,
        TemplateCategory::Planning,
        TemplateCategory::Writing,
        TemplateCategory::Strategy,
        TemplateCategory::Design,
        TemplateCategory::Guides,
        TemplateCategory::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TemplateCategory::Moodboards => "Mood boards",
            TemplateCategory::Briefs => "Briefs",
            TemplateCategory::Storyboards => "Storyboards",
            TemplateCategory::Planning => "Planning",
            TemplateCategory::Writing => "Writing",
            TemplateCategory::Strategy => "Strategy",
            TemplateCategory::Design => "Design",
            TemplateCategory::Guides => "Guides",
            TemplateCategory::Other => "Other",
        }
    }
}

/// Which template: one of the system library, or one the user saved. In JSON `{"system": "mood_board"}` or
/// `{"user": 12}`; `template_list` returns both kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TemplateRef {
    System(SystemTemplate),
    User(TemplateId),
}

/// Where a template comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TemplateOrigin {
    System,
    User,
}

impl TemplateRef {
    pub fn origin(self) -> TemplateOrigin {
        match self {
            TemplateRef::System(_) => TemplateOrigin::System,
            TemplateRef::User(_) => TemplateOrigin::User,
        }
    }
}

/// What a template holds: its boards (the root first) and the project colours, fonts and labels their items
/// point at. Board ids are the template's own; applying it gives every board a fresh id.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TemplateContent {
    pub boards: Vec<TemplateBoard>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<ProjectColor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<ProjectFont>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<Label>,
    /// The Design variables (tokens) the items are bound to, keyed by the modes in `variable_modes`. Applying the
    /// template adds the ones the project doesn't have by name (`place::merge_variables`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<Variable>,
    /// The modes the `variables` have values for, in order (the first is the default).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variable_modes: Vec<String>,
    /// The text styles the items use.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub text_styles: Vec<TextStyle>,
}

impl TemplateContent {
    pub fn root(&self) -> Option<&TemplateBoard> {
        self.boards.first()
    }

    /// Cards in every board of the template.
    pub fn item_count(&self) -> usize {
        self.boards.iter().map(|board| board.doc.items.len()).sum()
    }

    /// Cards marked as sample content in every board.
    pub fn sample_count(&self) -> usize {
        self.boards.iter().map(|board| board.sample_items.len()).sum()
    }
}

/// One board of a template.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TemplateBoard {
    /// The template's own id for the board; `BoardRef` cards in the template's boards point at it.
    pub id: BoardId,
    pub name: String,
    #[serde(default)]
    pub kind: BoardKind,
    #[serde(default)]
    pub settings: BoardSettings,
    pub doc: Document,
    /// Items that are sample content (DR9.1.3): left out when the template is applied without samples. A sample
    /// wall takes its cards along, and a sample board card its board.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sample_items: Vec<Id>,
}

/// A template's content, shared between the undo snapshots of the workspace instead of copied into each of them.
/// Serialised as the content itself.
#[derive(Clone, Debug, Default)]
pub struct SharedContent(pub Arc<TemplateContent>);

impl PartialEq for SharedContent {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl Serialize for SharedContent {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SharedContent {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        TemplateContent::deserialize(deserializer).map(|content| SharedContent(Arc::new(content)))
    }
}

/// The content of `template`: built for a system template, shared for a user's. `None` for a deleted template.
pub fn content_of(ws: &Workspace, template: TemplateRef) -> Option<Arc<TemplateContent>> {
    match template {
        TemplateRef::System(system) => Some(Arc::new(system::content(system))),
        TemplateRef::User(id) => ws.templates.get(id).map(|found| found.content.0.clone()),
    }
}
