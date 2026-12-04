//! Applying a template (DR9.2): its root board's content lands on a board, and its sub-boards become new boards
//! inside it, like a paste. Every id is fresh: boards, items and links, the project colours, fonts and labels
//! (reused when the project already has an equal one), synced groups and guides. References inside items are
//! rewritten the way a project duplicate rewrites them (`project_copy::rewrite_references`).

use super::{TemplateBoard, TemplateContent};
use crate::author::Stamp;
use crate::color::ColorRef;
use crate::command::{CommandError, Outcome, free_spot};
use crate::ids::{ColorId, FontId, GuideId, LabelId};
use crate::items::Clip;
use crate::items::clip::OutsideWall;
use crate::math::V2;
use crate::model::{Document, Id, ItemKind};
use crate::project_copy::{IdMap, rewrite_references};
use crate::project_info::{Label, ProjectColor, ProjectFont};
use crate::wall;
use crate::workspace::{Board, BoardId, Workspace};
use std::collections::{HashMap, HashSet};

/// How a template is applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub board: BoardId,
    /// Center of the root content on the board. `None`: where the template has it on an empty board, else right
    /// of the existing content.
    pub at: Option<V2>,
    pub keeps_sample: bool,
}

/// Applies `content` as `placement` says. The outcome holds the root's new items and links on `placement.board`,
/// the new sub-boards, and the project colours and fonts it created. On error nothing is changed.
pub fn place(
    ws: &mut Workspace,
    content: &TemplateContent,
    placement: Placement,
    stamp: &Stamp,
) -> Result<Outcome, CommandError> {
    let Some(target) = ws.board(placement.board) else {
        return Err(CommandError(format!("board {} does not exist", placement.board)));
    };
    if let Some(at) = placement.at
        && !(at.x.is_finite() && at.y.is_finite())
    {
        return Err(CommandError("`at` must be a finite point".into()));
    }
    let was_empty = target.doc.items.is_empty();
    let boards = prepared_boards(content, placement.keeps_sample);
    let Some(root) = boards.first() else { return Err(CommandError("the template has no boards".into())) };
    let root_settings = root.settings.clone();
    let mut outcome = Outcome::default();
    let mut ids = merge_project_lists(ws, placement.board, content, &mut outcome);
    let has_new_tokens = merge_variables(ws, placement.board, content);
    ids.boards.insert(root.id, placement.board);
    for board in &boards[1..] {
        ids.boards.insert(board.id, ws.alloc_id());
    }
    for group in sync_groups(&boards) {
        ids.sync_groups.insert(group, ws.alloc_id());
    }
    let mut new_guides: HashMap<GuideId, GuideId> = HashMap::new();
    for guide in guides(&boards) {
        new_guides.insert(guide, GuideId(ws.alloc_id()));
    }

    let mut docs = Vec::with_capacity(boards.len());
    for board in &boards {
        docs.push(rewritten_doc(&board.doc, &ids, &new_guides, stamp)?);
    }
    let parents = parents(&docs, &boards, &ids);

    let mut docs = docs.into_iter();
    let root_doc = docs.next().expect("the root is the first board");
    let target_doc = &mut ws.board_mut(placement.board).expect("checked above").doc;
    let clip = Clip { items: root_doc.items, links: root_doc.links, tracks: root_doc.timeline.tracks };
    let offset = match (placement.at, clip.center(), clip.top_left()) {
        (Some(at), Some(center), _) => at - center,
        (None, _, Some(_)) if was_empty => V2::ZERO,
        (None, _, Some(top_left)) => free_spot(target_doc) - top_left,
        (_, None, _) | (None, _, None) => V2::ZERO,
    };
    let (items, links) = clip.paste(target_doc, offset, OutsideWall::Leave);
    wall::layout(target_doc);
    outcome.items = items;
    outcome.links = links;
    if was_empty && let Some(target) = ws.board_mut(placement.board) {
        target.settings = root_settings;
    }

    for (board, mut doc) in boards[1..].iter().zip(docs) {
        let id = ids.boards[&board.id];
        wall::layout(&mut doc);
        let created = Board {
            id,
            name: board.name.clone(),
            kind: board.kind,
            parent: Some(parents.get(&id).copied().unwrap_or(placement.board)),
            doc,
            settings: board.settings.clone(),
            project: None,
            created: Some(stamp.clone()),
            changed: Some(stamp.clone()),
            branch: None,
        };
        ws.boards.insert(id, created);
        outcome.boards.push(id);
    }
    if has_new_tokens {
        // The items arrive with their tokens' values, but the project may have had the name with another value.
        crate::variables::resolve_project(ws, placement.board);
    }
    Ok(outcome)
}

