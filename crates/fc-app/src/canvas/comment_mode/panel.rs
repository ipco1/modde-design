//! The comment-mode panel (`Collab/CommentsPanel`, K17): in comment mode the right panel (the Design or Draft
//! inspector) is replaced by the list of the board's threads, 320 wide. Two segments, Open and Resolved, with counts;
//! a search field (text, `@name`, `@me`); a sort select, Newest or Unread; and one row per thread. A click on a row
//! opens the thread's popover and moves the camera to it. Leaving the mode gives the inspector back.
//!
//! The list is `comment_list` (`fc_core::kinds::comment::list_threads`) with the search and sort the panel holds, read
//! again only when the board's revision, the read marks, the people, the search or the sort change. Rows are laid out
//! by `ScrollArea::show_rows`, so a board with hundreds of threads draws only the rows on screen.
//!
//! The older View-menu panel (`canvas/comments_panel.rs`, tabs All, Unread, Mine, Resolved, whole project) stays for
//! the cards of Draft; this one is the panel of pin threads and shows every thread of the board.

use super::look::{self, AVATAR_SIDE};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, FieldSize, IconButtonSize, Segment, SegmentContent, SelectOption};
use eframe::egui::{self, Align2, Rect, Sense, pos2, vec2};
use fc_core::author::unix_ms_now;
use fc_core::kinds::comment::inbox::{ThreadQuery, ThreadSort, ThreadSummary, list_threads};
use fc_core::view_state::CommentRead;
use fc_core::{BoardId, Id};

/// The panel's width in comment mode (the Design inspector is 240).
pub const WIDTH: f32 = 320.0;
const HEADER_HEIGHT: f32 = 44.0;
const HEADER_PADDING: f32 = 12.0;
const CONTROLS_PADDING: f32 = 12.0;
const CONTROLS_GAP: f32 = 8.0;
const SORT_WIDTH: f32 = 96.0;
const LIST_PADDING: f32 = 8.0;
const ROW_GAP: f32 = 2.0;
const ROW_HEIGHT: f32 = 64.0;
const ROW_PADDING: f32 = 8.0;
const UNREAD_DOT: f32 = 8.0;
/// The unread dot sits on the avatar's top-right corner, this far in.
const DOT_INSET: f32 = 2.0;
const MESSAGE_LINES: usize = 2;
/// Words of a thread that is only an area or a point in the list.
const NO_MESSAGE: &str = "No messages yet";

/// Which threads the list shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Segmented {
    #[default]
    Open,
    Resolved,
}

/// What the list was read with.
type ListKey = (BoardId, u64, usize, u64, usize, String, ThreadSort);

/// The panel's state: its segment, search and sort, and the threads as last read.
pub(super) struct State {
    pub(super) segment: Segmented,
    pub(super) query: String,
    pub(super) sort: ThreadSort,
    key: Option<ListKey>,
    threads: Vec<ThreadSummary>,
}

impl Default for State {
    fn default() -> State {
        State {
            segment: Segmented::Open,
            query: String::new(),
            sort: ThreadSort::Newest,
            key: None,
            threads: Vec::new(),
        }
    }
}

impl State {
    /// Threads in `segment`.
    pub(super) fn count(&self, segment: Segmented) -> usize {
        self.threads.iter().filter(|thread| segment.includes(thread)).count()
    }

    #[cfg(test)]
    pub(super) fn listed(&self) -> &[ThreadSummary] {
        &self.threads
    }
}

impl Segmented {
    fn includes(self, thread: &ThreadSummary) -> bool {
        match self {
            Segmented::Open => !thread.is_resolved,
            Segmented::Resolved => thread.is_resolved,
        }
    }
}

/// What a click in the panel asks for.
enum Event {
    Open(Id),
    LeaveMode,
    TogglePins,
}

/// Whether the right panel is the comment list: comment mode is on.
pub fn replaces_inspector(app: &FrankApp) -> bool {
    super::is_active(app)
}

/// The panel's content, in place of the inspector.
pub fn show(app: &mut FrankApp, ui: &mut egui::Ui) {
    ui.set_max_width(WIDTH.min(ui.available_width()));
    let mut events: Vec<Event> = Vec::new();
    header(app, ui, &mut events);
    refresh(app);
    let mut state = std::mem::take(&mut app.canvas.view.comment_mode.panel);
    controls(ui, &mut state);
    let opened = app.canvas.view.comment_mode.opened_thread();
    list(app, ui, &state, opened, &mut events);
    app.canvas.view.comment_mode.panel = state;
    for event in events {
        run(app, event);
    }
}

