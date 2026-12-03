use super::Projection;
use crate::math::Aabb;
use crate::{Transform, V2, v2};

#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
    z: f32,
}

impl Point {
    const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    fn xy(self) -> V2 {
        v2(self.x, self.y)
    }

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }

    fn times(self, factor: f32) -> Self {
        Self::new(self.x * factor, self.y * factor, self.z * factor)
    }

    fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

}

/// A rigid transform of board coordinates, applied before projection.
#[derive(Clone, Copy)]
pub struct Space {
    origin: Point,
    axes: [Point; 3],
}

impl Default for Space {
    fn default() -> Self {
        Self {
            origin: Point::new(0.0, 0.0, 0.0),
            axes: [Point::new(1.0, 0.0, 0.0), Point::new(0.0, 1.0, 0.0), Point::new(0.0, 0.0, 1.0)],
        }
    }
}

impl Space {
    fn direction(self, point: Point) -> Point {
        self.axes[0].times(point.x).add(self.axes[1].times(point.y)).add(self.axes[2].times(point.z))
    }

    fn point(self, point: Point) -> Point {
        self.origin.add(self.direction(point))
    }

    /// Apply the child's own X/Y rotations and Z position before its ancestors' transform.
    pub fn with_effect(self, effect: Projection, pivot: V2) -> Self {
        let (sin_x, cos_x) = effect.rotation_x_deg.to_radians().sin_cos();
        let (sin_y, cos_y) = effect.rotation_y_deg.to_radians().sin_cos();
        let rotate = |point: Point| {
            let point = Point::new(point.x, cos_x * point.y - sin_x * point.z, sin_x * point.y + cos_x * point.z);
            Point::new(cos_y * point.x + sin_y * point.z, point.y, cos_y * point.z - sin_y * point.x)
        };
        let pivot = Point::new(pivot.x, pivot.y, 0.0);
        let offset = pivot.sub(rotate(pivot)).add(Point::new(0.0, 0.0, effect.z));
        Self { origin: self.point(offset), axes: Space::default().axes.map(|axis| self.direction(rotate(axis))) }
    }

    /// The plane of a 2D picture. `size` can include extra room for a stroke or shadow.
    pub fn plane(self, transform: Transform, size: V2) -> Plane {
        let (sin, cos) = transform.rotation.sin_cos();
        let u = self.direction(Point::new(cos, sin, 0.0));
        let v = self.direction(Point::new(-sin, cos, 0.0));
        Plane {
            center: self.point(Point::new(transform.pos.x, transform.pos.y, 0.0)),
            u,
            v,
            origin: self.origin,
            normal: self.axes[2],
            half: size * (transform.scale.abs() * 0.5),
            flipped: transform.scale.is_sign_negative(),
        }
    }
}

/// A single pinhole camera for a depth context; `None` represents parallel rays.
#[derive(Clone, Copy)]
pub struct Camera {
    pub center: V2,
    pub distance: Option<f32>,
}

impl Camera {
    fn project(self, point: Point, distance: f32) -> V2 {
        self.center + (point.xy() - self.center) * (distance / (distance - point.z))
    }
}

fn near(distance: f32) -> f32 {
    // ponytail: keep near-plane magnification bounded to 64×.
    distance / 64.0
}

#[derive(Clone, Copy)]
pub struct Plane {
    center: Point,
    origin: Point,
    u: Point,
    v: Point,
    normal: Point,
    half: V2,
    flipped: bool,
}

impl Plane {
    /// Screen-space footprint, clipped against the camera's near plane before dividing by depth.
    pub fn bounds(self, camera: Camera) -> Option<Aabb> {
        let corners = [
            v2(-self.half.x, -self.half.y),
            v2(self.half.x, -self.half.y),
            v2(self.half.x, self.half.y),
            v2(-self.half.x, self.half.y),
        ]
        .map(|p| self.center.add(self.u.times(p.x)).add(self.v.times(p.y)));
        let mut bounds: Option<Aabb> = None;
        let mut add = |point: V2| {
            bounds = Some(match bounds {
                Some(bounds) => Aabb { min: bounds.min.min(point), max: bounds.max.max(point) },
                None => Aabb { min: point, max: point },
            });
        };
        if let Some(distance) = camera.distance {
            let limit = distance - near(distance);
            for (index, point) in corners.into_iter().enumerate() {
                let next = corners[(index + 1) % corners.len()];
                if point.z <= limit {
                    add(camera.project(point, distance));
                }
                if (point.z > limit) != (next.z > limit) {
                    let fraction = (limit - point.z) / (next.z - point.z);
                    let crossing = Point::new(
                        point.x + (next.x - point.x) * fraction,
                        point.y + (next.y - point.y) * fraction,
                        limit,
                    );
                    add(camera.project(crossing, distance));
                }
            }
        } else {
            for point in corners {
                add(point.xy());
            }
        }
        bounds
    }

