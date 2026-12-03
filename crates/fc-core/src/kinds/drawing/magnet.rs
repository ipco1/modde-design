//! Where strokes go and what drawings stick to (DR5.17.4, DR5.17.5, DR5.17.6).
//!
//! - [`group_target`]: a new stroke joins the drawing it lands near, on the same card; a far stroke starts a new
//!   drawing. A stroke that starts inside a sketch goes into the sketch.
//! - [`card_under`]: the card a new drawing sticks to.
//! - [`StuckDrawings`]: `command::apply` takes it before every board command and calls [`follow`] after, so a
//!   drawing stuck to an item moves, resizes and turns with it and stays right above it. Drawing on an image is
//!   the same rule: the strokes scale with the image.

use super::Drawing;
use crate::kinds::image::Crop;
use crate::math::{Aabb, V2, v2};
use crate::model::{Document, Id, Item, ItemKind, Transform};
use std::collections::HashMap;

/// A stroke this close to a drawing joins it (world units).
pub const GROUP_GAP: f32 = 48.0;

/// The drawing a new stroke with these world `bounds`, starting at `start`, should join: the topmost sketch
/// whose frame holds `start`, else the topmost visible drawing within [`GROUP_GAP`] of the stroke that sticks
/// to the same card as the stroke would (see [`card_under`]) and has room for `points` more points. `None`
/// starts a new drawing.
pub fn group_target(doc: &Document, start: V2, bounds: Aabb, points: usize) -> Option<Id> {
    let has_room = |drawing: &Drawing| drawing.point_count() + points <= super::MAX_POINTS_PER_DRAWING;
    let drawings = doc.items.iter().rev().filter(|item| !item.is_hidden).filter_map(|item| match &item.kind {
        ItemKind::Drawing(drawing) if has_room(drawing) => Some((item, drawing)),
        _ => None,
    });
    let mut nearby = None;
    let card = card_under(doc, (bounds.min + bounds.max) * 0.5, None);
    for (item, drawing) in drawings {
        if drawing.has_frame {
            if box_contains(&item.transform, start) {
                return Some(item.id);
            }
            continue;
        }
        let reach = expanded(item.transform.aabb(), GROUP_GAP);
        if nearby.is_none() && drawing.attached_to == card && reach.intersects(&bounds) {
            nearby = Some(item.id);
        }
    }
    nearby
}

/// The card a drawing centered at `point` sticks to: the topmost visible item there that isn't a drawing,
/// preferring a card over the wall it is stacked in. With `below`, only items under that item in the draw
/// order count.
pub fn card_under(doc: &Document, point: V2, below: Option<Id>) -> Option<Id> {
    let end = below.and_then(|id| doc.items.iter().position(|item| item.id == id)).unwrap_or(doc.items.len());
    let is_candidate = |item: &&Item| {
        !item.is_hidden && !matches!(item.kind, ItemKind::Drawing(_)) && box_contains(&item.transform, point)
    };
    let mut candidates = doc.items[..end].iter().rev().filter(is_candidate);
    let first = candidates.next()?;
    if !matches!(first.kind, ItemKind::Wall { .. }) {
        return Some(first.id);
    }
    let card_in_wall = candidates.find(|item| item.parent == Some(first.id));
    Some(card_in_wall.unwrap_or(first).id)
}

fn box_contains(transform: &Transform, point: V2) -> bool {
    let local = transform.world_to_local(point);
    let half = transform.size * 0.5;
    local.x.abs() <= half.x && local.y.abs() <= half.y
}

fn expanded(bounds: Aabb, by: f32) -> Aabb {
    Aabb { min: bounds.min - v2(by, by), max: bounds.max + v2(by, by) }
}

/// A drawing stuck to an item, with both transforms as they were before a command.
struct Stuck {
    drawing: Id,
    target: Id,
    drawing_before: Transform,
    target_before: Transform,
    /// The picture area the target showed before (an image's crop and caption row), for [`recrop`].
    picture_before: Option<PictureArea>,
}

/// What part of its picture a media card shows, and where (DR5.17.6): the crop, and the card's height without the
/// caption row.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PictureArea {
    crop: Crop,
    caption_height: f32,
}

