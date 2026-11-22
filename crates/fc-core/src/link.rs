//! Links: arrows and lines between items or free points (Storyflow choice, Milanote arrow, DR5.16).
//!
//! Each end is an [`Endpoint`]: an item (the line follows it when it moves) or a free point in
//! world units. When an item is deleted, the links attached to it are deleted too (DR5.16.2 rule).

use crate::color::ColorRef;
use crate::math::V2;
use crate::model::Id;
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
}
