//! Toasts (`Toast`: info, success, error; an optional action such as Undo or Retry, and a close button), shown at
//! the bottom of the canvas above the floating toolbar (inside the Settings window while it is open), on
//! `bg/tooltip` in both themes (E-03).
//!
//! Any module raises one with [`push`]; the frame loop draws them once per frame with [`show`], on a board and on
//! Home. While files import, a progress toast ("Importing · 3 of 30 files") sits at the foot of the stack: it has
//! no close button and leaves when the import ends. A toast's action
//! is named by a key the raising module picks; that module asks [`take_clicked`] each frame whether it was
//! pressed, so toasts never hold callbacks into the app. The queue lives in egui's memory (UI-only view state):
//! nothing here changes the model, and an action that does goes through the raising module's Command.
//!
//! Budget: at most [`MAX_TOASTS`] at once (the oldest goes first). Info and success leave after
//! [`TIMED_TOAST_SECS`]; errors stay until closed or acted on, so no failure goes unseen. While a timed toast is
//! up the frame loop is asked for one repaint when it expires, not one per frame.


use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets;
use eframe::egui::{self, Align2, Color32, Id, Rect, Sense, Ui, Vec2, pos2, vec2};
use std::time::Duration;

/// Toasts on screen at once; a new one pushes the oldest out.
pub const MAX_TOASTS: usize = 3;
/// How long an info or success toast stays (seconds).
pub const TIMED_TOAST_SECS: f64 = 5.0;
/// Space between the bottom of the canvas and the lowest toast: the floating toolbar (48 tall, 16 from the
/// bottom) and 12 above it.
const BOTTOM_OFFSET: f32 = 16.0 + 48.0 + 12.0;
/// Toast height, padding and gaps (`Toast`).
const TOAST_HEIGHT: f32 = 40.0;
const TOAST_PADDING_X: f32 = 12.0;
const TOAST_GAP: f32 = 8.0;
const TOAST_ICON_GAP: f32 = 8.0;
/// Widest a toast's message gets before it is cut with an ellipsis.
const MESSAGE_MAX_WIDTH: f32 = 420.0;
/// Height and padding of the action button inside a toast.
const ACTION_HEIGHT: f32 = 24.0;
const ACTION_PADDING_X: f32 = 8.0;

/// What a toast reports (`Toast/<kind>`): the icon and whether it leaves on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    /// A failure. Stays until the user closes it or presses its action (Retry).
    Error,
}

/// One toast. `action` is the button's label and the key [`take_clicked`] answers to.
#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub kind: ToastKind,
    pub message: String,
    pub action: Option<ToastAction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastAction {
    /// The button text: "Undo", "Retry".
    pub label: String,
    /// Names the action for [`take_clicked`]: `"import-retry"`. Unique per kind of action, not per toast.
    pub key: &'static str,
}

impl Toast {
    pub fn info(message: impl Into<String>) -> Self {
        Self { kind: ToastKind::Info, message: message.into(), action: None }
    }

    pub fn success(message: impl Into<String>) -> Self {
        Self { kind: ToastKind::Success, message: message.into(), action: None }
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self { kind: ToastKind::Error, message: message.into(), action: None }
    }

    /// Adds the action button (`"Retry"`, `"import-retry"`).
    pub fn with_action(mut self, label: impl Into<String>, key: &'static str) -> Self {
        self.action = Some(ToastAction { label: label.into(), key });
        self
    }
}

/// The queue and the actions pressed last frame, in egui's memory.
#[derive(Clone, Default)]
struct Toasts {
    shown: Vec<Shown>,
    clicked: Vec<&'static str>,
    next_id: u64,
}

#[derive(Clone)]
struct Shown {
    id: u64,
    toast: Toast,
    /// When it leaves (`ctx` time, seconds); `None` for errors.
    expires_at: Option<f64>,
}

fn memory_id() -> Id {
    Id::unique("fc-toasts")
}

/// Raises `toast`. A toast equal to one already up replaces it (a second "Could not upload" doesn't stack).
pub fn push(ctx: &egui::Context, toast: Toast) {
    let now = ctx.input(|input| input.time);
    let expires_at = match toast.kind {
        ToastKind::Info | ToastKind::Success => Some(now + TIMED_TOAST_SECS),
        ToastKind::Error => None,
    };
    ctx.data_mut(|data| {
        let toasts = data.get_temp_mut_or_default::<Toasts>(memory_id());
        toasts.shown.retain(|shown| shown.toast != toast);
        if toasts.shown.len() >= MAX_TOASTS {
            toasts.shown.remove(0);
        }
        let id = toasts.next_id;
        toasts.next_id += 1;
        toasts.shown.push(Shown { id, toast, expires_at });
    });
    ctx.request_repaint();
}

/// Whether the action named `key` was pressed since the last [`show`]. Asking takes it: the next call says no.
pub fn take_clicked(ctx: &egui::Context, key: &str) -> bool {
    ctx.data_mut(|data| {
        let toasts = data.get_temp_mut_or_default::<Toasts>(memory_id());
        let before = toasts.clicked.len();
        toasts.clicked.retain(|clicked| *clicked != key);
        toasts.clicked.len() != before
    })
}

