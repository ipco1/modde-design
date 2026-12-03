use super::*;

const WHITE: [u8; 4] = [255, 255, 255, 255];
const RED: [u8; 4] = [200, 30, 30, 255];

/// A `size` × `size` picture of `background` with a disc of `colour` of `radius` pixels in the middle.
fn disc_on(background: [u8; 4], colour: [u8; 4], size: usize, radius: f32) -> Vec<u8> {
    let middle = (size as f32 - 1.0) / 2.0;
    let mut rgba = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let distance = ((x as f32 - middle).powi(2) + (y as f32 - middle).powi(2)).sqrt();
            rgba.extend_from_slice(if distance <= radius { &colour } else { &background });
        }
    }
    rgba
}

fn alpha_at(rgba: &[u8], size: usize, x: usize, y: usize) -> u8 {
    rgba[(y * size + x) * 4 + 3]
}

#[test]
fn a_plain_background_around_a_subject_becomes_transparent_and_the_subject_stays() {
    let mut picture = disc_on(WHITE, RED, 64, 20.0);
    let cut = remove_plain_background(&mut picture, 64, 64, DEFAULT_TOLERANCE).unwrap();
    assert_eq!(cut.background, [255, 255, 255]);
    assert_eq!(alpha_at(&picture, 64, 0, 0), 0, "a corner is cut");
    assert_eq!(alpha_at(&picture, 64, 63, 31), 0, "so is an edge");
    assert_eq!(alpha_at(&picture, 64, 32, 32), 255, "the subject stays");
    assert_eq!(picture[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 3], RED[..3], "with its own colour");
    let disc_area = std::f32::consts::PI * 20.0 * 20.0;
    let expected = 64.0 * 64.0 - disc_area;
    assert!((cut.removed_pixels as f32 - expected).abs() < expected * 0.05, "{} of {expected}", cut.removed_pixels);
    assert!((cut.removed_share() - cut.removed_pixels as f32 / 4096.0).abs() < f32::EPSILON);
}

#[test]
fn background_the_subject_surrounds_without_touching_the_edge_stays() {
    // A ring: white outside, a red band, white inside.
    let size = 64;
    let mut picture = disc_on(WHITE, RED, size, 24.0);
    let middle = (size as f32 - 1.0) / 2.0;
    for y in 0..size {
        for x in 0..size {
            let distance = ((x as f32 - middle).powi(2) + (y as f32 - middle).powi(2)).sqrt();
            if distance <= 14.0 {
                picture[(y * size + x) * 4..(y * size + x) * 4 + 4].copy_from_slice(&WHITE);
            }
        }
    }
    remove_plain_background(&mut picture, size, size, DEFAULT_TOLERANCE).unwrap();
    assert_eq!(alpha_at(&picture, size, 0, 0), 0);
    assert_eq!(alpha_at(&picture, size, 32, 32), 255, "the hole of the ring is not joined to the edge");
}

#[test]
fn a_flat_colour_that_is_not_white_is_found_and_cut() {
    let green = [20, 160, 60, 255];
    let mut picture = disc_on(green, RED, 40, 10.0);
    let cut = remove_plain_background(&mut picture, 40, 40, DEFAULT_TOLERANCE).unwrap();
    assert_eq!(cut.background, [20, 160, 60]);
    assert_eq!(alpha_at(&picture, 40, 0, 0), 0);
}

#[test]
fn a_background_with_a_little_noise_is_still_one_colour() {
    let size = 48;
    let mut picture = disc_on(WHITE, RED, size, 12.0);
    // Sensor noise of a few levels on every other background pixel.
    for index in (0..size * size).step_by(2) {
        let at = index * 4;
        if picture[at..at + 3] == WHITE[..3] {
            picture[at] = 250;
            picture[at + 2] = 247;
        }
    }
    let cut = remove_plain_background(&mut picture, size, size, DEFAULT_TOLERANCE).unwrap();
    assert!(cut.removed_share() > 0.75, "{}", cut.removed_share());
    assert_eq!(alpha_at(&picture, size, 0, 0), 0);
    assert_eq!(alpha_at(&picture, size, 1, 0), 0);
}

