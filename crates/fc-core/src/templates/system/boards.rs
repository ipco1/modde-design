//! The system templates that are boards of walls and cards. Each wall's help note says what goes in it and why
//! (structure); the examples are sample content, which "without samples" drops.

use super::build::{BoardBuilder, ROW_TOP, Role, bare, colors, no_extras, section, single, swatch, todo};
use crate::ids::ColorId;
use crate::kinds::Page;
use crate::math::v2;
use crate::model::{Id, ItemKind};
use crate::templates::TemplateContent;

use Role::{Sample, Structure};

/// Size of a scene card in the storyboard (world units).
const SHOT_SIZE: crate::math::V2 = v2(240.0, 160.0);
const SHOT_GAP: f32 = 48.0;

pub fn mood_board() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Mood board");
    board.heading("Mood board", 0.0);
    let inspiration = board.wall("Inspiration", BoardBuilder::column(0), ROW_TOP);
    board.note(
        inspiration,
        "Drop images, GIFs and videos here, or paste a link. Collect more than you need: you cut later.",
        Structure,
    );
    board.note(inspiration, "**Example:** fog over a lake at dawn, shot from low down.", Sample);
    let palette = board.wall("Palette", BoardBuilder::column(1), ROW_TOP);
    board.note(
        palette,
        "Pick four or five colours that repeat across your references: one dominant, one or two supporting, one \
         accent. Click a swatch to change it.",
        Structure,
    );
    for color in 1..=4 {
        board.stack(palette, swatch(ColorId(color)), Sample);
    }
    let type_wall = board.wall("Type", BoardBuilder::column(2), ROW_TOP);
    board.note(
        type_wall,
        "Add a font card for the titles and one for the text. Two families are usually enough.",
        Structure,
    );
    let words = board.wall("Words", BoardBuilder::column(3), ROW_TOP);
    board.note(words, "Three to five words for the feeling you want. Say them out loud: do they fit?", Structure);
    for word in ["Quiet", "Candlelit", "Overgrown"] {
        board.note(words, word, Sample);
    }
    let avoid = board.wall("Not this", BoardBuilder::column(4), ROW_TOP);
    board.note(
        avoid,
        "References that don't fit. Knowing what to avoid is half of a direction, and it ends arguments later.",
        Structure,
    );
    board.note(avoid, "Neon, stock-photo smiles, jump scares.", Sample);
    let mut content = single(board);
    content.colors = colors(&[("Ink", "#18151F"), ("Wax", "#E9DFC8"), ("Rust", "#8A3B2A"), ("Moss", "#4E5B3A")]);
    content
}

pub fn creative_brief() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Creative brief");
    board.heading("Creative brief", 0.0);
    let sections = [
        section(
            "Project",
            "What are we making, for whom, and by when? One short paragraph that anyone could read cold.",
            "A two-minute teaser for a haunted-house game, due Oct 31.",
        ),
        section(
            "Objectives",
            "What must this achieve? Two or three goals you could check at the end.",
            "Get 1,000 wishlists before launch.",
        ),
        section(
            "Audience",
            "Who is it for? What do they already know, like and expect?",
            "Players who like slow, quiet horror.",
        ),
        section(
            "Key message",
            "The one thing they should remember. If it needs an \"and\", it is two messages.",
            "The house remembers everyone who lived in it.",
        ),
        section(
            "Tone and style",
            "Three adjectives for how it should feel, and one for how it should not.",
            "Hushed, candlelit, patient. Never jokey.",
        ),
        bare("Deliverables", "What gets delivered, in which formats and sizes, and who signs it off."),
        section(
            "Timeline and budget",
            "Key dates, review rounds and the money available. Name who approves each round.",
            "First cut Oct 10, final Oct 28. Two review rounds.",
        ),
        bare("References", "Drop references, links and files: what you love, and what you don't want."),
    ];
    let mut extras = |board: &mut BoardBuilder, index: usize, wall: Id| {
        if index == 5 {
            board.stack(wall, todo("Deliverables", &["Teaser, 16:9 and 9:16", "Poster", "Three stills"]), Sample);
        }
    };
    board.sections(4, &sections, &mut extras);
    single(board)
}

