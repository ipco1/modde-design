//! System templates for making things: a project brief, a shot list, a character design sheet, a style guide, a
//! pitch deck (zone frames as slides), a story outline, meeting notes and a content calendar. Help notes are
//! structure; the examples (a haunted-house game) are sample content.

use super::build::{BoardBuilder, ROW_TOP, Role, bare, colors, no_extras, section, single, swatch, table, todo};
use crate::ids::ColorId;
use crate::math::{V2, v2};
use crate::model::{Id, ItemKind};
use crate::templates::TemplateContent;

use Role::{Sample, Structure};

/// The management side of a project: scope, people, dates, money and risks.
pub fn project_brief() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Project brief");
    board.heading("Project brief", 0.0);
    let sections = [
        section(
            "Overview",
            "What is this project, and why now? Two or three sentences a newcomer could repeat.",
            "A one-sitting haunted-house game for the Halloween jam.",
        ),
        section(
            "Goals",
            "What must be true when it is done? Each goal should be something you can check.",
            "Playable start to end in 20 minutes.",
        ),
        section(
            "Scope",
            "What is in, and what is out. The \"out\" list is the one that saves you later.",
            "In: seven rooms, two endings. Out: voice acting.",
        ),
        bare("People", "Who decides, who does the work, who needs to be told. One name per role."),
        bare("Timeline", "The dates that matter and who signs each one off."),
        bare("Budget", "What you can spend, in money and in hours, and what happens if it runs out."),
        section(
            "Risks and assumptions",
            "What you are assuming, and what could go wrong. Write what you will do about each.",
            "Assumes two weekends of playtesting.",
        ),
        bare("Approvals", "What has to be agreed before work starts, and by whom."),
    ];
    let mut extras = |board: &mut BoardBuilder, index: usize, wall: Id| {
        if index == 7 {
            board.stack(wall, todo("Before kickoff", &["Scope agreed", "Budget agreed", "Dates agreed"]), Structure);
        }
    };
    board.sections(4, &sections, &mut extras);
    single(board)
}

/// Size of the shot list table (world units): six columns of the default width.
const SHOT_TABLE_SIZE: V2 = v2(960.0, 360.0);
/// Shots the empty list starts with.
const SHOT_ROWS: usize = 8;

/// A shot list: one row per setup, with the columns a crew reads on set.
pub fn shot_list() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Shot list");
    board.heading("Shot list", 0.0);
    let numbers: Vec<String> = (1..=SHOT_ROWS).map(|number| number.to_string()).collect();
    let rows: Vec<[&str; 1]> = numbers.iter().map(|number| [number.as_str()]).collect();
    let row_refs: Vec<&[&str]> = rows.iter().map(|row| row.as_slice()).collect();
    let columns = ["Shot", "Scene", "Size and angle", "Description", "Sound", "Status"];
    let list = table("Shots", &columns, &row_refs);
    board.loose(list, v2(0.0, ROW_TOP) + SHOT_TABLE_SIZE * 0.5, SHOT_TABLE_SIZE, Structure);
    let left = SHOT_TABLE_SIZE.x + 48.0;
    let help = "One row per setup, in shooting order. Size: wide, medium, close-up. Angle: eye level, low, high, \
                over the shoulder. Write the sound you need to record next to the picture, not in another list.";
    board.loose(ItemKind::Note { text: help.into() }, v2(left + 140.0, ROW_TOP + 90.0), v2(280.0, 180.0), Structure);
    let example = "**Example row**\n\n1 · Scene 3 · Wide, low · The door opens by itself · Wind, a clock · To shoot";
    board.loose(ItemKind::Note { text: example.into() }, v2(left + 140.0, ROW_TOP + 300.0), v2(280.0, 120.0), Sample);
    single(board)
}

