//! The system templates that are boards of walls and cards. Help texts are structure; examples are sample content.

use super::build::{BoardBuilder, ROW_TOP, Role, colors, single, swatch, todo};
use crate::ids::ColorId;
use crate::kinds::{Kanban, KanbanColumn, Page, Ticket};
use crate::math::v2;
use crate::model::ItemKind;
use crate::templates::TemplateContent;

use Role::{Sample, Structure};

/// Width of a heading that spans a few walls (world units).
const HEADING_WIDTH: f32 = 600.0;
/// Size of a scene card in the storyboard (world units).
const SHOT_SIZE: crate::math::V2 = v2(240.0, 160.0);
const SHOT_GAP: f32 = 48.0;

pub fn mood_board() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Mood board");
    board.heading("Mood board", 0.0, HEADING_WIDTH);
    let inspiration = board.wall("Inspiration", BoardBuilder::column(0), ROW_TOP);
    board.note(inspiration, "Drop images, GIFs and videos here, or paste a link.", Structure);
    board.note(inspiration, "**Example:** fog over a lake at dawn, shot from low down.", Sample);
    let palette = board.wall("Palette", BoardBuilder::column(1), ROW_TOP);
    board.note(palette, "Pick four or five colours. Click a swatch to change it.", Structure);
    for color in 1..=4 {
        board.stack(palette, swatch(ColorId(color)), Sample);
    }
    let type_wall = board.wall("Type", BoardBuilder::column(2), ROW_TOP);
    board.note(type_wall, "Add a font card for the titles and one for the text.", Structure);
    let words = board.wall("Words", BoardBuilder::column(3), ROW_TOP);
    board.note(words, "Words that describe the feel.", Structure);
    for word in ["Quiet", "Candlelit", "Overgrown"] {
        board.note(words, word, Sample);
    }
    let mut content = single(board);
    content.colors = colors(&[("Ink", "#18151F"), ("Wax", "#E9DFC8"), ("Rust", "#8A3B2A"), ("Moss", "#4E5B3A")]);
    content
}

pub fn creative_brief() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Creative brief");
    board.heading("Creative brief", 0.0, HEADING_WIDTH);
    let sections = [
        ("Project", "What are we making, and by when?", "A two-minute teaser for a haunted-house game, due October 31."),
        ("Audience", "Who is it for? What do they already know?", "Players who like slow, quiet horror more than jump scares."),
        ("Message", "The one thing they should remember.", "The house remembers everyone who lived in it."),
    ];
    for (index, (title, help, example)) in sections.iter().enumerate() {
        let column = board.wall(title, BoardBuilder::column(index), ROW_TOP);
        board.note(column, help, Structure);
        board.note(column, example, Sample);
    }
    let deliverables = board.wall("Deliverables", BoardBuilder::column(3), ROW_TOP);
    board.note(deliverables, "What gets delivered, in which formats.", Structure);
    board.stack(deliverables, todo("Deliverables", &["Teaser, 16:9 and 9:16", "Poster", "Three stills"]), Sample);
    let references = board.wall("References", BoardBuilder::column(4), ROW_TOP);
    board.note(references, "Drop references, links and files here.", Structure);
    single(board)
}

pub fn storyboard() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Storyboard");
    board.heading("Storyboard", 0.0, HEADING_WIDTH);
    let hints = [
        "Wide: show where we are.",
        "Medium: who is there.",
        "Close-up: what they notice.",
        "Reaction.",
        "The turn: something changes.",
        "Out: how the scene ends.",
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
    board.note(notes, "Sound, camera moves and timing for each shot.", Structure);
    board.note(notes, "Shot 3: the candle flickers before the door opens.", Sample);
    single(board)
}

