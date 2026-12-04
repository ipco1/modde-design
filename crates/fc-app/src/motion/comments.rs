//! Comments at an instant (MO24, kit `52 · Collaboration`): a thread pinned to a composition time, and optionally to
//! a layer and a point of the frame. They are the board's own comment threads (`kinds/comment.rs`) with a
//! `TimeAnchor`, so replies, edits, deletes, resolving and `@` mentions are the same commands as on the canvas.
//!
//! On screen: a pin on the time ruler at each thread's time (a stretch draws its length under the pin), a pin in
//! the viewer while the playhead is on the thread (at its point of the frame, else at the frame's top-right corner),
//! and a popover with the thread. A click on either pin moves the playhead to the thread's time and opens it
//! (MO24.2). New threads start from the ruler's menu ("Comment here") or the viewer's menu ("Comment here"); the
//! thread is made with its first message, so closing the popover empty leaves nothing behind.
//!
//! MCP: `comment_start` and `comment_anchor` carry `time`, `comment_list` says it; the rest is `comment_add`,
//! `comment_edit`, `comment_delete` and `comment_resolve`. Opening a thread and the playhead are view state
//! (`playhead_set`).
//!
//! The pins are read again only when the board or the open composition changes (`PinCache`), so a board with
//! thousands of items costs one scan per edit, not three per frame.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, MenuRowKind};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use fc_core::author::unix_ms_now;
use fc_core::ids::CommentId;
use fc_core::kinds::CommentCommand;
use fc_core::kinds::comment::inbox::{CommentsRead, agents_in_comments};
use fc_core::kinds::comment::{
    CommentAdd, CommentAnchor, CommentDelete, CommentEdit, CommentResolve, CommentStart, CommentThread, Spot,
    TimeAnchor, author_name, timed_threads,
};
use fc_core::richtext::complete::{self, TriggerKind};
use fc_core::{Author, Command, Id, ItemKind};

/// Diameter of a pin on the ruler and in the viewer (points, 4 px grid).
const RULER_PIN_SIZE: f32 = 12.0;
const VIEWER_PIN_SIZE: f32 = 24.0;
/// Size of the area that takes a pin's click: a little bigger than the pin.
const PIN_HIT_PADDING: f32 = 2.0;
/// Height of a stretch's line under its ruler pin.
const SPAN_HEIGHT: f32 = 2.0;
/// Ring around the open thread's pin.
const OPEN_RING_GAP: f32 = 3.0;
/// Width of the popover (the kit's comment item is 280 wide).
const POPOVER_WIDTH: f32 = 280.0;
/// Gap between a pin and its popover.
const POPOVER_GAP: f32 = 8.0;
/// Rows the `@` list shows.
const MAX_MENTIONS: usize = 5;
/// Longest message shown in a pin's tooltip.
const TOOLTIP_CHARS: usize = 80;

/// One timed thread as the pins need it, kept between frames.
#[derive(Clone, Debug, PartialEq)]
struct Pin {
    card: Id,
    time: TimeAnchor,
    spot: Option<Spot>,
    is_resolved: bool,
    message_count: usize,
    first_message: String,
}

/// The open composition's pins, for the board revision and composition they were read at.
#[derive(Default)]
struct PinCache {
    key: Option<(u64, Id)>,
    pins: Vec<Pin>,
}

/// A comment being written before it exists: where it will be pinned.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Draft {
    time: TimeAnchor,
    spot: Option<Spot>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Thread(Id),
    New(Draft),
}

/// The open popover: what it shows and where it hangs (screen).
#[derive(Clone, Debug, PartialEq)]
struct Open {
    target: Target,
    at: Pos2,
    /// Opened this frame, so the click that opened it doesn't close it, and the reply box takes the focus.
    is_new: bool,
}

