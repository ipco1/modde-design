//! System templates for creative projects: a vision board, a brand strategy, a motion brief, a photoshoot plan, a game
//! design one-pager, a world bible, a website plan and a retrospective. Help notes are structure; the examples (a
//! haunted-house game) are sample content.
//
// ponytail: the help notes follow each method's usual boxes (brand positioning statement, shot table, one-pager
// sections, retrospective columns) and are the lead's own wording; the examples are invented. The owner can rewrite
// both; `Role::Sample` marks what "without samples" drops.

use super::build::{BoardBuilder, Role, bare, colors, no_extras, section, single, swatch, table, todo};
use crate::ids::ColorId;
use crate::math::{V2, v2};
use crate::model::Id;
use crate::templates::TemplateContent;

use Role::{Sample, Structure};

/// Size of a table that sits under the walls (world units): five columns of the default width.
const TABLE_SIZE: V2 = v2(800.0, 320.0);
/// Rows a table starts with, numbered by their first cell.
const TABLE_ROWS: usize = 6;

/// A table of [`TABLE_ROWS`] numbered empty rows under `walls` of `board`, in a row of its own.
fn table_below(board: &mut BoardBuilder, walls: &[Id], title: &str, columns: &[&str]) {
    let top = board.bottom_of(walls);
    let numbers: Vec<String> = (1..=TABLE_ROWS).map(|number| number.to_string()).collect();
    let rows: Vec<[&str; 1]> = numbers.iter().map(|number| [number.as_str()]).collect();
    let row_refs: Vec<&[&str]> = rows.iter().map(|row| row.as_slice()).collect();
    let list = table(title, columns, &row_refs);
    board.loose(list, v2(0.0, top) + TABLE_SIZE * 0.5, TABLE_SIZE, Structure);
}

/// A vision board: what the finished thing looks like and feels like, and the first steps toward it.
pub fn vision_board() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Vision board");
    board.heading("Vision board", 0.0);
    let sections = [
        section(
            "The vision",
            "Describe the finished thing in the present tense, as if you were standing in it. A short paragraph, \
             written for yourself.",
            "Hollow Manor opens every October. People queue at the door and nobody talks.",
        ),
        section(
            "Why it matters",
            "What does it give you, or the people it is for? Write the reason you can still believe on a bad day.",
            "A small, strange place that people remember for years.",
        ),
        bare(
            "Pictures",
            "Drop the images, GIFs and clips that look like the vision. Choose with your gut: if it makes you want to \
             start, keep it.",
        ),
        section(
            "Words",
            "Five words you want people to use about it, and a few you never want to hear.",
            "Yes: patient, handmade, quiet. No: loud, slick.",
        ),
        section(
            "Colours",
            "The few colours that carry the feeling. Click a swatch to change it.",
            "Candle yellow, soot and old paper.",
        ),
        bare(
            "Signs it is working",
            "What will you see or be able to do in a month, in six months, in a year? Make each sign something you \
             can check.",
        ),
        bare("First steps", "Three things you can do this week, each small enough to finish. Tick them off here."),
    ];
    let mut extras = |board: &mut BoardBuilder, index: usize, wall: Id| match index {
        4 => {
            for color in 1..=3 {
                board.stack(wall, swatch(ColorId(color)), Sample);
            }
        }
        6 => {
            board.stack(wall, todo("This week", &[]), Structure);
        }
        _ => {}
    };
    board.sections(4, &sections, &mut extras);
    let mut content = single(board);
    content.colors = colors(&[("Candle", "#D9A13B"), ("Soot", "#1C1A1F"), ("Paper", "#E9DFC8")]);
    content
}

/// A brand strategy: why it exists, who it is for and how it speaks, before any logo is drawn.
pub fn brand_strategy() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Brand strategy");
    board.heading("Brand strategy", 0.0);
    let sections = [
        section(
            "Purpose",
            "Why does this exist beyond making money? Finish the sentence \"We exist so that...\".",
            "We exist so that a small house can tell a big story.",
        ),
        section(
            "Audience",
            "Describe one real person, not a demographic: what they care about, what they use today, what annoys \
             them about it.",
            "Marta runs a seasonal haunted barn and has no studio.",
        ),
        section(
            "Positioning",
            "For [who], [name] is the [category] that [main benefit], because [reason to believe]. Fill it in, then \
             cut it down.",
            "For people who like to be unsettled, not startled, Hollow Manor is the slow haunted-house game that \
             remembers you.",
        ),
        section(
            "Personality",
            "If the brand were a person at a party, who would they be? Three adjectives, and one thing they are not.",
            "Quiet, exact, a little sad. Never jokey.",
        ),
        section(
            "Voice",
            "How it talks: sentence length, words it likes, words it never uses. Add a line that sounds like us and \
             one that doesn't.",
            "\"The door is open.\" Not: \"Spooky doors ahead!\"",
        ),
        section(
            "Values",
            "Three beliefs that decide what you do when it is hard. A value that costs nothing isn't one.",
            "We cut a scare before we cut a story beat.",
        ),
        bare("Promise", "What people can count on every time they meet the brand, in one sentence you could print."),
        bare("Proof", "The facts, stories and details that make the promise believable."),
    ];
    board.sections(4, &sections, &mut no_extras);
    single(board)
}

