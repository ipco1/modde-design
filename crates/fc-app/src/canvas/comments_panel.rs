//! The comments panel (I3.7, kit `52 · Collaboration`): every comment thread of the open board in one list, with the
//! tabs All, Unread, Mine and Resolved. A click on a row selects the thread and moves the camera to it; the selected
//! thread shows its messages under the list, with reactions, "Attach image…", "Copy link" and Resolve.
//!
//! What is unread comes from the person's read marks (`fc_core::view_state::CommentRead`, local state). Selecting a
//! thread by any route, a click on the canvas, a pin, a link or this list, marks it read ([`mark_selected_read`]).
//!
//! The list is read from the board again only when the board or the read marks change. Rows are laid out by
//! `ScrollArea::show_rows`, so a board with hundreds of threads draws only the rows on screen.
//!
//! MCP: the list is `comment_list` (its `filter` is the tab), marking read is `comment_read`, reacting and attaching
//! are `comment_react` and `comment_attach`. Opening and closing the panel is view state with no tool.
// ponytail: the panel lists the open board's threads only; a project-wide list needs a read of every board.

use super::cards::{CommentTarget, comment_reaction_buttons};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, Tab as KitTab};
use eframe::egui::{self, Align2, Rect, Sense, pos2, vec2};
use fc_core::assets::{self, ImportedAsset};
use fc_core::author::unix_ms_now;
use fc_core::ids::CommentId;
use fc_core::kinds::comment::inbox::{
    CommentsRead, ThreadFilter, ThreadQuery, ThreadSummary, list_threads, read_up_to, thread_link, unread_count,
};
use fc_core::kinds::comment::{CommentThread, author_name};
use fc_core::view_state::CommentRead;
use fc_core::{Author, BoardId, Command, Id, ItemKind, MediaKind};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// Width of the panel's content and the height its list scrolls in (screen points).
const CONTENT_WIDTH: f32 = 340.0;
const LIST_HEIGHT: f32 = 280.0;
/// Distance of the panel from the canvas's top-right corner.
const PANEL_INSET: f32 = 16.0;
/// A thread's row: unread dot, author and time, the message, and what the thread is about.
const ROW_HEIGHT: f32 = 60.0;
const ROW_PADDING: f32 = 8.0;
/// The dot that marks an unread thread, and the gap to the avatar.
const UNREAD_DOT: f32 = 8.0;
const AVATAR_SIZE: f32 = 24.0;
/// Characters of a message shown in the selected thread's details before the rest is cut.
const DETAIL_MESSAGE_CHARS: usize = 240;
/// File types the attach picker offers; the asset import decides what is really an image.
const IMAGE_EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    All,
    Unread,
    Mine,
    Resolved,
}

impl Tab {
    fn includes(self, thread: &ThreadSummary) -> bool {
        match self {
            Tab::All => true,
            Tab::Unread => thread.is_unread,
            Tab::Mine => thread.is_mine,
            Tab::Resolved => thread.is_resolved,
        }
    }
}

/// The threads of the open board as the panel last read them.
struct Listed {
    /// The board, its revision and the read marks the list was made from.
    key: (BoardId, u64, usize, u64),
    threads: Vec<ThreadSummary>,
    /// The tab `visible` was filtered for, and the indexes into `threads` it keeps.
    tab: Tab,
    visible: Vec<usize>,
}

/// A picked file being copied into the project on a worker thread, for a message's attachment.
struct Attaching {
    target: CommentTarget,
    message: CommentId,
    import: Receiver<Result<ImportedAsset, String>>,
}

#[derive(Default)]
pub struct PanelState {
    pub is_open: bool,
    tab: Tab,
    list: Option<Listed>,
    selected: Option<Id>,
    attaching: Option<Attaching>,
}

