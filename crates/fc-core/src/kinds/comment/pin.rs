//! Pin threads: a comment thread drawn as a pin and a popover instead of a card (comments behaviour spec, K11–K14).
//!
//! A pin thread is still an item of the board (`ItemKind::Comment`), so ids, undo, search and the inbox treat it like
//! any thread. What differs is where it lives:
//!
//! - **Its transform is the pin's place.** `transform.pos` is the pin's tip in world units and `transform.size` is
//!   always [`PIN_SIZE`], a one-unit square: the pin is drawn at a fixed size on screen, so the item has no size of its
//!   own, and a non-zero size keeps generic code that divides by a size (ratios, resizing, spatial cells) safe. One
//!   point also makes "fit to content" and hit-testing cheap: the app tests the pin's screen point, not a card.
//! - **`follow_anchors` keeps `pos` true** (`comment::follow_anchors`): an anchored pin sits where its spot says on its
//!   item (rotation and scale included), a free area pin sits on its area's top-left corner, and a free point pin
//!   stays where it was put. Pins never stack beside their item.
//! - **Its extent, if any, is `area`**: world units when the thread has no anchor, fractions of the item's width
//!   and height (like [`Spot`]) when it has one. The pin sits on the area's top-left corner, so for an anchored
//!   thread `spot` is always that corner.
//!
//! [`CommentMove`] moves a pin (one command, so one undo step); [`container_at`] says which item a pin placed at a
//! point is tied to.

use super::{CommentThread, Spot, check_anchor_target, checked_focus};
use crate::command::{CommandError, Outcome};
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind, Transform};
use crate::workspace::{BoardId, BoardKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Size of a pin thread's item (world units): a point. See the module doc for why it isn't zero.
pub const PIN_SIZE: V2 = v2(1.0, 1.0);

/// Largest distance from the origin, and largest side of an area, a command may name (world units). Past this an
/// `f32` loses the precision a pin needs, and a hand-typed `1e30` is a mistake.
// ponytail: the limit is invented; it is far past any board the app lays out.
pub const WORLD_LIMIT: f32 = 1.0e7;

/// How rounding may overshoot a fraction (an area that ends exactly at the item's edge).
const FRACTION_SLACK: f32 = 1.0e-4;

/// How a thread is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Presentation {
    /// A card on the board, stacked beside the item it is about (Draft's comment card). What every file from before
    /// pins holds.
    #[default]
    Card,
    /// A pin and a popover, at a place. Made by the comment tool.
    Pin,
}

impl Presentation {
    pub(super) fn is_card(&self) -> bool {
        *self == Presentation::Card
    }
}

/// A rectangle a pin thread is about (the user dragged a region instead of clicking a point).
///
/// The numbers are world units when the thread has no `anchor`, and fractions of the anchored item's width and height
/// counted from its top-left corner when it has one (as a [`Spot`] is), so the area follows the item.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Area {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Area {
    /// The corner the pin sits on, as a place on the item (for an anchored thread).
    pub fn top_left_spot(&self) -> Spot {
        Spot { x: self.x, y: self.y }
    }

    /// The corners in world units, clockwise from the top-left: the outline to draw. `item` is the anchored item's
    /// transform; leave it out for a free area.
    pub fn corners(&self, item: Option<&Transform>) -> [V2; 4] {
        let corners = [(0.0, 0.0), (self.width, 0.0), (self.width, self.height), (0.0, self.height)];
        corners.map(|(dx, dy)| match item {
            Some(transform) => Spot { x: self.x + dx, y: self.y + dy }.world(transform),
            None => v2(self.x + dx, self.y + dy),
        })
    }

    /// The area of a thread as `follow_anchors` places a free pin: its top-left corner, in world units.
    pub(super) fn world_top_left(&self) -> V2 {
        v2(self.x, self.y)
    }

    /// Refuses an area that can't be right: not finite numbers, no size, beyond [`WORLD_LIMIT`] (free), or not inside
    /// the item (anchored, fractions between 0 and 1).
    pub(super) fn check(self, is_on_item: bool) -> Result<Area, CommandError> {
        let numbers = [self.x, self.y, self.width, self.height];
        if numbers.iter().any(|value| !value.is_finite()) || self.width <= 0.0 || self.height <= 0.0 {
            return Err(CommandError("an area needs finite numbers and a width and height above 0".to_owned()));
        }
        if is_on_item {
            let is_inside = self.x >= 0.0
                && self.y >= 0.0
                && self.x + self.width <= 1.0 + FRACTION_SLACK
                && self.y + self.height <= 1.0 + FRACTION_SLACK;
            if !is_inside {
                return Err(CommandError(
                    "an area on an item is fractions of its width and height and must lie inside it: x and y from 0, \
                     x + width and y + height up to 1"
                        .to_owned(),
                ));
            }
        } else if numbers.iter().any(|value| value.abs() > WORLD_LIMIT) {
            return Err(CommandError(format!("an area must stay within {WORLD_LIMIT} world units of the origin")));
        }
        Ok(self)
    }
}