/// The root board's content as applying it to an empty board would lay it out, for the live preview and the
/// library's thumbnails. Its colours, fonts and labels still have the template's own ids.
pub fn root_preview(content: &TemplateContent, keeps_sample: bool) -> Option<Document> {
    let root = prepared_boards(content, keeps_sample).into_iter().next()?;
    let mut doc = root.doc;
    let preview_stamp = Stamp::new(crate::author::Author::User, 0);
    for item in &mut doc.items {
        // Parts without ids (a system kanban's columns) get them, as they would when applied. A kind that fails
        // its check keeps its data; the preview only draws it.
        let _ = crate::kinds::prepare_new(&mut item.kind, &preview_stamp);
    }
    wall::layout(&mut doc);
    Some(doc)
}

/// The template's boards as they will be applied: without sample content unless kept, and only the boards whose
/// card is still on a board that is applied. The root comes first.
fn prepared_boards(content: &TemplateContent, keeps_sample: bool) -> Vec<TemplateBoard> {
    let mut boards: Vec<TemplateBoard> = content.boards.clone();
    if !keeps_sample {
        for board in &mut boards {
            let samples = with_followers(&board.doc, &board.sample_items);
            board.doc.remove(&samples);
            board.sample_items.clear();
        }
    }
    let Some(root) = boards.first().map(|board| board.id) else { return boards };
    let mut is_reached: HashSet<BoardId> = HashSet::from([root]);
    let mut queue = vec![root];
    while let Some(parent) = queue.pop() {
        let Some(board) = boards.iter().find(|board| board.id == parent) else { continue };
        for item in &board.doc.items {
            if let ItemKind::BoardRef { board: child } = item.kind
                && is_reached.insert(child)
            {
                queue.push(child);
            }
        }
    }
    boards.retain(|board| is_reached.contains(&board.id));
    boards
}

/// `samples` plus the cards of sample walls and the drawings stuck to removed items.
fn with_followers(doc: &Document, samples: &[Id]) -> Vec<Id> {
    let mut removed: HashSet<Id> = samples.iter().copied().collect();
    for item in &doc.items {
        if item.parent.is_some_and(|wall| removed.contains(&wall)) {
            removed.insert(item.id);
        }
    }
    let is_stuck_to_removed = |item: &&crate::model::Item| match &item.kind {
        ItemKind::Drawing(drawing) => drawing.attached_to.is_some_and(|target| removed.contains(&target)),
        _ => false,
    };
    let stuck: Vec<Id> = doc.items.iter().filter(is_stuck_to_removed).map(|item| item.id).collect();
    removed.extend(stuck);
    removed.into_iter().collect()
}

/// Adds the template's colours, fonts and labels to the target's project, reusing equal ones (same colour value,
/// same font family and source, same label name), and returns the id map for them.
// ponytail: every colour, font and label the template carries is added, used or not; a user template carries its
// whole source project's lists. Narrow it to the ones its items use if projects fill up with unused colours.
fn merge_project_lists(ws: &mut Workspace, board: BoardId, content: &TemplateContent, outcome: &mut Outcome) -> IdMap {
    let mut ids = IdMap::default();
    let existing = ws.project_info(board).clone();
    let mut new_colors: Vec<ProjectColor> = Vec::new();
    for color in &content.colors {
        let equal = existing.colors.iter().find(|known| known.value == color.value);
        let id = match equal {
            Some(known) => known.id,
            None => {
                let id = ColorId(ws.alloc_id());
                new_colors.push(ProjectColor { id, ..color.clone() });
                outcome.colors.push(id);
                id
            }
        };
        ids.colors.insert(color.id.0, id.0);
    }
    let mut new_fonts: Vec<ProjectFont> = Vec::new();
    for font in &content.fonts {
        let equal = existing.fonts.iter().find(|known| known.family == font.family && known.source == font.source);
        let id = match equal {
            Some(known) => known.id,
            None => {
                let id = FontId(ws.alloc_id());
                new_fonts.push(ProjectFont { id, ..font.clone() });
                outcome.fonts.push(id);
                id
            }
        };
        ids.fonts.insert(font.id.0, id.0);
    }
    let mut new_labels: Vec<Label> = Vec::new();
    for label in &content.labels {
        let equal = existing.labels.iter().find(|known| known.name.eq_ignore_ascii_case(&label.name));
        let id = match equal {
            Some(known) => known.id,
            None => {
                let id = LabelId(ws.alloc_id());
                let color = match label.color {
                    ColorRef::Project { color } => ColorRef::Project { color: ColorId(remap(&ids.colors, color.0)) },
                    other => other,
                };
                new_labels.push(Label { id, name: label.name.clone(), color });
                id
            }
        };
        ids.labels.insert(label.id.0, id.0);
    }
    if let Some(info) = ws.project_info_mut(board) {
        info.colors.extend(new_colors);
        info.fonts.extend(new_fonts);
        info.labels.extend(new_labels);
    }
    ids
}

