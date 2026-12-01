//! Outlines as Lottie bezier paths, and the 2D transforms that carry a clip from one layer's space to another's.
//!
//! An item's outline is in its local space, centred on 0, 0, as the SVG export draws it. An [`Affine`] is an
//! item's or a layer's placement (translate, rotate, scale, then the layer's anchor); a clip outline is carried
//! into a layer's space with `layer⁻¹ × clipper`. Affine maps keep beziers beziers: vertices take the whole map,
//! tangents (relative vectors) only its linear part.

use super::format::Bezier;
use crate::math::V2;
use crate::model::PathPoint;

/// How far a quarter circle's control points sit from its ends, × the radius (the usual 4/3 · tan(π/8)).
const KAPPA: f64 = 0.552_284_75;

/// `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Affine {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Affine {
    /// Move to `position`, turn `rotation_degrees` clockwise, scale by `scale`, after moving `anchor` to 0, 0
    /// (Lottie's layer transform; SVG's `translate rotate scale`).
    pub fn placement(position: [f64; 2], rotation_degrees: f64, scale: [f64; 2], anchor: [f64; 2]) -> Affine {
        let (sin, cos) = rotation_degrees.to_radians().sin_cos();
        let (a, b) = (cos * scale[0], sin * scale[0]);
        let (c, d) = (-sin * scale[1], cos * scale[1]);
        let e = position[0] - (a * anchor[0] + c * anchor[1]);
        let f = position[1] - (b * anchor[0] + d * anchor[1]);
        Affine { a, b, c, d, e, f }
    }

    /// The map that undoes this one; `None` when it squashes everything onto a line (a scale of 0).
    pub fn inverse(&self) -> Option<Affine> {
        let determinant = self.a * self.d - self.b * self.c;
        if determinant.abs() < 1e-12 {
            return None;
        }
        let a = self.d / determinant;
        let b = -self.b / determinant;
        let c = -self.c / determinant;
        let d = self.a / determinant;
        let e = -(a * self.e + c * self.f);
        let f = -(b * self.e + d * self.f);
        Some(Affine { a, b, c, d, e, f })
    }

    /// `self` after `first`.
    #[cfg(test)]
    pub fn then_after(&self, first: &Affine) -> Affine {
        Affine {
            a: self.a * first.a + self.c * first.b,
            b: self.b * first.a + self.d * first.b,
            c: self.a * first.c + self.c * first.d,
            d: self.b * first.c + self.d * first.d,
            e: self.a * first.e + self.c * first.f + self.e,
            f: self.b * first.e + self.d * first.f + self.f,
        }
    }

    fn point(&self, point: [f64; 2]) -> [f64; 2] {
        [self.a * point[0] + self.c * point[1] + self.e, self.b * point[0] + self.d * point[1] + self.f]
    }

    fn vector(&self, vector: [f64; 2]) -> [f64; 2] {
        [self.a * vector[0] + self.c * vector[1], self.b * vector[0] + self.d * vector[1]]
    }

    pub fn path(&self, path: &Bezier) -> Bezier {
        Bezier {
            c: path.c,
            v: path.v.iter().map(|point| self.point(*point)).collect(),
            i: path.i.iter().map(|tangent| self.vector(*tangent)).collect(),
            o: path.o.iter().map(|tangent| self.vector(*tangent)).collect(),
        }
    }
}

