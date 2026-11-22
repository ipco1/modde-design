//! Snapping of moved and resized items (DR3: the board's grid, guides to other items).
//!
//! The move drag snaps the first dragged item's position with [`snap_point`] and moves the rest of the selection by
//! the same amount; the resize drag snaps the new size with [`snap_size`]. Both return their input for now.

use crate::app::FrankApp;
use fc_core::V2;

/// Where a dragged item's center at `world` lands (world units).
pub fn snap_point(_app: &FrankApp, world: V2) -> V2 {
    world
}

/// The size a resize to `size` lands on (world units).
pub fn snap_size(_app: &FrankApp, size: V2) -> V2 {
    size
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::v2;

    #[test]
    fn without_snapping_points_and_sizes_stay_where_the_pointer_put_them() {
        let dir = std::env::temp_dir().join(format!("fc-snap-test-{}", std::process::id()));
        let app = FrankApp::new(Some(dir));
        assert_eq!(snap_point(&app, v2(13.5, -7.25)), v2(13.5, -7.25));
        assert_eq!(snap_size(&app, v2(101.0, 33.0)), v2(101.0, 33.0));
    }
}