/// Marks the selected thread read, draws the panel when it is open, and finishes an attachment that was copying.
/// Called every frame by the canvas.
pub fn show(app: &mut FrankApp, ctx: &egui::Context, canvas: Rect) {
    mark_selected_read(app);
    finish_attachment(app, ctx);
    if !app.canvas.view.comments_panel.is_open {
        return;
    }
    let mut state = std::mem::take(&mut app.canvas.view.comments_panel);
    refresh(app, &mut state);
    let mut actions: Vec<Action> = Vec::new();
    let corner = pos2(canvas.right() - PANEL_INSET, canvas.top() + PANEL_INSET);
    egui::Window::new("Comments")
        .id(egui::Id::unique("fc-comments-panel"))
        .title_bar(false)
        .frame(widgets::modal_frame())
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::RIGHT_TOP)
        .fixed_pos(corner)
        .show(ctx, |ui| {
            ui.set_width(CONTENT_WIDTH);
            if widgets::modal_title_bar(ui, "Comments").clicked() {
                actions.push(Action::Close);
            }
            contents(app, ui, &mut state, &mut actions);
        });
    app.canvas.view.comments_panel = state;
    for action in actions {
        run(app, ctx, action);
    }
}

/// What the user did in the panel this frame.
enum Action {
    Close,
    MarkAllRead,
    Open(Id),
    Run(Box<Command>),
    Attach { target: CommentTarget, message: CommentId },
}

fn contents(app: &FrankApp, ui: &mut egui::Ui, state: &mut PanelState, actions: &mut Vec<Action>) {
    let Some(listed) = state.list.as_mut() else { return };
    let count = |tab: Tab| listed.threads.iter().filter(|thread| tab.includes(thread)).count();
    let tabs = [
        KitTab {
            value: Tab::All,
            label: "All",
            count: Some(count(Tab::All)),
            tooltip: "",
        },
        KitTab {
            value: Tab::Unread,
            label: "Unread",
            count: Some(count(Tab::Unread)),
            tooltip: "",
        },
        KitTab {
            value: Tab::Mine,
            label: "Mine",
            count: Some(count(Tab::Mine)),
            tooltip: "Threads you started or wrote in",
        },
        KitTab {
            value: Tab::Resolved,
            label: "Resolved",
            count: Some(count(Tab::Resolved)),
            tooltip: "",
        },
    ];
    widgets::tabs(ui, &mut state.tab, &tabs);
    ui.add_space(8.0);
    if listed.tab != state.tab {
        listed.tab = state.tab;
        listed.visible = visible_indexes(&listed.threads, state.tab);
    }
    if widgets::button(
        ui,
        ButtonKind::Ghost,
        ButtonSize::Small,
        Some(Icon::Check),
        "Mark all as read",
    )
    .clicked()
    {
        actions.push(Action::MarkAllRead);
    }
    ui.add_space(4.0);
    if listed.visible.is_empty() {
        empty_note(ui, state.tab, listed.threads.is_empty());
    } else {
        list(app, ui, listed, state.selected, actions);
    }
    if let Some(thread) = state.selected {
        selected_details(app, ui, thread, actions);
    }
}

fn empty_note(ui: &mut egui::Ui, tab: Tab, has_no_threads: bool) {
    let text = match (tab, has_no_threads) {
        (_, true) => "No comments yet. Press C, then click a layer.",
        (Tab::Unread, false) => "You have read everything.",
        (Tab::Mine, false) => "You haven't started or answered a thread.",
        (Tab::Resolved, false) => "No resolved threads.",
        (Tab::All, false) => "No threads here.",
    };
    ui.add_space(8.0);
    ui.label(egui::RichText::new(text).color(theme::text_secondary()));
    ui.add_space(8.0);
}

fn list(app: &FrankApp, ui: &mut egui::Ui, listed: &Listed, selected: Option<Id>, actions: &mut Vec<Action>) {
    let now_ms = unix_ms_now();
    egui::ScrollArea::vertical()
        .id_salt("fc-comments-list")
        .auto_shrink([false, true])
        .max_height(LIST_HEIGHT)
        .show_rows(ui, ROW_HEIGHT, listed.visible.len(), |ui, rows| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for &index in &listed.visible[rows] {
                let thread = &listed.threads[index];
                if thread_row(app, ui, thread, selected == Some(thread.thread), now_ms).clicked() {
                    actions.push(Action::Open(thread.thread));
                }
            }
        });
}

