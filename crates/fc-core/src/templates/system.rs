//! The system template library (DR9.1): a fixed set of templates built in code, so they always match the current
//! model. Each is cheap to build (tens of cards), so it is built when listed in detail or applied.
//!
// ponytail: every system template's names, texts, colours and layout are invented sample content (no owner
// copy yet); the owner rewrites them, and more categories come from Milanote's catalogue.

mod boards;
mod build;
mod guides;

use super::{TemplateCategory, TemplateContent};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SystemTemplate {
    MoodBoard,
    CreativeBrief,
    Storyboard,
    ProjectPlan,
    CharacterProfile,
    WeeklyPlan,
    /// The v3 design's mood board ("The Manor").
    SampleBoard,
    /// A step-by-step guide (DR9.4).
    ThreeActStory,
}

/// What the library shows about a system template before building it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemInfo {
    pub name: &'static str,
    pub description: &'static str,
    pub category: TemplateCategory,
}

impl SystemTemplate {
    pub const ALL: [SystemTemplate; 8] = [
        SystemTemplate::MoodBoard,
        SystemTemplate::CreativeBrief,
        SystemTemplate::Storyboard,
        SystemTemplate::ProjectPlan,
        SystemTemplate::CharacterProfile,
        SystemTemplate::WeeklyPlan,
        SystemTemplate::SampleBoard,
        SystemTemplate::ThreeActStory,
    ];

    pub fn info(self) -> SystemInfo {
        let (name, description, category) = match self {
            SystemTemplate::MoodBoard => (
                "Mood board",
                "Collect images, colours, type and words that set the feel of a project.",
                TemplateCategory::Moodboards,
            ),
            SystemTemplate::CreativeBrief => (
                "Creative brief",
                "Agree on what you are making, for whom, the message and what gets delivered.",
                TemplateCategory::Briefs,
            ),
            SystemTemplate::Storyboard => (
                "Storyboard",
                "Six shots in a row, linked in order, with room for notes on each.",
                TemplateCategory::Storyboards,
            ),
            SystemTemplate::ProjectPlan => (
                "Project plan",
                "Goals, milestones, risks and a kanban of tasks.",
                TemplateCategory::Planning,
            ),
            SystemTemplate::CharacterProfile => (
                "Character profile",
                "Who a character is: basics, wants and fears, look, voice and backstory.",
                TemplateCategory::Writing,
            ),
            SystemTemplate::WeeklyPlan => (
                "Weekly plan",
                "A wall per day with a to-do list, plus notes for the week.",
                TemplateCategory::Planning,
            ),
            SystemTemplate::SampleBoard => (
                "The Manor (sample board)",
                "The sample mood board of a small haunted-house story: brief, mood, cast, to-dos and a sub-board.",
                TemplateCategory::Moodboards,
            ),
            SystemTemplate::ThreeActStory => (
                "Three-act story",
                "A guide in five steps, from the setup to the resolution. Flip each card for the how and why.",
                TemplateCategory::Guides,
            ),
        };
        SystemInfo { name, description, category }
    }
}

/// The content of a system template.
pub fn content(template: SystemTemplate) -> TemplateContent {
    match template {
        SystemTemplate::MoodBoard => boards::mood_board(),
        SystemTemplate::CreativeBrief => boards::creative_brief(),
        SystemTemplate::Storyboard => boards::storyboard(),
        SystemTemplate::ProjectPlan => boards::project_plan(),
        SystemTemplate::CharacterProfile => boards::character_profile(),
        SystemTemplate::WeeklyPlan => boards::weekly_plan(),
        SystemTemplate::SampleBoard => boards::sample_board(),
        SystemTemplate::ThreeActStory => guides::three_act_story(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ItemKind;

    #[test]
    fn every_system_template_has_a_root_board_with_cards_and_some_sample_content() {
        for template in SystemTemplate::ALL {
            let content = content(template);
            let root = content.root().unwrap_or_else(|| panic!("{template:?} has no board"));
            assert!(!root.doc.items.is_empty(), "{template:?} is empty");
            let is_guide = template.info().category == TemplateCategory::Guides;
            assert!(is_guide || content.sample_count() > 0, "{template:?} marks no sample content");
        }
    }

    #[test]
    fn sample_marks_and_board_cards_point_at_what_the_template_holds() {
        for template in SystemTemplate::ALL {
            let content = content(template);
            let board_ids: Vec<u64> = content.boards.iter().map(|board| board.id).collect();
            for board in &content.boards {
                for sample in &board.sample_items {
                    assert!(board.doc.item(*sample).is_some(), "{template:?}: sample {sample} is missing");
                }
                for item in &board.doc.items {
                    if let ItemKind::BoardRef { board } = item.kind {
                        assert!(board_ids.contains(&board), "{template:?}: card for a board it doesn't hold");
                    }
                }
            }
        }
    }
}