/// A character design sheet: the views and details an artist needs to draw the character the same every time.
pub fn character_sheet() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Character design sheet");
    board.heading("Character design sheet", 0.0);
    let sections = [
        bare("Turnaround", "Drop the front, side and back views. Keep the head, shoulders and feet on the same lines."),
        bare("Expressions", "Six faces: neutral, happy, angry, afraid, sad, surprised. Make the eyes and mouth clear."),
        bare("Costume", "Clothes, layers and what changes from scene to scene. Add close-ups of details."),
        bare("Props", "What they carry or wear, with a close-up of each one."),
        section(
            "Colour",
            "The colours of skin, hair, clothes and one accent. Click a swatch to change it.",
            "Pale wax, soot black, one candle-yellow ribbon.",
        ),
        section(
            "Shape and silhouette",
            "Fill the silhouette black: do you still know who it is? Describe the three basic shapes that build them.",
            "Tall triangle body, round head, thin hands.",
        ),
    ];
    let mut extras = |board: &mut BoardBuilder, index: usize, wall: Id| {
        if index == 4 {
            for color in 1..=4 {
                board.stack(wall, swatch(ColorId(color)), Sample);
            }
        }
    };
    board.sections(3, &sections, &mut extras);
    let mut content = single(board);
    content.colors = colors(&[("Wax", "#E9DFC8"), ("Soot", "#1C1A1F"), ("Ribbon", "#D9A13B"), ("Shadow", "#5A4B63")]);
    content
}

/// A style guide: the rules that keep a brand or a project looking like itself.
pub fn style_guide() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Style guide");
    board.heading("Style guide", 0.0);
    let sections = [
        bare("Logo", "Drop the logo, its clear space and the smallest size it can be shown at. Add what never to do to it."),
        section(
            "Colour",
            "Primary, secondary and neutrals. Name each one and give its value. Click a swatch to change it.",
            "Ink, wax and rust, with one flame accent.",
        ),
        bare("Typography", "The fonts for headings and for text, with the sizes and weights you use."),
        bare("Imagery", "What photos and illustrations look like here. Show two that fit and two that don't."),
        section(
            "Voice and tone",
            "Three adjectives for how we sound, a line that sounds like us and a line that doesn't.",
            "Quiet, exact, a little sad. \"The door is open.\" Not: \"Spooky doors ahead!\"",
        ),
        bare("Layout and spacing", "The grid, the margins and the few things that always stay the same."),
    ];
    let mut extras = |board: &mut BoardBuilder, index: usize, wall: Id| {
        if index == 1 {
            for color in 1..=4 {
                board.stack(wall, swatch(ColorId(color)), Sample);
            }
        }
    };
    board.sections(3, &sections, &mut extras);
    let mut content = single(board);
    content.colors = colors(&[("Ink", "#18151F"), ("Wax", "#E9DFC8"), ("Rust", "#8A3B2A"), ("Flame", "#D9A13B")]);
    content
}

/// Size of a slide (world units, 16:9) and the gap between slides.
const SLIDE_SIZE: V2 = v2(960.0, 540.0);
const SLIDE_GAP: f32 = 160.0;
/// Where a slide's heading and help note start inside the slide.
const SLIDE_MARGIN: f32 = 48.0;
const SLIDE_HEADING_FONT: f32 = 40.0;
const SLIDE_HEADING_HEIGHT: f32 = 56.0;
const SLIDE_HEADING_CHAR_WIDTH: f32 = 0.65;
const SLIDE_NOTE_SIZE: V2 = v2(640.0, 160.0);

/// A pitch deck: one zone frame per slide, in slide order, each with a heading and what to put on it. Present it
/// with "Present zones as slides".
pub fn pitch_deck() -> TemplateContent {
    const SLIDES: [(&str, &str); 8] = [
        ("Cover", "The name, one line that says what it is, and one image that carries the mood."),
        ("The problem", "What is broken or missing, for whom. One concrete scene beats a statistic."),
        ("The idea", "What you make and how it solves it. Show it before you explain it."),
        ("Who it is for", "The people who will love it first, and how you know."),
        ("How it works", "Three steps at most, with a picture for each."),
        ("Look and feel", "A few references and the palette: what it will feel like to meet it."),
        ("Plan", "What gets made, by whom and when. Three milestones are enough."),
        ("The ask", "What you need from this audience, in one sentence, and the next step."),
    ];
    let mut board = BoardBuilder::new(1, "Pitch deck");
    board.heading("Pitch deck", 0.0);
    for (index, (title, help)) in SLIDES.iter().enumerate() {
        let top_left = v2(index as f32 * (SLIDE_SIZE.x + SLIDE_GAP), ROW_TOP);
        board.zone(&format!("{} {title}", index + 1), index as f64 + 1.0, top_left, SLIDE_SIZE);
        let width = title.chars().count() as f32 * SLIDE_HEADING_FONT * SLIDE_HEADING_CHAR_WIDTH;
        let heading_at = top_left + v2(SLIDE_MARGIN + width * 0.5, SLIDE_MARGIN + SLIDE_HEADING_HEIGHT * 0.5);
        let heading = ItemKind::Text { text: (*title).to_owned(), font_size: SLIDE_HEADING_FONT };
        board.loose(heading, heading_at, v2(width, SLIDE_HEADING_HEIGHT), Structure);
        let note_at = top_left + v2(SLIDE_MARGIN, SLIDE_MARGIN * 2.0 + SLIDE_HEADING_HEIGHT) + SLIDE_NOTE_SIZE * 0.5;
        board.loose(ItemKind::Note { text: (*help).to_owned() }, note_at, SLIDE_NOTE_SIZE, Structure);
    }
    let example = "**Example:** Hollow Manor. A haunted-house game you play in one sitting.";
    let example_at = v2(SLIDE_MARGIN, 360.0 + ROW_TOP) + SLIDE_NOTE_SIZE * 0.5;
    board.loose(ItemKind::Note { text: example.into() }, example_at, v2(640.0, 80.0), Sample);
    single(board)
}