    /// Intersect a screen sample with the plane, returning texture UV and its actual depth.
    /// Unlike affine triangle interpolation, this maps texels correctly under perspective.
    // ponytail: planes are double-sided; the kit does not specify a backface-visibility control.
    pub fn sample(self, camera: Camera, point: V2) -> Option<(V2, f32)> {
        let world = if let Some(distance) = camera.distance {
            let eye = Point::new(camera.center.x, camera.center.y, distance);
            let direction = Point::new((point.x - camera.center.x) / distance, (point.y - camera.center.y) / distance, -1.0);
            let denominator = direction.dot(self.normal);
            if denominator.abs() < 1e-6 {
                return None;
            }
            let travel = self.origin.sub(eye).dot(self.normal) / denominator;
            if travel < near(distance) {
                return None;
            }
            eye.add(direction.times(travel))
        } else {
            if self.normal.z.abs() < 1e-6 {
                return None;
            }
            let z = self.origin.z
                - ((point.x - self.origin.x) * self.normal.x + (point.y - self.origin.y) * self.normal.y) / self.normal.z;
            Point::new(point.x, point.y, z)
        };
        let local = world.sub(self.center);
        let u = local.dot(self.u) / self.half.x;
        let v = local.dot(self.v) / self.half.y;
        if !(-1.0..=1.0).contains(&u) || !(-1.0..=1.0).contains(&v) || !world.z.is_finite() {
            return None;
        }
        let sign = if self.flipped { -0.5 } else { 0.5 };
        Some((v2(0.5 + u * sign, 0.5 + v * sign), world.z))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_recovers_depth_and_texture_coordinates_after_perspective() {
        let pivot = v2(320.0, 240.0);
        let transform = Transform::new(pivot, v2(300.0, 220.0));
        let plane = Space::default()
            .with_effect(Projection { rotation_y_deg: 38.0, ..Projection::default() }, pivot)
            .plane(transform, transform.size);
        let angle = 38.0_f32.to_radians();
        let z = -117.0 * angle.sin();
        for distance in [800.0, 600.0] {
            let camera = Camera { center: pivot, distance: Some(distance) };
            let factor = distance / (distance - z);
            let point = pivot + v2(117.0 * angle.cos(), -65.0) * factor;
            let (uv, depth) = plane.sample(camera, point).unwrap();
            assert!((uv.x - 0.89).abs() < 1e-5);
            assert!((uv.y - (0.5 - 65.0 / 220.0)).abs() < 1e-5);
            assert!((depth - z).abs() < 1e-4);
        }
    }

    #[test]
    fn crossing_the_near_plane_has_finite_bounds_and_geometry_behind_it_disappears() {
        let camera = Camera { center: V2::ZERO, distance: Some(100.0) };
        let transform = Transform::new(V2::ZERO, v2(50.0, 40.0));
        let plane = |z| Space::default()
            .with_effect(Projection { z, rotation_y_deg: 45.0, ..Projection::default() }, V2::ZERO)
            .plane(transform, transform.size);
        let bounds = plane(90.0).bounds(camera).unwrap();
        assert!(bounds.min.x > -1200.0 && bounds.max.y <= 1280.0);
        assert!(plane(130.0).bounds(camera).is_none());
        assert!(plane(130.0).sample(camera, V2::ZERO).is_none());
    }

    #[test]
    fn parallel_edges_meet_at_the_pinhole_vanishing_point() {
        let camera = Camera { center: v2(320.0, 240.0), distance: Some(800.0) };
        let angle = 38.0_f32;
        let space = Space::default().with_effect(
            Projection { rotation_y_deg: angle, ..Projection::default() }, camera.center,
        );
        let edge = |y| {
            [170.0, 470.0].map(|x| camera.project(space.point(Point::new(x, y, 0.0)), 800.0))
        };
        let [top_left, top_right] = edge(130.0);
        let [bottom_left, bottom_right] = edge(350.0);
        let difference_left = bottom_left.y - top_left.y;
        let difference_right = bottom_right.y - top_right.y;
        let vanishing = top_left.lerp(top_right, difference_left / (difference_left - difference_right));
        let reference = camera.center + v2(800.0 / angle.to_radians().tan(), 0.0);
        assert!((vanishing - reference).length() < 1.0, "{vanishing:?} != {reference:?}");
    }
}
