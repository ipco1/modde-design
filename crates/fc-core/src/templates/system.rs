//! The system template library (DR9.1): a fixed set of templates built in code, so they always match the current
//! model. Each is cheap to build (tens of cards), so it is built when listed in detail or applied.
//!
//! Each template is a board of walls whose help notes say what goes in them and why, so it works as a guide on
//! its own; the examples are sample content ("a haunted-house game") that the user can leave out. The catalogue
//! follows Milanote's public template gallery (its categories: mood boards, briefs, storyboards, brainstorming, project
//! plans, film, creative writing, photography, marketing, UX, brand, motion, game design, strategy, events), narrowed
//! to what a creative project needs.
//
// ponytail: the sample content and the wall layouts are the lead's own writing, and the owner can rewrite them.

mod boards;
mod build;
mod creative;
mod guides;
mod production;
mod strategy;
mod web_kit;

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
    LeanCanvas,
    Swot,
    UserPersona,
    CustomerJourney,
    Brainstorm,
    MindMap,
    ProjectBrief,
    ShotList,
    CharacterSheet,
    StyleGuide,
    PitchDeck,
    StoryOutline,
    MeetingNotes,
    ContentCalendar,
    VisionBoard,
    BrandStrategy,
    MotionBrief,
    PhotoshootPlan,
    GameDesign,
    Worldbuilding,
    WebsitePlan,
    Retrospective,
    /// Main components and tokens for a web page (Design, H7.1).
    WebKit,
}

/// What the library shows about a system template before building it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemInfo {
    pub name: &'static str,
    pub description: &'static str,
    pub category: TemplateCategory,
}

