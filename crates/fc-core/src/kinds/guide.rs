//! Step-by-step guides (DR9.4, Storyflow's "Tactics"): a guide is a set of step cards on a board. Each step has
//! two faces: the front, where the user works (title, subtitle, content, image), and the back, the guide for that
//! step (why it matters, how to do it, questions, a weak and a strong example, an exercise).
//!
//! The steps of one guide share a [`GuideId`]; their order is their `number`, and the guide's progress is how many
//! of them are done (DR9.4.5). Guides come from templates (DR9.4, `templates::system`), or the user builds their
//! own (DR9.4.6) with `guide_create` and "Add a step".
//!
//! [`GuideCommand`] is wrapped by `Command::Guide` and serialized as `{"type": "guide", "op": "step_update", ...}`;
//! the MCP tool of an op is `guide_<op>`. `guide_create` allocates the guide's id from the workspace, so the whole
//! enum is applied at workspace level.

use super::{error, wrong_kind};
use crate::assets::AssetId;
use crate::command::{CommandError, Outcome, free_spot};
use crate::ids::GuideId;
use crate::math::{V2, v2};
use crate::model::{Document, Id, Item, ItemKind};
use crate::patch;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Size of a new step card (world units), on the 4 px grid.
// ponytail: the step card's size and layout are the lead's guess (no design yet); tune with the owner.
pub const STEP_SIZE: V2 = v2(320.0, 400.0);
/// Gap between step cards laid out by `guide_create` and "Add a step" (world units).
pub const STEP_GAP: f32 = 32.0;
/// Columns of the grid `guide_create` lays steps out in, unless told otherwise.
pub const DEFAULT_COLUMNS: u32 = 3;
/// Steps a guide can have at most, so a bad call can't fill a board with thousands of cards.
pub const MAX_STEPS: usize = 64;
/// Columns a guide grid can have at most.
const MAX_COLUMNS: u32 = 16;

/// One step of a guide, as a card.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GuideStep {
    /// The guide the step belongs to. `guide_create` gives a new guide its id; read it with `guide_read`.
    pub guide: GuideId,
    /// The guide's name, shown on every step ("Three-act story").
    #[serde(default)]
    pub guide_name: String,
    /// Order of the step in its guide (1 = first). The card shows its place among the guide's steps on the
    /// board, so numbers may have gaps.
    #[serde(default)]
    pub number: u32,
    #[serde(default)]
    pub front: StepFront,
    #[serde(default)]
    pub back: StepBack,
    /// The user finished this step (DR9.4.5).
    #[serde(default)]
    pub is_done: bool,
    /// The card shows its back (the guide) instead of its front (DR9.4.3).
    #[serde(default)]
    pub is_flipped: bool,
}

/// The face of a step where the user works (DR9.4.1).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StepFront {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    /// The user's work on this step. Rich text as Markdown.
    #[serde(default)]
    pub content: String,
    /// An image in `assets/` shown at the top of the front.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<AssetId>,
}

/// The guide for a step (DR9.4.2). Every field is rich text as Markdown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StepBack {
    /// Why the step matters.
    #[serde(default)]
    pub why: String,
    /// How to do it.
    #[serde(default)]
    pub how: String,
    /// Questions to think about.
    #[serde(default)]
    pub questions: String,
    #[serde(default)]
    pub weak_example: String,
    #[serde(default)]
    pub strong_example: String,
    /// A short exercise.
    #[serde(default)]
    pub exercise: String,
}

impl StepBack {
    /// The back's sections in reading order, with their headings, skipping empty ones.
    pub fn sections(&self) -> Vec<(&'static str, &str)> {
        let all = [
            ("Why it matters", self.why.as_str()),
            ("How", self.how.as_str()),
            ("Questions", self.questions.as_str()),
            ("Weak example", self.weak_example.as_str()),
            ("Strong example", self.strong_example.as_str()),
            ("Exercise", self.exercise.as_str()),
        ];
        all.into_iter().filter(|(_, text)| !text.trim().is_empty()).collect()
    }
}

/// How far a guide is (DR9.4.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

/// The steps of `guide` on a board, in order (by number, then by board order).
pub fn steps_of(doc: &Document, guide: GuideId) -> Vec<&Item> {
    let mut steps: Vec<&Item> = doc.items.iter().filter(|item| step(item).is_some_and(|s| s.guide == guide)).collect();
    steps.sort_by_key(|item| step(item).map_or(0, |s| s.number));
    steps
}

/// The guides on a board, in the order their first step appears.
pub fn guides_on(doc: &Document) -> Vec<GuideId> {
    let mut guides: Vec<GuideId> = Vec::new();
    for found in doc.items.iter().filter_map(step) {
        if !guides.contains(&found.guide) {
            guides.push(found.guide);
        }
    }
    guides
}