/// Motion's comment view state.
#[derive(Default)]
pub struct CommentUi {
    open: Option<Open>,
    /// The text of the reply (or first message) being typed.
    reply: String,
    /// The message being edited and its text.
    edit: Option<(CommentId, String)>,
    cache: PinCache,
    /// Where the viewer's pins were last frame, so the viewer's own click handling can leave them alone.
    viewer_pins: Vec<Rect>,
    /// Where the viewer's menu was opened (screen), for the point it comments on.
    menu_point: Option<Pos2>,
    /// The layer under the last right-click in the viewer (`viewer_menu`).
    menu_layer: Option<Id>,
}

impl CommentUi {
    /// Whether `point` is on one of the viewer's pins as of the last frame.
    pub fn is_over_viewer_pin(&self, point: Pos2) -> bool {
        self.viewer_pins.iter().any(|pin| pin.contains(point))
    }

    /// The thread open in the popover, if any (view state; the tests read it).
    #[cfg(test)]
    pub fn open_thread(&self) -> Option<Id> {
        match self.open.as_ref()?.target {
            Target::Thread(card) => Some(card),
            Target::New(_) => None,
        }
    }
}

// ── pins ────────────────────────────────────────────────────────────────────────────────────────────────────────

/// The pins of the open composition, read again when the board changed.
fn pins(app: &mut FrankApp) -> Vec<Pin> {
    let Some(composition) = super::composition(app) else { return Vec::new() };
    let key = (app.doc_revision, composition.id());
    if app.motion_ui.comments.cache.key != Some(key) {
        let found = timed_threads(&app.doc, composition)
            .into_iter()
            .map(|timed| Pin {
                card: timed.card,
                time: timed.time,
                spot: timed.thread.anchored_spot().map(|(_, spot)| spot),
                is_resolved: timed.thread.is_resolved,
                message_count: timed.thread.messages.len(),
                first_message: timed
                    .thread
                    .messages
                    .first()
                    .map(|message| fc_core::richtext::plain_text(&message.text))
                    .unwrap_or_default(),
            })
            .collect();
        app.motion_ui.comments.cache = PinCache { key: Some(key), pins: found };
    }
    app.motion_ui.comments.cache.pins.clone()
}

fn is_open(app: &FrankApp, card: Id) -> bool {
    matches!(&app.motion_ui.comments.open, Some(Open { target: Target::Thread(open), .. }) if *open == card)
}

fn pin_color(pin: &Pin) -> Color32 {
    if pin.is_resolved { theme::icon_secondary() } else { theme::accent() }
}

fn pin_tooltip(pin: &Pin, fps: f32) -> String {
    let when = super::bars::time_label(pin.time.at_ms, fps);
    let preview: String = pin.first_message.chars().take(TOOLTIP_CHARS).collect();
    let state = if pin.is_resolved { " · resolved" } else { "" };
    if preview.is_empty() { format!("Comment · {when}{state}") } else { format!("{when}{state}\n{preview}") }
}

