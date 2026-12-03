//! Rounded boxes and per-side borders in SVG (`crate::corners`): a box with one radius is a `<rect rx>` as ever, a
//! box with a radius per corner is a `<path>` of straight sides and elliptical arcs, and a border with a width per
//! side is the ring between two such outlines, filled with the stroke colour.

use super::{box_origin, num};
use crate::corners::{BoxOutline, CornerRadii, border_ring};
use crate::math::V2;
use crate::paint::SideWidths;
use std::fmt::Write;

/// The start of the element for a box of `size` centred on 0, 0, without paint and without the closing `/>`:
/// `<rect …` when its corners are equal, else `<path d="…"`. `extra` is written after the tag name (a `transform`
/// attribute, say).
pub(super) fn box_element(extra: &str, size: V2, radii: CornerRadii) -> String {
    let outline = BoxOutline::of_box(size, radii);
    if radii.is_uniform() {
        let radius = outline.corners[0].x;
        let corner = if radius > 0.0 { format!(r#" rx="{}""#, num(radius)) } else { String::new() };
        return format!(
            r#"<rect{extra}{} width="{}" height="{}"{corner}"#,
            box_origin(size * 0.5),
            num(size.x),
            num(size.y)
        );
    }
    format!(r#"<path{extra} d="{}""#, outline_path(&outline))
}

/// The border of a box as one element, filled with the colour attributes `colour` (`fill="…"`), inside the box.
pub(super) fn border_element(size: V2, radii: CornerRadii, sides: SideWidths, colour: &str) -> String {
    let (outer, inner) = border_ring(size, radii, sides);
    let path = format!("{} {}", outline_path(&outer), outline_path(&inner));
    format!(r#"<path d="{path}" fill-rule="evenodd"{colour} stroke="none"/>"#)
}

/// A closed path round the outline: each side straight, each corner an elliptical arc (a square corner is a point).
fn outline_path(outline: &BoxOutline) -> String {
    let (min, max) = (outline.min, outline.max);
    let [top_left, top_right, bottom_right, bottom_left] = outline.corners;
    let mut path = String::new();
    let _ = write!(path, "M{} {}", num(min.x + top_left.x), num(min.y));
    let _ = write!(path, " L{} {}", num(max.x - top_right.x), num(min.y));
    write_arc(&mut path, top_right, max.x, min.y + top_right.y);
    let _ = write!(path, " L{} {}", num(max.x), num(max.y - bottom_right.y));
    write_arc(&mut path, bottom_right, max.x - bottom_right.x, max.y);
    let _ = write!(path, " L{} {}", num(min.x + bottom_left.x), num(max.y));
    write_arc(&mut path, bottom_left, min.x, max.y - bottom_left.y);
    let _ = write!(path, " L{} {}", num(min.x), num(min.y + top_left.y));
    write_arc(&mut path, top_left, min.x + top_left.x, min.y);
    path.push_str(" Z");
    path
}

/// A clockwise arc to `(x, y)`; a corner without radius needs none, the next line starts there.
fn write_arc(path: &mut String, radii: V2, x: f32, y: f32) {
    if radii.x > 0.0 && radii.y > 0.0 {
        let _ = write!(path, " A{} {} 0 0 1 {} {}", num(radii.x), num(radii.y), num(x), num(y));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v2;

    #[test]
    fn equal_corners_are_a_rect_with_rx_and_square_ones_have_none() {
        let rounded = box_element("", v2(100.0, 50.0), CornerRadii::uniform(8.0));
        assert_eq!(rounded, r#"<rect x="-50" y="-25" width="100" height="50" rx="8""#);
        let square = box_element("", v2(100.0, 50.0), CornerRadii::default());
        assert_eq!(square, r#"<rect x="-50" y="-25" width="100" height="50""#);
    }

    #[test]
    fn different_corners_are_a_path_with_one_arc_per_rounded_corner() {
        let radii = CornerRadii { top_left: 10.0, top_right: 0.0, bottom_right: 20.0, bottom_left: 0.0 };
        let element = box_element(r#" transform="x""#, v2(100.0, 50.0), radii);
        assert!(element.starts_with(r#"<path transform="x" d="M-40 -25 L50 -25 L50 5"#), "{element}");
        assert_eq!(element.matches(" A").count(), 2);
        assert!(element.contains("A20 20 0 0 1 30 25"));
    }

    #[test]
    fn a_bottom_border_is_a_ring_whose_inner_path_stops_short_of_the_bottom() {
        let sides = SideWidths { top: 0.0, right: 0.0, bottom: 2.0, left: 0.0 };
        let element = border_element(v2(100.0, 50.0), CornerRadii::default(), sides, r##" fill="#000""##);
        assert!(element.contains(r#"fill-rule="evenodd""#));
        assert!(element.contains("L50 23"), "inner bottom edge sits 2 above the box's bottom: {element}");
    }
}
