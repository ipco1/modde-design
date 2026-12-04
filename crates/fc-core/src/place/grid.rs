//! Where cards go when several land on a board at once (files dropped or pasted, an agent's import): the size of a
//! new media card and a grid of cards centred on a point. The app's drop and the MCP server's imports place their
//! cards with these, so a board an agent fills and one filled by dragging files in look the same.

use crate::assets::MediaKind;
use crate::math::{V2, v2};

/// Width of a new media card (world units).
pub const MEDIA_CARD_WIDTH: f32 = 280.0;
/// Space between the cards of one drop (world units, on the 4 px grid).
pub const DROP_GAP: f32 = 16.0;

/// Height of a video card for its width when its real size isn't known yet: 16:9.
const UNKNOWN_VIDEO_ASPECT: f32 = 9.0 / 16.0;
/// Height of a picture card for its width when its real size isn't known: 4:3.
// ponytail: 4:3 is a placeholder until the picture's size is read; a card made without one is resized by its caller.
const UNKNOWN_PICTURE_ASPECT: f32 = 3.0 / 4.0;

/// The size of a new media card: [`MEDIA_CARD_WIDTH`] wide, as tall as the file's aspect ratio says. `pixels` is the
/// file's size in pixels when it is known; without it a video is 16:9 and a picture 4:3.
pub fn media_card_size(pixels: Option<V2>, kind: MediaKind) -> V2 {
    let aspect = match pixels {
        Some(size) if size.x > 0.0 && size.y > 0.0 => size.y / size.x,
        _ if kind == MediaKind::Video => UNKNOWN_VIDEO_ASPECT,
        _ => UNKNOWN_PICTURE_ASPECT,
    };
    v2(MEDIA_CARD_WIDTH, MEDIA_CARD_WIDTH * aspect)
}

/// Columns of the grid [`grid_centers`] makes for `count` cards: about the square root of the count, so the group
/// comes out roughly square.
fn grid_columns(count: usize) -> usize {
    (count as f32).sqrt().ceil() as usize
}

/// The height of each row of the grid: the tallest card in it.
fn row_heights(sizes: &[V2], columns: usize) -> Vec<f32> {
    sizes
        .chunks(columns)
        .map(|row| row.iter().fold(0.0_f32, |tallest, size| tallest.max(size.y)))
        .collect()
}

/// Width and height of the grid [`grid_centers`] makes for cards of `sizes`.
pub fn grid_extent(sizes: &[V2], column_width: f32, gap: f32) -> V2 {
    if sizes.is_empty() {
        return V2::ZERO;
    }
    let columns = grid_columns(sizes.len());
    let rows = row_heights(sizes, columns);
    let used_columns = columns.min(sizes.len()) as f32;
    let width = used_columns * column_width + (used_columns - 1.0) * gap;
    let height = rows.iter().sum::<f32>() + (rows.len() as f32 - 1.0) * gap;
    v2(width, height)
}

