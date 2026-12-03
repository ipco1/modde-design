//! A clip: copies of items taken off a board, ready to be pasted on any board (DR4.5).
//!
//! Copy and cut (Ctrl+C, Ctrl+X), duplicate (Ctrl+D) and synced copies all go through a [`Clip`]. [`Clip::copy`]
//! takes the items, the cards of copied walls, the drawings and comment threads stuck to copied items, their
//! animation tracks and the links between them. [`Clip::paste`] adds them to a board with fresh ids, all shifted by
//! the same offset, so they keep their positions relative to each other on any board. A thread pasted with its item
//! is anchored to the item's copy; pasted alone, it is a free comment.
//!
//! Board cards are never in a copied clip: a board has exactly one card, so a copy of it would point at the same
//! board. Moving items to another board (`board::MoveItems`) takes a clip that keeps them ([`BoardCards::Carry`]),
//! since the card itself moves.

use crate::link::{Endpoint, Link};
use crate::math::V2;
use crate::model::{Document, Id, Item, ItemKind};
use crate::motion::{Prop, Track};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub mod design;

/// Items copied off a board, as `items_copy` returns them and `items_paste` takes them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    /// Back to front, as they were on their board. Positions are centers on that board (world units). A card
    /// whose `parent` wall is in the clip is stacked in that wall's copy; otherwise it lands loose.
    pub items: Vec<Item>,
    /// Links whose item ends are all in the clip. A free end is a point on the board.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
    /// Animation tracks of clip items (kept so a duplicate stays animated).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<Track>,
}

/// A clip is whatever `items_copy` answered, passed on as it came. The schema says so in a few lines instead of
/// listing every kind of card: spelled out, it was 90 KB in each of the two paste tools, a tenth of everything a
/// host loads into the model's context. Nobody writes a clip by hand: `items_create` makes new cards.
impl JsonSchema for Clip {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Clip".into()
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "object",
            "description": "The clip `items_copy` answered, exactly as it came: its `items` (back to front), the \
                `links` between them and their `tracks`. Don't build one by hand; `items_create` makes new cards.",
            "properties": {
                "items": { "type": "array", "items": { "type": "object" } },
                "links": { "type": "array", "items": { "type": "object" } },
                "tracks": { "type": "array", "items": { "type": "object" } }
            },
            "required": ["items"]
        })
    }
}

/// Whether a clip takes board cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BoardCards {
    /// Left out (copy, cut, duplicate, synced copy).
    Skip,
    /// Taken (a move to another board: the card and its board go together).
    Carry,
}

/// What happens to a card whose wall isn't in the clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OutsideWall {
    /// It stays in the same wall (a duplicate on the same board).
    Keep,
    /// It lands loose at its place (a paste).
    Leave,
}

impl Clip {
    /// Copies of `items`, the cards of copied walls and the drawings stuck to copied items. Board cards and
    /// missing ids are left out.
    pub fn copy(doc: &Document, items: &[Id]) -> Clip {
        Clip::of_items(doc, &with_followers(doc, items, BoardCards::Skip))
    }