/// The comment pins on the time ruler (MO24.1), with their clicks. Called after the ruler's own scrub area, so a pin
/// takes the pointer where it is.
pub fn ruler_pins(app: &mut FrankApp, ui: &mut Ui, ruler: Rect) {
    let pins = pins(app);
    let Some(fps) = super::composition(app).map(|composition| composition.fps) else { return };
    let mut clicked = None;
    let painter = ui.painter().with_clip_rect(ruler);
    for pin in &pins {
        let timeline = &app.motion_ui.timeline;
        let x = timeline.x_of(pin.time.at_ms);
        let end_x = pin.time.end_ms.map_or(x, |end_ms| timeline.x_of(end_ms));
        if end_x < ruler.left() - RULER_PIN_SIZE || x > ruler.right() + RULER_PIN_SIZE {
            continue;
        }
        let color = pin_color(pin);
        let center = pos2(x, ruler.bottom() - RULER_PIN_SIZE * 0.5 - SPAN_HEIGHT - 1.0);
        if end_x > x {
            let span = Rect::from_min_max(pos2(x, ruler.bottom() - SPAN_HEIGHT - 1.0), pos2(end_x, ruler.bottom() - 1.0));
            painter.rect_filled(span, 0.0, color);
        }
        if is_open(app, pin.card) {
            painter.circle_stroke(center, RULER_PIN_SIZE * 0.5 + OPEN_RING_GAP, Stroke::new(2.0, color.gamma_multiply(0.3)));
        }
        painter.circle_filled(center, RULER_PIN_SIZE * 0.5, color);
        icons::paint(&painter, Rect::from_center_size(center, Vec2::splat(RULER_PIN_SIZE - 4.0)), Icon::ChatCenteredText, Color32::WHITE);
        let hit = Rect::from_center_size(center, Vec2::splat(RULER_PIN_SIZE + PIN_HIT_PADDING * 2.0)).intersect(ruler);
        let response = ui.interact(hit, ui.scope_id().with(("motion-comment-pin", pin.card)), Sense::click());
        if response.on_hover_text(pin_tooltip(pin, fps)).clicked() {
            clicked = Some((pin.card, pin.time.at_ms, pos2(x, ruler.top())));
        }
    }
    if let Some((card, at_ms, at)) = clicked {
        open_thread(app, card, at_ms, at);
    }
}

/// The pins of the threads the playhead is on, in the viewer (MO24), with their clicks. A thread about a point of
/// the frame has its pin there; one about the whole frame has it at the frame's top-right corner. Resolved threads
/// show nothing, as on the canvas.
pub fn viewer_pins(app: &mut FrankApp, ui: &mut Ui, painter: &egui::Painter, rect: Rect) {
    app.motion_ui.comments.viewer_pins.clear();
    let Some(composition) = super::composition(app) else { return };
    let (frame, frame_ms) = (composition.frame, composition.frame_ms());
    let playhead = app.motion_ui.playhead_ms;
    let Some(transform) = app.motion_ui.posed.doc.item(frame).map(|item| item.transform) else { return };
    let corner = transform.aabb();
    let corner = fc_core::v2(corner.max.x, corner.min.y);
    let cam = app.motion_ui.viewer.cam;
    let place = |spot: Option<Spot>| cam.to_screen(rect, spot.map_or(corner, |spot| spot.world(&transform)));
    let mut clicked = None;
    let shown: Vec<Pin> =
        pins(app).into_iter().filter(|pin| !pin.is_resolved && pin.time.is_at(playhead, frame_ms)).collect();
    let draft = match &app.motion_ui.comments.open {
        Some(Open { target: Target::New(draft), .. }) => Some(*draft),
        _ => None,
    };
    for pin in shown {
        let center = place(pin.spot);
        let is_open = is_open(app, pin.card);
        paint_viewer_pin(painter, center, Some(pin.message_count), is_open);
        let hit = Rect::from_center_size(center, Vec2::splat(VIEWER_PIN_SIZE + PIN_HIT_PADDING * 2.0));
        app.motion_ui.comments.viewer_pins.push(hit);
        let response = ui.interact(hit, ui.scope_id().with(("motion-viewer-comment-pin", pin.card)), Sense::click());
        if response.on_hover_text(pin_tooltip(&pin, composition_fps(app))).clicked() {
            clicked = Some((pin.card, pin.time.at_ms, center));
        }
    }
    if let Some(draft) = draft {
        paint_viewer_pin(painter, place(draft.spot), None, true);
    }
    if let Some((card, at_ms, at)) = clicked {
        open_thread(app, card, at_ms, at);
    }
}

fn composition_fps(app: &FrankApp) -> f32 {
    super::composition(app).map_or(fc_core::motion::composition::DEFAULT_FPS, |composition| composition.fps)
}

