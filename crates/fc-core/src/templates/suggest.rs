//! Which templates to suggest on an empty board (DR9.1.4). The suggestions come from the board's name and from the
//! user's own templates: a board called "Teaser storyboard" is offered the storyboard and shot list first, one called
//! "Q3 weekly" the weekly plan, and templates the user saved are offered next to the system ones. When the name says
//! nothing, the user's latest templates and a few general starting points fill the bar.
//!
//! It reads names, descriptions and a keyword list, never the cards inside a template, so it is cheap to ask on
//! every board. Suggesting builds a few templates' summaries (at most `MAX_SUGGESTIONS`), not their content.

use super::query::{TemplateSummary, summary_of};
use super::system::SystemTemplate;
use super::{TemplateCategory, TemplateRef};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Templates the suggestions bar offers at most.
pub const MAX_SUGGESTIONS: usize = 4;
/// Templates of the user's that fill the bar when the board's name matches nothing of theirs.
const MAX_USER_FILLERS: usize = 2;
/// Offered last, to fill the bar, in this order.
const GENERAL_STARTS: [SystemTemplate; 4] = [
    SystemTemplate::MoodBoard,
    SystemTemplate::Storyboard,
    SystemTemplate::CreativeBrief,
    SystemTemplate::ThreeActStory,
];
/// Shortest word that may match another by its start ("storyboards" and "storyboard"); shorter ones match whole.
const MIN_STEM_CHARS: usize = 4;
/// Most letters one word may add to another and still match it: a plural or "-ing", not a compound ("story" is
/// not "storyboard").
const MAX_STEM_EXTRA_CHARS: usize = 2;
/// What a matching word is worth: in the template's name, in its keywords, in its description or category.
const NAME_SCORE: u32 = 3;
const KEYWORD_SCORE: u32 = 2;
const TEXT_SCORE: u32 = 1;
/// The user's own template wins a tie, so it is worth this much more.
const OWN_TEMPLATE_BONUS: u32 = 1;

/// Asks which templates to suggest for a board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateSuggestArgs {
    /// The empty board the suggestions are for. Its name decides which templates come first.
    pub board: BoardId,
}

/// The templates to suggest for a board called `name`, best first, at most [`MAX_SUGGESTIONS`].
pub fn suggest(ws: &Workspace, name: &str) -> Vec<TemplateRef> {
    let words = words_of(name);
    let mut scored: Vec<(u32, usize, TemplateRef)> = Vec::new();
    for (position, template) in SystemTemplate::ALL.into_iter().enumerate() {
        let info = template.info();
        let mut score = score_of(&words, info.name, info.description, info.category);
        score += words.iter().map(|word| keyword_score(word, template)).sum::<u32>();
        if score > 0 {
            scored.push((score, position, TemplateRef::System(template)));
        }
    }
    for (position, template) in ws.templates.templates.iter().enumerate() {
        let score = score_of(&words, &template.name, &template.description, template.category);
        if score > 0 {
            scored.push((score + OWN_TEMPLATE_BONUS, position, TemplateRef::User(template.id)));
        }
    }
    // Highest score first; on a tie the user's own comes before the system's, then the library's order.
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.2.origin_rank().cmp(&a.2.origin_rank())).then(a.1.cmp(&b.1)));
    let mut picked: Vec<TemplateRef> = scored.into_iter().map(|(_, _, template)| template).collect();
    picked.truncate(MAX_SUGGESTIONS);
    let fillers = ws.templates.templates.iter().rev().map(|template| TemplateRef::User(template.id));
    let own_fillers = fillers.filter(|template| !picked.contains(template)).take(MAX_USER_FILLERS);
    for template in own_fillers.collect::<Vec<_>>() {
        if picked.len() < MAX_SUGGESTIONS {
            picked.push(template);
        }
    }
    for template in GENERAL_STARTS.map(TemplateRef::System) {
        if picked.len() < MAX_SUGGESTIONS && !picked.contains(&template) {
            picked.push(template);
        }
    }
    picked
}

/// The suggestions for `board` with their names and descriptions (`template_suggest`).
pub fn suggest_for_board(ws: &Workspace, board: BoardId) -> Result<Vec<TemplateSummary>, String> {
    let Some(found) = ws.board(board) else { return Err(format!("board {board} does not exist")) };
    let suggested = suggest(ws, &found.name);
    Ok(suggested.into_iter().filter_map(|template| summary_of(ws, template)).collect())
}

impl TemplateRef {
    /// 1 for the user's own, 0 for the system's: the user's wins a tie.
    fn origin_rank(self) -> u8 {
        match self {
            TemplateRef::User(_) => 1,
            TemplateRef::System(_) => 0,
        }
    }
}

/// Lower-case words of a name or a text, at least two letters long. Splits on anything that isn't a letter or digit.
fn words_of(text: &str) -> Vec<String> {
    let lowered = text.to_lowercase();
    let is_word_char = |character: char| character.is_alphanumeric();
    let words = lowered.split(|character: char| !is_word_char(character));
    words.filter(|word| word.chars().count() >= 2).map(str::to_owned).collect()
}

