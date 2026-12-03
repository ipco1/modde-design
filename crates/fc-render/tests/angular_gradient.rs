//! An angular gradient in a render (design_render's path: the SVG export drawn by resvg): every pixel of the box is
//! painted, with no seams between wedges, in the colour the gradient has at its angle.

use fc_core::paint::{Fill, FillKind, GradientStop, Paint, gradient_color, gradient_position};
use fc_core::{Document, ItemKind, Rgba, v2};

const WIDTH: u32 = 200;
const HEIGHT: u32 = 120;
/// Pixels within this many of the centre or of the box's edge aren't compared (the wedges meet; the clip is soft).
const SKIP_RADIUS: f32 = 3.0;
/// How far a channel may be from the exact gradient: one wedge is 2° = 1/180 of the turn, about 3 levels here.
const CHANNEL_TOLERANCE: i32 = 8;

#[test]
fn an_angular_fill_has_no_seams_and_follows_its_stops_in_the_render() {
    let mut doc = Document::default();
    let rect = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(WIDTH as f32, HEIGHT as f32));
    let stops = vec![
        GradientStop::new(0.0, Rgba::rgb(255, 0, 0)),
        GradientStop::new(0.5, Rgba::rgb(0, 255, 0)),
        GradientStop::new(1.0, Rgba::rgb(0, 0, 255)),
    ];
    let kind = FillKind::Angular { angle_degrees: -90.0, stops: stops.clone() };
    let fill = Fill { kind: kind.clone(), opacity: 1.0, is_visible: true };
    doc.item_mut(rect).unwrap().paint = Some(Paint { fills: vec![fill], ..Default::default() });
    let svg = fc_core::export::svg::export(&doc, &[rect], &|_| None).unwrap();
    let pixmap = fc_render::raster::pixels(&svg.svg, svg.size, WIDTH, HEIGHT).unwrap();
    let mut wrong = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let local = v2(x as f32 + 0.5 - WIDTH as f32 / 2.0, y as f32 + 0.5 - HEIGHT as f32 / 2.0);
            let is_edge = x == 0 || y == 0 || x == WIDTH - 1 || y == HEIGHT - 1;
            let at = gradient_position(&kind, v2(WIDTH as f32, HEIGHT as f32), local);
            let is_seam = !(0.01..=0.99).contains(&at);
            if local.length() < SKIP_RADIUS || is_edge || is_seam {
                continue;
            }
            let pixel = pixmap.pixel(x, y).unwrap();
            let expected = gradient_color(&stops, at).0;
            let got = [pixel.red(), pixel.green(), pixel.blue()];
            let is_far = (0..3)
                .any(|channel| (i32::from(got[channel]) - i32::from(expected[channel])).abs() > CHANNEL_TOLERANCE);
            if pixel.alpha() != 255 || is_far {
                wrong.push((x, y, got, pixel.alpha(), expected));
            }
        }
    }
    assert!(wrong.is_empty(), "{} pixels differ, first: {:?}", wrong.len(), &wrong[..wrong.len().min(5)]);
}