/// Done and total steps of `guide` on a board.
pub fn progress(doc: &Document, guide: GuideId) -> Progress {
    let steps = steps_of(doc, guide);
    let done = steps.iter().filter(|item| step(item).is_some_and(|s| s.is_done)).count();
    Progress { done, total: steps.len() }
}

/// The step data of an item, if it is a step.
pub fn step(item: &Item) -> Option<&GuideStep> {
    match &item.kind {
        ItemKind::GuideStep(found) => Some(found),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
#[expect(clippy::large_enum_variant, reason = "a command is applied once and dropped; boxing buys nothing")]
pub enum GuideCommand {
    Create(GuideCreate),
    StepAdd(GuideStepAdd),
    StepUpdate(GuideStepUpdate),
    FlipAll(GuideFlipAll),
}

impl GuideCommand {
    pub fn board(&self) -> BoardId {
        match self {
            GuideCommand::Create(create) => create.board,
            GuideCommand::StepAdd(add) => add.board,
            GuideCommand::StepUpdate(update) => update.board,
            GuideCommand::FlipAll(flip) => flip.board,
        }
    }

    /// The existing items the command edits (stamped `edited`). `flip_all` stamps the steps it flips itself.
    pub fn edited_items(&self) -> Vec<Id> {
        match self {
            GuideCommand::StepUpdate(update) => vec![update.item],
            GuideCommand::Create(_) | GuideCommand::StepAdd(_) | GuideCommand::FlipAll(_) => Vec::new(),
        }
    }
}

/// The two faces of one step, as `guide_create` takes them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StepContent {
    #[serde(default)]
    pub front: StepFront,
    #[serde(default)]
    pub back: StepBack,
}

/// Creates your own step-by-step guide (DR9.4.6, the add menu's "New guide"): one step card per entry of `steps`,
/// numbered in order and laid out in a grid. Returns the cards' ids in step order; read the new guide's id with
/// `guide_read`. Add more steps later with `guide_step_add`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GuideCreate {
    pub board: BoardId,
    /// The guide's name, shown on every step.
    pub name: String,
    /// At least one, at most 64.
    pub steps: Vec<StepContent>,
    /// Center of the grid (world units). Default: right of the existing content.
    #[serde(default)]
    pub at: Option<V2>,
    /// Steps per row, 1 to 16. Default 3.
    #[serde(default)]
    pub columns: Option<u32>,
}

/// Adds an empty step right after a step (a step card's menu "Add a step"): same guide, the next number, placed
/// to the right of it. The steps after it move one number up. Returns the new card's id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GuideStepAdd {
    pub board: BoardId,
    /// The step the new one follows.
    pub item: Id,
}

/// Edits a step card: its front (the user's work), its back (the guide), whether it is done, and which face it
/// shows (the card's flip button, DR9.4.3). Fields left out stay as they are. Text fields are rich text as
/// Markdown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GuideStepUpdate {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub guide_name: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    /// An asset id from `media_import`; `null` removes the image.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub image: Option<Option<AssetId>>,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default)]
    pub how: Option<String>,
    #[serde(default)]
    pub questions: Option<String>,
    #[serde(default)]
    pub weak_example: Option<String>,
    #[serde(default)]
    pub strong_example: Option<String>,
    #[serde(default)]
    pub exercise: Option<String>,
    #[serde(default)]
    pub is_done: Option<bool>,
    #[serde(default)]
    pub is_flipped: Option<bool>,
}

/// Flips every step of a guide on a board ("Show every back" / "Show every front", DR9.4.3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GuideFlipAll {
    pub board: BoardId,
    pub guide: GuideId,
    /// `true` shows the backs, `false` the fronts.
    pub is_flipped: bool,
}

/// Applies a guide command. On error nothing is changed.
pub(crate) fn apply(ws: &mut Workspace, cmd: &GuideCommand) -> Result<Outcome, CommandError> {
    let board = cmd.board();
    if ws.board(board).is_none() {
        return error(format!("board {board} does not exist"));
    }
    match cmd {
        GuideCommand::Create(create) => {
            check_create(create)?;
            let guide = GuideId(ws.alloc_id());
            create_steps(doc_mut(ws, board)?, create, guide)
        }
        GuideCommand::StepAdd(add) => step_add(doc_mut(ws, board)?, add),
        GuideCommand::StepUpdate(update) => step_update(doc_mut(ws, board)?, update),
        GuideCommand::FlipAll(flip) => flip_all(doc_mut(ws, board)?, flip),
    }
}