impl PictureArea {
    fn of(item: &Item) -> Option<PictureArea> {
        if !matches!(item.kind, ItemKind::Media { .. }) {
            return None;
        }
        let crop = item.image.as_ref().and_then(|edits| edits.crop).unwrap_or(Crop::FULL);
        let caption_height = if item.caption.is_empty() { 0.0 } else { crate::kinds::image::CAPTION_HEIGHT };
        Some(PictureArea { crop, caption_height })
    }
}

/// The stuck drawings of a board before a command runs, for [`follow`]. Empty (and cheap) on a board without
/// stuck drawings.
pub(crate) struct StuckDrawings(Vec<Stuck>);

impl StuckDrawings {
    pub(crate) fn before(doc: &Document) -> StuckDrawings {
        let mut stuck: Vec<(Id, Id, Transform)> = doc
            .items
            .iter()
            .filter_map(|item| match &item.kind {
                ItemKind::Drawing(Drawing { attached_to: Some(target), .. }) => {
                    Some((item.id, *target, item.transform))
                }
                _ => None,
            })
            .collect();
        if stuck.is_empty() {
            return StuckDrawings(Vec::new());
        }
        let transforms: HashMap<Id, (Transform, Option<PictureArea>)> =
            doc.items.iter().map(|item| (item.id, (item.transform, PictureArea::of(item)))).collect();
        let list = stuck
            .drain(..)
            .filter_map(|(drawing, target, drawing_before)| {
                let (target_before, picture_before) = *transforms.get(&target)?;
                Some(Stuck { drawing, target, drawing_before, target_before, picture_before })
            })
            .collect();
        StuckDrawings(list)
    }
}

/// After a command: carries each stuck drawing along with its item when the item moved, resized, turned or
/// scaled (a drawing the command moved itself stays where the command put it), and keeps it right above its
/// item in the draw order. A drawing on an image whose crop changed stays on the same pixels of the picture
/// ([`recrop`]); the card paints only what falls inside the picture.
pub(crate) fn follow(doc: &mut Document, stuck: StuckDrawings) {
    if stuck.0.is_empty() {
        return;
    }
    for entry in &stuck.0 {
        let Some(target) = doc.item(entry.target) else { continue };
        let target_now = target.transform;
        let picture_now = PictureArea::of(target);
        let resize = if is_stretched_with(&target.kind) { Resize::Stretch } else { Resize::KeepCorner };
        let is_recropped = picture_now.is_some() && picture_now != entry.picture_before;
        if target_now == entry.target_before && !is_recropped {
            continue;
        }
        let Some(drawing) = doc.item_mut(entry.drawing) else { continue };
        if drawing.transform != entry.drawing_before {
            continue;
        }
        match (entry.picture_before, picture_now) {
            (Some(before), Some(now)) if is_recropped => {
                recrop(drawing, (&entry.target_before, before), (&target_now, now));
            }
            _ => carry(drawing, &entry.target_before, &target_now, resize),
        }
    }
    for entry in &stuck.0 {
        keep_above(doc, entry.drawing, entry.target);
    }
}

/// What a stuck drawing does when its item changes size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Resize {
    /// The strokes stretch with the item: images and shapes, whose content scales (DR5.17.6).
    Stretch,
    /// The drawing keeps its size and its place from the item's top-left corner: cards whose size follows their
    /// text (a note that grows while you type doesn't squash the drawing on it).
    KeepCorner,
}

/// Whether drawings stuck to an item of this kind stretch when it is resized.
fn is_stretched_with(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Media { .. } | ItemKind::ImageStack(_) | ItemKind::Rect { .. })
        || matches!(kind, ItemKind::Ellipse | ItemKind::Path { .. })
}