/// A pin in the viewer: a disc with the message count, or the bubble icon for a comment not written yet.
fn paint_viewer_pin(painter: &egui::Painter, center: Pos2, count: Option<usize>, is_open: bool) {
    let radius = VIEWER_PIN_SIZE * 0.5;
    if is_open {
        let ring = Stroke::new(2.0, theme::accent().gamma_multiply(0.3));
        painter.circle_stroke(center, radius + OPEN_RING_GAP, ring);
    }
    painter.circle_filled(center, radius, theme::accent());
    painter.circle_stroke(center, radius, Stroke::new(1.0, Color32::WHITE));
    match count {
        Some(count) if count > 1 => {
            let text = if count > 9 { "9+".to_owned() } else { count.to_string() };
            painter.text(center, Align2::CENTER_CENTER, text, theme::semibold(theme::UI_XS), Color32::WHITE);
        }
        _ => icons::paint(painter, Rect::from_center_size(center, Vec2::splat(14.0)), Icon::ChatCenteredText, Color32::WHITE),
    }
}

// ── starting and opening ────────────────────────────────────────────────────────────────────────────────────────

/// Opens thread `card`: the playhead goes to its time (MO24.2) and the popover hangs at `at`.
fn open_thread(app: &mut FrankApp, card: Id, at_ms: f32, at: Pos2) {
    super::seek(app, at_ms);
    let comments = &mut app.motion_ui.comments;
    comments.open = Some(Open { target: Target::Thread(card), at, is_new: true });
    comments.reply.clear();
    comments.edit = None;
    let read = CommentsRead { board: app.current, threads: vec![card], ..Default::default() };
    if let Err(error) = crate::resume::mark_comments_read(app, &read) {
        app.status = error;
    }
}

/// Closes the comment popover, if one is open (Escape, before it deselects). Returns whether there was one.
pub fn close(app: &mut FrankApp) -> bool {
    let comments = &mut app.motion_ui.comments;
    comments.edit = None;
    comments.open.take().is_some()
}

/// "Comment here": starts a comment at the playhead, on `layer` and at `spot` when given. Nothing is made until the
/// first message is posted.
pub fn start_at_playhead(app: &mut FrankApp, spot: Option<Spot>, layer: Option<Id>, at: Pos2) {
    let Some(composition) = super::composition(app) else { return };
    let time = TimeAnchor {
        composition: Some(composition.id()),
        at_ms: composition.grid_snap(app.motion_ui.playhead_ms).clamp(0.0, composition.duration_ms),
        end_ms: None,
        layer: layer.filter(|node| composition.layer(*node).is_some()),
    };
    let comments = &mut app.motion_ui.comments;
    comments.open = Some(Open { target: Target::New(Draft { time, spot }), at, is_new: true });
    comments.reply.clear();
    comments.edit = None;
}

/// The ruler menu's "Comment here" (a comment on the selected layer when one is selected).
pub fn start_from_ruler(app: &mut FrankApp, at: Pos2) {
    let layer = super::edit::selected_nodes(app).into_iter().next();
    start_at_playhead(app, None, layer, at);
}