pub fn project_plan() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Project plan");
    board.heading("Project plan", 0.0, HEADING_WIDTH);
    let goals = board.wall("Goals", BoardBuilder::column(0), ROW_TOP);
    board.note(goals, "What does done look like? Two or three goals.", Structure);
    board.note(goals, "Ship a playable demo for the festival.", Sample);
    let milestones = board.wall("Milestones", BoardBuilder::column(1), ROW_TOP);
    board.stack(milestones, todo("Milestones", &["Script locked", "First playable", "Festival build"]), Sample);
    let risks = board.wall("Risks", BoardBuilder::column(2), ROW_TOP);
    board.note(risks, "What could go wrong, and what you'll do about it.", Structure);
    board.note(risks, "Voice actors book up in October: ask in September.", Sample);
    let columns = ["To do", "Doing", "Done"].map(|name| KanbanColumn { id: Default::default(), name: name.into(), color: None });
    let tickets = [("Write the opening scene", 0), ("Sketch the house", 1), ("Pick the palette", 2)]
        .map(|(title, column)| Ticket { title: title.into(), column: crate::ids::ColumnId(column), ..Default::default() });
    let kanban = Kanban { title: "Tasks".into(), columns: columns.to_vec(), tickets: tickets.to_vec() };
    let size = crate::command::default_size(&ItemKind::Kanban(Kanban::default()));
    let left = BoardBuilder::column(3);
    board.loose(ItemKind::Kanban(kanban), v2(left, ROW_TOP) + size * 0.5, size, Sample);
    single(board)
}

pub fn character_profile() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Character profile");
    board.heading("Character profile", 0.0, HEADING_WIDTH);
    let basics = board.wall("Basics", BoardBuilder::column(0), ROW_TOP);
    board.note(basics, "Name, age, where they live, what they do.", Structure);
    board.note(basics, "**Elsie**, 19 forever. The ghost of the manor's last maid.", Sample);
    let wants = board.wall("Wants and fears", BoardBuilder::column(1), ROW_TOP);
    board.note(wants, "What they want, what stops them, what they fear most.", Structure);
    board.note(wants, "Wants the house to be lived in again. Fears being forgotten.", Sample);
    let look = board.wall("Look", BoardBuilder::column(2), ROW_TOP);
    board.note(look, "Drop pictures of faces, clothes and places that fit them.", Structure);
    let voice = board.wall("Voice", BoardBuilder::column(3), ROW_TOP);
    board.note(voice, "A line they would say, the way they'd say it.", Structure);
    board.note(voice, "> \"You left the door open. Again.\"", Sample);
    let page = Page {
        title: "Backstory".into(),
        content: "Write their story before the story starts.\n\nElsie came to the manor in 1921...".into(),
        ..Default::default()
    };
    let size = crate::command::default_size(&ItemKind::Page(Page::default()));
    let left = BoardBuilder::column(4);
    board.loose(ItemKind::Page(page), v2(left, ROW_TOP) + size * 0.5, size, Sample);
    single(board)
}

pub fn weekly_plan() -> TemplateContent {
    let mut board = BoardBuilder::new(1, "Weekly plan");
    board.heading("This week", 0.0, HEADING_WIDTH);
    let days = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Weekend"];
    for (index, day) in days.iter().enumerate() {
        let column = board.wall(day, BoardBuilder::column(index), ROW_TOP);
        let tasks: &[&str] = if index == 0 { &["Plan the week", "Reply to the festival"] } else { &[] };
        let role = if tasks.is_empty() { Structure } else { Sample };
        board.stack(column, todo(day, tasks), role);
    }
    let notes = board.wall("Notes", BoardBuilder::column(days.len()), ROW_TOP);
    board.note(notes, "Anything that doesn't belong to a day.", Structure);
    single(board)
}

/// The v3 design's mood board: brief, mood, cast, a to-do list and a sub-board.
pub fn sample_board() -> TemplateContent {
    let cellar_id = 2;
    let mut board = BoardBuilder::new(1, "The Manor");
    board.heading("The Manor", 0.0, HEADING_WIDTH);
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
