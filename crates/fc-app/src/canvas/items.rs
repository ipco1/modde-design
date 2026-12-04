//! Paints every item, back to front, through its card (`cards::card`), then the story marks, then applies the
//! sizes the cards asked for (notes that grow, labels that hug their text, media that take the file's aspect).

use super::cards::{self, CardPaint, CardView, is_wall_item};
use super::paint::{self, Fonts, Geo};
use super::{camera::Camera, emit};
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Painter, Rect, Stroke, StrokeKind, epaint, vec2};
use fc_core::{Command, Document, Id, Item, ItemKind, Transform, V2, command};
use std::collections::{HashMap, HashSet};

/// Items whose screen box is this close to the canvas are still painted, so shadows and outlines don't pop in.
const CULL_MARGIN: f32 = 40.0;
/// While a card is loading, the board checks back this often. Workers wake the UI when they finish; this only
/// catches a loader that doesn't, and nothing moves meanwhile (skeletons are flat).
pub(super) const LOADING_POLL: std::time::Duration = std::time::Duration::from_millis(250);
/// The board stops checking back once cards have been loading this long without a break (seconds), so a loader
/// that never ends (a `pdftoppm` that hangs, a fetch whose worker died) can't keep an idle board at 4 Hz. Finished
/// work still wakes the UI, and any input starts the checks again.
// ponytail: 10 s covers a slow page preview or a large GIF; a load longer than that shows when the next frame comes.
const LOADING_POLL_LIMIT_SECS: f64 = 10.0;
/// Where the time the cards started loading is kept (egui memory, view state).
const LOADING_SINCE_MEMORY: &str = "fc-canvas-loading-since";
/// The "Start" pill of a story is hidden below this zoom.
const START_PILL_MIN_ZOOM: f32 = 0.3;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Chrome {
    Editor,
    Outline,
    Artwork,
}

pub fn draw(app: &mut FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect, hovered: Option<Id>, chrome: Chrome) {
    let cam = app.canvas.cam;
    let time = app.time;
    let story_current = app.story.as_ref().map(|story| story.current);
    let story_start = if app.doc.links.is_empty() { None } else { app.doc.story_start() };
    let editing = app.canvas.editing;
    let fonts = Fonts::new(painter);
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
    let has_literal_colors = crate::design::is_design_board(app);
    let shown_only = crate::present::shown_only(&app.present_ui, &app.export_ui);
    let are_comments_hidden = app.canvas.view.are_comments_hidden;
    let frames = app.design_ui.frames.refresh(&app.doc, app.current, app.doc_revision);
    let masks = app.design_ui.masks.refresh(&app.doc, app.current, app.doc_revision);
    let clip_painters = frame_clip_painters(&app.doc, frames, &cam, painter, rect, time);
    let mask_painters: HashMap<Id, Painter> = masks
        .masks()
        .filter_map(|mask| {
            let base = frames.clipping_frame(mask).and_then(|frame| clip_painters.get(&frame)).unwrap_or(painter);
            Some((mask, mask_painter(&app.doc, mask, &cam, base, rect, time)?))
        })
        .collect();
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
        is_loading: false,
        fetching: &app.web.fetching,
        commands: Vec::new(),
        date_format: crate::prefs::get().date_format,
        helpers: crate::prefs::helpers(),
    };
    let mut resizes: Vec<(Id, V2)> = Vec::new();
    let has_projection = app.canvas.projection.is_active();
    let search_words = crate::search::words_this_frame(painter.ctx());

    for &index in order {
        if has_projection
            && let id = app.doc.items[index].id
            && let Some(root) = app.canvas.projection.root_of(id)
        {
            if root == id && shown_only.is_none_or(|only| only.contains(&id)) {
                app.canvas.projection.paint(root, &cam, painter, rect);
            }
            continue;
        }
        if near_view.as_ref().is_some_and(|mask| !mask[index]) {
            continue;
        }
        let item = &app.doc.items[index];
        if chrome == Chrome::Artwork
            && matches!(&item.kind, fc_core::ItemKind::Frame(frame) if !frame.role.is_artboard())
        {
            continue;
        }
        let is_left_out = shown_only.is_some_and(|only| !only.contains(&item.id));
        let is_hidden_comment = are_comments_hidden && matches!(item.kind, ItemKind::Comment(_));
        // A pin thread is drawn as a pin by `comment_mode`, never as a card.
        let is_pin_thread = matches!(&item.kind, ItemKind::Comment(thread) if thread.is_pin());
        let is_hidden = item.is_hidden || is_hidden_comment || is_pin_thread || frames.is_hidden_by_frame(item.id);
        if is_hidden || masks.is_mask(item.id) || is_left_out {
            continue;
        }
        let transform = app.doc.transform_at(item, time);
        if !is_on_screen(&cam, rect, &transform) {
            continue;
        }
        let clip = frames.clipping_frame(item.id).and_then(|frame| clip_painters.get(&frame));
        paint.painter = clip.unwrap_or(painter);
        if let Some(masked) = masks.mask_of(item.id).and_then(|mask| mask_painters.get(&mask)) {
            paint.painter = masked;
        }
        let marked_item = search_words.as_ref().filter(|words| words.includes(item.id)).map(|_| item.id);
        let geo = Geo { marked_item, ..Geo::new(&cam, rect, &transform) };
        if chrome == Chrome::Outline {
            crate::design::overlay::paint_outline(paint.painter, item, &geo);
            continue;
        }
        let field = editing.filter(|(id, _)| *id == item.id).map(|(_, field)| field);
        let view = CardView { item, transform: &transform, geo: &geo, editing: field, has_literal_colors };
        let card = cards::card(&item.kind);
        if let Some(size) = card.paint(&mut paint, &view) {
            resizes.push((item.id, size));
        }
        card.interact(ui, &mut paint, &view);
        paint_story_marks(&paint, &view, &marks);
    }

    poll_while_loading(painter.ctx(), paint.is_loading);
    let control_commands = std::mem::take(&mut paint.commands);
    for cmd in control_commands {
        emit(app, cmd);
    }
    apply_content_sizes(app, resizes);
}

