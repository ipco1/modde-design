//! Headless tests of text while zooming: every zoom keeps the reference's rows, glyphs move in proportion to the
//! zoom, the editor lays a note out as the card draws it, and single lines and plain blocks keep their cut and wrap.
//! Run `cargo test -p fc-app zoom_sweep_report -- --ignored --nocapture` for the numbers before and after.

use super::cache::{LayoutCache, scale_step, step_scale};
use super::editor::RichEditor;
use super::layout::{LayoutParams, Mode, RichLayout, layout};
use super::look::{RichLook, Weight};
use super::zoom::{SETTLE, Shown};
use crate::canvas::paint::Geo;
use eframe::egui::text::Galley;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, pos2, vec2};

/// Texts of every shape a card has: a sentence that wraps, a heading over a paragraph, a list, a short note.
const TEXTS: [&str; 5] = [
    "The fog rolls over Hollow Pines at dusk, and the lanterns of the old mill flicker one by one.",
    "# Act two\nThe sheriff finds the second map under the floorboards of the chapel, wrapped in oilcloth.",
    "- Ravens on the fence\n- A broken compass that still points north-west\n- Mud on the stairs",
    "**Bold** start, *italic* middle and a [link](https://example.com) that wraps across the edge of the card.",
    "Short note",
];
/// Widths the texts are wrapped at (world units): every 7 units from a narrow note to a wide one, so some row of
/// some text lands within a pixel of its edge.
const WIDTHS: std::ops::RangeInclusive<usize> = 150..=300;
const WIDTH_STEP: usize = 7;
/// The zoom sweep: from a quarter to four times, 1 % per frame.
const SWEEP_FROM: f32 = 0.25;
const SWEEP_TO: f32 = 4.0;
const SWEEP_RATIO: f32 = 1.01;
/// Where a card sits on the board and where the camera puts the board's origin (screen points): fractional, as
/// they are on a real canvas.
const CARD_AT: egui::Vec2 = vec2(37.3, 81.7);
const BOARD_ORIGIN: Pos2 = pos2(600.3, 400.7);
/// The most a glyph may move against its card from one frame of a zoom to the next when the zoom crosses a step
/// (screen points): egui puts each glyph's pen on a whole pixel and its baseline on a whole pixel at the size it is
/// laid out at, so two steps' layouts may disagree by up to a pixel in each direction.
const MAX_GLYPH_JITTER: f32 = 2.0;
/// The same within one zoom step, where the same layout is drawn scaled (float noise only).
const MAX_GLYPH_JITTER_WITHIN_STEP: f32 = 0.01;

/// A context with the app's fonts and an input clock that moves one 60 fps frame at a time.
struct Frames {
    ctx: egui::Context,
    time_secs: f64,
}

impl Frames {
    fn new() -> Self {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut frames = Frames { ctx, time_secs: 0.0 };
        frames.run(|_| ());
        frames
    }

    fn run<R>(&mut self, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            time: Some(self.time_secs),
            ..Default::default()
        };
        let mut body = Some(body);
        let mut result = None;
        let mut output = self.ctx.run_ui(input, |ui| {
            if let Some(body) = body.take() {
                result = Some(body(ui));
            }
        });
        output.textures_delta.clear();
        result.expect("the frame ran")
    }

    /// Runs frames until `SETTLE` has passed, each running `body`.
    fn settle(&mut self, mut body: impl FnMut(&mut egui::Ui)) {
        let frames = (SETTLE.as_secs_f64() * 60.0).ceil() as usize + 2;
        for _ in 0..frames {
            self.run(&mut body);
        }
    }
}

fn zooms() -> Vec<f32> {
    let mut zooms = Vec::new();
    let mut zoom = SWEEP_FROM;
    while zoom <= SWEEP_TO {
        zooms.push(zoom);
        zoom *= SWEEP_RATIO;
    }
    zooms
}

/// A text, its look and the width it wraps at.
struct Case {
    source: &'static str,
    look: RichLook,
    width: f32,
}

