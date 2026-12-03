//! Corner radii of a box (C2.1, C2.2, D6.2) and the geometry of a box with per-side borders (D5.3).
//!
//! A rectangle, a frame and an image take a radius per corner, as CSS `border-radius` does with four values. The
//! common case stays one number: a rectangle's or frame's own `radius` field. [`Item::corners`] holds four numbers
//! only when they differ (images always keep theirs there, since they have no `radius` field), so old files and
//! Motion's `radius` property keep working. While `corners` is set the item's `radius` mirrors the largest corner,
//! for readers that know one radius only.
//!
//! The box geometry is shared by the canvas (sampled outlines), the SVG export (arcs) and `design_render`.

use crate::math::{V2, v2};
use crate::model::{Item, ItemKind};
use crate::paint::SideWidths;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The largest corner radius that can be stored (world units).
pub const MAX_RADIUS: f32 = 10_000.0;
/// Straight pieces a sampled corner arc is cut into.
pub const ARC_STEPS: usize = 8;

/// A radius for each corner of a box (world units), clockwise from the top left as CSS `border-radius` writes them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CornerRadii {
    #[serde(default)]
    pub top_left: f32,
    #[serde(default)]
    pub top_right: f32,
    #[serde(default)]
    pub bottom_right: f32,
    #[serde(default)]
    pub bottom_left: f32,
}

/// Corners to change, by name; a corner left out keeps its radius.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CornerRadiiUpdate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_left: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_right: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom_right: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom_left: Option<f32>,
}

impl CornerRadiiUpdate {
    /// The same radius for the four corners.
    pub fn all(radius: f32) -> Self {
        CornerRadiiUpdate {
            top_left: Some(radius),
            top_right: Some(radius),
            bottom_right: Some(radius),
            bottom_left: Some(radius),
        }
    }

    /// `radii` with the corners named here replaced.
    pub fn over(&self, radii: CornerRadii) -> CornerRadii {
        CornerRadii {
            top_left: self.top_left.unwrap_or(radii.top_left),
            top_right: self.top_right.unwrap_or(radii.top_right),
            bottom_right: self.bottom_right.unwrap_or(radii.bottom_right),
            bottom_left: self.bottom_left.unwrap_or(radii.bottom_left),
        }
    }
}

impl CornerRadii {
    pub const fn uniform(radius: f32) -> Self {
        CornerRadii { top_left: radius, top_right: radius, bottom_right: radius, bottom_left: radius }
    }

    /// The corners clockwise from the top left.
    pub fn to_array(self) -> [f32; 4] {
        [self.top_left, self.top_right, self.bottom_right, self.bottom_left]
    }

    pub fn from_array([top_left, top_right, bottom_right, bottom_left]: [f32; 4]) -> Self {
        CornerRadii { top_left, top_right, bottom_right, bottom_left }
    }

    pub fn is_uniform(self) -> bool {
        let [first, rest @ ..] = self.to_array();
        rest.iter().all(|radius| *radius == first)
    }

    pub fn is_square(self) -> bool {
        self.to_array().iter().all(|radius| *radius <= 0.0)
    }

    pub fn largest(self) -> f32 {
        self.to_array().into_iter().fold(0.0, f32::max)
    }

    /// Each corner grown by `change`, never below 0 (Motion's `radius` property).
    pub fn grown_by(self, change: f32) -> Self {
        CornerRadii::from_array(self.to_array().map(|radius| (radius + change).max(0.0)))
    }

    /// The radii that fit a box of `size`: when two corners on one side add up to more than the side, all four
    /// shrink together by the same share (CSS `border-radius`). A uniform radius is capped at half the shorter side.
    pub fn fitted(self, size: V2) -> Self {
        let [top_left, top_right, bottom_right, bottom_left] = self.to_array().map(|radius| radius.max(0.0));
        if self.is_uniform() {
            return CornerRadii::uniform(top_left.min(size.x * 0.5).min(size.y * 0.5));
        }
        let sides = [
            (size.x, top_left + top_right),
            (size.y, top_right + bottom_right),
            (size.x, bottom_right + bottom_left),
            (size.y, bottom_left + top_left),
        ];
        let share = sides
            .into_iter()
            .filter(|(_, sum)| *sum > 0.0)
            .map(|(side, sum)| side / sum)
            .fold(1.0, f32::min)
            .max(0.0);
        CornerRadii::from_array([top_left, top_right, bottom_right, bottom_left].map(|radius| radius * share))
    }

    /// Whether every corner is a finite number from 0 to [`MAX_RADIUS`].
    pub fn is_valid(self) -> bool {
        self.to_array().iter().all(|radius| radius.is_finite() && (0.0..=MAX_RADIUS).contains(radius))
    }
}

/// The kinds with corners to round: rectangles, frames and images.
pub fn takes_corner_radii(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Rect { .. } | ItemKind::Frame(_) | ItemKind::Media { .. })
}

