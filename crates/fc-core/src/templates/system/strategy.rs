//! System templates for thinking a project through: lean canvas, SWOT, persona, customer journey, brainstorm and
//! mind map. Help notes are structure; the examples (a haunted-house tour) are sample content.

use super::build::{BoardBuilder, ROW_TOP, Role, bare, no_extras, section, single};
use crate::math::{V2, v2};
use crate::model::ItemKind;
use crate::templates::TemplateContent;

use Role::{Sample, Structure};

/// Ash Maurya's Lean Canvas: the nine boxes of a business model on one page, in one board.
pub fn lean_canvas() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Lean canvas");
    board.heading("Lean canvas", 0.0);
    let sections = [
        section(
            "Problem",
            "The top three problems your customers have. Add the existing alternatives: how do they cope today?",
            "Small haunted attractions can't afford a game studio.",
        ),
        section(
            "Solution",
            "The top three features that solve those problems. Keep each one to a sentence.",
            "A kit that turns a floor plan into a playable ghost story.",
        ),
        section(
            "Unique value proposition",
            "One clear sentence on why you are different and worth attention. Add a high-level concept: \"X for Y\".",
            "A ghost story your visitors can play, in an afternoon.",
        ),
        section(
            "Unfair advantage",
            "Something that can't easily be copied or bought: insider knowledge, a community, a rare skill.",
            "A library of 40 real local legends.",
        ),
        section(
            "Customer segments",
            "Who has the problem? List target customers and users, then the early adopters you can reach first.",
            "Owners of seasonal haunted attractions.",
        ),
        section(
            "Key metrics",
            "The few numbers that tell you whether it works. Pick the ones you can act on.",
            "Tours played per week, repeat visits.",
        ),
        section(
            "Channels",
            "How you reach customers, free and paid. Start with the path you can test this month.",
            "Halloween trade fairs, attraction forums.",
        ),
        section(
            "Cost structure",
            "Fixed and variable costs: what it takes to build and run this.",
            "Hosting, art commissions, support.",
        ),
        section(
            "Revenue streams",
            "How money comes in: the model, price points, lifetime value and margin.",
            "Seasonal licence per attraction.",
        ),
    ];
    board.sections(5, &sections, &mut no_extras);
    single(board)
}

/// SWOT: what helps and hurts, inside and outside, then what to do about it.
pub fn swot() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "SWOT analysis");
    board.heading("SWOT analysis", 0.0);
    let sections = [
        section(
            "Strengths",
            "Inside, helpful. What do you do well? What do you have that others don't?",
            "A small, fast team with one clear style.",
        ),
        section(
            "Weaknesses",
            "Inside, harmful. Where are you thin? What would a critic point at first?",
            "No marketing budget.",
        ),
        section(
            "Opportunities",
            "Outside, helpful. Trends, gaps and events you could use.",
            "Halloween jams bring free attention in October.",
        ),
        section(
            "Threats",
            "Outside, harmful. Competitors, changes and dependencies you can't control.",
            "A bigger studio ships a similar game first.",
        ),
        bare(
            "Actions",
            "Pick one thing for each: a strength to use, a weakness to fix, an opportunity to grab, a threat to \
             watch.",
        ),
    ];
    board.sections(2, &sections, &mut no_extras);
    single(board)
}

/// A user persona: who they are, what they want and what gets in the way.
pub fn user_persona() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "User persona");
    board.heading("User persona", 0.0);
    let sections = [
        section(
            "Profile",
            "Name, age, job, where they live. Add a photo. Base it on people you talked to, not on a guess.",
            "**Marta**, 41, runs a seasonal haunted barn.",
        ),
        section(
            "Goals",
            "What are they trying to get done, and what would make them say it worked?",
            "Sell out every weekend in October.",
        ),
        section(
            "Frustrations",
            "What slows them down, costs them money or makes them give up?",
            "Every new effect needs an electrician.",
        ),
        section(
            "Behaviour",
            "What do they do today: tools, habits, routines, who they ask for help.",
            "Reads forums at night, buys props in August.",
        ),
        section(
            "Motivations",
            "Why they care: pride, money, fear, belonging. One or two, in order.",
            "Pride in a scare that is hers alone.",
        ),
        section(
            "Quote",
            "One sentence in their own words that sums them up.",
            "\"I don't want a bigger scare. I want a better one.\"",
        ),
    ];
    board.sections(3, &sections, &mut no_extras);
    single(board)
}