/// Notes of every text at every width, and every text as a heading whose box hugs it (the heading card's rule).
fn cases(frames: &mut Frames) -> Vec<Case> {
    let mut cases = Vec::new();
    for source in TEXTS {
        for width in WIDTHS.step_by(WIDTH_STEP) {
            cases.push(Case { source, look: RichLook::default(), width: width as f32 });
        }
        let look = RichLook { body_weight: Weight::Semibold, font_size: 28.0, ..RichLook::default() };
        let hug = LayoutParams { width: 100_000.0, scale: 1.0, look: look.clone() };
        let natural = frames.run(|ui| layout(ui.ctx(), source, &hug, Mode::Display).natural_width);
        cases.push(Case { source, look, width: natural + 1.0 });
    }
    cases
}

fn params(case: &Case, scale: f32) -> LayoutParams {
    LayoutParams { width: case.width, scale, look: case.look.clone() }
}

/// The char each row starts at.
fn row_starts(galley: &Galley) -> Vec<usize> {
    let mut starts = Vec::with_capacity(galley.rows.len());
    let mut char_index = 0;
    for row in &galley.rows {
        starts.push(char_index);
        char_index += row.glyphs.len() + usize::from(row.ends_with_newline);
    }
    starts
}

/// Where the tessellator draws every glyph of `galley` painted at `origin` (it rounds the origin to the pixel), in
/// world units from the card's text origin `exact` at `zoom`. `Pen` is the glyph's place in its row, where egui
/// puts it and carets and selections read it; `Bitmap` is its bitmap's corner, which also moves with the shape
/// egui's font hinting gives the glyph at each size.
fn glyph_points(galley: &Galley, origin: Pos2, exact: Pos2, zoom: f32, point: GlyphPoint) -> Vec<Pos2> {
    let drawn_at = origin.round();
    let mut points = Vec::new();
    for row in &galley.rows {
        for glyph in row.glyphs.iter().filter(|glyph| !glyph.uv_rect.is_nothing()) {
            let in_row = match point {
                GlyphPoint::Pen => glyph.pos,
                GlyphPoint::Bitmap => row.visuals.mesh.vertices[glyph.first_vertex as usize].pos,
            };
            let screen = drawn_at + row.pos.to_vec2() + in_row.to_vec2();
            points.push(((screen - exact) / zoom).to_pos2());
        }
    }
    points
}

#[derive(Clone, Copy)]
enum GlyphPoint {
    Pen,
    Bitmap,
}

fn glyph_corners(galley: &Galley, origin: Pos2, exact: Pos2, zoom: f32) -> Vec<Pos2> {
    glyph_points(galley, origin, exact, zoom, GlyphPoint::Pen)
}

/// The most any glyph moved between two frames, in screen points at the later zoom.
fn jitter(before: &[Pos2], after: &[Pos2], zoom: f32) -> f32 {
    let moved = before.iter().zip(after).map(|(a, b)| (*a - *b).length() * zoom);
    moved.fold(0.0, f32::max)
}

fn text_origin(zoom: f32) -> Pos2 {
    BOARD_ORIGIN + CARD_AT * zoom
}

/// What the sweep saw for one way of drawing.
#[derive(Default)]
struct Sweep {
    samples: usize,
    break_changes: usize,
    max_jitter: f32,
    /// The same between two frames of the same zoom step.
    max_jitter_within_step: f32,
    /// The same for the bitmaps' corners (hinting included).
    max_bitmap_jitter: f32,
    max_height_drift: f32,
}

impl Sweep {
    fn add(&mut self, other: Sweep) {
        self.samples += other.samples;
        self.break_changes += other.break_changes;
        self.max_jitter = self.max_jitter.max(other.max_jitter);
        self.max_jitter_within_step = self.max_jitter_within_step.max(other.max_jitter_within_step);
        self.max_bitmap_jitter = self.max_bitmap_jitter.max(other.max_bitmap_jitter);
        self.max_height_drift = self.max_height_drift.max(other.max_height_drift);
    }
}