/// A `size` box centred on 0, 0 with corners rounded by `radius` (at most half the shorter side), clockwise from
/// the top left.
pub(super) fn rounded_rect(size: V2, radius: f32) -> Bezier {
    let half_x = f64::from(size.x.max(0.0)) * 0.5;
    let half_y = f64::from(size.y.max(0.0)) * 0.5;
    let radius = f64::from(radius.max(0.0)).min(half_x).min(half_y);
    if radius <= 0.0 {
        let corners = vec![[-half_x, -half_y], [half_x, -half_y], [half_x, half_y], [-half_x, half_y]];
        return straight(corners, true);
    }
    let handle = radius * KAPPA;
    // Each corner is two vertices: where its arc starts and ends; the straight sides join them.
    let v = vec![
        [-half_x + radius, -half_y],
        [half_x - radius, -half_y],
        [half_x, -half_y + radius],
        [half_x, half_y - radius],
        [half_x - radius, half_y],
        [-half_x + radius, half_y],
        [-half_x, half_y - radius],
        [-half_x, -half_y + radius],
    ];
    let i = vec![
        [-handle, 0.0],
        [0.0, 0.0],
        [0.0, -handle],
        [0.0, 0.0],
        [handle, 0.0],
        [0.0, 0.0],
        [0.0, handle],
        [0.0, 0.0],
    ];
    let o = vec![
        [0.0, 0.0],
        [handle, 0.0],
        [0.0, 0.0],
        [0.0, handle],
        [0.0, 0.0],
        [-handle, 0.0],
        [0.0, 0.0],
        [0.0, -handle],
    ];
    Bezier { c: true, v, i, o }
}

/// The ellipse inside a `size` box centred on 0, 0.
pub(super) fn ellipse(size: V2) -> Bezier {
    let half_x = f64::from(size.x) * 0.5;
    let half_y = f64::from(size.y) * 0.5;
    let (handle_x, handle_y) = (half_x * KAPPA, half_y * KAPPA);
    Bezier {
        c: true,
        v: vec![[0.0, -half_y], [half_x, 0.0], [0.0, half_y], [-half_x, 0.0]],
        i: vec![[-handle_x, 0.0], [0.0, -handle_y], [handle_x, 0.0], [0.0, handle_y]],
        o: vec![[handle_x, 0.0], [0.0, handle_y], [-handle_x, 0.0], [0.0, -handle_y]],
    }
}

/// A closed outline of straight sides through `corners`.
pub(super) fn polygon(corners: &[V2]) -> Bezier {
    straight(corners.iter().map(|corner| [f64::from(corner.x), f64::from(corner.y)]).collect(), true)
}

/// A pen path: each point's handle is its out tangent and, mirrored, its in tangent (as `Item::path_outline`).
pub(super) fn pen_path(points: &[PathPoint], is_closed: bool) -> Bezier {
    let vector = |value: V2| [f64::from(value.x), f64::from(value.y)];
    Bezier {
        c: is_closed,
        v: points.iter().map(|point| vector(point.p)).collect(),
        i: points.iter().map(|point| vector(point.handle * -1.0)).collect(),
        o: points.iter().map(|point| vector(point.handle)).collect(),
    }
}

fn straight(corners: Vec<[f64; 2]>, is_closed: bool) -> Bezier {
    let count = corners.len();
    Bezier { c: is_closed, v: corners, i: vec![[0.0, 0.0]; count], o: vec![[0.0, 0.0]; count] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v2;

    fn close(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
    }

    #[test]
    fn a_placement_and_its_inverse_cancel_out() {
        let placement = Affine::placement([30.0, -12.0], 33.0, [2.0, 0.5], [4.0, 6.0]);
        let back = placement.inverse().unwrap().then_after(&placement);
        assert!(close(back.point([7.0, -3.0]), [7.0, -3.0]));
        assert!(Affine::placement([0.0, 0.0], 0.0, [0.0, 1.0], [0.0, 0.0]).inverse().is_none());
    }

    #[test]
    fn a_placement_turns_clockwise_then_moves_like_svg() {
        let placement = Affine::placement([100.0, 50.0], 90.0, [1.0, 1.0], [0.0, 0.0]);
        assert!(close(placement.point([10.0, 0.0]), [100.0, 60.0]), "x turns to y, y points down");
    }

    #[test]
    fn a_rounded_rectangle_keeps_its_box_and_a_huge_radius_is_capped() {
        let path = rounded_rect(v2(100.0, 40.0), 500.0);
        let max_x = path.v.iter().map(|point| point[0]).fold(f64::MIN, f64::max);
        let max_y = path.v.iter().map(|point| point[1]).fold(f64::MIN, f64::max);
        assert_eq!((path.v.len(), max_x, max_y), (8, 50.0, 20.0));
        assert_eq!(rounded_rect(v2(10.0, 10.0), 0.0).v.len(), 4);
    }
}