/// One row: an unread dot, the avatar of who started the thread, their name and when, the first message, and what the
/// thread is about.
fn thread_row(
    app: &FrankApp,
    ui: &mut egui::Ui,
    thread: &ThreadSummary,
    is_selected: bool,
    now_ms: u64,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let fill = match (is_selected, response.hovered()) {
        (true, _) => Some(theme::accent_subtle()),
        (false, true) => Some(theme::bg_hover()),
        (false, false) => None,
    };
    let painter = ui.painter();
    if let Some(fill) = fill {
        painter.rect_filled(rect, theme::RADIUS_MD, fill);
    }
    if thread.is_unread {
        let dot = pos2(
            rect.left() + ROW_PADDING + UNREAD_DOT * 0.5,
            rect.top() + ROW_PADDING + AVATAR_SIZE * 0.5,
        );
        painter.circle_filled(dot, UNREAD_DOT * 0.5, theme::accent());
    }
    let avatar = pos2(
        rect.left() + ROW_PADDING + UNREAD_DOT + 8.0 + AVATAR_SIZE * 0.5,
        rect.top() + ROW_PADDING + AVATAR_SIZE * 0.5,
    );
    let name = thread.started.as_ref().map_or_else(
        || "New thread".to_owned(),
        |stamp| author_name(&stamp.by, &app.ws.people),
    );
    painter.circle_filled(avatar, AVATAR_SIZE * 0.5, theme::bg_pressed());
    let initial: String = name
        .chars()
        .next()
        .map(|first| first.to_uppercase().collect())
        .unwrap_or_default();
    painter.text(
        avatar,
        Align2::CENTER_CENTER,
        initial,
        theme::semibold(theme::UI_SM),
        theme::text_secondary(),
    );
    let text_left = avatar.x + AVATAR_SIZE * 0.5 + 8.0;
    let text_width = (rect.right() - ROW_PADDING - text_left).max(0.0);
    let when = thread
        .last_message_at_ms
        .map(|at_ms| crate::versions::ago(at_ms, now_ms))
        .unwrap_or_default();
    let title = if thread.is_resolved {
        format!("{name} · {when} · resolved")
    } else {
        format!("{name} · {when}")
    };
    let lines = [
        (title, theme::semibold(theme::UI_SM), theme::text_primary(), 6.0),
        (
            thread.first_message.clone(),
            theme::regular(theme::UI_SM),
            theme::text_primary(),
            24.0,
        ),
        (
            about_line(app, thread),
            theme::regular(theme::UI_XS),
            about_color(thread),
            42.0,
        ),
    ];
    for (text, font, color, top) in lines {
        let galley = crate::projects::truncated(ui, &text, font, color, text_width);
        ui.painter().galley(pos2(text_left, rect.top() + top), galley, color);
    }
    response
}

/// "On Hero shot", "Layer deleted" or "Free comment", plus the images and message counts.
fn about_line(app: &FrankApp, thread: &ThreadSummary) -> String {
    let about = match thread.anchor {
        _ if thread.anchor_is_deleted => "The commented layer was deleted".to_owned(),
        Some(anchor) => match app.doc.item(anchor) {
            Some(item) if !item.name.is_empty() => format!("On {}", item.name),
            Some(item) => format!("On a {}", item.kind.label().to_lowercase()),
            None => "On an item".to_owned(),
        },
        None => "Free comment".to_owned(),
    };
    let replies = thread.message_count.saturating_sub(1);
    match (replies, thread.attachment_count) {
        (0, 0) => about,
        (replies, 0) => format!("{about} · {replies} {}", if replies == 1 { "reply" } else { "replies" }),
        (0, images) => format!("{about} · {images} image(s)"),
        (replies, images) => format!("{about} · {replies} repl. · {images} image(s)"),
    }
}