/// The radii an item is drawn with.
pub fn radii_of(item: &Item) -> CornerRadii {
    if let Some(radii) = item.corners {
        return radii;
    }
    match &item.kind {
        ItemKind::Rect { radius } => CornerRadii::uniform(*radius),
        ItemKind::Frame(frame) => CornerRadii::uniform(frame.radius),
        _ => CornerRadii::default(),
    }
}

/// Sets an item's corner radii. Four equal radii on a rectangle or frame become its single `radius`.
pub fn set_radii(item: &mut Item, radii: CornerRadii) -> Result<(), String> {
    if !takes_corner_radii(&item.kind) {
        return Err("only rectangles, frames and images have corner radii".into());
    }
    if !radii.is_valid() {
        return Err(format!("corner radii are numbers from 0 to {MAX_RADIUS}"));
    }
    let own_radius = match &mut item.kind {
        ItemKind::Rect { radius } => Some(radius),
        ItemKind::Frame(frame) => Some(&mut frame.radius),
        _ => None,
    };
    let Some(own_radius) = own_radius else {
        // An image has no radius of its own: its corners are the only record.
        item.corners = if radii.is_square() { None } else { Some(radii) };
        return Ok(());
    };
    *own_radius = radii.largest();
    item.corners = if radii.is_uniform() { None } else { Some(radii) };
    Ok(())
}

/// Sets one radius for every corner, as typing a single number in the properties panel does.
pub fn set_uniform_radius(item: &mut Item, radius: f32) -> Result<(), String> {
    set_radii(item, CornerRadii::uniform(radius))
}

/// The outline of a box centred on 0, 0: its corner and the radius of the arcs, as elliptical arcs. A corner
/// whose two radii are 0 is square.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxOutline {
    pub min: V2,
    pub max: V2,
    /// Horizontal and vertical radius of each corner, clockwise from the top left.
    pub corners: [V2; 4],
}

impl BoxOutline {
    /// The outside of a box of `size` with its corners rounded by `radii` (fitted to the box first).
    pub fn of_box(size: V2, radii: CornerRadii) -> Self {
        let half = size * 0.5;
        let fitted = radii.fitted(size).to_array().map(|radius| v2(radius, radius));
        BoxOutline { min: half * -1.0, max: half, corners: fitted }
    }

    /// The straight line of every side and a sampled arc of every corner, clockwise from the top left corner's
    /// start. Each corner gives `steps + 1` points even when it is square, so two outlines of the same `steps` have
    /// matching points (a ring between them is a strip of quads).
    pub fn sample(&self, steps: usize) -> Vec<V2> {
        let [top_left, top_right, bottom_right, bottom_left] = self.corners;
        let corner_centres = [
            (v2(self.min.x + top_left.x, self.min.y + top_left.y), top_left, std::f32::consts::PI),
            (v2(self.max.x - top_right.x, self.min.y + top_right.y), top_right, std::f32::consts::PI * 1.5),
            (v2(self.max.x - bottom_right.x, self.max.y - bottom_right.y), bottom_right, 0.0),
            (v2(self.min.x + bottom_left.x, self.max.y - bottom_left.y), bottom_left, std::f32::consts::PI * 0.5),
        ];
        let mut points = Vec::with_capacity(4 * (steps + 1));
        for (centre, radii, start) in corner_centres {
            for step in 0..=steps {
                let angle = start + std::f32::consts::FRAC_PI_2 * step as f32 / steps as f32;
                points.push(v2(centre.x + radii.x * angle.cos(), centre.y + radii.y * angle.sin()));
            }
        }
        points
    }
}