#[test]
fn a_subject_touching_the_edge_is_not_cut_where_it_touches() {
    // White picture with a red block along the left edge.
    let size = 32;
    let mut picture = disc_on(WHITE, WHITE, size, 0.0);
    for y in 8..24 {
        for x in 0..10 {
            picture[(y * size + x) * 4..(y * size + x) * 4 + 4].copy_from_slice(&RED);
        }
    }
    remove_plain_background(&mut picture, size, size, DEFAULT_TOLERANCE).unwrap();
    assert_eq!(alpha_at(&picture, size, 0, 16), 255, "the block stays where it touches the edge");
    assert_eq!(alpha_at(&picture, size, 20, 16), 0);
    assert_eq!(alpha_at(&picture, size, 0, 0), 0);
}

#[test]
fn edges_that_are_not_one_colour_are_refused_and_nothing_changes() {
    let size = 32;
    let mut picture = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let value = ((x * 8 + y * 3) % 256) as u8;
            picture.extend_from_slice(&[value, 255 - value, (value / 2).wrapping_mul(3), 255]);
        }
    }
    let before = picture.clone();
    assert_eq!(remove_plain_background(&mut picture, size, size, DEFAULT_TOLERANCE), Err(CutoutError::EdgesNotPlain));
    assert_eq!(picture, before);
}

#[test]
fn a_picture_that_is_transparent_already_is_refused() {
    let mut picture = [255, 255, 255, 0].repeat(16 * 16);
    assert_eq!(remove_plain_background(&mut picture, 16, 16, DEFAULT_TOLERANCE), Err(CutoutError::AlreadyTransparent));
}

#[test]
fn a_picture_of_one_colour_has_no_subject_and_nothing_is_cut() {
    let mut picture = disc_on(WHITE, WHITE, 16, 0.0);
    let before = picture.clone();
    assert_eq!(
        remove_plain_background(&mut picture, 16, 16, DEFAULT_TOLERANCE),
        Err(CutoutError::WouldRemoveEverything)
    );
    assert_eq!(picture, before);
}

#[test]
fn a_subject_the_colour_of_the_background_leaves_nothing_to_cut_around() {
    // Only a dot of a different colour: more than 97 % would go.
    let mut picture = disc_on(WHITE, RED, 64, 1.0);
    assert_eq!(
        remove_plain_background(&mut picture, 64, 64, DEFAULT_TOLERANCE),
        Err(CutoutError::WouldRemoveEverything)
    );
}

#[test]
fn the_tolerance_decides_how_far_from_the_background_a_colour_still_counts() {
    let pale = [225, 225, 225, 255];
    let mut strict = disc_on(WHITE, pale, 32, 8.0);
    let mut loose = strict.clone();
    remove_plain_background(&mut strict, 32, 32, 8).unwrap();
    assert_eq!(alpha_at(&strict, 32, 16, 16), 255, "a pale grey subject is kept at a low tolerance");
    // A tolerance of 40 takes the pale subject for background too, and it is joined to nothing at the edge.
    remove_plain_background(&mut loose, 32, 32, 40).unwrap_err();
}

/// An 8 × 8 picture with a white border and, inside it, rows of `inner` (8 pixels).
fn white_frame_around(inner: [[u8; 4]; 8]) -> Vec<u8> {
    let mut picture = Vec::new();
    for y in 0..8 {
        let is_border_row = y == 0 || y == 7;
        for pixel in &inner {
            picture.extend_from_slice(if is_border_row { &WHITE } else { pixel });
        }
    }
    picture
}

