//! Paints every item, back to front, through its card (`cards::card`), then the story marks, then applies the
//! sizes the cards asked for (notes that grow, labels that hug their text, media that take the file's aspect).

use super::cards::{self, CardPaint, CardView, is_wall_item};
use super::paint::{Fonts, Geo, SKELETON, SKELETON_HI, START_BG, lerp_color};
use super::{camera::Camera, emit};
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Painter, Rect, Stroke, StrokeKind, epaint, vec2};
use fc_core::{Command, Document, Id, Item, Transform, V2, command};
use std::collections::{HashMap, HashSet};

/// Items whose screen box is this close to the canvas are still painted, so shadows and outlines don't pop in.
const CULL_MARGIN: f32 = 40.0;
/// One skeleton pulse takes this long.
const SKELETON_PULSE_SECS: f64 = 1.6;
/// The "Start" pill of a story is hidden below this zoom.
const START_PILL_MIN_ZOOM: f32 = 0.3;

pub fn draw(app: &mut FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect, hovered: Option<Id>) {
    let cam = app.canvas.cam;
    let time = app.time;
    let story_current = app.story.as_ref().map(|story| story.current);
    let story_start = if app.doc.links.is_empty() { None } else { app.doc.story_start() };
    let editing = app.canvas.editing;
    let fonts = Fonts::new(painter);
    // ponytail: egui has no OS "reduce motion" query; animation_time == 0 is the closest switch we have.
    let prefers_reduced_motion = ui.style().animation_time <= 0.0;
    let phase = skeleton_phase(painter.ctx().input(|i| i.time), prefers_reduced_motion);
    // The board index has the draw order and the items near the view; it is stale only if a command changed the
    // board since `view::refresh_index` this frame, and then everything is worked out here instead.
    let index = &app.canvas.view.index;
    let is_index_fresh = index.is_fresh(&app.doc, app.current, app.doc_revision, time);
    let rebuilt;
    let (order, wall_counts) = if is_index_fresh {
        (index.draw_order(), index.wall_counts())
    } else {
        rebuilt = draw_order(&app.doc);
        (rebuilt.0.as_slice(), &rebuilt.1)
    };
    let near_view = if is_index_fresh { Some(near_view_mask(app, rect)) } else { None };
    let marks = StoryMarks { current: story_current, start: story_start };
    let mut paint = CardPaint {
        painter,
        fonts: &fonts,
        cam,
        rect,
        board: app.current,
        ws: &app.ws,
        doc: &app.doc,
        media: &mut app.media,
        sized_media: &mut app.canvas.sized,
        wall_counts,
        selection: &app.sel.items,
        hovered,
        skeleton: lerp_color(SKELETON, SKELETON_HI, phase),
        is_loading: false,
        fetching: &app.web.fetching,
        commands: Vec::new(),
    };
    let mut resizes: Vec<(Id, V2)> = Vec::new();

    for &index in order {
        if near_view.as_ref().is_some_and(|mask| !mask[index]) {
            continue;
        }
        let item = &app.doc.items[index];
        let transform = app.doc.transform_at(item, time);
        if !is_on_screen(&cam, rect, &transform) {
            continue;
        }
        let geo = Geo::new(&cam, rect, &transform);
        let field = editing.filter(|(id, _)| *id == item.id).map(|(_, field)| field);
        let view = CardView { item, transform: &transform, geo: &geo, editing: field };
        let card = cards::card(&item.kind);
        if let Some(size) = card.paint(&mut paint, &view) {
            resizes.push((item.id, size));
        }
        card.interact(ui, &mut paint, &view);
        paint_story_marks(&paint, &view, &marks);
    }

    if paint.is_loading && !prefers_reduced_motion {
        painter.ctx().request_repaint();
    }
    let control_commands = std::mem::take(&mut paint.commands);
    for cmd in control_commands {
        emit(app, cmd);
    }
    apply_content_sizes(app, resizes);
}