/// The outer and inner outline of a box whose border is `sides` wide (inside the box, as CSS borders are). The
/// ring between them is the border. Inner corners follow CSS: each radius loses the width of the sides it
/// touches.
pub fn border_ring(size: V2, radii: CornerRadii, sides: SideWidths) -> (BoxOutline, BoxOutline) {
    let outer = BoxOutline::of_box(size, radii);
    let [top_left, top_right, bottom_right, bottom_left] = outer.corners;
    let SideWidths { top, right, bottom, left } = sides;
    let mut inner_min = v2(outer.min.x + left, outer.min.y + top);
    let mut inner_max = v2(outer.max.x - right, outer.max.y - bottom);
    // Sides wider than the box leave no inside: the inner outline collapses to a point on the border.
    if inner_max.x < inner_min.x {
        let middle = (inner_min.x + inner_max.x) * 0.5;
        (inner_min.x, inner_max.x) = (middle, middle);
    }
    if inner_max.y < inner_min.y {
        let middle = (inner_min.y + inner_max.y) * 0.5;
        (inner_min.y, inner_max.y) = (middle, middle);
    }
    let half_inside = (inner_max - inner_min) * 0.5;
    let shrink = |corner: V2, horizontal: f32, vertical: f32| {
        v2((corner.x - horizontal).max(0.0).min(half_inside.x), (corner.y - vertical).max(0.0).min(half_inside.y))
    };
    let inner_corners = [
        shrink(top_left, left, top),
        shrink(top_right, right, top),
        shrink(bottom_right, right, bottom),
        shrink(bottom_left, left, bottom),
    ];
    (outer, BoxOutline { min: inner_min, max: inner_max, corners: inner_corners })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Item, Transform};

    fn rect(radius: f32) -> Item {
        Item::new(1, "Rect".into(), ItemKind::Rect { radius }, Transform::new(v2(0.0, 0.0), v2(100.0, 60.0)))
    }

    #[test]
    fn a_uniform_radius_is_capped_at_half_the_shorter_side() {
        let fitted = CornerRadii::uniform(500.0).fitted(v2(100.0, 60.0));
        assert_eq!(fitted, CornerRadii::uniform(30.0));
    }

    #[test]
    fn corners_that_add_up_to_more_than_a_side_shrink_together() {
        let radii = CornerRadii { top_left: 80.0, top_right: 80.0, bottom_right: 0.0, bottom_left: 0.0 };
        let fitted = radii.fitted(v2(100.0, 100.0));
        assert!((fitted.top_left - 50.0).abs() < 1e-4);
        assert!((fitted.top_right - 50.0).abs() < 1e-4);
        assert_eq!(fitted.bottom_left, 0.0);
    }

    #[test]
    fn four_equal_corners_are_the_rectangles_own_radius_and_four_different_ones_are_kept_apart() {
        let mut item = rect(0.0);
        set_radii(&mut item, CornerRadii::uniform(8.0)).unwrap();
        assert_eq!((item.kind.clone(), item.corners), (ItemKind::Rect { radius: 8.0 }, None));
        let radii = CornerRadii { top_left: 4.0, top_right: 12.0, bottom_right: 0.0, bottom_left: 20.0 };
        set_radii(&mut item, radii).unwrap();
        assert_eq!(item.corners, Some(radii));
        assert_eq!(item.kind, ItemKind::Rect { radius: 20.0 }, "the radius mirrors the largest corner");
        assert_eq!(radii_of(&item), radii);
        set_uniform_radius(&mut item, 6.0).unwrap();
        assert_eq!((item.kind.clone(), item.corners), (ItemKind::Rect { radius: 6.0 }, None));
    }

    #[test]
    fn an_image_keeps_its_corners_in_the_item_and_square_corners_clear_them() {
        let kind = ItemKind::Media { asset: "a.png".into(), media: crate::assets::MediaKind::Image };
        let mut image = Item::new(2, "Image".into(), kind, Transform::new(v2(0.0, 0.0), v2(100.0, 60.0)));
        set_uniform_radius(&mut image, 10.0).unwrap();
        assert_eq!(image.corners, Some(CornerRadii::uniform(10.0)));
        set_uniform_radius(&mut image, 0.0).unwrap();
        assert_eq!(image.corners, None);
    }

    #[test]
    fn bad_radii_and_kinds_without_corners_are_refused() {
        let mut item = rect(0.0);
        assert!(set_radii(&mut item, CornerRadii::uniform(f32::NAN)).is_err());
        assert!(set_radii(&mut item, CornerRadii::uniform(-1.0)).is_err());
        assert!(set_radii(&mut item, CornerRadii::uniform(MAX_RADIUS + 1.0)).is_err());
        let mut ellipse = Item::new(3, "Ellipse".into(), ItemKind::Ellipse, Transform::new(v2(0.0, 0.0), v2(10.0, 10.0)));
        assert!(set_uniform_radius(&mut ellipse, 4.0).is_err());
    }

    #[test]
    fn the_inner_outline_of_a_bottom_only_border_keeps_the_top_and_loses_the_bottom_width() {
        let sides = SideWidths { top: 0.0, right: 0.0, bottom: 4.0, left: 0.0 };
        let (outer, inner) = border_ring(v2(100.0, 60.0), CornerRadii::default(), sides);
        assert_eq!((outer.min, outer.max), (v2(-50.0, -30.0), v2(50.0, 30.0)));
        assert_eq!((inner.min, inner.max), (v2(-50.0, -30.0), v2(50.0, 26.0)));
        assert_eq!(outer.sample(ARC_STEPS).len(), inner.sample(ARC_STEPS).len());
    }

    #[test]
    fn inner_corners_lose_the_width_of_the_sides_they_touch() {
        let sides = SideWidths { top: 2.0, right: 2.0, bottom: 2.0, left: 6.0 };
        let (_, inner) = border_ring(v2(100.0, 60.0), CornerRadii::uniform(10.0), sides);
        assert_eq!(inner.corners[0], v2(4.0, 8.0), "top left: 10 - left 6, 10 - top 2");
        assert_eq!(inner.corners[1], v2(8.0, 8.0));
    }

    #[test]
    fn a_border_wider_than_the_box_collapses_the_inside() {
        let sides = SideWidths { top: 40.0, right: 0.0, bottom: 40.0, left: 0.0 };
        let (_, inner) = border_ring(v2(100.0, 60.0), CornerRadii::default(), sides);
        assert_eq!(inner.min.y, inner.max.y);
    }
}