    /// Copies of exactly `ids` (followers already added, see [`with_followers`]), in board order, with their tracks
    /// and the links between them.
    pub(crate) fn of_items(doc: &Document, ids: &[Id]) -> Clip {
        let is_copied: HashSet<Id> = ids.iter().copied().collect();
        let clip_items = doc.items.iter().filter(|item| is_copied.contains(&item.id)).cloned().collect();
        let tracks = doc.timeline.tracks.iter().filter(|track| is_copied.contains(&track.item)).cloned().collect();
        let ends_in_clip = |end: &Endpoint| end.item_id().is_none_or(|item| is_copied.contains(&item));
        let touches_clip = |link: &&Link| [link.from, link.to].iter().any(|end| end.item_id().is_some());
        let links = doc
            .links
            .iter()
            .filter(touches_clip)
            .filter(|link| ends_in_clip(&link.from) && ends_in_clip(&link.to))
            .cloned()
            .collect();
        Clip { items: clip_items, links, tracks }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Center of the loose items' bounds (cards in a wall follow their wall). `None` for an empty clip.
    pub fn center(&self) -> Option<V2> {
        let (min, max) = self.bounds()?;
        Some((min + max) * 0.5)
    }

    /// Top-left corner of the loose items' bounds.
    pub fn top_left(&self) -> Option<V2> {
        self.bounds().map(|(min, _)| min)
    }

    fn bounds(&self) -> Option<(V2, V2)> {
        let in_clip: HashSet<Id> = self.items.iter().map(|item| item.id).collect();
        let is_loose = |item: &&Item| {
            [item.parent, item.group, item.frame].into_iter().flatten().all(|id| !in_clip.contains(&id))
        };
        let mut loose = self.items.iter().filter(is_loose).map(|item| item.transform.aabb());
        let first = loose.next()?;
        Some(loose.fold((first.min, first.max), |(min, max), bounds| (min.min(bounds.min), max.max(bounds.max))))
    }

    /// Adds the clip to `doc` with fresh ids, every position shifted by `offset`, on top of everything. Returns the
    /// new item ids in clip order (each one at the index of its source in `self.items`) and the new link ids.
    /// The caller runs `wall::layout`.
    pub(crate) fn paste(&self, doc: &mut Document, offset: V2, outside_wall: OutsideWall) -> (Vec<Id>, Vec<Id>) {
        self.paste_mapped(doc, offset, outside_wall, None)
    }

    fn paste_mapped(
        &self, doc: &mut Document, offset: V2, outside_wall: OutsideWall, replacement: Option<(Id, Id)>,
    ) -> (Vec<Id>, Vec<Id>) {
        let new_ids: HashMap<Id, Id> = self.items.iter().map(|item| {
            let id = match replacement {
                Some((source, target)) if source == item.id => target,
                _ => doc.alloc_id(),
            };
            (item.id, id)
        }).collect();
        let existing_walls: HashSet<Id> =
            doc.items.iter().filter(|item| matches!(item.kind, ItemKind::Wall { .. })).map(|item| item.id).collect();
        let mut items = Vec::with_capacity(self.items.len());
        for source in &self.items {
            let mut item = source.clone();
            item.id = new_ids[&source.id];
            item.parent = match (source.parent, outside_wall) {
                (Some(wall), _) if new_ids.contains_key(&wall) => Some(new_ids[&wall]),
                (Some(wall), OutsideWall::Keep) if existing_walls.contains(&wall) => Some(wall),
                _ => None,
            };
            // A member pasted without its group lands outside any group.
            item.group = source.group.and_then(|group| new_ids.get(&group).copied());
            item.frame = source.frame.and_then(|frame| new_ids.get(&frame).copied());
            if outside_wall == OutsideWall::Keep && item.frame.is_none() {
                item.frame = source.frame;
            }
            if let ItemKind::Frame(frame) = &mut item.kind {
                frame.children = frame.children.iter().filter_map(|(id, layout)| {
                    Some((*new_ids.get(id)?, *layout))
                }).collect();
            }
            Self::remap_component(&mut item, &new_ids);
            item.transform.pos = item.transform.pos + offset;
            if let ItemKind::Drawing(drawing) = &mut item.kind {
                drawing.attached_to = drawing.attached_to.and_then(|target| new_ids.get(&target).copied());
            }
            // A thread follows the copy of its item; pasted without it, it is a free comment, since an id on
            // another board (or the old item) would point at something it is not about.
            if let ItemKind::Comment(thread) = &mut item.kind {
                thread.anchor = thread.anchor.and_then(|target| new_ids.get(&target).copied());
            }
            // A board has one cover frame (`frame_update` keeps it so); a copy of the cover is a plain frame.
            if let ItemKind::Frame(frame) = &mut item.kind {
                frame.is_cover = false;
            }
            items.push(item.id);
            doc.items.push(item);
        }
        for source in &self.tracks {
            let Some(item) = new_ids.get(&source.item) else { continue };
            let mut track = source.clone();
            track.item = *item;
            let shift = match track.prop {
                Prop::X => offset.x,
                Prop::Y => offset.y,
                Prop::Rotation | Prop::Scale | Prop::Opacity => 0.0,
            };
            track.keys.iter_mut().for_each(|key| key.value += shift);
            doc.timeline.tracks.push(track);
        }
        let mut links = Vec::with_capacity(self.links.len());
        for source in &self.links {
            let (Some(from), Some(to)) = (pasted_end(source.from, &new_ids, offset), pasted_end(source.to, &new_ids, offset))
            else {
                continue;
            };
            let mut link = source.clone();
            link.id = doc.alloc_id();
            link.from = from;
            link.to = to;
            link.waypoints.iter_mut().for_each(|point| *point = *point + offset);
            links.push(link.id);
            doc.links.push(link);
        }
        (items, links)
    }

    fn remap_component(item: &mut Item, ids: &HashMap<Id, Id>) {
        use crate::components::{ComponentRole, PropertyValue};
        use crate::design_tree::NodeRef;
        let remap = |id: Id| ids.get(&id).copied().unwrap_or(id);
        let remap_value = |value: &mut PropertyValue| {
            if let PropertyValue::Component(id) = value {
                *id = remap(*id);
            }
        };
        match &mut item.component {
            Some(ComponentRole::Instance(instance)) => {
                instance.main = remap(instance.main);
                instance.source = instance.source.map(remap);
                instance.properties.values_mut().for_each(remap_value);
                for entry in instance.overrides.values_mut() {
                    if let Some(NodeRef::Id(id)) = &mut entry.component {
                        *id = remap(*id);
                    }
                    entry.properties.values_mut().for_each(remap_value);
                }
            }
            Some(ComponentRole::Part(part)) => part.source = remap(part.source),
            Some(ComponentRole::Main(main)) => main.properties.iter_mut().for_each(|prop| remap_value(&mut prop.default)),
            Some(ComponentRole::Set(set)) => set.properties.iter_mut().for_each(|prop| remap_value(&mut prop.default)),
            None => {}
        }
    }

    /// The text other apps get when the user copies these items: one block per item that has words, separated by
    /// a blank line. Media have no words here; the app adds their file paths.
    pub fn plain_text(&self) -> String {
        let blocks: Vec<String> = self.items.iter().filter_map(item_plain_text).collect();
        blocks.join("\n\n")
    }
}

/// `items` (in board order) plus the cards of copied walls and the drawings and comment threads stuck to copied
/// items. Missing ids are left out, and board cards too unless `board_cards` carries them.
pub(crate) fn with_followers(doc: &Document, items: &[Id], board_cards: BoardCards) -> Vec<Id> {
    let asked: HashSet<Id> = items.iter().copied().collect();
    let is_board_card = |item: &Item| board_cards == BoardCards::Skip && matches!(item.kind, ItemKind::BoardRef { .. });
    let mut copied: HashSet<Id> =
        doc.items.iter().filter(|item| asked.contains(&item.id) && !is_board_card(item)).map(|item| item.id).collect();
    let mut children = HashMap::<Id, Vec<Id>>::new();
    for item in &doc.items {
        if !is_board_card(item) && let Some(parent) = item.parent.or(item.group).or(item.frame) {
            children.entry(parent).or_default().push(item.id);
        }
    }
    let mut pending: Vec<_> = copied.iter().copied().collect();
    while let Some(parent) = pending.pop() {
        for &child in children.get(&parent).into_iter().flatten() {
            if copied.insert(child) {
                pending.push(child);
            }
        }
    }
    let is_stuck = |item: &Item| {
        let target = match &item.kind {
            ItemKind::Drawing(drawing) => drawing.attached_to,
            ItemKind::Comment(thread) => thread.anchor,
            _ => None,
        };
        target.is_some_and(|target| copied.contains(&target))
    };
    let stuck: Vec<Id> = doc.items.iter().filter(|item| is_stuck(item)).map(|item| item.id).collect();
    copied.extend(stuck);
    doc.items.iter().filter(|item| copied.contains(&item.id)).map(|item| item.id).collect()
}

/// A link end on the pasted board: an item end points at the item's copy, a free point shifts with the items.
/// `None` when the item isn't in the clip (an agent's hand-written clip).
fn pasted_end(end: Endpoint, new_ids: &HashMap<Id, Id>, offset: V2) -> Option<Endpoint> {
    match end {
        Endpoint::Item { item, anchor } => new_ids.get(&item).map(|item| Endpoint::Item { item: *item, anchor }),
        Endpoint::Point { point } => Some(Endpoint::Point { point: point + offset }),
    }
}

/// The words of one item for other apps, or `None` when it has none (media, shapes, an empty note).
pub fn item_plain_text(item: &Item) -> Option<String> {
    let rich = |source: &str| crate::richtext::plain_text(source);
    let text = match &item.kind {
        ItemKind::Note { text } | ItemKind::Text { text, .. } => rich(text),
        ItemKind::Scene { title, body } => join_lines([title.clone(), body.clone()]),
        ItemKind::Wall { title } => title.clone(),
        ItemKind::Frame(_) | ItemKind::Group(_) => item.name.clone(),
        ItemKind::FreeWall(wall) => wall.title.clone(),
        ItemKind::Zone(zone) => zone.title.clone(),
        ItemKind::Page(page) => join_lines([page.title.clone(), rich(&page.content)]),
        ItemKind::Ticket(ticket) => join_lines([ticket.title.clone(), rich(&ticket.description)]),
        ItemKind::Bookmark(bookmark) => join_lines([bookmark.title.clone(), bookmark.url.clone()]),
        ItemKind::Map(place) => join_lines([place.name.clone(), place.address.clone(), place.url.clone()]),
        ItemKind::Todo(list) => {
            let tasks = list.tasks.iter().map(|task| {
                let mark = if task.is_done { "x" } else { " " };
                format!("- [{mark}] {}", rich(&task.text))
            });
            join_lines(std::iter::once(list.title.clone()).chain(tasks))
        }
        ItemKind::GuideStep(step) => {
            let front = [step.front.title.clone(), step.front.subtitle.clone(), rich(&step.front.content)];
            join_lines(front)
        }
        ItemKind::Media { .. }
        | ItemKind::Rect { .. }
        | ItemKind::Ellipse
        | ItemKind::Polygon(_)
        | ItemKind::Icon(_)
        | ItemKind::Path { .. }
        | ItemKind::BoardRef { .. }
        | ItemKind::BoardShortcut { .. }
        | ItemKind::FramePreview(_)
        | ItemKind::File(_)
        | ItemKind::ImageStack(_)
        | ItemKind::Swatch(_)
        | ItemKind::Font(_)
        | ItemKind::Table(_)
        | ItemKind::Kanban(_)
        | ItemKind::Drawing(_)
        | ItemKind::Comment(_)
        | ItemKind::Audio(_) => String::new(),
    };
    let with_caption = join_lines([text, item.caption.clone()]);
    if with_caption.trim().is_empty() { None } else { Some(with_caption) }
}

/// The non-empty lines, joined by line breaks.
fn join_lines(lines: impl IntoIterator<Item = String>) -> String {
    let kept: Vec<String> = lines.into_iter().filter(|line| !line.trim().is_empty()).collect();
    kept.join("\n")
}