fn about_color(thread: &ThreadSummary) -> egui::Color32 {
    if thread.anchor_is_deleted {
        super::paint::overdue_text()
    } else {
        theme::text_secondary()
    }
}

/// The selected thread under the list: its messages with reaction buttons, an attach button on your own, and the
/// thread's actions.
fn selected_details(app: &FrankApp, ui: &mut egui::Ui, thread: Id, actions: &mut Vec<Action>) {
    let Some(ItemKind::Comment(found)) = app.doc.item(thread).map(|item| &item.kind) else {
        return;
    };
    let target = CommentTarget {
        board: app.current,
        item: thread,
    };
    ui.add_space(8.0);
    widgets::separator(ui);
    ui.add_space(8.0);
    egui::ScrollArea::vertical()
        .id_salt("fc-comments-detail")
        .max_height(LIST_HEIGHT)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            message_details(app, ui, found, target, actions);
        });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if widgets::button(
            ui,
            ButtonKind::Secondary,
            ButtonSize::Small,
            Some(Icon::Link),
            "Copy link",
        )
        .clicked()
        {
            ui.ctx().copy_text(thread_link(app.current, thread));
        }
        let label = if found.is_resolved { "Reopen" } else { "Resolve" };
        if widgets::button(
            ui,
            ButtonKind::Secondary,
            ButtonSize::Small,
            Some(Icon::CheckCircle),
            label,
        )
        .clicked()
        {
            actions.push(Action::Run(Box::new(target.resolve(!found.is_resolved))));
        }
    });
}

fn message_details(
    app: &FrankApp,
    ui: &mut egui::Ui,
    found: &CommentThread,
    target: CommentTarget,
    actions: &mut Vec<Action>,
) {
    let now_ms = unix_ms_now();
    for message in &found.messages {
        let name = author_name(&message.posted.by, &app.ws.people);
        let when = crate::versions::ago(message.posted.at_ms, now_ms);
        ui.label(egui::RichText::new(format!("{name} · {when}")).strong());
        let text: String = fc_core::richtext::plain_text(&message.text)
            .chars()
            .take(DETAIL_MESSAGE_CHARS)
            .collect();
        ui.label(text);
        if !message.attachments.is_empty() {
            let note = format!("{} image(s) attached", message.attachments.len());
            ui.label(egui::RichText::new(note).color(theme::text_secondary()));
        }
        let mut commands = Vec::new();
        comment_reaction_buttons(ui, target, message, &mut commands);
        actions.extend(commands.into_iter().map(|command| Action::Run(Box::new(command))));
        if message.posted.by == Author::User && ui.small_button("Attach image…").clicked() {
            actions.push(Action::Attach {
                target,
                message: message.id,
            });
        }
        ui.add_space(8.0);
    }
}

fn run(app: &mut FrankApp, ctx: &egui::Context, action: Action) {
    match action {
        Action::Close => app.canvas.view.comments_panel.is_open = false,
        Action::MarkAllRead => {
            let read = CommentsRead {
                board: app.current,
                threads: Vec::new(),
            };
            if let Err(error) = crate::resume::mark_comments_read(app, &read) {
                app.status = error;
            }
        }
        Action::Open(thread) => {
            app.canvas.view.comments_panel.selected = Some(thread);
            super::center_on_item(app, thread);
        }
        Action::Run(command) => {
            // A refusal (someone else's message) goes to the status line.
            let _ = app.dispatch(*command);
        }
        Action::Attach { target, message } => start_attachment(app, ctx, target, message),
    }
}

