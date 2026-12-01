//! A Design frame's preview card on a Draft board (spec MO28, "Send to Draft"): right-click a frame in Design or a
//! composition in Motion and the frame shows on the Draft board the design space lives on, still or, when the frame
//! is a composition, playing its animation in a loop. The card only points at the frame (`board` + `frame`), so
//! editing the frame or its animation updates the card; nothing is copied.
//!
//! The card is made with `item_create` (`{"FramePreview": {"board": B, "frame": F}}`); [`draft_board_above`] and
//! [`placement`] say where Send to Draft puts it (the app and the `frame_send_to_draft` tool both use them).

use crate::command::CommandError;
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind};
use crate::workspace::{BoardId, BoardKind, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Width of a new preview card (world units); its height follows the frame's aspect.
pub const CARD_WIDTH: f32 = 320.0;
/// Gap between the design space's card and a preview sent next to it (world units).
const GAP: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FramePreview {
    /// The design space the frame is in.
    pub board: BoardId,
    /// The top-level Design frame it shows.
    pub frame: Id,
}

/// Where Send to Draft puts a frame's card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub pos: V2,
    pub size: V2,
    /// The frame is a composition: the card plays it.
    pub is_animated: bool,
}

/// The Draft board Send to Draft uses for design space `space`: the nearest board above it that isn't a design
/// space.
pub fn draft_board_above(ws: &Workspace, space: BoardId) -> Result<BoardId, CommandError> {
    let Some(design) = ws.board(space) else { return Err(CommandError(format!("board {space} does not exist"))) };
    let mut target = design.parent;
    while let Some(board) = target.and_then(|id| ws.board(id)) {
        if board.kind != BoardKind::Design {
            return Ok(board.id);
        }
        target = board.parent;
    }
    Err(CommandError(format!("board {space} has no Draft board above it to send the frame to")))
}

/// Where the card of `frame` (a top-level frame of design space `space`, whose board is `design`) goes on the
/// Draft board `target`: right of the cards already there for this space, below the space's own card (else in free
/// space), sized like the frame.
pub fn placement(design: &Document, space: BoardId, frame: Id, target: &Document) -> Result<Placement, CommandError> {
    let Some(item) = design.item(frame) else {
        return Err(CommandError(format!("frame {frame} is not on board {space}")));
    };
    if !matches!(item.kind, ItemKind::Frame(_)) || item.frame.is_some() {
        return Err(CommandError(format!("item {frame} is not a top-level frame")));
    }
    let frame_size = item.transform.size;
    let height = if frame_size.x > 0.0 { CARD_WIDTH * frame_size.y / frame_size.x } else { CARD_WIDTH };
    let size = v2(CARD_WIDTH, height.clamp(1.0, 4.0 * CARD_WIDTH));
    let is_space_card = |card: &&crate::model::Item| matches!(card.kind, ItemKind::BoardRef { board } if board == space);
    let space_card = target.items.iter().find(is_space_card);
    let is_preview = |card: &&crate::model::Item| {
        matches!(&card.kind, ItemKind::FramePreview(preview) if preview.board == space)
    };
    let rightmost = target
        .items
        .iter()
        .filter(is_preview)
        .map(|card| card.transform.aabb().max.x)
        .fold(f32::NEG_INFINITY, f32::max);
    let pos = match space_card {
        Some(card) => {
            let bounds = card.transform.aabb();
            let left = if rightmost.is_finite() { rightmost + GAP } else { bounds.min.x };
            v2(left + size.x * 0.5, bounds.max.y + GAP + size.y * 0.5)
        }
        None => {
            let free = crate::command::free_spot(target);
            v2(free.x + size.x * 0.5, free.y + size.y * 0.5)
        }
    };
    let is_animated = design.timeline.composition(frame).is_some();
    Ok(Placement { pos, size, is_animated })
}