fn doc_mut(ws: &mut Workspace, board: BoardId) -> Result<&mut Document, CommandError> {
    match ws.board_mut(board) {
        Some(found) => Ok(&mut found.doc),
        None => error(format!("board {board} does not exist")),
    }
}

fn check_create(create: &GuideCreate) -> Result<(), CommandError> {
    if create.steps.is_empty() {
        return error("a guide needs at least one step");
    }
    if create.steps.len() > MAX_STEPS {
        return error(format!("a guide has at most {MAX_STEPS} steps"));
    }
    if let Some(columns) = create.columns
        && !(1..=MAX_COLUMNS).contains(&columns)
    {
        return error(format!("columns must be 1 to {MAX_COLUMNS}"));
    }
    if let Some(at) = create.at
        && !(at.x.is_finite() && at.y.is_finite())
    {
        return error("`at` must be a finite point");
    }
    Ok(())
}

fn create_steps(doc: &mut Document, create: &GuideCreate, guide: GuideId) -> Result<Outcome, CommandError> {
    let columns = create.columns.unwrap_or(DEFAULT_COLUMNS) as usize;
    let count = create.steps.len();
    let rows = count.div_ceil(columns);
    let cell = STEP_SIZE + v2(STEP_GAP, STEP_GAP);
    let grid = v2(cell.x * columns.min(count) as f32 - STEP_GAP, cell.y * rows as f32 - STEP_GAP);
    let top_left = match create.at {
        Some(center) => center - grid * 0.5,
        None => free_spot(doc),
    };
    let mut items = Vec::with_capacity(count);
    for (index, content) in create.steps.iter().enumerate() {
        let column = (index % columns) as f32;
        let row = (index / columns) as f32;
        let center = top_left + v2(cell.x * column, cell.y * row) + STEP_SIZE * 0.5;
        let step = GuideStep {
            guide,
            guide_name: create.name.clone(),
            number: index as u32 + 1,
            front: content.front.clone(),
            back: content.back.clone(),
            is_done: false,
            is_flipped: false,
        };
        items.push(doc.add_item(ItemKind::GuideStep(step), center, STEP_SIZE));
    }
    Ok(Outcome { items, ..Default::default() })
}

fn step_add(doc: &mut Document, add: &GuideStepAdd) -> Result<Outcome, CommandError> {
    let Some(after) = doc.item(add.item) else {
        return error(format!("item {} does not exist on this board", add.item));
    };
    let Some(previous) = step(after) else { return Err(wrong_kind(add.item, "guide step", &after.kind)) };
    let guide = previous.guide;
    let number = previous.number + 1;
    let step = GuideStep { guide, guide_name: previous.guide_name.clone(), number, ..Default::default() };
    let transform = &after.transform;
    let center = transform.pos + v2(transform.size.x + STEP_GAP, 0.0);
    let size = transform.size;
    for item in &mut doc.items {
        if let ItemKind::GuideStep(later) = &mut item.kind
            && later.guide == guide
            && later.number >= number
        {
            later.number += 1;
        }
    }
    let id = doc.add_item(ItemKind::GuideStep(step), center, size);
    Ok(Outcome { items: vec![id], ..Default::default() })
}

fn step_update(doc: &mut Document, update: &GuideStepUpdate) -> Result<Outcome, CommandError> {
    let Some(item) = doc.item_mut(update.item) else {
        return error(format!("item {} does not exist on this board", update.item));
    };
    let ItemKind::GuideStep(step) = &mut item.kind else {
        return Err(wrong_kind(update.item, "guide step", &item.kind));
    };
    patch::set(&mut step.guide_name, &update.guide_name);
    patch::set(&mut step.front.title, &update.title);
    patch::set(&mut step.front.subtitle, &update.subtitle);
    patch::set(&mut step.front.content, &update.content);
    patch::set(&mut step.front.image, &update.image);
    patch::set(&mut step.back.why, &update.why);
    patch::set(&mut step.back.how, &update.how);
    patch::set(&mut step.back.questions, &update.questions);
    patch::set(&mut step.back.weak_example, &update.weak_example);
    patch::set(&mut step.back.strong_example, &update.strong_example);
    patch::set(&mut step.back.exercise, &update.exercise);
    patch::set(&mut step.is_done, &update.is_done);
    patch::set(&mut step.is_flipped, &update.is_flipped);
    Ok(Outcome::default())
}

