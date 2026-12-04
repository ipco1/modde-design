//! The place on an item that a comment thread points at (DR10.5.1: a comment on a point).
//!
//! A spot is a fraction of the item's width and height, counted from its top-left corner, so it stays on the same
//! part of a picture when the item is moved, resized, scaled or rotated. Nothing else is saved: the canvas works the
//! world position out from the item's transform whenever it draws the pin ([`Spot::world`]).

use crate::command::CommandError;
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind, Transform};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A place on an item, as fractions of its width and height counted from its top-left corner: `x` 0, `y` 0 is that
/// corner, `x` 1, `y` 1 the opposite one and `x` 0.5, `y` 0.5 the middle.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Spot {
    /// How far across the item the place is: 0 is its left edge and 1 its right edge. Between 0 and 1.
    pub x: f32,
    /// How far down the item the place is: 0 is its top edge and 1 its bottom edge. Between 0 and 1.
    pub y: f32,
}

impl Spot {
    /// The place on an item with this `transform`, in world units. A value that is not a finite number (only a
    /// hand-edited file holds one) counts as the middle, and one outside the item as its nearest edge, so the pin is
    /// always drawn on the item.
    pub fn world(&self, transform: &Transform) -> V2 {
        let local = v2((fraction(self.x) - 0.5) * transform.size.x, (fraction(self.y) - 0.5) * transform.size.y);
        transform.local_to_world(local)
    }

    /// The place of `point` (world units) on an item with this `transform`, or `None` when the point is off the item
    /// (or the item has no size).
    pub fn at(transform: &Transform, point: V2) -> Option<Spot> {
        let local = transform.world_to_local(point);
        let half = transform.size * 0.5;
        if half.x <= 0.0 || half.y <= 0.0 || local.x.abs() > half.x || local.y.abs() > half.y {
            return None;
        }
        Some(Spot { x: fraction(local.x / transform.size.x + 0.5), y: fraction(local.y / transform.size.y + 0.5) })
    }

    /// Refuses a spot that is not a fraction of the item: a command carries what the user or the agent chose, and a
    /// pin outside its item would be a mistake nobody would see.
    pub(super) fn check(self) -> Result<Spot, CommandError> {
        let is_fraction = |value: f32| (0.0..=1.0).contains(&value);
        if is_fraction(self.x) && is_fraction(self.y) {
            return Ok(self);
        }
        Err(CommandError(
            "a spot is a fraction between 0 and 1 of the item's width (x) and height (y): 0, 0 is its top-left corner"
                .to_owned(),
        ))
    }
}

/// `value` as a fraction of an item: between 0 and 1, and the middle when it is not a number.
fn fraction(value: f32) -> f32 {
    if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.5 }
}

/// The place one open thread points at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpotMark {
    /// The thread's comment card.
    pub thread: Id,
    pub spot: Spot,
}

