//! Polygons and stars (Design, C1.7 and C1.8): a regular shape with a number of corners, drawn in the item's box.
//! A star is a polygon with a `star_ratio`: every other corner sits on an inner circle of that size.
//!
//! Created with `item_create` and kind `{"Polygon": {"corners": 5}}` (add `"star_ratio": 0.4` for a star), or with
//! the Polygon and Star tools. [`PolygonCommand`] is wrapped by `Command::Polygon` (`polygon_update`). Fill, stroke
//! and effects are the item's like any shape's.

use super::{kind_command, kind_mut, wrong_kind};
use crate::command::{CommandError, Outcome};
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Corners a polygon or star can have.
pub const MIN_CORNERS: u32 = 3;
pub const MAX_CORNERS: u32 = 60;
/// The inner radius of a star, as a share of its outer radius.
pub const MIN_STAR_RATIO: f32 = 0.05;
pub const MAX_STAR_RATIO: f32 = 1.0;
/// What the Polygon tool draws: a triangle, as in Figma.
pub const DEFAULT_POLYGON_CORNERS: u32 = 3;
/// What the Star tool draws: five points, inner radius 38 % (Figma's default star).
pub const DEFAULT_STAR_CORNERS: u32 = 5;
pub const DEFAULT_STAR_RATIO: f32 = 0.38;

/// A polygon's own data. Its size, fill and stroke are the item's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Polygon {
    /// Corners of a polygon, points of a star (3 to 60).
    pub corners: u32,
    /// A star's inner radius as a share of the outer one (0.05 to 1). `None` is a regular polygon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub star_ratio: Option<f32>,
}

impl Polygon {
    /// A regular polygon with `corners` corners.
    pub fn regular(corners: u32) -> Polygon {
        Polygon { corners, star_ratio: None }
    }

    /// The Star tool's star.
    pub fn star() -> Polygon {
        Polygon { corners: DEFAULT_STAR_CORNERS, star_ratio: Some(DEFAULT_STAR_RATIO) }
    }

    pub fn is_star(&self) -> bool {
        self.star_ratio.is_some()
    }

    /// The outline in the item's local space (centred on 0, 0), the first corner at the top, clockwise on screen.
    /// The shape fills a box of `size`, as an ellipse does.
    pub fn outline(&self, size: V2) -> Vec<V2> {
        let corners = self.corners.clamp(MIN_CORNERS, MAX_CORNERS) as usize;
        let half = size * 0.5;
        let vertex_count = if self.is_star() { corners * 2 } else { corners };
        let inner = self.star_ratio.unwrap_or(1.0).clamp(MIN_STAR_RATIO, MAX_STAR_RATIO);
        (0..vertex_count)
            .map(|index| {
                let angle = index as f32 / vertex_count as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let radius = if self.is_star() && index % 2 == 1 { inner } else { 1.0 };
                v2(angle.cos() * half.x * radius, angle.sin() * half.y * radius)
            })
            .collect()
    }

    /// Refuses corner counts and ratios out of range.
    pub(crate) fn check(&self) -> Result<(), CommandError> {
        if !(MIN_CORNERS..=MAX_CORNERS).contains(&self.corners) {
            return Err(CommandError(format!("a polygon has {MIN_CORNERS} to {MAX_CORNERS} corners")));
        }
        if let Some(ratio) = self.star_ratio
            && !(ratio.is_finite() && (MIN_STAR_RATIO..=MAX_STAR_RATIO).contains(&ratio))
        {
            return Err(CommandError(format!("a star's ratio is {MIN_STAR_RATIO} to {MAX_STAR_RATIO}")));
        }
        Ok(())
    }
}

kind_command!(
    /// Edits a polygon or star.
    PolygonCommand { Update(PolygonUpdate) }
);

/// Changes a polygon's corner count or turns it into a star and back (properties panel, Polygon section).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PolygonUpdate {
    pub board: BoardId,
    pub item: Id,
    /// Corners of a polygon, points of a star (3 to 60).
    #[serde(default)]
    pub corners: Option<u32>,
    /// A star's inner radius as a share of the outer one (0.05 to 1); setting it makes the polygon a star.
    #[serde(default)]
    pub star_ratio: Option<f32>,
    /// `false` makes a star a regular polygon again; `true` makes a polygon a star with the default ratio.
    #[serde(default)]
    pub is_star: Option<bool>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &PolygonCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let polygon = match kind_mut(doc, item)? {
        ItemKind::Polygon(polygon) => polygon,
        other => return Err(wrong_kind(item, "polygon", other)),
    };
    let PolygonCommand::Update(update) = cmd;
    let mut changed = polygon.clone();
    if let Some(corners) = update.corners {
        changed.corners = corners;
    }
    match update.is_star {
        Some(false) => changed.star_ratio = None,
        Some(true) if changed.star_ratio.is_none() => changed.star_ratio = Some(DEFAULT_STAR_RATIO),
        _ => {}
    }
    if let Some(ratio) = update.star_ratio {
        changed.star_ratio = Some(ratio);
    }
    changed.check()?;
    *polygon = changed;
    Ok(Outcome::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate};
    use crate::workspace::Workspace;

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    #[test]
    fn a_star_has_twice_its_points_as_corners_and_its_inner_ones_on_the_ratio() {
        let star = Polygon::star();
        let outline = star.outline(v2(100.0, 100.0));
        assert_eq!(outline.len(), 10);
        assert!((outline[0] - v2(0.0, -50.0)).length() < 1e-3, "the first point is at the top");
        assert!((outline[1].length() - 50.0 * DEFAULT_STAR_RATIO).abs() < 1e-3);
        assert_eq!(Polygon::regular(6).outline(v2(10.0, 10.0)).len(), 6);
    }

    #[test]
    fn polygon_update_changes_corners_makes_a_star_and_refuses_bad_values() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let kind = ItemKind::Polygon(Polygon::regular(3));
        let create = ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None };
        let item = command::apply(&mut workspace, &Command::ItemCreate(create), &stamp()).unwrap().items[0];
        let update = PolygonUpdate { board, item, corners: Some(7), is_star: Some(true), ..Default::default() };
        command::apply(&mut workspace, &Command::Polygon(PolygonCommand::Update(update)), &stamp()).unwrap();
        let kind = &workspace.board(board).unwrap().doc.item(item).unwrap().kind;
        assert_eq!(kind, &ItemKind::Polygon(Polygon { corners: 7, star_ratio: Some(DEFAULT_STAR_RATIO) }));
        let bad = PolygonUpdate { board, item, corners: Some(2), ..Default::default() };
        assert!(command::apply(&mut workspace, &Command::Polygon(PolygonCommand::Update(bad)), &stamp()).is_err());
        let bad_ratio = PolygonUpdate { board, item, star_ratio: Some(3.0), ..Default::default() };
        let cmd = Command::Polygon(PolygonCommand::Update(bad_ratio));
        assert!(command::apply(&mut workspace, &cmd, &stamp()).is_err());
    }

    #[test]
    fn item_create_refuses_a_polygon_with_two_corners() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let kind = ItemKind::Polygon(Polygon::regular(2));
        let create = ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None };
        assert!(command::apply(&mut workspace, &Command::ItemCreate(create), &stamp()).is_err());
    }
}