fn flip_all(doc: &mut Document, flip: &GuideFlipAll) -> Result<Outcome, CommandError> {
    let mut flipped = 0;
    for item in &mut doc.items {
        if let ItemKind::GuideStep(step) = &mut item.kind
            && step.guide == flip.guide
        {
            step.is_flipped = flip.is_flipped;
            flipped += 1;
        }
    }
    if flipped == 0 {
        return error(format!("guide {} has no steps on this board", flip.guide));
    }
    Ok(Outcome::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{Command, apply};

    fn user() -> Stamp {
        Stamp::new(Author::User, 1_000)
    }

    fn run(ws: &mut Workspace, cmd: GuideCommand) -> Outcome {
        let cmd = Command::Guide(cmd);
        apply(ws, &cmd, &user()).unwrap_or_else(|e| panic!("{cmd:?}: {e}"))
    }

    fn titled(title: &str) -> StepContent {
        StepContent { front: StepFront { title: title.into(), ..Default::default() }, back: StepBack::default() }
    }

    /// A project with a three-step guide "Story".
    fn story() -> (Workspace, BoardId, Vec<Id>) {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let steps = vec![titled("Setup"), titled("Conflict"), titled("Ending")];
        let create = GuideCreate { board, name: "Story".into(), steps, at: None, columns: Some(2) };
        let items = run(&mut ws, GuideCommand::Create(create)).items;
        (ws, board, items)
    }

    fn doc(ws: &Workspace, board: BoardId) -> &Document {
        &ws.board(board).unwrap().doc
    }

    #[test]
    fn a_new_guide_numbers_its_steps_in_order_and_lays_them_out_in_rows() {
        let (ws, board, items) = story();
        let doc = doc(&ws, board);
        let guide = guides_on(doc)[0];
        let steps = steps_of(doc, guide);
        let titles: Vec<&str> = steps.iter().map(|item| step(item).unwrap().front.title.as_str()).collect();
        assert_eq!(titles, ["Setup", "Conflict", "Ending"]);
        let positions: Vec<V2> = items.iter().map(|id| doc.item(*id).unwrap().transform.pos).collect();
        assert_eq!(positions[0].y, positions[1].y, "two per row");
        assert!(positions[2].y > positions[0].y, "the third starts a new row");
        assert_eq!(positions[2].x, positions[0].x);
    }

    #[test]
    fn progress_counts_the_done_steps_of_one_guide() {
        let (mut ws, board, items) = story();
        let done = GuideStepUpdate { board, item: items[1], is_done: Some(true), ..Default::default() };
        run(&mut ws, GuideCommand::StepUpdate(done));
        let guide = guides_on(doc(&ws, board))[0];
        assert_eq!(progress(doc(&ws, board), guide), Progress { done: 1, total: 3 });
    }

    #[test]
    fn an_added_step_follows_its_step_and_pushes_the_later_ones_up() {
        let (mut ws, board, items) = story();
        let added = run(&mut ws, GuideCommand::StepAdd(GuideStepAdd { board, item: items[0] })).items[0];
        let doc = doc(&ws, board);
        let guide = guides_on(doc)[0];
        let order: Vec<Id> = steps_of(doc, guide).iter().map(|item| item.id).collect();
        assert_eq!(order, vec![items[0], added, items[1], items[2]]);
        assert_eq!(step(doc.item(items[2]).unwrap()).unwrap().number, 4);
    }

    #[test]
    fn flip_all_shows_every_back_of_one_guide_only() {
        let (mut ws, board, items) = story();
        let other = GuideCreate { board, name: "Other".into(), steps: vec![titled("Alone")], at: None, columns: None };
        let alone = run(&mut ws, GuideCommand::Create(other)).items[0];
        let guide = guides_on(doc(&ws, board))[0];
        run(&mut ws, GuideCommand::FlipAll(GuideFlipAll { board, guide, is_flipped: true }));
        let is_flipped = |ws: &Workspace, id: Id| step(doc(ws, board).item(id).unwrap()).unwrap().is_flipped;
        assert!(items.iter().all(|id| is_flipped(&ws, *id)));
        assert!(!is_flipped(&ws, alone), "another guide keeps its faces");
    }

    #[test]
    fn a_guide_needs_steps_and_a_step_update_needs_a_step() {
        let (mut ws, board, _) = story();
        let empty = GuideCreate { board, name: "None".into(), steps: Vec::new(), at: None, columns: None };
        assert!(apply(&mut ws, &Command::Guide(GuideCommand::Create(empty)), &user()).is_err());
        let doc = &mut ws.board_mut(board).unwrap().doc;
        let note = doc.add_item(ItemKind::Note { text: String::new() }, V2::ZERO, STEP_SIZE);
        let update = GuideStepUpdate { board, item: note, is_done: Some(true), ..Default::default() };
        assert!(apply(&mut ws, &Command::Guide(GuideCommand::StepUpdate(update)), &user()).is_err());
    }
}
