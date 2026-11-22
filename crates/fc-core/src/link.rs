//! Links: arrows and lines between items or free points (Storyflow choice, Milanote arrow, DR5.16).
//!
//! Each end is an [`Endpoint`]: an item (the line follows it when it moves) or a free point in
//! world units. When an item is deleted, the links attached to it are deleted too (DR5.16.2 rule).
//!
//! Link edits that aren't a top-level command (`link_create`, `line_create`, `link_style`, ...) are
//! ops of [`LinkCommand`], wrapped by `Command::Link`; the MCP tool of an op is `link_<op>`.
//! Where a link runs on the board (its ends on the items' edges, curves, elbows) is [`route`].

pub mod route;

use crate::color::ColorRef;
use crate::command::{CommandError, Outcome};
use crate::math::V2;
use crate::model::{Document, Id};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Width of a link drawn without a width set (world units).
pub const DEFAULT_LINK_WIDTH: f32 = 2.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Link {
    pub id: Id,
    pub from: Endpoint,
    pub to: Endpoint,
    /// Text on the line (a story choice's text).
    pub label: String,
    /// Points the line passes through between its ends, in world units. Empty = direct.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waypoints: Vec<V2>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub style: LineStyle,
    #[serde(default, skip_serializing_if = "is_default")]
    pub routing: Routing,
    /// Line width in world units.
    #[serde(default = "default_width")]
    pub width: f32,
    /// `None` = the app's default link colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorRef>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub start_head: Arrowhead,
    #[serde(default = "default_end_head")]
    pub end_head: Arrowhead,
}

impl Link {
    /// An arrow from one item to another with the default look.
    pub fn between(id: Id, from: Id, to: Id) -> Link {
        Link::new(id, Endpoint::item(from), Endpoint::item(to))
    }

    pub fn new(id: Id, from: Endpoint, to: Endpoint) -> Link {
        Link {
            id,
            from,
            to,
            label: String::new(),
            waypoints: Vec::new(),
            style: LineStyle::default(),
            routing: Routing::default(),
            width: DEFAULT_LINK_WIDTH,
            color: None,
            start_head: Arrowhead::None,
            end_head: default_end_head(),
        }
    }

    /// Whether either end is attached to `item`.
    pub fn touches(&self, item: Id) -> bool {
        self.from.item_id() == Some(item) || self.to.item_id() == Some(item)
    }
}

/// One end of a link. Serialized untagged: `{"item": 5, "anchor": "auto"}` or `{"point": {"x": 0, "y": 0}}`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Endpoint {
    /// Attached to an item; the line follows it.
    Item {
        item: Id,
        #[serde(default, skip_serializing_if = "is_default")]
        anchor: Anchor,
    },
    /// A free point in world units.
    Point { point: V2 },
}

impl Endpoint {
    pub fn item(item: Id) -> Endpoint {
        Endpoint::Item { item, anchor: Anchor::Auto }
    }

    /// The item this end is attached to, if any.
    pub fn item_id(&self) -> Option<Id> {
        match self {
            Endpoint::Item { item, .. } => Some(*item),
            Endpoint::Point { .. } => None,
        }
    }
}

/// Where on its item a link end attaches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    /// The point of the item's edge facing the other end.
    #[default]
    Auto,
    Top,
    Right,
    Bottom,
    Left,
    Center,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LineStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

/// How the line runs between its ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Routing {
    #[default]
    Straight,
    Curved,
    /// Horizontal and vertical segments only.
    Orthogonal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Arrowhead {
    #[default]
    None,
    Arrow,
    Dot,
    Diamond,
}

/// Which end of a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LinkEnd {
    /// `from`.
    Start,
    /// `to`, where the arrow points by default.
    End,
}

/// Edits to a link beyond its label and look. Serialized as `{"type": "link", "op": "reconnect", ...}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LinkCommand {
    Reconnect(LinkReconnect),
}

impl LinkCommand {
    pub fn board(&self) -> BoardId {
        match self {
            LinkCommand::Reconnect(reconnect) => reconnect.board,
        }
    }
}

/// Moves one end of a link onto an item or to a free point (drag the end handle of a selected link and drop
/// it on a card or on empty space). Its waypoints and look stay.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LinkReconnect {
    pub board: BoardId,
    pub link: Id,
    pub end: LinkEnd,
    /// `{"item": 5}` (optionally with `"anchor"`) or `{"point": {"x": 0, "y": 0}}`.
    pub to: Endpoint,
}

/// Applies a link command. On error nothing is changed.
pub(crate) fn apply(doc: &mut Document, cmd: &LinkCommand) -> Result<Outcome, CommandError> {
    match cmd {
        LinkCommand::Reconnect(reconnect) => apply_reconnect(doc, reconnect),
    }
}