/// Which items (by index in `doc.items`) the board index finds near the view, so the paint loop skips the rest
/// without sampling their transforms.
fn near_view_mask(app: &FrankApp, rect: Rect) -> Vec<bool> {
    let margin = CULL_MARGIN / app.canvas.cam.zoom;
    let near = super::index::expand(super::camera::visible_world(&app.canvas.cam, rect), margin);
    let mut mask = vec![false; app.doc.items.len()];
    for index in app.canvas.view.index.items_in(near) {
        if let Some(is_near) = mask.get_mut(index) {
            *is_near = true;
        }
    }
    mask
}

fn is_on_screen(cam: &Camera, rect: Rect, transform: &Transform) -> bool {
    let bounds = transform.aabb();
    let screen_bounds = Rect::from_min_max(cam.to_screen(rect, bounds.min), cam.to_screen(rect, bounds.max));
    screen_bounds.expand(CULL_MARGIN).intersects(rect)
}

/// Skeleton shimmer in 0..=1, one pulse every `SKELETON_PULSE_SECS`. Flat under reduced motion.
fn skeleton_phase(time_secs: f64, prefers_reduced_motion: bool) -> f32 {
    if prefers_reduced_motion {
        return 0.0;
    }
    let wave = (time_secs * std::f64::consts::TAU / SKELETON_PULSE_SECS).sin() as f32;
    (wave + 1.0) * 0.5
}

/// Item draw order: back to front, each wall immediately followed by its cards.
/// Also returns the number of cards per wall.
pub fn draw_order(doc: &Document) -> (Vec<usize>, HashMap<Id, usize>) {
    let walls: HashSet<Id> = doc.items.iter().filter(|item| is_wall_item(item)).map(|item| item.id).collect();
    let is_in_wall = |item: &Item| item.parent.is_some_and(|parent| walls.contains(&parent));
    let mut children: HashMap<Id, Vec<usize>> = HashMap::new();
    for (index, item) in doc.items.iter().enumerate() {
        if is_in_wall(item)
            && let Some(parent) = item.parent
        {
            children.entry(parent).or_default().push(index);
        }
    }
    let mut order = Vec::with_capacity(doc.items.len());
    for (index, item) in doc.items.iter().enumerate() {
        if is_in_wall(item) {
            continue;
        }
        order.push(index);
        if let Some(stacked) = children.get(&item.id) {
            order.extend(stacked);
        }
    }
    let counts = children.into_iter().map(|(wall_id, stacked)| (wall_id, stacked.len())).collect();
    (order, counts)
}

/// Which items the story preview marks this frame.
struct StoryMarks {
    /// The scene the story preview is on: an amber outline.
    current: Option<Id>,
    /// The story's first scene: a green "Start" pill.
    start: Option<Id>,
}

fn paint_story_marks(paint: &CardPaint<'_>, view: &CardView<'_>, marks: &StoryMarks) {
    let painter = paint.painter;
    let id = view.item.id;
    if marks.current == Some(id) {
        let stroke = Stroke::new(3.0, theme::warning());
        let outline = epaint::RectShape::stroke(view.geo.full().expand(6.0), 10.0, stroke, StrokeKind::Outside);
        painter.add(outline.with_angle(view.transform.rotation));
    }
    if marks.start == Some(id) && paint.cam.zoom > START_PILL_MIN_ZOOM {
        let corner = paint.cam.to_screen(paint.rect, view.transform.corners()[0]) - vec2(0.0, 6.0);
        let galley = painter.layout_no_wrap("Start".into(), paint.fonts.strong(11.0), theme::success());
        let pill_min = corner - vec2(0.0, galley.size().y + 4.0);
        let pill = Rect::from_min_size(pill_min, galley.size() + vec2(12.0, 4.0));
        painter.rect_filled(pill, pill.height() * 0.5, START_BG);
        painter.galley(pill.min + vec2(6.0, 2.0), galley, theme::success());
    }
}

/// Applies the sizes the cards asked for. The command re-stacks the wall when the item is in one.
fn apply_content_sizes(app: &mut FrankApp, resizes: Vec<(Id, V2)>) {
    let board = app.current;
    let time = app.time;
    for (item, size) in resizes {
        let cmd = command::ItemTransform { board, item, size: Some(size), time, ..Default::default() };
        let old_size = app.doc.item(item).map(|found| found.transform.size);
        emit(app, Command::ItemTransform(cmd));
        super::arrange_menu::after_content_resize(app, item, old_size);
    }
}