/// Reads the threads again when something the list is made of changed.
pub(super) fn refresh(app: &mut FrankApp) {
    let reads = crate::resume::comment_reads(&app.dashboard_ui.resume);
    let marks: u64 = reads.iter().map(|read: &CommentRead| read.last_read.0).sum();
    let panel = &mut app.canvas.view.comment_mode.panel;
    let key = (app.current, app.doc_revision, reads.len(), marks, app.ws.people.len(), panel.query.clone(), panel.sort);
    if panel.key.as_ref() == Some(&key) {
        return;
    }
    let query = ThreadQuery {
        text: panel.query.clone(),
        sort: panel.sort,
        people: app.ws.people.clone(),
        ..Default::default()
    };
    panel.threads = list_threads(&app.doc, app.current, &query, reads);
    panel.key = Some(key);
}

/// The title with the eye (Shift+C, hides or shows every pin) and close (leaves the mode).
fn header(app: &FrankApp, ui: &mut egui::Ui, events: &mut Vec<Event>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_HEIGHT), Sense::hover());
    let mut bar = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(HEADER_PADDING, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    bar.label(egui::RichText::new("Comments").font(theme::semibold(theme::UI_LG)).color(theme::text_primary()));
    bar.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Leave comment mode (Esc)").clicked() {
            events.push(Event::LeaveMode);
        }
        let are_hidden = app.canvas.view.are_comments_hidden;
        let (icon, tooltip) = if are_hidden {
            (Icon::EyeSlash, "Show comments (Shift+C)")
        } else {
            (Icon::Eye, "Hide comments (Shift+C)")
        };
        if widgets::icon_button(ui, icon, IconButtonSize::Small, are_hidden, tooltip).clicked() {
            events.push(Event::TogglePins);
        }
    });
    ui.painter().hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, theme::border()));
}

/// The Open / Resolved segments, the search field and the sort select.
fn controls(ui: &mut egui::Ui, state: &mut State) {
    egui::Frame::new().inner_margin(egui::Margin::same(CONTROLS_PADDING as i8)).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(CONTROLS_GAP, CONTROLS_GAP);
        let open = format!("Open · {}", state.count(Segmented::Open));
        let resolved = format!("Resolved · {}", state.count(Segmented::Resolved));
        let segments = [
            Segment::new(Segmented::Open, SegmentContent::Text(&open)),
            Segment::new(Segmented::Resolved, SegmentContent::Text(&resolved)),
        ];
        widgets::segmented(ui, &mut state.segment, &segments);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = CONTROLS_GAP;
            let field_width = (ui.available_width() - SORT_WIDTH - CONTROLS_GAP).max(0.0);
            widgets::Input::search(&mut state.query)
                .hint("Search")
                .size(FieldSize::Medium)
                .width(field_width)
                .id_salt("fc-comment-search")
                .show(ui);
            let options = [
                SelectOption { value: ThreadSort::Newest, label: "Newest" },
                SelectOption { value: ThreadSort::Unread, label: "Unread" },
            ];
            widgets::select(ui, "fc-comment-sort", &mut state.sort, &options, SORT_WIDTH);
        });
    });
}

/// The rows of the segment, or the empty state.
fn list(app: &FrankApp, ui: &mut egui::Ui, state: &State, opened: Option<Id>, events: &mut Vec<Event>) {
    let shown: Vec<&ThreadSummary> = state.threads.iter().filter(|thread| state.segment.includes(thread)).collect();
    if shown.is_empty() {
        empty(ui, state);
        return;
    }
    let now_ms = unix_ms_now();
    let padding = egui::Margin::symmetric(LIST_PADDING as i8, 0);
    egui::Frame::new().inner_margin(padding).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = ROW_GAP;
        egui::ScrollArea::vertical().id_salt("fc-comment-mode-list").auto_shrink([false, false]).show_rows(
            ui,
            ROW_HEIGHT,
            shown.len(),
            |ui, rows| {
                for thread in &shown[rows] {
                    if row(app, ui, thread, opened == Some(thread.thread), now_ms).clicked() {
                        events.push(Event::Open(thread.thread));
                    }
                }
            },
        );
    });
}

/// "No open comments" and how to start one, or what the search found nothing of.
fn empty(ui: &mut egui::Ui, state: &State) {
    let is_searching = !state.query.trim().is_empty();
    let (title, text) = match (state.segment, is_searching) {
        (_, true) => ("No matching comments", "Try another word or a name with @."),
        (Segmented::Open, false) => ("No open comments", "Press C, then click the canvas to start a thread."),
        (Segmented::Resolved, false) => ("No resolved comments", "A thread you resolve with the check lands here."),
    };
    ui.add_space(24.0);
    widgets::empty_state(ui, Icon::ChatCircle, title, text, "");
}