/// The viewer's menu on a right-click: on a layer, that layer's menu (`canvas::menu::motion_layer_menu`: clipboard,
/// Send to Draft, Add motion, order, group, hide and lock, delete) with "Comment here" as its last row; on empty space,
/// "Comment here" alone. A layer that isn't selected becomes the selection first, as it does in Design's canvas. The
/// comment starts at the point clicked (when it is on the frame) and on the layer under it. Call with the viewer's
/// response.
pub fn viewer_menu(app: &mut FrankApp, response: &egui::Response, rect: Rect) {
    if response.secondary_clicked() {
        let point = response.interact_pointer_pos();
        let layer = point.and_then(|point| super::viewer::hit(app, app.motion_ui.viewer.cam.to_world(rect, point)));
        if let Some(layer) = layer.filter(|layer| !app.sel.items.contains(layer)) {
            app.sel.set(layer);
        }
        let comments = &mut app.motion_ui.comments;
        comments.menu_point = point;
        comments.menu_layer = layer;
    }
    let mut start = false;
    response.context_menu(|ui| {
        crate::canvas::menu::setup(ui);
        if let Some(point) = app.motion_ui.comments.menu_point
            && app.motion_ui.comments.menu_layer.is_some()
        {
            let world = app.motion_ui.viewer.cam.to_world(rect, point);
            crate::canvas::menu::motion_layer_menu(app, ui, world);
            widgets::menu_separator(ui);
        }
        if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::ChatCenteredText), COMMENT_HERE, "").clicked() {
            start = true;
            ui.close();
        }
    });
    if !start {
        return;
    }
    let Some(point) = app.motion_ui.comments.menu_point else { return };
    let Some(frame) = super::active_frame(app) else { return };
    let world = app.motion_ui.viewer.cam.to_world(rect, point);
    let spot = app.motion_ui.posed.doc.item(frame).and_then(|item| Spot::at(&item.transform, world));
    let layer = app.motion_ui.comments.menu_layer;
    start_at_playhead(app, spot, layer, point);
}

/// The viewer menu's last row.
const COMMENT_HERE: &str = "Comment here";

// ── the popover ─────────────────────────────────────────────────────────────────────────────────────────────────

/// What the popover asked for this frame (run after drawing).
#[derive(Clone, Debug, PartialEq)]
enum Action {
    Post(String),
    Edit(CommentId, String),
    Delete(CommentId),
    Resolve(bool),
    MoveToPlayhead,
    Close,
}

/// What the popover shows of the open thread, copied out so the board can change while it draws.
struct ThreadView {
    thread: CommentThread,
    time: TimeAnchor,
    layer_name: Option<String>,
}

fn thread_view(app: &FrankApp, card: Id) -> Option<ThreadView> {
    let ItemKind::Comment(thread) = &app.doc.item(card)?.kind else { return None };
    let (_, time) = thread.anchored_time()?;
    let layer_name = time.layer.and_then(|node| app.doc.item(node)).map(|item| {
        if item.name.is_empty() { "Layer".to_owned() } else { item.name.clone() }
    });
    Some(ThreadView { thread: thread.clone(), time, layer_name })
}

/// The comment popover: the thread's messages, a reply box with `@` suggestions, and the thread's actions.
pub fn popover(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(open) = app.motion_ui.comments.open.clone() else { return };
    if !super::is_active(app) {
        app.motion_ui.comments.open = None;
        return;
    }
    let view = match open.target {
        Target::Thread(card) => match thread_view(app, card) {
            Some(view) => Some(view),
            // The thread is gone (deleted, undone): nothing to show.
            None => {
                app.motion_ui.comments.open = None;
                return;
            }
        },
        Target::New(_) => None,
    };
    let time = match (&view, open.target) {
        (Some(view), _) => view.time,
        (None, Target::New(draft)) => draft.time,
        (None, Target::Thread(_)) => return,
    };
    // Read before the fields draw: a focused text field takes Escape for itself.
    let has_escaped = ctx.input(|input| input.key_pressed(egui::Key::Escape));
    let mut state = std::mem::take(&mut app.motion_ui.comments);
    let mut actions: Vec<Action> = Vec::new();
    let fps = composition_fps(app);
    let is_low = open.at.y > ctx.content_rect().center().y;
    let (pivot, gap) = if is_low { (Align2::LEFT_BOTTOM, -POPOVER_GAP) } else { (Align2::LEFT_TOP, POPOVER_GAP) };
    let area = egui::Area::new(egui::Id::unique("motion-comment-popover"))
        .order(egui::Order::Foreground)
        .pivot(pivot)
        .constrain(true)
        .fixed_pos(pos2(open.at.x, open.at.y + gap))
        .show(ctx, |ui| {
            widgets::popover_frame().show(ui, |ui| {
                ui.set_width(POPOVER_WIDTH);
                body(app, ui, &mut state, view.as_ref(), &time, fps, open.is_new, &mut actions);
            });
        });
    let is_dismissed = !open.is_new && area.response.clicked_elsewhere();
    if has_escaped || is_dismissed {
        actions.push(Action::Close);
    }
    if let Some(open) = state.open.as_mut() {
        open.is_new = false;
    }
    app.motion_ui.comments = state;
    for action in actions {
        run(app, open.target, action);
    }
}