/// Moves `drawing` the way its item went from `before` to `now`.
// ponytail: the stretch assumes the drawing isn't turned relative to its item (the usual case); a turned
// drawing on a resized card stretches along its own axes instead.
fn carry(drawing: &mut Item, before: &Transform, now: &Transform, resize: Resize) {
    let local = before.world_to_local(drawing.transform.pos);
    let stretch = match resize {
        Resize::Stretch => v2(now.size.x / before.size.x.max(1e-3), now.size.y / before.size.y.max(1e-3)),
        Resize::KeepCorner => v2(1.0, 1.0),
    };
    let from_corner = local + before.size * 0.5;
    let new_local = v2(from_corner.x * stretch.x, from_corner.y * stretch.y) - now.size * 0.5;
    drawing.transform.pos = now.local_to_world(new_local);
    drawing.transform.rotation += now.rotation - before.rotation;
    drawing.transform.scale *= now.scale / before.scale.max(1e-4);
    if stretch == v2(1.0, 1.0) {
        return;
    }
    drawing.transform.size = v2(drawing.transform.size.x * stretch.x, drawing.transform.size.y * stretch.y);
    if let ItemKind::Drawing(strokes) = &mut drawing.kind {
        strokes.stretch(stretch);
    }
}

/// Moves `drawing` so its strokes stay on the same pixels of the picture when the image card's crop (or its caption
/// row) changed from `before` to `now`: a point at a share of the old crop goes to the same picture point in the
/// new one, so a tighter crop enlarges the strokes with the picture and what falls outside is cut by the card.
// ponytail: like `carry`, this assumes the drawing isn't turned relative to its image.
fn recrop(drawing: &mut Item, before: (&Transform, PictureArea), now: (&Transform, PictureArea)) {
    let (target_before, picture_before) = before;
    let (target_now, picture_now) = now;
    let shown_before = picture_size(target_before, picture_before);
    let shown_now = picture_size(target_now, picture_now);
    let (crop_before, crop_now) = (picture_before.crop, picture_now.crop);
    // Per axis, local_now = scale * local_before + offset, both measured from the picture's top-left corner.
    let scale = v2(
        shown_now.x / shown_before.x.max(1e-3) * crop_before.width / crop_now.width.max(1e-6),
        shown_now.y / shown_before.y.max(1e-3) * crop_before.height / crop_now.height.max(1e-6),
    );
    let to_picture = |local: V2, size: V2, shown: V2, crop: Crop| {
        let share = v2((local.x + size.x * 0.5) / shown.x.max(1e-3), (local.y + size.y * 0.5) / shown.y.max(1e-3));
        v2(crop.x + share.x * crop.width, crop.y + share.y * crop.height)
    };
    let local = target_before.world_to_local(drawing.transform.pos);
    let picture_point = to_picture(local, target_before.size, shown_before, crop_before);
    let share_now = v2(
        (picture_point.x - crop_now.x) / crop_now.width.max(1e-6),
        (picture_point.y - crop_now.y) / crop_now.height.max(1e-6),
    );
    let local_now = v2(share_now.x * shown_now.x, share_now.y * shown_now.y) - target_now.size * 0.5;
    drawing.transform.pos = target_now.local_to_world(local_now);
    drawing.transform.rotation += target_now.rotation - target_before.rotation;
    drawing.transform.size = v2(drawing.transform.size.x * scale.x, drawing.transform.size.y * scale.y);
    if let ItemKind::Drawing(strokes) = &mut drawing.kind {
        strokes.stretch(scale);
    }
}

/// The size of the picture on a media card: the card without its caption row.
fn picture_size(transform: &Transform, picture: PictureArea) -> V2 {
    v2(transform.size.x, (transform.size.y - picture.caption_height).max(1e-3))
}