/// Refuses a world point that is not a place on the board.
pub(super) fn check_world_point(point: V2) -> Result<V2, CommandError> {
    if point.x.is_finite() && point.y.is_finite() && point.x.abs() <= WORLD_LIMIT && point.y.abs() <= WORLD_LIMIT {
        return Ok(point);
    }
    Err(CommandError(format!("a pin's place must be finite and within {WORLD_LIMIT} world units of the origin")))
}

impl CommentThread {
    /// Whether the thread is drawn as a pin.
    pub fn is_pin(&self) -> bool {
        self.presentation == Presentation::Pin
    }

    /// The shape rules of a pin thread, on top of `check_focus_shape`'s: a pin points at a place (never at words), a
    /// pin on an item has a spot, and `area` only belongs to a pin, valid, with its corner as the spot.
    pub(super) fn check_pin_shape(&self) -> Result<(), CommandError> {
        if !self.is_pin() {
            return match self.area {
                Some(_) => Err(CommandError("an area belongs to a pin thread: set `presentation` to `pin`".to_owned())),
                None => Ok(()),
            };
        }
        if self.quote.is_some() {
            return Err(CommandError("a pin points at a place, not at words: send `spot` or `area`".to_owned()));
        }
        if self.anchor.is_some() && self.spot.is_none() {
            return Err(CommandError("a pin on an item needs a `spot` (or an `area`, whose corner is the spot)".to_owned()));
        }
        if let Some(area) = self.area {
            area.check(self.anchor.is_some())?;
            if self.anchor.is_some() && self.spot != Some(area.top_left_spot()) {
                return Err(CommandError("the spot of an area is its top-left corner: leave `spot` out".to_owned()));
            }
        }
        Ok(())
    }
}

/// Where a moved pin goes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PinTarget {
    /// Free on the board, at this world point.
    Free { at: V2 },
    /// On this item, at this place of it. It then follows the item.
    Anchored { item: Id, spot: Spot },
}

/// Moves a pin thread: drag a minimized pin, to empty canvas or onto an item (`to`). One command, so one undo step.
/// An area keeps its size (converted between world units and fractions of the new item) and its top-left corner goes
/// where the pin goes; an area that wouldn't fit inside the new item refuses the move. The thread's moment stays only
/// when the item stays the same. Only pin threads move this way: a card moves with `items_move`.
///
/// Why a command of its own and not `comment_anchor`: that command's meaning is "what is the thread about" for cards
/// (a detached card stays where it was). A pin's place is its whole identity, so moving it is one fact, `to`, and it
/// can't leave a pin half-moved (an item with no spot).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentMove {
    pub board: BoardId,
    /// The pin thread's comment item.
    pub item: Id,
    pub to: PinTarget,
}