/// One thread (`Collab/CommentRow`): avatar with the unread dot, who and when, the first lines, the replies.
fn row(app: &FrankApp, ui: &mut egui::Ui, thread: &ThreadSummary, is_open: bool, now_ms: u64) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let fill = match (is_open, response.hovered()) {
        (true, _) => Some(theme::accent_subtle()),
        (false, true) => Some(theme::bg_hover()),
        (false, false) => None,
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, fill);
    }
    let author = thread.started.as_ref().map(|stamp| &stamp.by).unwrap_or(&fc_core::Author::User);
    let who = look::who(&app.ws.people, author);
    let avatar = pos2(rect.left() + ROW_PADDING + AVATAR_SIDE / 2.0, rect.top() + ROW_PADDING + AVATAR_SIDE / 2.0);
    look::paint_avatar(ui.painter(), avatar, AVATAR_SIDE, &who);
    if thread.is_unread {
        let dot = pos2(avatar.x + AVATAR_SIDE / 2.0 - DOT_INSET, avatar.y - AVATAR_SIDE / 2.0 + DOT_INSET);
        ui.painter().circle_filled(dot, UNREAD_DOT / 2.0 + 1.0, theme::bg_panel());
        ui.painter().circle_filled(dot, UNREAD_DOT / 2.0, theme::accent());
    }
    paint_text(ui, rect, avatar.x + AVATAR_SIDE / 2.0 + ROW_PADDING, &who.name, thread, now_ms);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &who.name));
    response
}

fn paint_text(ui: &egui::Ui, rect: Rect, left: f32, name: &str, thread: &ThreadSummary, now_ms: u64) {
    let painter = ui.painter();
    let width = (rect.right() - ROW_PADDING - left).max(0.0);
    let top = rect.top() + ROW_PADDING;
    let when = thread.last_message_at_ms.map(|at_ms| look::short_ago(at_ms, now_ms)).unwrap_or_default();
    let name_galley = painter.layout_no_wrap(name.to_owned(), theme::semibold(theme::UI_SM), theme::text_primary());
    painter.galley(pos2(left, top), name_galley.clone(), theme::text_primary());
    let when_pos = pos2(left + name_galley.size().x + 6.0, top + 1.0);
    painter.text(when_pos, Align2::LEFT_TOP, when, theme::regular(theme::UI_XS), theme::text_secondary());
    let body = if thread.first_message.is_empty() { NO_MESSAGE } else { thread.first_message.as_str() };
    let mut job =
        egui::text::LayoutJob::simple(body.to_owned(), theme::regular(theme::UI_SM), theme::text_secondary(), width);
    job.wrap.max_rows = MESSAGE_LINES;
    job.wrap.overflow_character = Some('…');
    let galley = painter.layout_job(job);
    painter.galley(pos2(left, top + 18.0), galley, theme::text_secondary());
    if thread.message_count > 1 {
        let replies = format!("{} replies", thread.message_count - 1);
        let at = pos2(left, rect.bottom() - ROW_PADDING - 12.0);
        painter.text(at, Align2::LEFT_TOP, replies, theme::regular(theme::UI_XS), theme::accent_text());
    }
}

/// Does what a click in the panel asked for.
fn run(app: &mut FrankApp, event: Event) {
    match event {
        Event::LeaveMode => super::leave(app),
        Event::TogglePins => super::toggle_pins_visible(app),
        Event::Open(thread) => open_from_panel(app, thread),
    }
}

/// A row click: opens the thread's popover and moves the camera to its pin. A card thread (Draft's comment card)
/// is selected and centred instead, as the View-menu panel does.
pub(super) fn open_from_panel(app: &mut FrankApp, thread: Id) {
    let is_pin = app
        .doc
        .item(thread)
        .is_some_and(|item| matches!(&item.kind, fc_core::ItemKind::Comment(found) if found.is_pin()));
    if is_pin {
        super::open_pin_thread(app, thread);
    } else {
        crate::canvas::center_on_item(app, thread);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::kinds::comment::{Comment, CommentThread, Presentation};
    use fc_core::{Author, Document, ItemKind, Stamp, v2};

    fn summary(is_resolved: bool) -> ThreadSummary {
        let mut doc = Document::default();
        let message = Comment {
            id: fc_core::ids::CommentId(1),
            text: "Hm".into(),
            posted: Stamp::new(Author::User, 5),
            ..Default::default()
        };
        let thread = CommentThread {
            messages: vec![message],
            is_resolved,
            presentation: Presentation::Pin,
            ..Default::default()
        };
        doc.add_item(ItemKind::Comment(thread), v2(0.0, 0.0), v2(1.0, 1.0));
        list_threads(&doc, 1, &ThreadQuery::default(), &[]).remove(0)
    }

    #[test]
    fn the_segments_split_open_from_resolved_threads() {
        assert!(Segmented::Open.includes(&summary(false)) && !Segmented::Open.includes(&summary(true)));
        assert!(Segmented::Resolved.includes(&summary(true)) && !Segmented::Resolved.includes(&summary(false)));
    }

    #[test]
    fn the_counts_follow_the_listed_threads() {
        let state = State { threads: vec![summary(false), summary(false), summary(true)], ..Default::default() };
        assert_eq!((state.count(Segmented::Open), state.count(Segmented::Resolved)), (2, 1));
    }
}