/// Moves `drawing` right above `target` in the draw order when it is below it.
fn keep_above(doc: &mut Document, drawing: Id, target: Id) {
    let Some(drawing_index) = doc.items.iter().position(|item| item.id == drawing) else { return };
    let Some(target_index) = doc.items.iter().position(|item| item.id == target) else { return };
    if drawing_index > target_index {
        return;
    }
    let item = doc.items.remove(drawing_index);
    // The target moved one place down when the drawing (below it) was taken out.
    doc.items.insert(target_index, item);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board_with_a_card_and_a_stuck_drawing() -> (Document, Id, Id) {
        let mut doc = Document::default();
        let card = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(200.0, 100.0));
        let drawing = Drawing { attached_to: Some(card), ..Default::default() };
        let drawing = doc.add_item(ItemKind::Drawing(drawing), v2(50.0, 0.0), v2(20.0, 20.0));
        (doc, card, drawing)
    }

    #[test]
    fn a_stuck_drawing_follows_its_card_when_it_moves_and_resizes() {
        let (mut doc, card, drawing) = board_with_a_card_and_a_stuck_drawing();
        let stuck = StuckDrawings::before(&doc);
        let moved = doc.item_mut(card).unwrap();
        moved.transform.pos = v2(100.0, 10.0);
        moved.transform.size = v2(400.0, 100.0);
        follow(&mut doc, stuck);
        let carried = doc.item(drawing).unwrap().transform;
        assert_eq!(carried.pos, v2(200.0, 10.0), "keeps its place on the card, stretched with it");
        assert_eq!(carried.size, v2(40.0, 20.0));
    }

    #[test]
    fn a_drawing_on_a_note_that_grows_keeps_its_size_and_its_place_from_the_top_left() {
        let (mut doc, card, drawing) = board_with_a_card_and_a_stuck_drawing();
        doc.item_mut(card).unwrap().kind = ItemKind::Note { text: String::new() };
        let stuck = StuckDrawings::before(&doc);
        let grown = doc.item_mut(card).unwrap();
        grown.transform.pos = v2(0.0, 50.0);
        grown.transform.size = v2(200.0, 200.0);
        follow(&mut doc, stuck);
        let carried = doc.item(drawing).unwrap().transform;
        assert_eq!((carried.pos, carried.size), (v2(50.0, 0.0), v2(20.0, 20.0)));
    }

    #[test]
    fn a_drawing_moved_with_its_card_isnt_moved_twice_and_stays_above_it() {
        let (mut doc, card, drawing) = board_with_a_card_and_a_stuck_drawing();
        let stuck = StuckDrawings::before(&doc);
        for id in [card, drawing] {
            let item = doc.item_mut(id).unwrap();
            item.transform.pos = item.transform.pos + v2(10.0, 0.0);
        }
        // Bring the card to the front, as a drag does.
        let card_item = doc.items.remove(0);
        doc.items.push(card_item);
        follow(&mut doc, stuck);
        assert_eq!(doc.item(drawing).unwrap().transform.pos, v2(60.0, 0.0));
        let order: Vec<Id> = doc.items.iter().map(|item| item.id).collect();
        assert_eq!(order, vec![card, drawing]);
    }

    #[test]
    fn a_stroke_joins_a_nearby_drawing_on_the_same_card_and_a_far_one_starts_another() {
        let (doc, _, drawing) = board_with_a_card_and_a_stuck_drawing();
        let near = Aabb::from_points(v2(70.0, 0.0), v2(80.0, 10.0));
        assert_eq!(group_target(&doc, near.min, near, 2), Some(drawing));
        let far = Aabb::from_points(v2(600.0, 0.0), v2(610.0, 10.0));
        assert_eq!(group_target(&doc, far.min, far, 2), None);
        let too_many = super::super::MAX_POINTS_PER_DRAWING + 1;
        assert_eq!(group_target(&doc, near.min, near, too_many), None, "no room");
    }

    #[test]
    fn a_new_drawing_sticks_to_the_card_under_it_not_to_a_drawing_or_the_wall() {
        let (mut doc, card, _) = board_with_a_card_and_a_stuck_drawing();
        assert_eq!(card_under(&doc, v2(50.0, 0.0), None), Some(card));
        assert_eq!(card_under(&doc, v2(500.0, 0.0), None), None);
        let wall = doc.add_item(ItemKind::Wall { title: String::new() }, v2(1000.0, 0.0), v2(300.0, 600.0));
        let stacked = doc.add_item(ItemKind::Note { text: String::new() }, v2(1000.0, 0.0), v2(200.0, 100.0));
        doc.item_mut(stacked).unwrap().parent = Some(wall);
        doc.items.swap(2, 3); // the wall above its card in the list, as after "bring to front"
        assert_eq!(card_under(&doc, v2(1000.0, 0.0), None), Some(stacked));
    }

    /// Through `command::apply`: the follow and copy rules hold for real commands.
    mod commands {
        use super::*;
        use crate::author::{Author, Stamp};
        use crate::command::{Command, ItemCreate, ItemPos, ItemsDuplicate, ItemsMove, apply};
        use crate::workspace::{BoardId, Workspace};

        fn run(ws: &mut Workspace, cmd: Command) -> crate::command::Outcome {
            apply(ws, &cmd, &Stamp::new(Author::User, 1)).unwrap()
        }

        fn create(board: BoardId, kind: ItemKind, x: f32) -> Command {
            Command::ItemCreate(ItemCreate {
                board,
                kind,
                pos: Some(v2(x, 0.0)),
                size: Some(v2(100.0, 100.0)),
                name: None,
                wall: None,
                index: None,
            })
        }

        fn card_with_drawing() -> (Workspace, BoardId, Id, Id) {
            let mut ws = Workspace::default();
            let board = ws.add_project("Manor");
            let card = run(&mut ws, create(board, ItemKind::Note { text: String::new() }, 0.0)).items[0];
            let stuck = Drawing { attached_to: Some(card), ..Default::default() };
            let drawing = run(&mut ws, create(board, ItemKind::Drawing(stuck), 10.0)).items[0];
            (ws, board, card, drawing)
        }

        #[test]
        fn moving_a_card_with_items_move_carries_its_drawing() {
            let (mut ws, board, card, drawing) = card_with_drawing();
            let moves = vec![ItemPos { item: card, pos: v2(500.0, 0.0) }];
            run(&mut ws, Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false }));
            let doc = &ws.board(board).unwrap().doc;
            assert_eq!(doc.item(drawing).unwrap().transform.pos, v2(510.0, 0.0));
        }

        #[test]
        fn duplicating_a_card_copies_its_drawing_stuck_to_the_copy() {
            let (mut ws, board, card, drawing) = card_with_drawing();
            let duplicate = ItemsDuplicate { board, items: vec![card], offset: None };
            let copies = run(&mut ws, Command::ItemsDuplicate(duplicate));
            assert_eq!(copies.items.len(), 2, "the card and its drawing");
            let doc = &ws.board(board).unwrap().doc;
            let copied_drawing = doc.item(copies.items[1]).unwrap();
            let ItemKind::Drawing(data) = &copied_drawing.kind else { panic!("{copied_drawing:?}") };
            assert_eq!(data.attached_to, Some(copies.items[0]));
            assert_ne!(copies.items[1], drawing);
        }

        #[test]
        fn cropping_an_image_keeps_its_drawing_on_the_same_pixels() {
            let mut ws = Workspace::default();
            let board = ws.add_project("Manor");
            let image = ItemKind::Media { asset: "a.png".into(), media: crate::assets::MediaKind::Image };
            let image = run(&mut ws, create(board, image, 0.0)).items[0];
            let stuck = Drawing { attached_to: Some(image), ..Default::default() };
            let drawing = run(&mut ws, create(board, ItemKind::Drawing(stuck), 25.0)).items[0];
            let lift = vec![ItemPos { item: drawing, pos: v2(25.0, -25.0) }];
            run(&mut ws, Command::ItemsMove(ItemsMove { board, moves: lift, time: 0.0, record: false }));
            // Keep the right half of a square picture: the card becomes 100 × 200.
            let crop = crate::kinds::image::ImageCrop {
                board,
                item: image,
                crop: Some(Crop { x: 0.5, y: 0.0, width: 0.5, height: 1.0 }),
                ratio: None,
                source_size: Some([1_000, 1_000]),
            };
            run(&mut ws, Command::Image(crate::kinds::ImageCommand::Crop(crop)));
            let doc = &ws.board(board).unwrap().doc;
            assert_eq!(doc.item(image).unwrap().transform.size, v2(100.0, 200.0));
            let carried = doc.item(drawing).unwrap().transform;
            assert_eq!(carried.pos, v2(0.0, -50.0), "picture point (75 %, 25 %) is now the top half's middle");
            assert_eq!(carried.size, v2(200.0, 200.0), "enlarged with the picture");
            let full = crate::kinds::image::ImageCrop {
                board,
                item: image,
                crop: None,
                ratio: None,
                source_size: Some([1_000, 1_000]),
            };
            run(&mut ws, Command::Image(crate::kinds::ImageCommand::Crop(full)));
            let back = ws.board(board).unwrap().doc.item(drawing).unwrap().transform;
            assert_eq!((back.pos, back.size), (v2(25.0, -25.0), v2(100.0, 100.0)), "uncropping brings it back");
        }
    }
}