/// `comment_move`.
pub(super) fn move_pin(doc: &mut Document, command: &CommentMove) -> Result<Outcome, CommandError> {
    let thread = match doc.item(command.item).map(|item| &item.kind) {
        Some(ItemKind::Comment(thread)) => thread.clone(),
        Some(other) => return Err(super::wrong_kind(command.item, "comment card", other)),
        None => return Err(CommandError(format!("item {} does not exist on this board", command.item))),
    };
    if !thread.is_pin() {
        return Err(CommandError("only a pin thread moves with `comment_move`; move a card with `items_move`".into()));
    }
    let size = area_size_in_world(doc, &thread)?;
    let mut moved = CommentThread { quote: None, ..thread.clone() };
    match command.to {
        PinTarget::Free { at } => {
            let at = check_world_point(at)?;
            moved.anchor = None;
            moved.spot = None;
            moved.time = None;
            moved.area = size.map(|size| Area { x: at.x, y: at.y, width: size.x, height: size.y });
            if let Some(area) = moved.area {
                area.check(false)?;
            }
        }
        PinTarget::Anchored { item, spot } => {
            check_anchor_target(doc, item)?;
            let focus = checked_focus(doc, item, None, Some(spot), None)?;
            moved.anchor = Some(item);
            moved.spot = focus.spot;
            if thread.anchor != Some(item) {
                moved.time = None;
            }
            moved.area = match size {
                Some(size) => Some(fraction_area(doc, item, spot, size)?),
                None => None,
            };
        }
    }
    moved.check_pin_shape()?;
    if let Some(item) = doc.item_mut(command.item) {
        if let (PinTarget::Free { at }, ItemKind::Comment(_)) = (command.to, &item.kind) {
            // A free point pin is where it is put; `follow_anchors` places the other pins from their anchor or area.
            item.transform.pos = at;
        }
        item.kind = ItemKind::Comment(moved);
    }
    super::follow_anchors(doc);
    Ok(Outcome::default())
}

/// The area's size in world units, as it is now: as saved when free, fractions times the item's size when anchored.
/// `None` for a point thread.
fn area_size_in_world(doc: &Document, thread: &CommentThread) -> Result<Option<V2>, CommandError> {
    let Some(area) = thread.area else { return Ok(None) };
    let Some(target) = thread.anchor else { return Ok(Some(v2(area.width, area.height))) };
    let Some(item) = doc.item(target) else {
        return Err(CommandError("this pin's item is gone, so its area can't be carried: restore the item first".into()));
    };
    let item_size = item.transform.size * item.transform.scale;
    Ok(Some(v2(area.width * item_size.x, area.height * item_size.y)))
}

/// An area of `size` world units whose top-left corner is `spot` on item `target`, as fractions of it.
fn fraction_area(doc: &Document, target: Id, spot: Spot, size: V2) -> Result<Area, CommandError> {
    let item_size = doc.item(target).map(|item| item.transform.size * item.transform.scale).unwrap_or(V2::ZERO);
    if item_size.x <= 0.0 || item_size.y <= 0.0 {
        return Err(CommandError("that item has no size to hold an area".into()));
    }
    let area = Area { x: spot.x, y: spot.y, width: size.x / item_size.x, height: size.y / item_size.y };
    area.check(true).map_err(|_| CommandError("the pin's area doesn't fit inside that item from there".into()))
}

/// Whether `kind` can hold a pin on a board of this kind, for [`container_at`].
fn can_hold_pins(board: BoardKind, kind: &ItemKind) -> bool {
    match board {
        // Design: frames, which include sections, components, instances and variant sets (all frames).
        BoardKind::Design => crate::kinds::frame::is_frame(kind),
        // Draft: what moves its content with it. Zones don't (they only mark an area), so they can't hold a pin.
        _ => matches!(kind, ItemKind::Wall { .. } | ItemKind::FreeWall(_)) || crate::kinds::frame::is_frame(kind),
    }
}

/// The item a pin placed at `point` (world units) is tied to, if any: the topmost visible item under the point that
/// can hold pins (K12). `board_kind` tells which: on a Design board a frame (section, artboard, component, instance),
/// on a Draft board also a wall or a free wall. Topmost is the one drawn last, which is the innermost for nested
/// frames, because a frame's children are drawn after it. The point must be on the item itself (rotation and scale
/// count), not only inside its bounding box. Hidden items, the nodes inside a component instance (the instance is the
/// thing to tie to, they are rebuilt when it syncs) and comment items never hold a pin.
///
/// Pure and one pass over the board, so the app can call it on every pointer move of the comment tool.
pub fn container_at(doc: &Document, board_kind: BoardKind, point: V2) -> Option<Id> {
    doc.items
        .iter()
        .rev()
        .filter(|item| !item.is_hidden && can_hold_pins(board_kind, &item.kind))
        .filter(|item| !matches!(item.component, Some(crate::components::ComponentRole::Part(_))))
        .find(|item| Spot::at(&item.transform, point).is_some())
        .map(|item| item.id)
}

#[cfg(test)]
mod tests;