/// A brief for a motion piece: what it says, where it plays, how things move and what is needed to make it.
pub fn motion_brief() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Motion brief");
    board.heading("Motion brief", 0.0);
    let sections = [
        section(
            "Idea",
            "What happens, in two sentences, and the one thing the viewer should feel at the end.",
            "A door opens by itself. The viewer should feel invited, and a little afraid.",
        ),
        section(
            "Where it plays",
            "Format and size, length, frame rate and whether it loops. Say where it will be seen: a phone, a screen, \
             a projector.",
            "16:9 and 9:16, 15 s, 30 fps, no loop. Muted autoplay on social.",
        ),
        bare(
            "Style frames",
            "Drop two or three frames of the finished look: colour, type and texture. Get these approved before you \
             animate anything.",
        ),
        section(
            "Beats",
            "One note per beat, in order, with its length in seconds. Draw each beat as a frame in a design space, \
             then animate it in Motion.",
            "0–2 s: the door, closed. A candle flickers.",
        ),
        section(
            "Motion language",
            "How things move: fast or slow, snappy or soft, where they ease. Choose one feeling and use it for \
             everything.",
            "Slow, with a long ease-out. Nothing bounces.",
        ),
        bare(
            "Sound",
            "Music, effects and voice, with the moments they land on. Sound sets the timing, so decide it first.",
        ),
        bare("Assets", "Everything that has to arrive before work starts. Tick each one when it is in the project."),
        bare("Review rounds", "The dates, who gives notes and how many rounds are included. A round is one list."),
    ];
    let mut extras = |board: &mut BoardBuilder, index: usize, wall: Id| {
        if index == 6 {
            let tasks = ["Logo as a vector", "Fonts licensed", "Photos cleared", "Voice recorded"];
            board.stack(wall, todo("Before animating", &tasks), Sample);
        }
    };
    board.sections(4, &sections, &mut extras);
    single(board)
}

/// A photoshoot plan: the idea, the look, the places, the people and the shots in the order you take them.
pub fn photoshoot_plan() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Photoshoot plan");
    board.heading("Photoshoot plan", 0.0);
    let sections = [
        section(
            "Concept",
            "The idea in a sentence and the feeling in three words. Which picture must come out of the day?",
            "A woman at an open door, lit by one candle. Hushed, cold, patient.",
        ),
        bare("Look and wardrobe", "Clothes, hair, make-up and props for each setup, with a reference for every item."),
        section(
            "Locations",
            "Where, with the address, the light at your hours, the permissions needed and a plan B for rain.",
            "The old rectory hall. Window light until 16:00.",
        ),
        bare(
            "People",
            "Who is in front of the camera and who is behind it, with a phone number each. Note who signs releases.",
        ),
        bare(
            "Schedule",
            "Call time, setups in order, meals and wrap. Put the shot you can't miss first, or in the best light.",
        ),
        bare("Gear", "Cameras, lenses, lights, stands and spares. Tick each one when it is in the bag."),
    ];
    let mut extras = |board: &mut BoardBuilder, index: usize, wall: Id| {
        if index == 5 {
            let gear = ["Camera and spare battery", "Cards, formatted", "One reflector", "Gaffer tape"];
            board.stack(wall, todo("Packing", &gear), Sample);
        }
    };
    let walls = board.sections(3, &sections, &mut extras);
    table_below(&mut board, &walls, "Shots", &["Shot", "Setup", "Light", "Pose or action", "Done"]);
    single(board)
}