/// Zooms through every scale with `draw` giving the galley a frame paints and where, against the reference.
/// What a frame drew: the galley, where it was painted, and the text's height in world units.
type Drawn = (std::sync::Arc<Galley>, Pos2, f32);

fn sweep(frames: &mut Frames, case: &Case, mut draw: impl FnMut(&egui::Context, f32) -> Drawn) -> Sweep {
    let reference = frames.run(|ui| layout(ui.ctx(), case.source, &params(case, 1.0), Mode::Display));
    let reference_rows = row_starts(&reference.galley);
    let mut seen = Sweep::default();
    let mut previous: Option<(Vec<Pos2>, Vec<Pos2>)> = None;
    for zoom in zooms() {
        let (galley, origin, height) = frames.run(|ui| draw(ui.ctx(), zoom));
        seen.samples += 1;
        if row_starts(&galley) != reference_rows {
            seen.break_changes += 1;
        }
        let pens = glyph_points(&galley, origin, text_origin(zoom), zoom, GlyphPoint::Pen);
        let bitmaps = glyph_points(&galley, origin, text_origin(zoom), zoom, GlyphPoint::Bitmap);
        if let Some((pens_before, bitmaps_before)) = &previous {
            let moved = jitter(pens_before, &pens, zoom);
            if scale_step(zoom) == scale_step(zoom / SWEEP_RATIO) {
                seen.max_jitter_within_step = seen.max_jitter_within_step.max(moved);
            }
            seen.max_jitter = seen.max_jitter.max(moved);
            seen.max_bitmap_jitter = seen.max_bitmap_jitter.max(jitter(bitmaps_before, &bitmaps, zoom));
        }
        seen.max_height_drift = seen.max_height_drift.max((height - reference.height()).abs() * zoom);
        previous = Some((pens, bitmaps));
    }
    seen
}

/// How cards draw text now: the cache's choice for the frame, placed and scaled.
fn sweep_now(frames: &mut Frames, case: &Case) -> Sweep {
    let mut cache = LayoutCache::default();
    sweep(frames, case, |ctx, zoom| {
        let shown = cache.display(ctx, case.source, &params(case, zoom)).expect("no budget in tests");
        let placed = shown.place(ctx, text_origin(zoom), 0.0);
        (placed.galley, placed.origin, shown.layout.height())
    })
}

/// How cards drew text before: the zoom step's own layout, wrapped at its scale, drawn at its own size.
fn sweep_before(frames: &mut Frames, case: &Case) -> Sweep {
    sweep(frames, case, |ctx, zoom| {
        let step = LayoutParams { scale: step_scale(scale_step(zoom)), ..params(case, zoom) };
        let laid_out = layout(ctx, case.source, &step, Mode::Display);
        let height = laid_out.height();
        (laid_out.galley.clone(), text_origin(zoom), height)
    })
}

#[test]
fn zooming_from_a_quarter_to_four_times_keeps_every_rows_line_breaks() {
    let mut frames = Frames::new();
    for case in cases(&mut frames) {
        let seen = sweep_now(&mut frames, &case);
        assert_eq!(seen.break_changes, 0, "{:?} at width {}", case.source, case.width);
        assert!(seen.max_height_drift < 0.01, "the text's height follows the card: {}", seen.max_height_drift);
    }
}

#[test]
fn a_glyph_moves_in_proportion_to_the_zoom_from_one_frame_to_the_next() {
    let mut frames = Frames::new();
    for case in cases(&mut frames) {
        let seen = sweep_now(&mut frames, &case);
        let what = format!("{:?} at width {}", case.source, case.width);
        assert!(seen.max_jitter <= MAX_GLYPH_JITTER, "{what}: {} px", seen.max_jitter);
        let within_step = seen.max_jitter_within_step;
        assert!(within_step <= MAX_GLYPH_JITTER_WITHIN_STEP, "{what}: {within_step} px within a step");
    }
}