pub fn storyboard() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Storyboard");
    board.heading("Storyboard", 0.0);
    let hints = [
        "Establishing shot. Where are we? Show the place before the people.",
        "Who is in the scene, and what do they want?",
        "Detail. What do they notice that we should notice too?",
        "Reaction. Show how it lands on them.",
        "The turn. Something changes: a sound, an arrival, a decision.",
        "Out. How does the scene end, and what does the next one pick up?",
    ];
    let mut previous = None;
    for (index, hint) in hints.iter().enumerate() {
        let left = index as f32 * (SHOT_SIZE.x + SHOT_GAP);
        let center = v2(left, ROW_TOP) + SHOT_SIZE * 0.5;
        let shot = ItemKind::Scene { title: format!("Shot {}", index + 1), body: (*hint).to_owned() };
        let id = board.loose(shot, center, SHOT_SIZE, Structure);
        if let Some(previous) = previous {
            board.link(previous, id);
        }
        previous = Some(id);
    }
    let notes = board.wall("Notes", 0.0, ROW_TOP + SHOT_SIZE.y + SHOT_GAP);
    board.note(
        notes,
        "Camera moves, sound and timing for each shot: one note per shot. Drag a shot card to reorder; the arrows \
         follow.",
        Structure,
    );
    board.note(notes, "Shot 3: the candle flickers before the door opens.", Sample);
    single(board)
}

pub fn project_plan() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Project plan");
    board.heading("Project plan", 0.0);
    let sections = [
        section(
            "Goals",
            "What does done look like? Two or three goals, each one you could check.",
            "Ship a playable demo for the festival.",
        ),
        bare("Scope", "What is in, and what is out. Writing the \"out\" list prevents most arguments later."),
        bare("Milestones", "The dates that matter, in order. A milestone is something you can show."),
        section(
            "Risks",
            "What could go wrong, how likely it is, and what you will do. Review it every week.",
            "Voice actors book up in October: ask in September.",
        ),
    ];
    let mut extras = |board: &mut BoardBuilder, index: usize, wall: Id| {
        if index == 2 {
            board.stack(wall, todo("Milestones", &["Script locked", "First playable", "Festival build"]), Sample);
        }
    };
    board.sections(4, &sections, &mut extras);
    let tasks = [("Write the opening scene", 0), ("Sketch the house", 1), ("Pick the palette", 2)];
    board.kanban("Tasks", &["To do", "Doing", "Done"], &tasks, BoardBuilder::column(4), ROW_TOP, Sample);
    single(board)
}

pub fn character_profile() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Character profile");
    board.heading("Character profile", 0.0);
    let sections = [
        section(
            "Basics",
            "Name, age, where they live, what they do. Add what a stranger would notice first.",
            "**Elsie**, 19 forever. The ghost of the manor's last maid.",
        ),
        section(
            "Wants and fears",
            "What they want, what stops them, what they fear most. A story starts where the want meets the fear.",
            "Wants the house to be lived in again. Fears being forgotten.",
        ),
        bare("Look", "Drop pictures of faces, clothes and places that fit them."),
        section(
            "Voice",
            "A line they would say, the way they would say it. Add how they speak when they are afraid.",
            "> \"You left the door open. Again.\"",
        ),
        bare("Relationships", "Who matters to them, and what each person wants from them."),
    ];
    board.sections(5, &sections, &mut no_extras);
    let page = Page {
        title: "Backstory".into(),
        content: "Write their story before the story starts: where they grew up, the event that made them who \
                  they are, and the one thing they never talk about.\n\nElsie came to the manor in 1921..."
            .into(),
        ..Default::default()
    };
    let size = crate::command::default_size(&ItemKind::Page(Page::default()));
    let left = BoardBuilder::column(5);
    board.loose(ItemKind::Page(page), v2(left, ROW_TOP) + size * 0.5, size, Sample);
    single(board)
}

