//! The crop tool's geometry (DR5.5.5): dragging the crop frame or one of its corners, with or without a fixed
//! ratio. Pure functions on shares of the picture (0..1), so they are tested without a window.

use fc_core::kinds::Crop;
use fc_core::kinds::image::MIN_CROP_SIDE;
use fc_core::kinds::Ratio;

/// What a crop drag holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grab {
    /// The whole frame: it moves.
    Frame,
    /// A corner: the opposite corner stays put.
    Corner { is_right: bool, is_bottom: bool },
}

/// Ratios the crop tool offers, after Free and Original.
pub const PRESET_RATIOS: [(&str, Ratio); 5] = [
    ("1:1", Ratio { width: 1, height: 1 }),
    ("4:5", Ratio { width: 4, height: 5 }),
    ("3:2", Ratio { width: 3, height: 2 }),
    ("16:9", Ratio { width: 16, height: 9 }),
    ("9:16", Ratio { width: 9, height: 16 }),
];

/// The crop after dragging `grab` by `delta` (shares of the picture) from `start`. With `ratio` (width ÷ height in
/// pixels of a picture of `source_size`), a corner drag keeps that shape.
pub fn drag(start: Crop, grab: Grab, delta: [f32; 2], source_size: [f32; 2], ratio: Option<f32>) -> Crop {
    match grab {
        Grab::Frame => Crop {
            x: (start.x + delta[0]).clamp(0.0, 1.0 - start.width),
            y: (start.y + delta[1]).clamp(0.0, 1.0 - start.height),
            ..start
        },
        Grab::Corner { is_right, is_bottom } => drag_corner(start, is_right, is_bottom, delta, source_size, ratio),
    }
}

fn drag_corner(start: Crop, is_right: bool, is_bottom: bool, delta: [f32; 2], source: [f32; 2], ratio: Option<f32>) -> Crop {
    // Room from the fixed corner to the picture's edge, on each axis.
    let room_x = if is_right { 1.0 - start.x } else { start.x + start.width };
    let room_y = if is_bottom { 1.0 - start.y } else { start.y + start.height };
    let grow_x = if is_right { delta[0] } else { -delta[0] };
    let grow_y = if is_bottom { delta[1] } else { -delta[1] };
    let mut width = (start.width + grow_x).clamp(MIN_CROP_SIDE, room_x);
    let mut height = (start.height + grow_y).clamp(MIN_CROP_SIDE, room_y);
    if let Some(ratio) = ratio {
        // The height share that keeps `ratio` for this width share, in pixels of the picture.
        height = width * source[0] / (ratio * source[1].max(1.0));
        if height > room_y {
            height = room_y;
            width = height * ratio * source[1] / source[0].max(1.0);
        }
        width = width.max(MIN_CROP_SIDE);
        height = height.max(MIN_CROP_SIDE);
    }
    let x = if is_right { start.x } else { start.x + start.width - width };
    let y = if is_bottom { start.y } else { start.y + start.height - height };
    Crop { x, y, width, height }
}

/// The picture's own ratio, reduced (1920 × 1080 is 16:9), for the Original choice.
pub fn original_ratio(source_size: [u32; 2]) -> Ratio {
    let [width, height] = source_size.map(|side| side.max(1));
    let divisor = gcd(width, height);
    let (mut width, mut height) = (width / divisor, height / divisor);
    // A ratio is two small numbers; very odd sizes are scaled down to fit and lose a little precision.
    while width > u32::from(u16::MAX) || height > u32::from(u16::MAX) {
        width = (width / 2).max(1);
        height = (height / 2).max(1);
    }
    Ratio { width: width as u16, height: height as u16 }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a.max(1) } else { gcd(b, a % b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: Crop = Crop { x: 0.25, y: 0.25, width: 0.5, height: 0.5 };

    #[test]
    fn moving_the_frame_stays_inside_the_picture() {
        let moved = drag(HALF, Grab::Frame, [0.6, -0.1], [100.0, 100.0], None);
        assert_eq!(moved, Crop { x: 0.5, y: 0.15, width: 0.5, height: 0.5 });
    }

    #[test]
    fn a_corner_drag_keeps_the_opposite_corner() {
        let corner = Grab::Corner { is_right: false, is_bottom: false };
        let grown = drag(HALF, corner, [-0.1, -0.2], [100.0, 100.0], None);
        assert!((grown.x - 0.15).abs() < 1e-6 && (grown.y - 0.05).abs() < 1e-6, "{grown:?}");
        assert!((grown.x + grown.width - 0.75).abs() < 1e-6);
        assert!((grown.y + grown.height - 0.75).abs() < 1e-6);
    }

    #[test]
    fn a_fixed_ratio_holds_in_pixels_and_never_leaves_the_picture() {
        let corner = Grab::Corner { is_right: true, is_bottom: true };
        // A 200 × 100 picture: a square crop is half as wide (share) as it is tall.
        let square = drag(HALF, corner, [0.0, 0.0], [200.0, 100.0], Some(1.0));
        assert!((square.width * 200.0 - square.height * 100.0).abs() < 1e-3, "{square:?}");
        let huge = drag(HALF, corner, [5.0, 5.0], [200.0, 100.0], Some(1.0));
        assert!(huge.y + huge.height <= 1.0 + 1e-6 && huge.x + huge.width <= 1.0 + 1e-6, "{huge:?}");
        assert!((huge.width * 200.0 - huge.height * 100.0).abs() < 1e-3, "{huge:?}");
    }

    #[test]
    fn the_original_ratio_is_reduced() {
        assert_eq!(original_ratio([1920, 1080]), Ratio { width: 16, height: 9 });
        assert_eq!(original_ratio([0, 5]), Ratio { width: 1, height: 5 });
    }
}