#[test]
fn once_the_zoom_stops_the_text_is_laid_out_at_it_and_drawn_on_whole_pixels() {
    let mut frames = Frames::new();
    let case = Case { source: TEXTS[0], look: RichLook::default(), width: 216.0 };
    let mut cache = LayoutCache::default();
    let zoom = 1.37;
    let first = frames.run(|ui| cache.display(ui.ctx(), case.source, &params(&case, zoom)).expect("laid out"));
    assert!(!first.is_settled, "a scale first drawn this frame is still moving");
    assert_eq!(first.layout.scale, step_scale(scale_step(zoom)));
    frames.settle(|ui| {
        cache.display(ui.ctx(), case.source, &params(&case, zoom));
    });
    let settled = frames.run(|ui| cache.display(ui.ctx(), case.source, &params(&case, zoom)).expect("laid out"));
    assert!(settled.is_settled);
    assert_eq!(settled.layout.scale, zoom);
    assert_eq!(row_starts(&settled.layout.galley), row_starts(&first.layout.galley), "sharpening keeps the rows");
    let origin = text_origin(zoom);
    let (moving, placed) = frames.run(|ui| (first.place(ui.ctx(), origin, 0.0), settled.place(ui.ctx(), origin, 0.0)));
    assert!(std::sync::Arc::ptr_eq(&placed.galley, &settled.layout.galley), "a settled text is drawn as laid out");
    let moved = jitter(
        &glyph_corners(&moving.galley, moving.origin, origin, zoom),
        &glyph_corners(&placed.galley, placed.origin, origin, zoom),
        zoom,
    );
    assert!(moved <= MAX_GLYPH_JITTER * 2.0, "the step's layout and the exact one sit within two pixels: {moved}");
}

#[test]
fn a_link_drawn_between_zoom_steps_is_where_a_click_looks_for_it() {
    let mut frames = Frames::new();
    let mut cache = LayoutCache::default();
    let source = "See [the map](https://example.com) here";
    let case = Case { source, look: RichLook::default(), width: 300.0 };
    let zoom = 1.9;
    let shown = frames.run(|ui| cache.display(ui.ctx(), source, &params(&case, zoom)).expect("laid out"));
    assert!((shown.factor - 1.0).abs() > 0.001, "drawn scaled");
    // A click hit-tests the layout at the exact zoom (`rich_card::display_layout`).
    let exact = frames.run(|ui| cache.exact(ui.ctx(), source, &params(&case, zoom)));
    let origin = text_origin(zoom);
    let (drawn, _) = shown.layout.link_regions().next().expect("a link");
    let drawn_center = origin + drawn.center().to_vec2() * shown.factor;
    let (exact_link, _) = exact.link_regions().next().expect("a link");
    assert!((drawn_center - (origin + exact_link.center().to_vec2())).length() < 1.0);
    assert!(matches!(exact.hit(origin, drawn_center), Some(super::layout::HitTarget::Link(_))));
}

/// The editor's layout and the card's, for a note at `zoom` once the zoom has settled.
fn editor_and_card(frames: &mut Frames, source: &str, zoom: f32) -> (std::sync::Arc<RichLayout>, Shown) {
    let mut cache = LayoutCache::default();
    let params = LayoutParams { width: 216.0, scale: zoom, look: RichLook::default() };
    frames.settle(|ui| {
        cache.display(ui.ctx(), source, &params);
    });
    let card = frames.run(|ui| cache.display(ui.ctx(), source, &params).expect("laid out"));
    let mut text = source.to_owned();
    let id = egui::Id::unique("zoom-test-editor");
    let editor = frames.run(|ui| RichEditor::new(id, &mut text, params.clone()).show(ui).drawn);
    (editor.expect("the editor drew its text").layout, card)
}

#[test]
fn editing_starts_with_the_rows_and_glyphs_the_card_drew() {
    let mut frames = Frames::new();
    for source in [TEXTS[0], TEXTS[3], TEXTS[4]] {
        for zoom in [0.6, 1.0, 1.37, 2.3] {
            let (editor, card) = editor_and_card(&mut frames, source, zoom);
            assert!(card.is_settled);
            assert_eq!(row_starts(&editor.galley), row_starts(&card.layout.galley), "{source:?} at {zoom}");
            let at = Pos2::ZERO;
            let edited = glyph_corners(&editor.galley, at, at, 1.0);
            let moved = jitter(&edited, &glyph_corners(&card.layout.galley, at, at, 1.0), 1.0);
            assert!(moved < 0.5, "{source:?} at {zoom}: glyphs moved {moved} px");
        }
    }
}