/// Presses the action named `key`, as a click on its button would (tests of the modules that raise toasts).
#[cfg(test)]
pub(crate) fn press_for_test(ctx: &egui::Context, key: &'static str) {
    ctx.data_mut(|data| data.get_temp_mut_or_default::<Toasts>(memory_id()).clicked.push(key));
}

/// Where the lowest toast sits over `area` (the canvas, or the window on Home): its bottom centre, above the
/// floating toolbar.
pub fn board_anchor(area: Rect) -> egui::Pos2 {
    pos2(area.center().x, area.bottom() - BOTTOM_OFFSET)
}

/// Draws the toasts stacked up from `anchor` (the bottom centre of the lowest one; [`board_anchor`] on a board),
/// newest at the bottom, with the import's `progress` ("3 of 30 files") under them while files import. Call once
/// per frame, after everything else. Actions nobody took since the last call are dropped here.
pub fn show(ctx: &egui::Context, anchor: egui::Pos2, progress: Option<&str>) {
    let now = ctx.input(|input| input.time);
    let mut toasts: Toasts = ctx.data(|data| data.get_temp(memory_id())).unwrap_or_default();
    toasts.clicked.clear();
    toasts.shown.retain(|shown| shown.expires_at.is_none_or(|expires_at| expires_at > now));
    let mut bottom = anchor.y;
    if let Some(progress) = progress {
        progress_area(ctx, progress, pos2(anchor.x, bottom));
        bottom -= TOAST_HEIGHT + TOAST_GAP;
    }
    if toasts.shown.is_empty() {
        ctx.data_mut(|data| data.insert_temp(memory_id(), toasts));
        return;
    }
    let mut closed = Vec::new();
    for shown in toasts.shown.iter().rev() {
        let pressed = toast_area(ctx, shown, pos2(anchor.x, bottom));
        bottom -= TOAST_HEIGHT + TOAST_GAP;
        match pressed {
            Pressed::Nothing => {}
            Pressed::Close => closed.push(shown.id),
            Pressed::Action(key) => {
                toasts.clicked.push(key);
                closed.push(shown.id);
            }
        }
    }
    toasts.shown.retain(|shown| !closed.contains(&shown.id));
    if let Some(next_expiry) = toasts.shown.iter().filter_map(|shown| shown.expires_at).reduce(f64::min) {
        ctx.request_repaint_after(Duration::from_secs_f64((next_expiry - now).max(0.0)));
    }
    ctx.data_mut(|data| data.insert_temp(memory_id(), toasts));
}

/// What the user pressed on a toast this frame.
enum Pressed {
    Nothing,
    Close,
    Action(&'static str),
}

/// One toast in its own area, its bottom centre at `anchor`. Toasts sit on egui's tooltip layer, over every window:
/// a click inside a modal (Settings) raises the modal over the other foreground areas, and the toast must stay on
/// top of it and keep its buttons.
fn toast_area(ctx: &egui::Context, shown: &Shown, anchor: egui::Pos2) -> Pressed {
    let area = egui::Area::new(Id::unique(("fc-toast", shown.id)))
        .order(egui::Order::Tooltip)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(anchor)
        .interactable(true);
    area.show(ctx, |ui| toast_body(ui, &shown.toast)).inner
}

/// The import's progress as a toast without buttons, its bottom centre at `anchor`. Never cut: the text is short.
fn progress_area(ctx: &egui::Context, progress: &str, anchor: egui::Pos2) {
    let area = egui::Area::new(Id::unique("fc-toast-progress"))
        .order(egui::Order::Tooltip)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(anchor)
        .interactable(false);
    area.show(ctx, |ui| {
        let palette = theme::palette();
        toast_frame(palette).show(ui, |ui| {
            ui.set_height(TOAST_HEIGHT);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = TOAST_ICON_GAP;
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(theme::ICON_SIZE), Sense::hover());
                icons::paint(ui.painter(), icon_rect, Icon::UploadSimple, palette.text_on_tooltip_secondary);
                let title = egui::RichText::new(tr("Importing")).font(theme::medium(theme::UI_SM));
                ui.label(title.color(palette.text_on_tooltip));
                let detail = egui::RichText::new(progress).font(theme::regular(theme::UI_SM));
                ui.label(detail.color(palette.text_on_tooltip_secondary));
            });
        });
    });
}

/// A toast's surface: `bg/tooltip` (dark in both themes), `radius/lg`, `shadow/md`.
fn toast_frame(palette: &theme::Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(palette.bg_tooltip)
        .corner_radius(theme::RADIUS_LG)
        .shadow(theme::shadow_md())
        .inner_margin(egui::Margin::symmetric(TOAST_PADDING_X as i8, 0))
}