#[test]
fn a_pixel_just_past_the_tolerance_next_to_the_cut_is_nearly_clear_and_its_colour_loses_the_background() {
    // 60 off white on two channels: its coverage is (60 - 32) / 32 = 0.875 of the subject over the background.
    let light_red = [255, 195, 195, 255];
    let mut picture = white_frame_around([WHITE, WHITE, light_red, RED, RED, RED, WHITE, WHITE]);
    remove_plain_background(&mut picture, 8, 8, DEFAULT_TOLERANCE).unwrap();
    let alpha = alpha_at(&picture, 8, 2, 4);
    assert_eq!(alpha, 223, "255 × 0.875");
    let at = (4 * 8 + 2) * 4;
    assert_eq!(picture[at..at + 3], [255, 186, 186], "the background taken back out of the colour");
    assert_eq!(alpha_at(&picture, 8, 3, 4), 255, "the next pixel doesn't touch the cut");
    assert_eq!(alpha_at(&picture, 8, 1, 4), 0);
}

#[test]
fn a_pixel_next_to_the_cut_that_is_far_from_the_background_stays_solid_and_untouched() {
    let mut picture = white_frame_around([WHITE, WHITE, RED, RED, RED, RED, WHITE, WHITE]);
    remove_plain_background(&mut picture, 8, 8, DEFAULT_TOLERANCE).unwrap();
    let at = (4 * 8 + 2) * 4;
    assert_eq!(picture[at..at + 4], RED);
}

#[test]
fn a_picture_one_pixel_wide_or_tall_does_not_panic() {
    let mut column = vec![255; 4 * 5];
    column[8..12].copy_from_slice(&RED);
    let before = column.clone();
    assert!(remove_plain_background(&mut column, 1, 5, DEFAULT_TOLERANCE).is_err() || column != before);
    let mut row = vec![255; 4 * 5];
    row[0..4].copy_from_slice(&RED);
    let _ = remove_plain_background(&mut row, 5, 1, DEFAULT_TOLERANCE);
    let mut dot = WHITE.to_vec();
    assert_eq!(remove_plain_background(&mut dot, 1, 1, DEFAULT_TOLERANCE), Err(CutoutError::WouldRemoveEverything));
}

#[test]
fn bad_sizes_are_refused_before_any_work() {
    assert_eq!(remove_plain_background(&mut [], 0, 0, 10), Err(CutoutError::BadBuffer));
    assert_eq!(remove_plain_background(&mut [0; 7], 1, 2, 10), Err(CutoutError::BadBuffer));
    assert_eq!(remove_plain_background(&mut [0; 4], usize::MAX, 2, 10), Err(CutoutError::TooLarge));
    assert_eq!(remove_plain_background(&mut [0; 4], MAX_PIXELS + 1, 1, 10), Err(CutoutError::TooLarge));
}

#[test]
fn the_same_picture_gives_the_same_cut_every_time() {
    let picture = disc_on(WHITE, RED, 50, 15.0);
    let (mut first, mut second) = (picture.clone(), picture);
    let a = remove_plain_background(&mut first, 50, 50, DEFAULT_TOLERANCE).unwrap();
    let b = remove_plain_background(&mut second, 50, 50, DEFAULT_TOLERANCE).unwrap();
    assert_eq!((a, first), (b, second));
}

#[test]
fn any_small_picture_and_tolerance_cuts_or_is_refused_without_a_panic_and_a_refusal_changes_nothing() {
    // A tiny generator: the same pictures on every run.
    let mut state = 0x2545_f491_u32;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    for _ in 0..300 {
        let (width, height) = (1 + next() as usize % 12, 1 + next() as usize % 12);
        let palette = [WHITE, RED, [0, 0, 0, 255], [10, 200, 90, 255], [0, 0, 0, 0], [250, 250, 250, 40]];
        let mut picture = Vec::new();
        for _ in 0..width * height {
            picture.extend_from_slice(&palette[next() as usize % palette.len()]);
        }
        let before = picture.clone();
        let tolerance = (next() % 256) as u8;
        match remove_plain_background(&mut picture, width, height, tolerance) {
            Ok(cut) => assert!(cut.removed_pixels <= width * height),
            Err(_) => assert_eq!(picture, before),
        }
    }
}