/// One line of `text` cut at `max_width`, through `Geo::galley` at `zoom`: the chars it shows and its width in
/// world units.
fn cut_line(ui: &egui::Ui, text: &str, max_width: f32, zoom: f32) -> (String, f32) {
    let geo = Geo {
        center: pos2(600.0, 400.0),
        size: vec2(200.0, 40.0),
        scale: zoom,
        rotation: 0.0,
        opacity: 1.0,
        marked_item: None,
    };
    let galley = geo.galley(ui.painter(), text, FontId::proportional(12.0), Color32::BLACK, max_width);
    let shown = galley.rows.iter().flat_map(|row| row.glyphs.iter().map(|glyph| glyph.chr)).collect();
    (shown, galley.size().x / zoom)
}

#[test]
fn a_cut_line_shows_the_same_characters_at_every_zoom() {
    let mut frames = Frames::new();
    let title = "Hollow Pines · storyboard for the chapel scene, second pass";
    for max_width in [60.0, 97.0, 133.0, 180.0, 400.0] {
        let (reference, reference_width) = frames.run(|ui| cut_line(ui, title, max_width, 1.0));
        for zoom in zooms() {
            let (shown, width) = frames.run(|ui| cut_line(ui, title, max_width, zoom));
            assert_eq!(shown, reference, "cut at {max_width}, zoom {zoom}");
            assert!((width - reference_width).abs() * zoom <= 2.0, "{width} vs {reference_width} at {zoom}");
        }
    }
}

#[test]
fn a_wrapped_block_keeps_its_rows_at_every_zoom() {
    let mut frames = Frames::new();
    let body = TEXTS[1];
    let geo_at = |zoom: f32| Geo {
        center: pos2(600.0, 400.0),
        size: vec2(200.0, 200.0),
        scale: zoom,
        rotation: 0.0,
        opacity: 1.0,
        marked_item: None,
    };
    let block = |ui: &egui::Ui, zoom: f32| {
        let (shape, size) = geo_at(zoom).text_block(ui.painter(), body, 13.0, 181.0, vec2(8.0, 8.0), Color32::BLACK);
        let rows = shape.galley.rows.len();
        let height = shape.galley.rows.last().map_or(0.0, |row| row.pos.y) / zoom;
        (rows, height, size)
    };
    let (reference_rows, reference_height, reference_size) = frames.run(|ui| block(ui, 1.0));
    for zoom in zooms() {
        let (rows, height, size) = frames.run(|ui| block(ui, zoom));
        assert_eq!(rows, reference_rows, "zoom {zoom}");
        let drift = (height - reference_height).abs() * zoom;
        assert!(drift <= 1.0, "zoom {zoom}: last row at {height} vs {reference_height}");
        assert_eq!(size, reference_size, "the block's size in world units never changes");
    }
}

#[test]
#[ignore = "measurement, not a check: run by hand with --nocapture"]
fn zoom_sweep_report() {
    let mut frames = Frames::new();
    let mut before = Sweep::default();
    let mut now = Sweep::default();
    for case in cases(&mut frames) {
        before.add(sweep_before(&mut frames, &case));
        now.add(sweep_now(&mut frames, &case));
    }
    for (name, seen) in [("before", before), ("now", now)] {
        println!(
            "{name}: rows changed in {} of {} zoom samples, worst glyph move between frames {:.2} px ({:.3} px within \
             a zoom step; bitmap corner {:.2} px), worst height drift {:.2} px",
            seen.break_changes,
            seen.samples,
            seen.max_jitter,
            seen.max_jitter_within_step,
            seen.max_bitmap_jitter,
            seen.max_height_drift,
        );
    }
}