/// Picks an image and copies it into the project on a worker; [`finish_attachment`] puts it on the message.
fn start_attachment(app: &mut FrankApp, ctx: &egui::Context, target: CommentTarget, message: CommentId) {
    // ponytail: blocking dialog, like the other pickers (`import::open_upload_dialog`).
    let picked = rfd::FileDialog::new()
        .set_title("Attach an image")
        .add_filter("Images", &IMAGE_EXTENSIONS)
        .pick_file();
    let Some(path) = picked else { return };
    let assets_dir = fc_core::project::assets_dir(&app.root);
    let (sender, import) = mpsc::channel();
    let wake = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("fc-comment-attach".to_owned())
        .spawn(move || {
            // The receiver is gone when the app closes; the result is not needed then.
            let _ = sender.send(import_image(&assets_dir, &path));
            wake.request_repaint();
        });
    match spawned {
        Ok(_) => {
            app.canvas.view.comments_panel.attaching = Some(Attaching {
                target,
                message,
                import,
            })
        }
        Err(error) => app.status = format!("Could not start the import: {error}"),
    }
}

/// Copies one image file into `assets/`; a GIF, a video or anything else is refused.
fn import_image(assets_dir: &Path, path: &Path) -> Result<ImportedAsset, String> {
    let imported =
        assets::import_file(assets_dir, path).map_err(|error| format!("could not attach the file: {error:?}"))?;
    if imported.kind != MediaKind::Image {
        return Err("only still images can be attached to a comment".to_owned());
    }
    Ok(imported)
}

/// Puts the image whose copy finished on its message.
fn finish_attachment(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(attaching) = app.canvas.view.comments_panel.attaching.take() else {
        return;
    };
    match attaching.import.try_recv() {
        Ok(Ok(imported)) => {
            let command = attaching.target.attach(attaching.message, imported.id);
            let _ = app.dispatch(command);
        }
        Ok(Err(error)) => app.status = error,
        Err(TryRecvError::Empty) => {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            app.canvas.view.comments_panel.attaching = Some(attaching);
        }
        Err(TryRecvError::Disconnected) => app.status = "The image could not be attached".to_owned(),
    }
}

/// Reads the board's threads again if the board or the read marks changed since the list was made.
fn refresh(app: &FrankApp, state: &mut PanelState) {
    let reads = crate::resume::comment_reads(&app.dashboard_ui.resume);
    let marks_sum: u64 = reads.iter().map(|read| read.last_read.0).sum();
    let key = (app.current, app.doc_revision, reads.len(), marks_sum);
    if state.list.as_ref().is_some_and(|listed| listed.key == key) {
        return;
    }
    let threads = list_threads(
        &app.doc,
        app.current,
        &ThreadQuery {
            anchor: None,
            filter: ThreadFilter::All,
        },
        reads,
    );
    let visible = visible_indexes(&threads, state.tab);
    state.list = Some(Listed {
        key,
        threads,
        tab: state.tab,
        visible,
    });
    // A thread that is gone can't stay selected.
    state.selected = state.selected.filter(|selected| app.doc.item(*selected).is_some());
}

fn visible_indexes(threads: &[ThreadSummary], tab: Tab) -> Vec<usize> {
    let kept = |(_, thread): &(usize, &ThreadSummary)| tab.includes(thread);
    threads
        .iter()
        .enumerate()
        .filter(kept)
        .map(|(index, _)| index)
        .collect()
}

/// Opening a thread reads it: when the one selected card is a thread with messages the person hasn't read, the read
/// mark moves to its newest message. Cheap when nothing is selected, which is nearly always.
pub fn mark_selected_read(app: &mut FrankApp) {
    let Some(card) = app.sel.single() else { return };
    let Some(ItemKind::Comment(thread)) = app.doc.item(card).map(|item| &item.kind) else {
        return;
    };
    let reads: &[CommentRead] = crate::resume::comment_reads(&app.dashboard_ui.resume);
    if unread_count(thread, read_up_to(reads, app.current, card)) == 0 {
        return;
    }
    let read = CommentsRead {
        board: app.current,
        threads: vec![card],
    };
    if let Err(error) = crate::resume::mark_comments_read(app, &read) {
        app.status = error;
    }
}

#[cfg(test)]
mod tests;
