//! Saving a board as a template (DR9.3, DR2.7): a copy of the board, and of its sub-boards when asked, taken out
//! of the workspace. Comment cards stay behind (they are a conversation, not content), and so do reactions and the
//! who-and-when stamps; the copy gets new stamps each time the template is applied.

use super::{MAX_TEMPLATE_BOARDS, MAX_TEMPLATE_ITEMS, TemplateBoard, TemplateContent};
use crate::command::CommandError;
use crate::model::{Document, Id, Item, ItemKind};
use crate::workspace::{BoardId, BoardKind, Workspace};
use std::collections::HashSet;

/// Which items a saved template marks as sample content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleRule {
    /// None: the template is applied as it was saved.
    Nothing,
    /// Every card that holds content (notes, images, tasks...), so applying without samples keeps only the
    /// structure: walls, headings, shapes, board cards and guide steps.
    Content,
}

/// A template's content from `board`, with every board inside it when `includes_sub_boards`.
pub fn capture(
    ws: &Workspace,
    board: BoardId,
    includes_sub_boards: bool,
    sample_rule: SampleRule,
) -> Result<TemplateContent, CommandError> {
    if ws.board(board).is_none() {
        return Err(CommandError(format!("board {board} does not exist")));
    }
    let boards = if includes_sub_boards { subtree(ws, board) } else { vec![board] };
    if boards.len() > MAX_TEMPLATE_BOARDS {
        return Err(CommandError(format!("a template holds at most {MAX_TEMPLATE_BOARDS} boards")));
    }
    let mut captured = Vec::with_capacity(boards.len());
    for id in &boards {
        let Some(source) = ws.board(*id) else { continue };
        let is_root = *id == board;
        let doc = template_doc(&source.doc, is_root && !includes_sub_boards);
        let sample_items = match sample_rule {
            SampleRule::Nothing => Vec::new(),
            SampleRule::Content => doc.items.iter().filter(|item| is_content(item)).map(|item| item.id).collect(),
        };
        captured.push(TemplateBoard {
            id: *id,
            name: source.name.clone(),
            kind: source.kind,
            settings: source.settings.clone(),
            doc,
            sample_items,
        });
    }
    let info = ws.project_info(board);
    // Tokens travel with a design space only: a mood board has no use for the project's variables.
    let has_design_space = captured.iter().any(|board| board.kind == BoardKind::Design);
    let mut content = TemplateContent {
        boards: captured,
        colors: info.colors.clone(),
        fonts: info.fonts.clone(),
        labels: info.labels.clone(),
        ..TemplateContent::default()
    };
    if has_design_space {
        // ponytail: only the default collection's variables travel; a collection's modes belong to its project.
        content.variables = info.variables.iter().filter(|variable| variable.collection.is_none()).cloned().collect();
        content.variable_modes = crate::variables::modes_of(&info.variable_modes);
        content.text_styles = info.text_styles.clone();
    }
    if content.item_count() > MAX_TEMPLATE_ITEMS {
        return Err(CommandError(format!("a template holds at most {MAX_TEMPLATE_ITEMS} cards")));
    }
    Ok(content)
}

/// A copy of a board's document for a template: no comment cards, reactions or stamps, and no board cards when
/// the sub-boards stay out.
fn template_doc(source: &Document, drops_board_cards: bool) -> Document {
    let mut doc = source.clone();
    let is_left_out = |item: &Item| match item.kind {
        ItemKind::Comment(_) => true,
        ItemKind::BoardRef { .. } => drops_board_cards,
        _ => false,
    };
    let left_out: Vec<Id> = doc.items.iter().filter(|item| is_left_out(item)).map(|item| item.id).collect();
    doc.remove(&left_out);
    for item in &mut doc.items {
        item.reactions.clear();
        item.created = None;
        item.edited = None;
    }
    doc
}

/// Whether an item holds content (sample when saved with [`SampleRule::Content`]) rather than structure.
fn is_content(item: &Item) -> bool {
    match item.kind {
        ItemKind::Wall { .. }
        | ItemKind::Text { .. }
        | ItemKind::Rect { .. }
        | ItemKind::Ellipse
        | ItemKind::Path { .. }
        | ItemKind::BoardRef { .. }
        | ItemKind::BoardShortcut { .. }
        | ItemKind::FramePreview(_)
        | ItemKind::GuideStep(_)
        | ItemKind::Frame(_)
        | ItemKind::FreeWall(_)
        | ItemKind::Zone(_) => false,
        | ItemKind::Polygon(_)
        | ItemKind::Icon(_)
        | ItemKind::Group(_) => false,
        ItemKind::Note { .. }
        | ItemKind::Scene { .. }
        | ItemKind::Media { .. }
        | ItemKind::Page(_)
        | ItemKind::Bookmark(_)
        | ItemKind::Map(_)
        | ItemKind::File(_)
        | ItemKind::ImageStack(_)
        | ItemKind::Swatch(_)
        | ItemKind::Font(_)
        | ItemKind::Todo(_)
        | ItemKind::Table(_)
        | ItemKind::Kanban(_)
        | ItemKind::Ticket(_)
        | ItemKind::Drawing(_)
        | ItemKind::Comment(_)
        | ItemKind::Audio(_) => true,
    }
}

/// `board` and every board inside it, parents before children, each once (a corrupt file can't loop).
fn subtree(ws: &Workspace, board: BoardId) -> Vec<BoardId> {
    let mut is_seen = HashSet::from([board]);
    let mut order = vec![board];
    let mut next = 0;
    while let Some(&parent) = order.get(next) {
        next += 1;
        for child in ws.children(parent) {
            if is_seen.insert(child) {
                order.push(child);
            }
        }
    }
    order
}