/// A game design one-pager: the whole game on a page, small enough to argue about.
pub fn game_design() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Game design one-pager");
    board.heading("Game design one-pager", 0.0);
    let sections = [
        section(
            "Concept",
            "The game in one sentence, then the one thing no other game does.",
            "You explore a haunted house that remembers what you touched.",
        ),
        section(
            "Player fantasy",
            "What does the player get to be or feel? Write it as \"You are...\".",
            "You are the first visitor in a hundred years.",
        ),
        section(
            "Core loop",
            "What the player does again and again, in three or four steps. If the loop isn't fun alone, nothing built \
             on it will be.",
            "Enter a room, notice a detail, make a choice, see the house react.",
        ),
        bare("Mechanics", "The rules and verbs: what the player can do, what stops them and how it is measured."),
        bare(
            "Progression",
            "How the game grows: new abilities, places or stakes. When does the player first feel stronger?",
        ),
        bare("World and story", "Where and when, who is there and what is at stake. Only what the play needs."),
        bare("Art direction", "The look, the camera and the three references that define it. Drop the images here."),
        bare("Audio", "The music and sound that carry the mood, and where you use silence."),
        bare("Scope", "Platform, length, team and dates. List what you will cut first if time runs out."),
        bare(
            "Risks",
            "What could kill it: untested tech, a mechanic nobody has tried, one person who knows everything. Name a \
             test for each.",
        ),
    ];
    board.sections(5, &sections, &mut no_extras);
    single(board)
}

/// A world bible: the facts a writer or artist needs so every story set in this world agrees.
pub fn worldbuilding() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Worldbuilding");
    board.heading("Worldbuilding", 0.0);
    let sections = [
        section(
            "Premise",
            "What makes this world different from ours, in one sentence? Everything else should follow from it.",
            "The dead stay in the house they died in, and the house keeps them.",
        ),
        bare(
            "Geography",
            "Places and the distances between them, climate and what grows. Draw a rough map and drop it here.",
        ),
        bare(
            "History",
            "Five events that explain how things are now. For each: who won, who lost, who still remembers.",
        ),
        bare("Peoples and cultures", "Who lives here, and what they eat, believe, fear and wear. One note per group."),
        section(
            "Power",
            "Who holds it and how: magic, technology, money or law. What does it cost, and who pays?",
            "The families who own houses with the oldest ghosts.",
        ),
        bare(
            "Conflicts",
            "Two groups who want the same thing. Leave the tension unresolved: that is where stories live.",
        ),
        bare("Daily life", "An ordinary day from morning to night. Small details here make the rest believable."),
        bare("Secrets", "What the world hides from its own people, and who knows. What breaks if it comes out?"),
    ];
    board.sections(4, &sections, &mut no_extras);
    single(board)
}

/// A website plan: the goal, the pages, what has to be written and what to check before launch.
pub fn website_plan() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Website plan");
    board.heading("Website plan", 0.0);
    let sections = [
        section(
            "Goal",
            "What should a visitor do in the first minute? Pick one main action and design everything around it.",
            "Join the waitlist.",
        ),
        section(
            "Audience",
            "Who visits, what they already know, which device they use and what they came to find.",
            "Horror fans on a phone, after watching a clip.",
        ),
        bare(
            "Look and tone",
            "Three reference sites, the palette and the type. Say what you like about each one in a line.",
        ),
        bare(
            "Content to write",
            "What has to be written or shot before design can finish. Tick each one when it is done.",
        ),
        bare("Launch checklist", "What you check on the day, so that nothing obvious breaks."),
    ];
    let mut extras = |board: &mut BoardBuilder, index: usize, wall: Id| match index {
        3 => {
            let content = ["Home page copy", "Three photos", "Clip, 30 seconds", "Privacy text"];
            board.stack(wall, todo("Content", &content), Sample);
        }
        4 => {
            let checks = ["Links work", "Works on a phone", "Titles and descriptions", "Images compressed"];
            board.stack(wall, todo("Before launch", &checks), Structure);
        }
        _ => {}
    };
    let walls = board.sections(5, &sections, &mut extras);
    table_below(&mut board, &walls, "Pages", &["Page", "Purpose", "Main action", "Content", "Status"]);
    single(board)
}

/// A retrospective: what to keep, what to change and who does what about it.
pub fn retrospective() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Retrospective");
    board.heading("Retrospective", 0.0);
    let sections = [
        section(
            "What went well",
            "What worked and should be repeated? Name a habit or a decision, not only the result.",
            "We playtested every Friday, so the bugs were small.",
        ),
        section(
            "What did not",
            "What slowed us or went wrong? Describe the situation, not the person.",
            "Art arrived after the rooms were built.",
        ),
        bare("What puzzled us", "Questions and surprises we can't explain yet. Leave them open: someone may know."),
        bare("Ideas", "What we could try next time. One idea per note, so each can be picked or dropped."),
        bare("Actions", "Pick the two or three that matter. Each gets one owner and one date."),
    ];
    let mut extras = |board: &mut BoardBuilder, index: usize, wall: Id| {
        if index == 4 {
            board.stack(wall, todo("Actions", &[]), Structure);
        }
    };
    board.sections(5, &sections, &mut extras);
    single(board)
}