pub fn weekly_plan() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Weekly plan");
    board.heading("This week", 0.0);
    let focus = board.wall("Focus", BoardBuilder::column(0), ROW_TOP);
    board.note(focus, "Up to three outcomes that would make this week a good one. Everything else is optional.", Structure);
    let days = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Weekend"];
    for (index, day) in days.iter().enumerate() {
        let column = board.wall(day, BoardBuilder::column(index + 1), ROW_TOP);
        let tasks: &[&str] = if index == 0 { &["Plan the week", "Reply to the festival"] } else { &[] };
        let role = if tasks.is_empty() { Structure } else { Sample };
        board.stack(column, todo(day, tasks), role);
    }
    let notes = board.wall("Notes", BoardBuilder::column(days.len() + 1), ROW_TOP);
    board.note(notes, "Anything that doesn't belong to a day. Move it to a day when you know when.", Structure);
    single(board)
}

/// The v3 design's mood board: brief, mood, cast, a to-do list and a sub-board.
pub fn sample_board() -> TemplateContent {
    let cellar_id = 2;
    let mut board = BoardBuilder::new(1, "The Manor");
    board.heading("The Manor", 0.0);
    let brief = board.wall("Brief", BoardBuilder::column(0), ROW_TOP);
    let pitch = "A haunted-house story you play in one sitting. Seven rooms, two endings. Halloween jam, due Sunday.";
    board.note(brief, pitch, Sample);
    board.note(brief, "**Rule**\n\nEvery room changes once you know something new. No jump scares.", Sample);
    let mood = board.wall("Mood", BoardBuilder::column(1), ROW_TOP);
    for color in 1..=5 {
        board.stack(mood, swatch(ColorId(color)), Sample);
    }
    board.note(mood, "**Tone**\n\nQuiet dread. Candles, never flashlights. Things are slightly wrong.", Sample);
    let cast = board.wall("Cast", BoardBuilder::column(2), ROW_TOP);
    let people = [
        "**You** · Player\n\nA courier with a letter for the house. Never seen on screen.",
        "**Elsie** · The ghost\n\nWas the maid. Wants the letter burned, not read.",
        "**Dr. Vale** · Owner of the lab\n\nStill working downstairs. Thinks it is 1921.",
    ];
    for person in people {
        board.note(cast, person, Sample);
    }
    let sunday = board.wall("Before Sunday", BoardBuilder::column(3), ROW_TOP);
    let tasks = ["Write Act I scenes", "Bind every scene to a screen", "Ghost float timing", "Playtest with 3 people"];
    board.stack(sunday, todo("Before Sunday", &tasks), Sample);
    board.board_card(cellar_id, "Act II · The cellar", BoardBuilder::column(4), ROW_TOP);

    let mut cellar = BoardBuilder::new(cellar_id, "Act II · The cellar");
    let rooms = cellar.wall("The cellar", 0.0, ROW_TOP);
    cellar.note(rooms, "Jars of something. A door with light under it, and a voice counting.", Sample);
    let mut content = TemplateContent { boards: vec![board.finish(), cellar.finish()], ..Default::default() };
    content.colors = colors(&[
        ("Ink", "#16131C"),
        ("Wax", "#E8DFC9"),
        ("Rust", "#8A3B2A"),
        ("Moss", "#4E5B3A"),
        ("Flame", "#D9A13B"),
    ]);
    content
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walls_start_under_the_heading() {
        let content = mood_board();
        let root = content.root().unwrap();
        let first_wall = root.doc.items.iter().find(|item| matches!(item.kind, ItemKind::Wall { .. })).unwrap();
        let top = first_wall.transform.pos.y - first_wall.transform.size.y * 0.5;
        assert_eq!(top, ROW_TOP);
        assert!(first_wall.transform.size.y > crate::wall::EMPTY_HEIGHT - 1.0);
    }
}