/// Whether two words are the same, or one is the other plus a plural or a short ending.
fn is_match(word: &str, other: &str) -> bool {
    if word == other {
        return true;
    }
    let (word_chars, other_chars) = (word.chars().count(), other.chars().count());
    let (shorter, longer) = if word_chars <= other_chars { (word, other) } else { (other, word) };
    let extra_chars = word_chars.abs_diff(other_chars);
    let is_long_enough = word_chars.min(other_chars) >= MIN_STEM_CHARS;
    is_long_enough && extra_chars <= MAX_STEM_EXTRA_CHARS && longer.starts_with(shorter)
}

/// What the words of a board's name score against a template's name, description and category.
fn score_of(words: &[String], name: &str, description: &str, category: TemplateCategory) -> u32 {
    let name_words = words_of(name);
    let text_words = words_of(&format!("{description} {}", category.label()));
    let mut score = 0;
    for word in words {
        if name_words.iter().any(|name_word| is_match(word, name_word)) {
            score += NAME_SCORE;
        } else if text_words.iter().any(|text_word| is_match(word, text_word)) {
            score += TEXT_SCORE;
        }
    }
    score
}

fn keyword_score(word: &str, template: SystemTemplate) -> u32 {
    if keywords(template).iter().any(|keyword| is_match(word, keyword)) { KEYWORD_SCORE } else { 0 }
}