impl SystemTemplate {
    pub const ALL: [SystemTemplate; 31] = [
        SystemTemplate::MoodBoard,
        SystemTemplate::CreativeBrief,
        SystemTemplate::Storyboard,
        SystemTemplate::ProjectPlan,
        SystemTemplate::CharacterProfile,
        SystemTemplate::WeeklyPlan,
        SystemTemplate::SampleBoard,
        SystemTemplate::ThreeActStory,
        SystemTemplate::LeanCanvas,
        SystemTemplate::Swot,
        SystemTemplate::UserPersona,
        SystemTemplate::CustomerJourney,
        SystemTemplate::Brainstorm,
        SystemTemplate::MindMap,
        SystemTemplate::ProjectBrief,
        SystemTemplate::ShotList,
        SystemTemplate::CharacterSheet,
        SystemTemplate::StyleGuide,
        SystemTemplate::PitchDeck,
        SystemTemplate::StoryOutline,
        SystemTemplate::MeetingNotes,
        SystemTemplate::ContentCalendar,
        SystemTemplate::VisionBoard,
        SystemTemplate::BrandStrategy,
        SystemTemplate::MotionBrief,
        SystemTemplate::PhotoshootPlan,
        SystemTemplate::GameDesign,
        SystemTemplate::Worldbuilding,
        SystemTemplate::WebsitePlan,
        SystemTemplate::Retrospective,
        SystemTemplate::WebKit,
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
            SystemTemplate::LeanCanvas => (
                "Lean canvas",
                "The nine boxes of a business model on one page: problem, solution, customers, channels and money.",
                TemplateCategory::Strategy,
            ),
            SystemTemplate::Swot => (
                "SWOT analysis",
                "Strengths, weaknesses, opportunities and threats, then what to do about each.",
                TemplateCategory::Strategy,
            ),
            SystemTemplate::UserPersona => (
                "User persona",
                "Who your user is: profile, goals, frustrations, behaviour and a quote in their words.",
                TemplateCategory::Strategy,
            ),
            SystemTemplate::CustomerJourney => (
                "Customer journey",
                "Five stages from first hearing about it to coming back, with what they do, think and feel.",
                TemplateCategory::Strategy,
            ),
            SystemTemplate::Brainstorm => (
                "Brainstorm",
                "One question, a pile of ideas, the wild ones, a shortlist and the next steps.",
                TemplateCategory::Planning,
            ),
            SystemTemplate::MindMap => (
                "Mind map",
                "A main idea with who, what, why, how and when branching out of it.",
                TemplateCategory::Planning,
            ),
            SystemTemplate::ProjectBrief => (
                "Project brief",
                "Overview, goals, scope, people, timeline, budget and risks, for agreeing a project before it starts.",
                TemplateCategory::Briefs,
            ),
            SystemTemplate::ShotList => (
                "Shot list",
                "A table with one row per setup: scene, size and angle, description, sound and status.",
                TemplateCategory::Storyboards,
            ),
            SystemTemplate::CharacterSheet => (
                "Character design sheet",
                "Turnaround, expressions, costume, props, colour and silhouette for drawing a character the same way every time.",
                TemplateCategory::Design,
            ),
            SystemTemplate::StyleGuide => (
                "Style guide",
                "Logo, colour, type, imagery, voice and layout rules that keep a project looking like itself.",
                TemplateCategory::Design,
            ),
            SystemTemplate::PitchDeck => (
                "Pitch deck",
                "Eight slides as zone frames, in order, ready to present with \"Present zones as slides\".",
                TemplateCategory::Strategy,
            ),
            SystemTemplate::StoryOutline => (
                "Story outline",
                "Logline, three acts and theme, one note per scene.",
                TemplateCategory::Writing,
            ),
            SystemTemplate::MeetingNotes => (
                "Meeting notes",
                "Agenda, notes, decisions and action items for one meeting.",
                TemplateCategory::Planning,
            ),
            SystemTemplate::ContentCalendar => (
                "Content calendar",
                "Your content pillars, where and how often you publish, and a kanban from idea to published.",
                TemplateCategory::Planning,
            ),
            SystemTemplate::VisionBoard => (
                "Vision board",
                "The finished thing in words, pictures and colours, why it matters, how you will know it works and \
                 the first steps.",
                TemplateCategory::Moodboards,
            ),
            SystemTemplate::BrandStrategy => (
                "Brand strategy",
                "Purpose, audience, positioning, personality, voice and values, written before any logo is drawn.",
                TemplateCategory::Strategy,
            ),
            SystemTemplate::MotionBrief => (
                "Motion brief",
                "The idea, where it plays, style frames, beats, how things move, sound, assets and review rounds for \
                 an animation.",
                TemplateCategory::Briefs,
            ),
            SystemTemplate::PhotoshootPlan => (
                "Photoshoot plan",
                "Concept, look, locations, people, schedule and gear, with a shot table to tick off on the day.",
                TemplateCategory::Storyboards,
            ),
            SystemTemplate::GameDesign => (
                "Game design one-pager",
                "The whole game on one page: concept, fantasy, core loop, mechanics, art, audio, scope and risks.",
                TemplateCategory::Design,
            ),
            SystemTemplate::Worldbuilding => (
                "Worldbuilding",
                "Premise, geography, history, peoples, power, conflicts, daily life and secrets of an invented world.",
                TemplateCategory::Writing,
            ),
            SystemTemplate::WebsitePlan => (
                "Website plan",
                "Goal, audience, look and tone, a table of pages, the content to write and a launch checklist.",
                TemplateCategory::Design,
            ),
            SystemTemplate::Retrospective => (
                "Retrospective",
                "What went well, what did not, what puzzled you, ideas to try and the actions someone owns.",
                TemplateCategory::Planning,
            ),
            SystemTemplate::WebKit => (
                "Web UI kit",
                "Components for a web page: button (primary, secondary, three sizes), input (default, focus, error), \
                 card and nav bar, with colour, space and radius variables for light and dark, and text styles.",
                TemplateCategory::Design,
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
        SystemTemplate::LeanCanvas => strategy::lean_canvas(),
        SystemTemplate::Swot => strategy::swot(),
        SystemTemplate::UserPersona => strategy::user_persona(),
        SystemTemplate::CustomerJourney => strategy::customer_journey(),
        SystemTemplate::Brainstorm => strategy::brainstorm(),
        SystemTemplate::MindMap => strategy::mind_map(),
        SystemTemplate::ProjectBrief => production::project_brief(),
        SystemTemplate::ShotList => production::shot_list(),
        SystemTemplate::CharacterSheet => production::character_sheet(),
        SystemTemplate::StyleGuide => production::style_guide(),
        SystemTemplate::PitchDeck => production::pitch_deck(),
        SystemTemplate::StoryOutline => production::story_outline(),
        SystemTemplate::MeetingNotes => production::meeting_notes(),
        SystemTemplate::ContentCalendar => production::content_calendar(),
        SystemTemplate::VisionBoard => creative::vision_board(),
        SystemTemplate::BrandStrategy => creative::brand_strategy(),
        SystemTemplate::MotionBrief => creative::motion_brief(),
        SystemTemplate::PhotoshootPlan => creative::photoshoot_plan(),
        SystemTemplate::GameDesign => creative::game_design(),
        SystemTemplate::Worldbuilding => creative::worldbuilding(),
        SystemTemplate::WebsitePlan => creative::website_plan(),
        SystemTemplate::Retrospective => creative::retrospective(),
        SystemTemplate::WebKit => web_kit::web_kit(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Id, ItemKind};

    #[test]
    fn every_system_template_has_a_root_board_with_cards_and_some_sample_content() {
        for template in SystemTemplate::ALL {
            let content = content(template);
            let root = content.root().unwrap_or_else(|| panic!("{template:?} has no board"));
            assert!(!root.doc.items.is_empty(), "{template:?} is empty");
            // A guide is all structure, and so is the kit: its components are what the user came for.
            let is_all_structure = template.info().category == TemplateCategory::Guides || template == SystemTemplate::WebKit;
            assert!(is_all_structure || content.sample_count() > 0, "{template:?} marks no sample content");
        }
    }

    #[test]
    fn system_template_names_are_unique() {
        let mut names: Vec<&str> = SystemTemplate::ALL.iter().map(|template| template.info().name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), SystemTemplate::ALL.len());
    }

    #[test]
    fn walls_of_a_template_do_not_overlap_each_other() {
        for template in SystemTemplate::ALL {
            for board in content(template).boards {
                let walls: Vec<_> = board
                    .doc
                    .items
                    .iter()
                    .filter(|item| matches!(item.kind, ItemKind::Wall { .. }))
                    .map(|item| (item.id, item.transform.aabb()))
                    .collect();
                for (index, (first_id, first)) in walls.iter().enumerate() {
                    for (second_id, second) in &walls[index + 1..] {
                        let is_apart = first.max.x <= second.min.x
                            || second.max.x <= first.min.x
                            || first.max.y <= second.min.y
                            || second.max.y <= first.min.y;
                        assert!(is_apart, "{template:?}: walls {first_id} and {second_id} overlap");
                    }
                }
            }
        }
    }

    #[test]
    fn the_pitch_deck_is_eight_zone_slides_in_order() {
        let content = content(SystemTemplate::PitchDeck);
        let doc = &content.root().expect("the deck has a board").doc;
        let slides = crate::kinds::zone::slides(doc);
        assert_eq!(slides.len(), 8);
        let titles: Vec<String> = slides
            .iter()
            .filter_map(|id| match &doc.item(*id)?.kind {
                ItemKind::Zone(zone) => Some(zone.title.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(titles.first().map(String::as_str), Some("1 Cover"));
        assert_eq!(titles.last().map(String::as_str), Some("8 The ask"));
    }

    #[test]
    fn the_shot_list_is_a_table_with_a_row_per_shot_and_no_sample_rows() {
        let content = content(SystemTemplate::ShotList);
        let root = content.root().expect("the list has a board");
        let table = root.doc.items.iter().find_map(|item| match &item.kind {
            ItemKind::Table(table) => Some(table),
            _ => None,
        });
        let table = table.expect("the list holds a table");
        assert_eq!(table.columns.len(), 6);
        assert_eq!(table.rows.len(), 8);
        assert!(table.rows.iter().all(|row| row.cells.len() == 1), "rows hold only their number");
    }

    #[test]
    fn every_wall_of_a_creative_template_keeps_a_help_note_when_the_samples_are_dropped() {
        let creative = [
            SystemTemplate::VisionBoard,
            SystemTemplate::BrandStrategy,
            SystemTemplate::MotionBrief,
            SystemTemplate::PhotoshootPlan,
            SystemTemplate::GameDesign,
            SystemTemplate::Worldbuilding,
            SystemTemplate::WebsitePlan,
            SystemTemplate::Retrospective,
        ];
        for template in creative {
            for board in content(template).boards {
                let is_sample: std::collections::HashSet<Id> = board.sample_items.iter().copied().collect();
                let walls = board.doc.items.iter().filter(|item| matches!(item.kind, ItemKind::Wall { .. }));
                for wall in walls.filter(|wall| !is_sample.contains(&wall.id)) {
                    let has_structure = board
                        .doc
                        .items
                        .iter()
                        .any(|card| card.parent == Some(wall.id) && !is_sample.contains(&card.id));
                    assert!(has_structure, "{template:?}: wall {} says nothing without its examples", wall.id);
                }
            }
        }
    }

    #[test]
    fn the_photoshoot_and_website_plans_end_in_a_table_of_numbered_rows_under_all_their_walls() {
        for template in [SystemTemplate::PhotoshootPlan, SystemTemplate::WebsitePlan] {
            let content = content(template);
            let doc = &content.root().expect("the plan has a board").doc;
            let table = doc.items.iter().find(|item| matches!(item.kind, ItemKind::Table(_))).expect("a table");
            let ItemKind::Table(rows) = &table.kind else { unreachable!("found as a table") };
            assert_eq!(rows.rows.len(), 6, "{template:?}");
            let walls_bottom = doc
                .items
                .iter()
                .filter(|item| matches!(item.kind, ItemKind::Wall { .. }))
                .map(|wall| wall.transform.aabb().max.y)
                .fold(0.0, f32::max);
            assert!(table.transform.aabb().min.y >= walls_bottom, "{template:?}: the table overlaps a wall");
        }
    }

    #[test]
    fn the_catalogue_has_thirty_templates_in_every_category_but_the_users_default() {
        assert_eq!(SystemTemplate::ALL.len(), 31);
        for category in TemplateCategory::ALL.into_iter().filter(|category| *category != TemplateCategory::Other) {
            let count = SystemTemplate::ALL.iter().filter(|template| template.info().category == category).count();
            assert!(count >= 1, "{category:?}");
        }
    }

    #[test]
    fn every_category_is_used_by_a_system_template_or_is_the_user_default() {
        for category in TemplateCategory::ALL {
            let is_used = SystemTemplate::ALL.iter().any(|template| template.info().category == category);
            assert!(is_used || category == TemplateCategory::Other, "{category:?} has no template");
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