/// The places the open threads of each item point at (DR10.5.1), in board order: the pins the canvas draws on the
/// items. Resolved threads are left out. The canvas asks again only when the board changes.
pub fn open_spots(doc: &Document) -> BTreeMap<Id, Vec<SpotMark>> {
    let mut spots: BTreeMap<Id, Vec<SpotMark>> = BTreeMap::new();
    for item in &doc.items {
        let ItemKind::Comment(thread) = &item.kind else { continue };
        // A pin thread is drawn as a pin of its own, not as a small mark on its item.
        if let Some((target, spot)) = thread.anchored_spot()
            && !thread.is_resolved
            && !thread.is_pin()
        {
            spots.entry(target).or_default().push(SpotMark { thread: item.id, spot });
        }
    }
    spots
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    fn item_at(pos: V2, size: V2) -> Transform {
        Transform::new(pos, size)
    }

    fn close(a: V2, b: V2) -> bool {
        (a.x - b.x).abs() < 0.001 && (a.y - b.y).abs() < 0.001
    }

    #[test]
    fn a_spot_is_a_fraction_of_the_item_from_its_top_left_corner() {
        let item = item_at(v2(100.0, 50.0), v2(200.0, 80.0));
        assert!(close(Spot { x: 0.0, y: 0.0 }.world(&item), v2(0.0, 10.0)), "top-left corner");
        assert!(close(Spot { x: 1.0, y: 1.0 }.world(&item), v2(200.0, 90.0)), "bottom-right corner");
        assert!(close(Spot { x: 0.5, y: 0.5 }.world(&item), v2(100.0, 50.0)), "the middle is the item's center");
        assert!(close(Spot { x: 0.25, y: 0.75 }.world(&item), v2(50.0, 70.0)));
    }

    #[test]
    fn a_spot_follows_the_items_size_scale_and_rotation() {
        let mut item = item_at(v2(0.0, 0.0), v2(100.0, 100.0));
        let spot = Spot { x: 1.0, y: 0.5 };
        assert!(close(spot.world(&item), v2(50.0, 0.0)), "the middle of the right edge");
        item.size = v2(300.0, 100.0);
        assert!(close(spot.world(&item), v2(150.0, 0.0)), "still the middle of the right edge after a resize");
        item.scale = 2.0;
        assert!(close(spot.world(&item), v2(300.0, 0.0)), "and after scaling");
        item.rotation = FRAC_PI_2;
        assert!(close(spot.world(&item), v2(0.0, 300.0)), "a quarter turn clockwise puts the right edge below");
    }

    #[test]
    fn a_world_point_on_the_item_gives_back_the_same_spot() {
        let mut item = item_at(v2(40.0, -30.0), v2(120.0, 60.0));
        item.rotation = 0.7;
        item.scale = 1.5;
        for spot in [Spot { x: 0.1, y: 0.9 }, Spot { x: 0.5, y: 0.5 }, Spot { x: 0.99, y: 0.01 }] {
            let back = Spot::at(&item, spot.world(&item)).expect("on the item");
            assert!((back.x - spot.x).abs() < 0.001 && (back.y - spot.y).abs() < 0.001, "{spot:?} came back {back:?}");
        }
    }

    #[test]
    fn a_world_point_off_the_item_or_on_an_item_with_no_size_is_no_spot() {
        let item = item_at(v2(0.0, 0.0), v2(100.0, 100.0));
        assert_eq!(Spot::at(&item, v2(500.0, -500.0)), None);
        assert_eq!(Spot::at(&item, v2(50.1, 0.0)), None, "just outside the right edge");
        assert_eq!(Spot::at(&item, v2(50.0, 0.0)), Some(Spot { x: 1.0, y: 0.5 }), "the edge is on the item");
        let flat = item_at(v2(0.0, 0.0), v2(0.0, 0.0));
        assert_eq!(Spot::at(&flat, v2(0.0, 0.0)), None);
    }

    #[test]
    fn a_spot_must_be_a_fraction_of_the_item() {
        assert!(Spot { x: 0.0, y: 1.0 }.check().is_ok(), "the edges are on the item");
        for (x, y) in [(-0.1, 0.5), (0.5, 1.1), (f32::NAN, 0.5), (0.5, f32::INFINITY), (f32::NEG_INFINITY, 0.0)] {
            let message = Spot { x, y }.check().unwrap_err().to_string();
            assert!(message.contains("between 0 and 1"), "{x} {y}: {message}");
        }
    }

    #[test]
    fn open_spots_list_the_places_of_unresolved_threads_for_each_item_in_board_order() {
        use crate::kinds::comment::CommentThread;
        let mut doc = Document::default();
        let image = doc.add_item(ItemKind::Note { text: "Hero".into() }, V2::ZERO, v2(100.0, 100.0));
        let other = doc.add_item(ItemKind::Note { text: "Palette".into() }, V2::ZERO, v2(100.0, 100.0));
        let thread = |anchor: Id, spot: Option<Spot>, is_resolved: bool| {
            ItemKind::Comment(CommentThread { anchor: Some(anchor), spot, is_resolved, ..Default::default() })
        };
        let first = doc.add_item(thread(image, Some(Spot { x: 0.1, y: 0.2 }), false), V2::ZERO, v2(10.0, 10.0));
        doc.add_item(thread(image, Some(Spot { x: 0.9, y: 0.9 }), true), V2::ZERO, v2(10.0, 10.0));
        doc.add_item(thread(image, None, false), V2::ZERO, v2(10.0, 10.0));
        let second = doc.add_item(thread(image, Some(Spot { x: 0.5, y: 0.5 }), false), V2::ZERO, v2(10.0, 10.0));
        let third = doc.add_item(thread(other, Some(Spot { x: 0.0, y: 1.0 }), false), V2::ZERO, v2(10.0, 10.0));
        let spots = open_spots(&doc);
        let mark = |thread: Id, x: f32, y: f32| SpotMark { thread, spot: Spot { x, y } };
        assert_eq!(spots.get(&image), Some(&vec![mark(first, 0.1, 0.2), mark(second, 0.5, 0.5)]));
        assert_eq!(spots.get(&other), Some(&vec![mark(third, 0.0, 1.0)]));
    }

    #[test]
    fn a_pin_thread_has_no_mark_on_its_item_and_no_corner_count() {
        use crate::kinds::comment::{CommentThread, Presentation};
        use crate::kinds::comment::inbox::pin_info;
        let mut doc = Document::default();
        let frame = doc.add_item(ItemKind::Note { text: "Hero".into() }, V2::ZERO, v2(100.0, 100.0));
        let spot = Some(Spot { x: 0.5, y: 0.5 });
        let pin = CommentThread { anchor: Some(frame), spot, presentation: Presentation::Pin, ..Default::default() };
        doc.add_item(ItemKind::Comment(pin), V2::ZERO, v2(1.0, 1.0));
        let card = CommentThread { anchor: Some(frame), spot, ..Default::default() };
        let card_id = doc.add_item(ItemKind::Comment(card), V2::ZERO, v2(10.0, 10.0));
        let marks = open_spots(&doc);
        assert_eq!(marks.get(&frame).map(|list| list.iter().map(|mark| mark.thread).collect::<Vec<_>>()), Some(vec![card_id]));
        assert_eq!(pin_info(&doc, 1, &[]).get(&frame).map(|info| info.open), Some(1), "only the card counts");
    }

    #[test]
    fn a_spot_from_a_hand_edited_file_is_drawn_on_the_item() {
        let item = item_at(v2(0.0, 0.0), v2(100.0, 100.0));
        assert!(close(Spot { x: 9.0, y: -9.0 }.world(&item), v2(50.0, -50.0)), "outside: the nearest edge");
        assert!(close(Spot { x: f32::NAN, y: f32::INFINITY }.world(&item), v2(0.0, 0.0)), "not a number: the middle");
    }
}