/// Words people put in a board's name when they want this template.
fn keywords(template: SystemTemplate) -> &'static [&'static str] {
    match template {
        SystemTemplate::MoodBoard => {
            &["moodboard", "vision", "inspiration", "references", "visual", "aesthetic", "palette"]
        }
        SystemTemplate::CreativeBrief => &["creative", "pitch", "client", "campaign"],
        SystemTemplate::Storyboard => {
            &["story", "scene", "scenes", "shots", "film", "video", "animation", "teaser", "comic"]
        }
        SystemTemplate::ProjectPlan => &["plan", "roadmap", "tasks", "milestones", "schedule", "sprint"],
        SystemTemplate::CharacterProfile => &["character", "characters", "cast", "protagonist", "villain", "hero"],
        SystemTemplate::WeeklyPlan => &["week", "weekly", "planner", "calendar", "todo"],
        SystemTemplate::SampleBoard => &["manor", "haunted", "house", "sample", "example", "halloween"],
        SystemTemplate::ThreeActStory => &["story", "script", "screenplay", "plot", "acts", "narrative", "writing"],
        SystemTemplate::LeanCanvas => &["startup", "business", "model", "product", "company", "venture"],
        SystemTemplate::Swot => &["strengths", "weaknesses", "competitors", "analysis", "strategy"],
        SystemTemplate::UserPersona => &["personas", "user", "users", "audience", "customer", "research"],
        SystemTemplate::CustomerJourney => &["customer", "funnel", "experience", "onboarding", "flow"],
        SystemTemplate::Brainstorm => &["ideas", "idea", "ideation", "workshop", "concepts"],
        SystemTemplate::MindMap => &["mindmap", "topic", "explore", "thinking"],
        SystemTemplate::ProjectBrief => &["project", "scope", "kickoff", "proposal"],
        SystemTemplate::ShotList => {
            &["storyboard", "shots", "shooting", "film", "video", "camera", "production", "shoot"]
        }
        SystemTemplate::CharacterSheet => &["character", "turnaround", "costume", "concept", "art", "illustration"],
        SystemTemplate::StyleGuide => &["brand", "branding", "identity", "logo", "typography", "guidelines"],
        SystemTemplate::PitchDeck => &["pitch", "presentation", "slides", "investor", "talk", "keynote"],
        SystemTemplate::StoryOutline => &["story", "novel", "script", "plot", "chapters", "screenplay", "book"],
        SystemTemplate::MeetingNotes => &["meetings", "minutes", "agenda", "standup", "sync"],
        SystemTemplate::ContentCalendar => &["social", "posts", "publishing", "editorial", "newsletter", "blog"],
        SystemTemplate::VisionBoard => &["vision", "goals", "dream", "manifest", "future", "aspiration"],
        SystemTemplate::BrandStrategy => &["brand", "branding", "positioning", "voice", "values", "identity"],
        SystemTemplate::MotionBrief => &["motion", "animation", "animated", "explainer", "title", "reel", "loop"],
        SystemTemplate::PhotoshootPlan => &["photo", "photos", "photography", "photoshoot", "shoot", "lookbook"],
        SystemTemplate::GameDesign => &["game", "games", "gameplay", "mechanics", "level", "jam", "player"],
        SystemTemplate::Worldbuilding => &["world", "lore", "setting", "fantasy", "universe", "bible", "worldbuilding"],
        SystemTemplate::WebsitePlan => &["website", "site", "web", "landing", "sitemap", "pages", "webpage"],
        SystemTemplate::Retrospective => &["retro", "retrospective", "review", "postmortem", "lessons", "debrief"],
        // "Untitled design space" is what a new design space is called, so it gets the kit first.
        SystemTemplate::WebKit => &["design", "web", "website", "landing", "ui", "kit", "components", "screens"],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command};
    use crate::templates::{TemplateCommand, TemplateSave};

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    fn save_template(ws: &mut Workspace, board: BoardId, name: &str) -> TemplateRef {
        let save = TemplateSave {
            board,
            name: Some(name.into()),
            description: String::new(),
            category: None,
            includes_sub_boards: false,
            marks_sample: false,
        };
        let outcome = command::apply(ws, &Command::Template(TemplateCommand::Save(save)), &stamp()).unwrap();
        TemplateRef::User(outcome.templates[0])
    }

    #[test]
    fn a_boards_name_puts_the_matching_templates_first() {
        let ws = Workspace::default();
        let picked = suggest(&ws, "Teaser storyboard");
        assert_eq!(picked[0], TemplateRef::System(SystemTemplate::Storyboard));
        assert!(picked.contains(&TemplateRef::System(SystemTemplate::ShotList)));
        let weekly = suggest(&ws, "Q3 weekly planner");
        assert_eq!(weekly[0], TemplateRef::System(SystemTemplate::WeeklyPlan));
    }

    #[test]
    fn a_board_named_after_a_creative_template_is_offered_that_template_first() {
        let ws = Workspace::default();
        let expected = [
            ("Lantern Hollow world bible", SystemTemplate::Worldbuilding),
            ("Logo animation reel", SystemTemplate::MotionBrief),
            ("Lookbook photoshoot", SystemTemplate::PhotoshootPlan),
            ("Sprint retrospective", SystemTemplate::Retrospective),
            ("Game jam one-pager", SystemTemplate::GameDesign),
            ("Landing page for the demo", SystemTemplate::WebsitePlan),
            ("Brand positioning", SystemTemplate::BrandStrategy),
            ("Vision for 2027", SystemTemplate::VisionBoard),
        ];
        for (name, template) in expected {
            let picked = suggest(&ws, name);
            assert_eq!(picked[0], TemplateRef::System(template), "{name}");
        }
    }

    #[test]
    fn plurals_and_word_starts_match_but_short_words_must_match_whole() {
        assert!(is_match("storyboards", "storyboard"));
        assert!(!is_match("moodboard", "mood"), "a compound is not a plural");
        assert!(is_match("plans", "plan"));
        assert!(!is_match("or", "ordinary"));
        assert!(!is_match("art", "party"));
    }

    #[test]
    fn a_name_that_says_nothing_gets_the_general_starting_points() {
        let ws = Workspace::default();
        let picked = suggest(&ws, "Untitled");
        assert_eq!(picked, GENERAL_STARTS.map(TemplateRef::System).to_vec());
        assert_eq!(suggest(&ws, "").len(), MAX_SUGGESTIONS);
    }

    #[test]
    fn the_users_own_templates_are_offered_by_name_and_as_latest_fillers() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let first = save_template(&mut ws, project, "Lighthouse kit");
        let second = save_template(&mut ws, project, "Podcast kit");
        let third = save_template(&mut ws, project, "Poster kit");

        let by_name = suggest(&ws, "Lighthouse");
        assert_eq!(by_name[0], first, "a name match on the user's template comes first");

        let filler = suggest(&ws, "Untitled");
        assert_eq!(&filler[..2], &[third, second], "the two latest saved templates fill the bar");
        assert_eq!(filler.len(), MAX_SUGGESTIONS);
        assert!(!filler.contains(&first));
    }

    #[test]
    fn a_tie_goes_to_the_users_template_and_the_list_has_no_repeats() {
        let mut ws = Workspace::default();
        let project = ws.add_project("P");
        let own = save_template(&mut ws, project, "Storyboard");
        let picked = suggest(&ws, "storyboard");
        assert_eq!(picked[0], own);
        let mut unique = picked.clone();
        unique.dedup();
        assert_eq!(unique, picked);
    }

    #[test]
    fn hostile_names_never_panic() {
        let ws = Workspace::default();
        let long = "é".repeat(10_000);
        for name in ["", " ", "🙂🙂🙂", long.as_str(), "a\u{0}b", "ÀÉÎ ñandú"] {
            assert!(suggest(&ws, name).len() <= MAX_SUGGESTIONS);
        }
    }

    #[test]
    fn suggesting_for_a_board_reads_its_name_and_refuses_a_missing_board() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Pitch deck for the festival");
        let suggested = suggest_for_board(&ws, project).unwrap();
        assert_eq!(suggested[0].template, TemplateRef::System(SystemTemplate::PitchDeck));
        assert!(suggest_for_board(&ws, 999).unwrap_err().contains("does not exist"));
    }
}