#[expect(clippy::too_many_arguments, reason = "one popover's data and what it hands back; a struct would only rename them")]
fn body(
    app: &FrankApp,
    ui: &mut Ui,
    state: &mut CommentUi,
    view: Option<&ThreadView>,
    time: &TimeAnchor,
    fps: f32,
    is_new: bool,
    actions: &mut Vec<Action>,
) {
    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
    header(ui, view, time, fps, actions);
    if let Some(view) = view {
        let now_ms = unix_ms_now();
        for message in &view.thread.messages {
            message_row(app, ui, state, message, now_ms, actions);
        }
    }
    reply_box(app, ui, state, is_new, view.is_some(), actions);
}

/// The title (the time, and the layer when there is one) with the resolve and close buttons.
fn header(ui: &mut Ui, view: Option<&ThreadView>, time: &TimeAnchor, fps: f32, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        let mut when = super::bars::time_label(time.at_ms, fps);
        if let Some(end_ms) = time.end_ms {
            when = format!("{when} – {}", super::bars::time_label(end_ms, fps));
        }
        let title = egui::RichText::new(format!("Comment · {when}")).font(theme::medium(theme::UI_SM)).color(theme::text_primary());
        ui.label(title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Close").clicked() {
                actions.push(Action::Close);
            }
            if let Some(view) = view {
                let (tooltip, is_resolved) = if view.thread.is_resolved { ("Reopen", true) } else { ("Resolve", false) };
                if widgets::icon_button(ui, Icon::CheckCircle, IconButtonSize::Small, is_resolved, tooltip).clicked() {
                    actions.push(Action::Resolve(!view.thread.is_resolved));
                }
            }
        });
    });
    if let Some(name) = view.and_then(|view| view.layer_name.as_ref()) {
        let line = egui::RichText::new(format!("On {name}")).font(theme::regular(theme::UI_XS)).color(theme::text_secondary());
        ui.label(line);
    }
}

fn message_row(
    app: &FrankApp,
    ui: &mut Ui,
    state: &mut CommentUi,
    message: &fc_core::kinds::comment::Comment,
    now_ms: u64,
    actions: &mut Vec<Action>,
) {
    let name = author_name(&message.posted.by, &app.ws.people);
    let when = crate::versions::ago(message.posted.at_ms, now_ms);
    let is_own = message.posted.by == Author::User;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(egui::RichText::new(name).font(theme::semibold(theme::UI_XS)).color(theme::text_primary()));
        ui.label(egui::RichText::new(format!("· {when}")).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
        if message.edited_at_ms.is_some() {
            ui.label(egui::RichText::new("· edited").font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
        }
        if is_own {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::icon_button(ui, Icon::Trash, IconButtonSize::Small, false, "Delete").clicked() {
                    actions.push(Action::Delete(message.id));
                }
                if widgets::icon_button(ui, Icon::PencilSimple, IconButtonSize::Small, false, "Edit").clicked() {
                    state.edit = Some((message.id, fc_core::richtext::plain_text(&message.text)));
                }
            });
        }
    });
    let mut is_cancelled = false;
    match &mut state.edit {
        Some((id, text)) if *id == message.id => {
            ui.add(egui::TextEdit::multiline(text).desired_width(f32::INFINITY).desired_rows(2));
            ui.horizontal(|ui| {
                if widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, None, "Save").clicked() {
                    actions.push(Action::Edit(message.id, text.clone()));
                }
                is_cancelled = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Cancel").clicked();
            });
        }
        _ => {
            let text = fc_core::richtext::plain_text(&message.text);
            ui.label(mention_job(&text, ui.available_width()));
        }
    }
    if is_cancelled {
        state.edit = None;
    }
}