/// Adds the template's variables and text styles that the project doesn't have by name; the project's own win. A
/// variable gets one value per mode of the project: the template's value in the same-named mode, else in its first
/// (as `carry` does for a paste). Returns whether anything was added.
// ponytail: aliases are kept as they are; one that points at a name the project already uses for another kind is
// left for `variables_set`'s alias check to refuse on the next edit. Narrow it if templates start carrying aliases.
fn merge_variables(ws: &mut Workspace, board: BoardId, content: &TemplateContent) -> bool {
    if content.variables.is_empty() && content.text_styles.is_empty() {
        return false;
    }
    let Some(info) = ws.project_info_mut(board) else { return false };
    let modes = crate::variables::modes_of(&info.variable_modes);
    let mut is_added = false;
    for variable in &content.variables {
        let is_known = info.variables.iter().any(|known| known.name == variable.name);
        if is_known || variable.collection.is_some() || info.variables.len() >= crate::variables::MAX_VARIABLES {
            continue;
        }
        let mut variable = variable.clone();
        let values = modes.iter().filter_map(|mode| {
            Some((mode.clone(), variable.value_in(mode, &content.variable_modes)?.clone()))
        });
        variable.values = values.collect();
        if variable.values.is_empty() {
            continue;
        }
        info.variables.push(variable);
        is_added = true;
    }
    for style in &content.text_styles {
        let is_known = info.text_styles.iter().any(|known| known.name == style.name);
        if !is_known && info.text_styles.len() < crate::variables::MAX_TEXT_STYLES {
            info.text_styles.push(style.clone());
            is_added = true;
        }
    }
    is_added
}

fn remap(map: &HashMap<u64, u64>, old: u64) -> u64 {
    map.get(&old).copied().unwrap_or(old)
}

fn sync_groups(boards: &[TemplateBoard]) -> HashSet<u64> {
    boards.iter().flat_map(|board| &board.doc.items).filter_map(|item| item.synced.map(|group| group.0)).collect()
}

fn guides(boards: &[TemplateBoard]) -> HashSet<GuideId> {
    let steps = boards.iter().flat_map(|board| &board.doc.items).filter_map(crate::kinds::guide::step);
    steps.map(|step| step.guide).collect()
}

/// A template board's document with every reference rewritten, guides renumbered and stamps set to `stamp`.
fn rewritten_doc(
    source: &Document,
    ids: &IdMap,
    guides: &HashMap<GuideId, GuideId>,
    stamp: &Stamp,
) -> Result<Document, CommandError> {
    let broken = |error: serde_json::Error| CommandError(format!("the template could not be read: {error}"));
    let mut json = serde_json::to_value(source).map_err(broken)?;
    rewrite_references(&mut json, ids);
    let mut doc: Document = serde_json::from_value(json).map_err(broken)?;
    for item in &mut doc.items {
        match &mut item.kind {
            ItemKind::BoardRef { board } | ItemKind::BoardShortcut { board } => *board = remap(&ids.boards, *board),
            ItemKind::GuideStep(step) => step.guide = guides.get(&step.guide).copied().unwrap_or(step.guide),
            _ => {}
        }
        // Gives parts without ids (a system template's kanban columns) their ids, and checks the kind's data.
        crate::kinds::prepare_new(&mut item.kind, stamp)?;
        item.reactions.clear();
        item.created = Some(stamp.clone());
        item.edited = Some(stamp.clone());
    }
    Ok(doc)
}

/// The new parent of every new sub-board: the board whose document holds its card.
fn parents(docs: &[Document], boards: &[TemplateBoard], ids: &IdMap) -> HashMap<BoardId, BoardId> {
    let mut parents = HashMap::new();
    for (doc, board) in docs.iter().zip(boards) {
        let parent = ids.boards[&board.id];
        for item in &doc.items {
            if let ItemKind::BoardRef { board: child } = item.kind {
                parents.entry(child).or_insert(parent);
            }
        }
    }
    parents
}