fn apply_reconnect(doc: &mut Document, reconnect: &LinkReconnect) -> Result<Outcome, CommandError> {
    match reconnect.to {
        Endpoint::Item { item, .. } if doc.item(item).is_none() => {
            return Err(CommandError(format!("item {item} does not exist on this board")));
        }
        Endpoint::Point { point } if !(point.x.is_finite() && point.y.is_finite()) => {
            return Err(CommandError("a link's points must be finite".into()));
        }
        Endpoint::Item { .. } | Endpoint::Point { .. } => {}
    }
    let Some(link) = doc.links.iter_mut().find(|link| link.id == reconnect.link) else {
        return Err(CommandError(format!("link {} does not exist", reconnect.link)));
    };
    let other = match reconnect.end {
        LinkEnd::Start => link.to,
        LinkEnd::End => link.from,
    };
    if other.item_id().is_some() && other.item_id() == reconnect.to.item_id() {
        return Err(CommandError("a link needs two different items, or a free point".into()));
    }
    match reconnect.end {
        LinkEnd::Start => link.from = reconnect.to,
        LinkEnd::End => link.to = reconnect.to,
    }
    Ok(Outcome::default())
}

fn default_width() -> f32 {
    DEFAULT_LINK_WIDTH
}

fn default_end_head() -> Arrowhead {
    Arrowhead::Arrow
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v2;
    use serde_json::json;

    #[test]
    fn endpoints_are_an_item_or_a_point() {
        let item = serde_json::to_value(Endpoint::item(5)).unwrap();
        assert_eq!(item, json!({ "item": 5 }));
        let point = Endpoint::Point { point: v2(1.0, 2.0) };
        assert_eq!(serde_json::to_value(point).unwrap(), json!({ "point": { "x": 1.0, "y": 2.0 } }));
        let anchored: Endpoint = serde_json::from_value(json!({ "item": 3, "anchor": "left" })).unwrap();
        assert_eq!(anchored, Endpoint::Item { item: 3, anchor: Anchor::Left });
    }

    #[test]
    fn a_minimal_link_gets_the_default_look() {
        let link: Link = serde_json::from_value(json!({ "id": 1, "from": { "item": 2 }, "to": { "item": 3 }, "label": "" }))
            .unwrap();
        assert_eq!(link, Link::between(1, 2, 3));
        assert_eq!((link.width, link.end_head, link.start_head), (DEFAULT_LINK_WIDTH, Arrowhead::Arrow, Arrowhead::None));
    }

    fn two_notes_and_a_link() -> (Document, Id, Id, Id) {
        let mut doc = Document::default();
        let note = || crate::model::ItemKind::Note { text: String::new() };
        let first = doc.add_item(note(), v2(0.0, 0.0), v2(100.0, 100.0));
        let second = doc.add_item(note(), v2(300.0, 0.0), v2(100.0, 100.0));
        let link = doc.add_link(first, second).unwrap();
        (doc, first, second, link)
    }

    fn reconnect(link: Id, end: LinkEnd, to: Endpoint) -> LinkCommand {
        LinkCommand::Reconnect(LinkReconnect { board: 1, link, end, to })
    }

    #[test]
    fn reconnecting_an_end_moves_it_to_another_item_or_a_free_point() {
        let (mut doc, first, _, link) = two_notes_and_a_link();
        let third = doc.add_item(crate::model::ItemKind::Ellipse, v2(0.0, 300.0), v2(50.0, 50.0));
        apply(&mut doc, &reconnect(link, LinkEnd::End, Endpoint::item(third))).unwrap();
        assert_eq!(doc.links[0].to, Endpoint::item(third));
        let free = Endpoint::Point { point: v2(-50.0, 10.0) };
        apply(&mut doc, &reconnect(link, LinkEnd::Start, free)).unwrap();
        assert_eq!((doc.links[0].from, doc.links[0].to), (free, Endpoint::item(third)));
        assert!(!doc.links[0].touches(first));
    }

    #[test]
    fn reconnecting_both_ends_to_one_item_or_to_nothing_is_refused() {
        let (mut doc, first, _, link) = two_notes_and_a_link();
        assert!(apply(&mut doc, &reconnect(link, LinkEnd::End, Endpoint::item(first))).is_err());
        assert!(apply(&mut doc, &reconnect(link, LinkEnd::End, Endpoint::item(99))).is_err());
        let nowhere = Endpoint::Point { point: v2(f32::NAN, 0.0) };
        assert!(apply(&mut doc, &reconnect(link, LinkEnd::End, nowhere)).is_err());
        assert!(apply(&mut doc, &reconnect(42, LinkEnd::End, Endpoint::Point { point: V2::ZERO })).is_err());
    }
}