/// The stages of a customer's path, each with what they do, think and feel and where you can help.
pub fn customer_journey() -> TemplateContent {
    const STAGES: [(&str, &str); 5] = [
        ("Awareness", "How do they first hear about it?"),
        ("Consideration", "What do they compare it with?"),
        ("Decision", "What makes them say yes, and what almost stops them?"),
        ("Use", "What happens in the first hour, and the first week?"),
        ("Loyalty", "What would make them come back or tell a friend?"),
    ];
    const PROMPTS: [&str; 4] = [
        "**Doing**\n\nThe steps they take.",
        "**Thinking**\n\nThe questions in their head.",
        "**Feeling**\n\nHigh points, low points, doubts.",
        "**Opportunity**\n\nWhere you can make this stage better.",
    ];
    let mut board = BoardBuilder::new(1, "Customer journey");
    board.heading("Customer journey", 0.0);
    let mut previous = None;
    for (index, (stage, question)) in STAGES.iter().enumerate() {
        let wall = board.wall(stage, BoardBuilder::column(index), ROW_TOP);
        board.note(wall, question, Structure);
        for prompt in PROMPTS {
            board.note(wall, prompt, Structure);
        }
        if index == 0 {
            board.note(wall, "Sees a clip of the game on a forum.", Sample);
        }
        if let Some(previous) = previous {
            board.link(previous, wall);
        }
        previous = Some(wall);
    }
    single(board)
}

/// A brainstorm: one question, many ideas, a shortlist and next steps.
pub fn brainstorm() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Brainstorm");
    board.heading("Brainstorm", 0.0);
    let sections = [
        section(
            "Question",
            "Write the problem as \"How might we...?\" Keep it open, specific and short.",
            "How might we make a haunted house feel different on the second visit?",
        ),
        section(
            "Ideas",
            "One idea per note. No judging yet: aim for quantity, set a ten-minute timer, build on each other's notes.",
            "The house remembers what you touched last time.",
        ),
        section(
            "Wild ideas",
            "The silly, expensive and impossible ones. They unlock the good ones, so keep them.",
            "The house is a different house every night.",
        ),
        bare(
            "Shortlist",
            "Move the best three here. For each: what makes it worth trying, and what is the cheapest test?",
        ),
        bare("Next steps", "Who tries what, by when. One owner for each step."),
    ];
    board.sections(5, &sections, &mut no_extras);
    single(board)
}

/// Size of a mind map node (world units).
const NODE_SIZE: V2 = v2(220.0, 80.0);
/// Where the main idea sits, and where the five branches sit around it (centres, world units).
const MAP_CENTER: V2 = v2(660.0, 420.0);
const BRANCHES: [(&str, V2, &str); 5] = [
    ("Who?", v2(0.0, -300.0), "Who is it for?"),
    ("What?", v2(520.0, -150.0), "What exactly is it?"),
    ("Why?", v2(520.0, 170.0), "Why does it matter?"),
    ("How?", v2(0.0, 300.0), "How will it work?"),
    ("When?", v2(-520.0, 0.0), "When does it need to be done?"),
];

/// A mind map: the main idea in the middle, five question branches around it, linked.
pub fn mind_map() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Mind map");
    board.heading("Mind map", 0.0);
    let main = ItemKind::Note { text: "**Main idea**\n\nWrite the topic in a few words.".into() };
    let center = board.loose(main, MAP_CENTER, NODE_SIZE * 1.25, Structure);
    let mut what_branch = center;
    for (title, offset, prompt) in BRANCHES {
        let text = format!("**{title}**\n\n{prompt}");
        let branch = board.loose(ItemKind::Note { text }, MAP_CENTER + offset, NODE_SIZE, Structure);
        board.link(center, branch);
        if title == "What?" {
            what_branch = branch;
        }
    }
    let example_text = "The ghost, not the player, has the key.".to_owned();
    let example_at = MAP_CENTER + BRANCHES[1].1 + v2(0.0, -140.0);
    let example = board.loose(ItemKind::Note { text: example_text }, example_at, NODE_SIZE, Sample);
    board.link(what_branch, example);
    single(board)
}