fn toast_body(ui: &mut Ui, toast: &Toast) -> Pressed {
    let palette = theme::palette();
    let mut pressed = Pressed::Nothing;
    toast_frame(palette).show(ui, |ui| {
        ui.set_height(TOAST_HEIGHT);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = TOAST_ICON_GAP;
            let (icon, icon_color) = kind_icon(toast.kind, palette);
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(theme::ICON_SIZE), Sense::hover());
            icons::paint(ui.painter(), icon_rect, icon, icon_color);
            let message = egui::RichText::new(tr(&toast.message))
                .font(theme::regular(theme::UI_SM))
                .color(palette.text_on_tooltip);
            ui.scope(|ui| {
                ui.set_max_width(MESSAGE_MAX_WIDTH);
                ui.add(egui::Label::new(message).truncate());
            });
            if let Some(action) = &toast.action
                && action_button(ui, tr(&action.label)).clicked()
            {
                pressed = Pressed::Action(action.key);
            }
            if close_button(ui).clicked() {
                pressed = Pressed::Close;
            }
        });
    });
    pressed
}

/// The icon of each kind. Success and error keep their state colour, lifted for the dark toast fill.
fn kind_icon(kind: ToastKind, palette: &theme::Palette) -> (Icon, Color32) {
    match kind {
        ToastKind::Info => (Icon::Info, palette.text_on_tooltip_secondary),
        ToastKind::Success => (Icon::CheckCircle, theme::DARK.success),
        ToastKind::Error => (Icon::WarningCircle, theme::DARK.danger),
    }
}

/// The toast's action (`Toast` action): white text on a faint white fill.
fn action_button(ui: &mut Ui, label: &str) -> egui::Response {
    let palette = theme::palette();
    let font = theme::medium(theme::UI_SM);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, palette.text_on_tooltip);
    let size = vec2(galley.size().x + ACTION_PADDING_X * 2.0, ACTION_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    // Hover doubles the faint fill (12% white to 24%).
    let hovered = palette.bg_tooltip_action.gamma_multiply(2.0);
    let fill = if response.hovered() { hovered } else { palette.bg_tooltip_action };
    ui.painter().rect_filled(rect, theme::RADIUS_SM, fill);
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_SM);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, palette.text_on_tooltip);
    response
}

/// The close cross, in the tooltip's secondary text colour (an `icon_button` would paint `icon/default`, which is
/// dark on light themes and vanishes on the dark toast).
fn close_button(ui: &mut Ui) -> egui::Response {
    let palette = theme::palette();
    let side = theme::ICON_BUTTON_SIZE;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tr("Close")));
    if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS_SM, palette.bg_tooltip_action);
    }
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_SM);
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE));
    icons::paint(ui.painter(), icon_rect, Icon::X, palette.text_on_tooltip_secondary);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, time: f64) {
        let input = egui::RawInput { time: Some(time), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| show(ui.ctx(), board_anchor(ui.max_rect()), None));
        output.textures_delta.clear(); // no renderer in tests
    }

    fn count(ctx: &egui::Context) -> usize {
        ctx.data(|data| data.get_temp::<Toasts>(memory_id())).map_or(0, |toasts| toasts.shown.len())
    }

    #[test]
    fn info_toasts_leave_on_their_own_and_errors_stay() {
        let ctx = egui::Context::default();
        frame(&ctx, 0.0);
        push(&ctx, Toast::info("Link copied"));
        push(&ctx, Toast::error("Could not upload the image").with_action("Retry", "test-retry"));
        frame(&ctx, 1.0);
        assert_eq!(count(&ctx), 2);
        frame(&ctx, TIMED_TOAST_SECS + 1.0);
        assert_eq!(count(&ctx), 1, "the info toast expired");
        frame(&ctx, 600.0);
        assert_eq!(count(&ctx), 1, "the error is still up");
    }

    #[test]
    fn the_queue_keeps_the_newest_and_an_equal_toast_replaces_the_old_one() {
        let ctx = egui::Context::default();
        frame(&ctx, 0.0);
        for index in 0..5 {
            push(&ctx, Toast::error(format!("Failure {index}")));
        }
        assert_eq!(count(&ctx), MAX_TOASTS);
        push(&ctx, Toast::error("Failure 4"));
        assert_eq!(count(&ctx), MAX_TOASTS, "the same failure doesn't stack");
        let toasts = ctx.data(|data| data.get_temp::<Toasts>(memory_id())).unwrap();
        assert_eq!(toasts.shown.last().unwrap().toast.message, "Failure 4");
    }

    #[test]
    fn the_import_progress_shows_without_any_toast_and_raises_none() {
        let ctx = egui::Context::default();
        let input = egui::RawInput { time: Some(0.0), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| show(ui.ctx(), board_anchor(ui.max_rect()), Some("3 of 30 files")));
        output.textures_delta.clear(); // no renderer in tests
        assert_eq!(count(&ctx), 0, "progress isn't a queued toast, it leaves when the import ends");
    }

    #[test]
    fn a_pressed_action_is_taken_once() {
        let ctx = egui::Context::default();
        ctx.data_mut(|data| data.get_temp_mut_or_default::<Toasts>(memory_id()).clicked.push("test-retry"));
        assert!(take_clicked(&ctx, "test-retry"));
        assert!(!take_clicked(&ctx, "test-retry"));
        assert!(!take_clicked(&ctx, "something-else"));
    }
}