/// Centers for cards of `sizes` laid out row by row in a grid centered on `at`: `ceil(sqrt(count))` columns of
/// width `column_width`, each row as tall as its tallest card, `gap` between them. Cards are top-aligned in their
/// row and centred in their column.
pub fn grid_centers(sizes: &[V2], at: V2, column_width: f32, gap: f32) -> Vec<V2> {
    if sizes.is_empty() {
        return Vec::new();
    }
    let columns = grid_columns(sizes.len());
    let rows = row_heights(sizes, columns);
    let extent = grid_extent(sizes, column_width, gap);
    let left = at.x - extent.x / 2.0;
    let mut row_top = at.y - extent.y / 2.0;
    let mut centers = Vec::with_capacity(sizes.len());
    for (row, row_sizes) in sizes.chunks(columns).enumerate() {
        for (column, size) in row_sizes.iter().enumerate() {
            let column_left = left + column as f32 * (column_width + gap);
            centers.push(v2(column_left + column_width / 2.0, row_top + size.y / 2.0));
        }
        row_top += rows[row] + gap;
    }
    centers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_media_card_is_the_standard_width_and_follows_the_pictures_aspect() {
        assert_eq!(
            media_card_size(Some(v2(200.0, 100.0)), MediaKind::Image),
            v2(280.0, 140.0)
        );
        assert_eq!(
            media_card_size(Some(v2(100.0, 400.0)), MediaKind::Gif),
            v2(280.0, 1120.0)
        );
    }

    #[test]
    fn a_media_card_of_unknown_size_is_sixteen_nine_for_video_and_four_three_for_a_picture() {
        assert_eq!(media_card_size(None, MediaKind::Video), v2(280.0, 157.5));
        assert_eq!(media_card_size(None, MediaKind::Image), v2(280.0, 210.0));
        assert_eq!(
            media_card_size(Some(v2(0.0, 50.0)), MediaKind::Image),
            v2(280.0, 210.0),
            "no zero divide"
        );
    }

    #[test]
    fn one_card_lands_centred_on_the_drop_point() {
        let centers = grid_centers(&[v2(280.0, 140.0)], v2(10.0, 20.0), MEDIA_CARD_WIDTH, DROP_GAP);
        assert_eq!(centers, vec![v2(10.0, 20.0)]);
    }

    #[test]
    fn five_cards_make_three_columns_of_rows_as_tall_as_their_tallest_card() {
        // Row 0 is 200 tall (its tallest), row 1 is 100.
        let sizes = [
            v2(280.0, 100.0),
            v2(280.0, 200.0),
            v2(280.0, 150.0),
            v2(280.0, 100.0),
            v2(280.0, 50.0),
        ];
        let centers = grid_centers(&sizes, V2::ZERO, MEDIA_CARD_WIDTH, DROP_GAP);
        assert_eq!(centers.len(), 5);
        // Three columns: 3 * 280 + 2 * 16 = 872 wide, so the left edge is at -436.
        assert_eq!(centers[0].x, -436.0 + 140.0);
        assert_eq!(centers[1].x, 0.0);
        assert_eq!(centers[2].x, 436.0 - 140.0);
        assert_eq!(centers[3].x, centers[0].x);
        // Two rows: 200 + 16 + 100 = 316 tall, so the top is at -158, and cards are top-aligned in their row.
        assert_eq!(centers[0].y, -158.0 + 50.0);
        assert_eq!(centers[1].y, -158.0 + 100.0);
        assert_eq!(centers[3].y, -158.0 + 200.0 + 16.0 + 50.0);
        assert_eq!(centers[4].y, -158.0 + 216.0 + 25.0);
        assert_eq!(grid_extent(&sizes, MEDIA_CARD_WIDTH, DROP_GAP), v2(872.0, 316.0));
    }

    #[test]
    fn no_cards_make_an_empty_grid_without_size() {
        assert!(grid_centers(&[], V2::ZERO, MEDIA_CARD_WIDTH, DROP_GAP).is_empty());
        assert_eq!(grid_extent(&[], MEDIA_CARD_WIDTH, DROP_GAP), V2::ZERO);
    }

    #[test]
    fn a_grid_of_many_cards_stays_inside_its_extent() {
        let sizes = vec![v2(280.0, 120.0); 37];
        let centers = grid_centers(&sizes, v2(500.0, -300.0), MEDIA_CARD_WIDTH, DROP_GAP);
        let extent = grid_extent(&sizes, MEDIA_CARD_WIDTH, DROP_GAP);
        for (center, size) in centers.iter().zip(&sizes) {
            assert!(center.x - size.x / 2.0 >= 500.0 - extent.x / 2.0 - 0.01);
            assert!(center.x + size.x / 2.0 <= 500.0 + extent.x / 2.0 + 0.01);
            assert!(center.y - size.y / 2.0 >= -300.0 - extent.y / 2.0 - 0.01);
            assert!(center.y + size.y / 2.0 <= -300.0 + extent.y / 2.0 + 0.01);
        }
    }
}