/// One painter per frame that clips its content (Design, `kinds/frame.rs`), clipped to the frame's box on screen
/// and to the frames that clip it in turn. A rotated frame clips to its axis-aligned box.
// ponytail: axis-aligned clipping; a rotated frame lets its content's corners show past its edges.
pub(crate) fn frame_clip_painters(
    doc: &Document,
    frames: &crate::design::frames::FrameCache,
    cam: &Camera,
    painter: &Painter,
    canvas: Rect,
    time: f32,
) -> HashMap<Id, Painter> {
    let mut painters: HashMap<Id, Painter> = HashMap::new();
    for &(frame, index) in frames.clippers() {
        let Some(item) = doc.items.get(index) else { continue };
        let bounds = doc.transform_at(item, time).aabb();
        let mut clip = Rect::from_min_max(cam.to_screen(canvas, bounds.min), cam.to_screen(canvas, bounds.max));
        if let Some(outer) = frames.clipping_frame(frame).and_then(|outer| painters.get(&outer)) {
            clip = clip.intersect(outer.clip_rect());
        }
        painters.insert(frame, painter.with_clip_rect(clip.intersect(painter.clip_rect())));
    }
    painters
}

/// A painter clipped to the screen box of `mask`, the mask of a mask group (`design::groups`), inside `painter`'s
/// own clip.
fn mask_painter(doc: &Document, mask: Id, cam: &Camera, painter: &Painter, canvas: Rect, time: f32) -> Option<Painter> {
    let item = doc.item(mask)?;
    let bounds = doc.transform_at(item, time).aabb();
    let clip = Rect::from_min_max(cam.to_screen(canvas, bounds.min), cam.to_screen(canvas, bounds.max));
    Some(painter.with_clip_rect(clip.intersect(painter.clip_rect())))
}

/// Asks for a frame in [`LOADING_POLL`] while some card is loading, for at most [`LOADING_POLL_LIMIT_SECS`] in a
/// row.
fn poll_while_loading(ctx: &egui::Context, is_loading: bool) {
    let memory = egui::Id::unique(LOADING_SINCE_MEMORY);
    if !is_loading {
        ctx.data_mut(|data| data.remove::<f64>(memory));
        return;
    }
    let now_secs = ctx.input(|input| input.time);
    let had_input = ctx.input(|input| !input.events.is_empty() || input.pointer.is_moving());
    let since_secs = match ctx.data(|data| data.get_temp::<f64>(memory)) {
        Some(since_secs) if !had_input => since_secs,
        _ => now_secs,
    };
    ctx.data_mut(|data| data.insert_temp(memory, since_secs));
    if should_poll(now_secs - since_secs) {
        ctx.request_repaint_after(LOADING_POLL);
    }
}

/// Whether a board whose cards have been loading for `loading_secs` still checks back.
fn should_poll(loading_secs: f64) -> bool {
    loading_secs < LOADING_POLL_LIMIT_SECS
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
        let galley = painter.layout_no_wrap("Start".into(), paint.fonts.strong(11.0), paint::success_text());
        let pill_min = corner - vec2(0.0, galley.size().y + 4.0);
        let pill = Rect::from_min_size(pill_min, galley.size() + vec2(12.0, 4.0));
        painter.rect_filled(pill, pill.height() * 0.5, paint::success_fill());
        painter.galley(pill.min + vec2(6.0, 2.0), galley, paint::success_text());
    }
}

/// Applies the sizes the cards asked for. The command re-stacks the wall when the item is in one.
fn apply_content_sizes(app: &mut FrankApp, resizes: Vec<(Id, V2)>) {
    let board = app.current;
    let time = app.time;
    for (item, size) in resizes {
        // A design space's text keeps its aligned side and its top (`design::text_tool`).
        let pos = crate::design::text_tool::grown_position(app, item, size);
        let cmd = command::ItemTransform { board, item, pos, size: Some(size), time, ..Default::default() };
        let old_size = app.doc.item(item).map(|found| found.transform.size);
        emit(app, Command::ItemTransform(cmd));
        super::arrange_menu::after_content_resize(app, item, old_size);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs one idle frame at `time_secs` in which the cards are (or aren't) loading; returns whether it asked for
    /// another frame.
    fn idle_frame(ctx: &egui::Context, time_secs: f64, is_loading: bool) -> bool {
        let input = egui::RawInput { time: Some(time_secs), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| poll_while_loading(ui.ctx(), is_loading));
        output.textures_delta.clear();
        let delay = output.viewport_output.get(&egui::ViewportId::ROOT).map(|viewport| viewport.repaint_delay);
        delay.is_some_and(|delay| delay <= LOADING_POLL)
    }

    #[test]
    fn a_loading_board_checks_back_until_the_limit_and_then_stays_idle() {
        let ctx = egui::Context::default();
        // A first frame, so the polls below are the only repaint requests.
        idle_frame(&ctx, 0.0, false);
        assert!(idle_frame(&ctx, 1.0, true), "a card started loading: check back");
        assert!(idle_frame(&ctx, 1.0 + LOADING_POLL_LIMIT_SECS - 1.0, true));
        assert!(!idle_frame(&ctx, 1.0 + LOADING_POLL_LIMIT_SECS + 1.0, true), "a load that never ends stops polling");
        idle_frame(&ctx, 20.0, false);
        assert!(idle_frame(&ctx, 21.0, true), "a new load checks back again");
    }
}