/// `text` with the `@mentions` in the accent colour.
fn mention_job(text: &str, width: f32) -> egui::text::LayoutJob {
    let font = theme::regular(theme::UI_SM);
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    for word in text.split_inclusive(char::is_whitespace) {
        let is_mention = word.starts_with('@') && word.trim().len() > 1;
        let color = if is_mention { theme::accent_text() } else { theme::text_primary() };
        job.append(word, 0.0, egui::text::TextFormat::simple(font.clone(), color));
    }
    job
}

/// The reply box (the first message of a new comment): Enter posts, Shift+Enter is a new line, `@` offers people and
/// agents.
fn reply_box(app: &FrankApp, ui: &mut Ui, state: &mut CommentUi, is_new: bool, is_reply: bool, actions: &mut Vec<Action>) {
    let hint = if is_reply { "Reply… @ to mention" } else { "Write a comment… @ to mention" };
    let id = egui::Id::unique("motion-comment-reply");
    // Enter posts: taken before the field sees it, which would add a line.
    let is_posting = ui.memory(|memory| memory.has_focus(id))
        && ui.input(|input| input.key_pressed(egui::Key::Enter) && !input.modifiers.shift && !input.modifiers.command);
    if is_posting {
        ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    }
    let output = egui::TextEdit::multiline(&mut state.reply)
        .id(id)
        .hint_text(hint)
        .desired_width(f32::INFINITY)
        .desired_rows(2)
        .font(theme::regular(theme::UI_SM))
        .show(ui);
    if is_new {
        output.response.request_focus();
    }
    if let Some(caret) = output.cursor_range.map(|range| range.primary.index) {
        mention_list(app, ui, state, id, caret.into());
    }
    ui.horizontal(|ui| {
        if let Some(Open { target: Target::Thread(_), .. }) = &state.open {
            let move_here = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Move to playhead");
            if move_here.clicked() {
                actions.push(Action::MoveToPlayhead);
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if is_reply { "Reply" } else { "Comment" };
            let has_text = !state.reply.trim().is_empty();
            let post = ui.add_enabled_ui(has_text, |ui| widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, None, label));
            if post.inner.clicked() || (is_posting && has_text) {
                actions.push(Action::Post(state.reply.trim().to_owned()));
            }
        });
    });
}

/// The people and agents that match the `@word` under the caret; a click puts the mention in the text.
fn mention_list(app: &FrankApp, ui: &mut Ui, state: &mut CommentUi, field: egui::Id, caret_chars: usize) {
    let text = state.reply.clone();
    let caret = text.char_indices().nth(caret_chars).map_or(text.len(), |(byte, _)| byte);
    let Some(trigger) = complete::trigger_at(&text, caret).filter(|trigger| trigger.kind == TriggerKind::Mention) else {
        return;
    };
    let people: Vec<String> = app.ws.people.iter().map(|person| person.name.clone()).collect();
    let agents = agents_in_comments(&app.ws, Some(&app.doc));
    let is_known = |agent: &&String| !people.iter().any(|person| person.eq_ignore_ascii_case(agent));
    let mut names: Vec<&String> = people.iter().chain(agents.iter().filter(is_known)).collect();
    names.retain(|name| complete::match_rank(&trigger.query, name, "").is_some());
    names.truncate(MAX_MENTIONS);
    for name in names {
        let detail = if people.contains(name) { "" } else { "Agent" };
        let label = if detail.is_empty() { name.to_owned() } else { format!("{name} · {detail}") };
        if widgets::menu_row_verbatim(ui, MenuRowKind::Default, None, &label, "").clicked() {
            let edited = complete::replace_trigger(&text, &trigger, caret, &complete::Snippet::new(complete::mention_source(name)));
            state.reply = edited.text;
            let caret = state.reply[..state.reply.len().min(trigger.start + complete::mention_source(name).len())].chars().count();
            let mut field_state = egui::text_edit::TextEditState::load(ui.ctx(), field).unwrap_or_default();
            let cursor = egui::text::CCursor::new(caret);
            field_state.cursor.set_char_range(Some(egui::text::CCursorRange::one(cursor)));
            field_state.store(ui.ctx(), field);
            ui.memory_mut(|memory| memory.request_focus(field));
        }
    }
}