/// A story outline in three acts, with the premise and the theme on either side.
pub fn story_outline() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Story outline");
    board.heading("Story outline", 0.0);
    let sections = [
        section(
            "Logline",
            "One sentence: who wants what, and what stands in the way. If you can't write it, the story isn't ready.",
            "A courier must deliver a letter to a house that doesn't want it read.",
        ),
        section(
            "Act I · Setup",
            "Show the normal world, the hero's want and the event that breaks it. One note per scene.",
            "Anna arrives at the manor in a storm.",
        ),
        section(
            "Act II · Confrontation",
            "Each try costs more than the last. Put the midpoint, where the hero learns something that changes the \
             goal, in the middle.",
            "The letter is dated 1921 and has her name on it.",
        ),
        section(
            "Act III · Resolution",
            "The hardest choice, then the new normal. The ending lands only if the hero makes the choice.",
            "She burns the letter she came to deliver.",
        ),
        bare("Theme", "What is it really about, in one line? Check that every act pushes on it."),
    ];
    board.sections(5, &sections, &mut no_extras);
    single(board)
}

/// Meeting notes: agenda, what was said, what was decided and who does what.
pub fn meeting_notes() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Meeting notes");
    board.heading("Meeting notes", 0.0);
    let sections = [
        bare("Who and when", "Date, time and who is there. Write down who is missing."),
        bare("Agenda", "The two or three things the meeting is for. Share it before, not during."),
        bare("Notes", "What was said that you will need later. One note per topic."),
        bare("Decisions", "What was decided, in one line each. If nobody wrote it, it wasn't decided."),
        bare("Action items", "Who does what by when. Tick them off here, and carry the rest to the next meeting."),
    ];
    let mut extras = |board: &mut BoardBuilder, index: usize, wall: Id| match index {
        1 => {
            board.stack(wall, todo("Agenda", &["Where are we?", "What is blocked?", "What next?"]), Sample);
        }
        4 => {
            board.stack(wall, todo("Action items", &[]), Structure);
        }
        _ => {}
    };
    board.sections(5, &sections, &mut extras);
    single(board)
}

/// A content calendar: what you say, where, and how an idea moves to published.
pub fn content_calendar() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Content calendar");
    board.heading("Content calendar", 0.0);
    let sections = [
        section(
            "Pillars",
            "Three or four themes everything you publish fits under. If it fits none, don't publish it.",
            "Behind the scenes, history of the house, tips.",
        ),
        section(
            "Channels and rhythm",
            "Where you publish and how often. Pick a rhythm you can keep for three months.",
            "Newsletter every Friday. Clips on Tuesday.",
        ),
    ];
    board.sections(1, &sections, &mut no_extras);
    let tickets = [("Teaser clip: the door", 0), ("Newsletter: how the house was built", 1), ("Poster reveal", 3)];
    let columns = ["Ideas", "Drafting", "Review", "Scheduled", "Published"];
    board.kanban("Posts", &columns, &tickets, BoardBuilder::column(1), ROW_TOP, Sample);
    single(board)
}