/// Runs what the popover asked for, each as one command.
fn run(app: &mut FrankApp, target: Target, action: Action) {
    let board = app.current;
    let command = match (action, target) {
        (Action::Close, _) => {
            app.motion_ui.comments.open = None;
            app.motion_ui.comments.edit = None;
            return;
        }
        (Action::Post(text), Target::Thread(item)) => {
            app.motion_ui.comments.reply.clear();
            CommentCommand::Add(CommentAdd { board, item, text, attachments: Vec::new() })
        }
        (Action::Post(text), Target::New(draft)) => {
            let start = CommentStart { board, item: Some(frame_of(app)), text, spot: draft.spot, time: Some(draft.time), ..Default::default() };
            match app.dispatch(Command::Comment(CommentCommand::Start(start))) {
                Ok(outcome) => {
                    // The comment exists now: the popover goes on showing it, as its thread.
                    let comments = &mut app.motion_ui.comments;
                    comments.reply.clear();
                    if let (Some(open), Some(&card)) = (comments.open.as_mut(), outcome.items.first()) {
                        open.target = Target::Thread(card);
                    }
                }
                Err(error) => app.status = error.to_string(),
            }
            return;
        }
        (Action::Edit(comment, text), Target::Thread(item)) => {
            app.motion_ui.comments.edit = None;
            CommentCommand::Edit(CommentEdit { board, item, comment, text })
        }
        (Action::Delete(comment), Target::Thread(item)) => CommentCommand::Delete(CommentDelete { board, item, comment }),
        (Action::Resolve(is_resolved), Target::Thread(item)) => CommentCommand::Resolve(CommentResolve { board, item, is_resolved }),
        (Action::MoveToPlayhead, Target::Thread(item)) => match move_to_playhead(app, item) {
            Some(command) => command,
            None => return,
        },
        // Nothing to edit, delete, resolve or move before the comment exists.
        (_, Target::New(_)) => return,
    };
    if let Err(error) = app.dispatch(Command::Comment(command)) {
        app.status = error.to_string();
    }
}

fn frame_of(app: &FrankApp) -> Id {
    super::active_frame(app).unwrap_or_default()
}

/// `comment_anchor` that keeps the thread's frame, point and layer and puts it at the playhead.
fn move_to_playhead(app: &FrankApp, card: Id) -> Option<CommentCommand> {
    let composition = super::composition(app)?;
    let ItemKind::Comment(thread) = &app.doc.item(card)?.kind else { return None };
    let (target, time) = thread.anchored_time()?;
    let at_ms = composition.grid_snap(app.motion_ui.playhead_ms).clamp(0.0, composition.duration_ms);
    // A stretch keeps its length, so it never ends past the composition.
    let end_ms = time.end_ms.map(|end_ms| (at_ms + (end_ms - time.at_ms)).min(composition.duration_ms));
    let time = TimeAnchor { at_ms, end_ms: end_ms.filter(|end_ms| *end_ms > at_ms), ..time };
    Some(CommentCommand::Anchor(CommentAnchor {
        board: app.current,
        item: card,
        target: Some(target),
        spot: thread.anchored_spot().map(|(_, spot)| spot),
        time: Some(time),
        ..Default::default()
    }))
}

#[cfg(test)]
mod tests;
