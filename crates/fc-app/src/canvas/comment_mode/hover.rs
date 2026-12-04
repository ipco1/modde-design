//! The hover preview (`Collab/CommentPreview`, K3): over a minimized pin, a compact dark card grows from the pin over
//! about 120 ms with the author, the time, the first lines of the message and how many replies there are. It takes
//! no focus and no clicks. Under reduced motion it appears at full size.

use super::look::{self, AVATAR_SIDE, PIN_SIDE};
use super::pins::pin_rect;
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Align2, Margin, Order, Pos2, Rect, pos2, vec2};
use fc_core::author::unix_ms_now;
use fc_core::kinds::comment::CommentThread;
use fc_core::{Id, ItemKind};

/// The preview's width, padding and gap between its rows (kit `Collab/CommentPreview`).
const WIDTH: f32 = 240.0;
const PADDING: i8 = 12;
const GAP: f32 = 8.0;
/// Space between the pin and the preview.
const PIN_GAP: f32 = 8.0;
/// Lines of the message shown.
const MAX_LINES: usize = 3;
/// How long the card takes to grow from the pin (seconds).
const GROW_SECONDS: f64 = 0.12;
/// Tall enough for any preview: the card grows sideways, its height is never the clip.
const CLIP_HEIGHT: f32 = 1_000.0;

/// Which pin the pointer is over and since when (seconds of egui's clock).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Hover {
    thread: Option<Id>,
    since: f64,
}

impl Hover {
    /// Notes the pin under the pointer this frame (`None` when it is over no pin). The clock restarts when the pin
    /// changes.
    pub fn observe(&mut self, thread: Option<Id>, now: f64) {
        if self.thread != thread {
            *self = Hover { thread, since: now };
        }
    }

    /// The pin under the pointer (the tests read it).
    #[cfg(test)]
    pub fn thread(&self) -> Option<Id> {
        self.thread
    }

    /// How far the card has grown, from 0 to 1, `now` seconds on the clock.
    fn growth(&self, now: f64, is_motion_reduced: bool) -> f32 {
        if is_motion_reduced {
            return 1.0;
        }
        (((now - self.since) / GROW_SECONDS) as f32).clamp(0.0, 1.0)
    }
}

/// Draws the preview of the hovered pin, unless that pin's popover is open.
pub(super) fn show(app: &FrankApp, ctx: &egui::Context, canvas: Rect) {
    let mode = &app.canvas.view.comment_mode;
    let Some(thread_id) = mode.hover.thread.filter(|thread| mode.opened_thread() != Some(*thread)) else { return };
    if mode.pin_drag.is_some() {
        return;
    }
    let Some(item) = app.doc.item(thread_id) else { return };
    let ItemKind::Comment(thread) = &item.kind else { return };
    let now = ctx.input(|input| input.time);
    let growth = mode.hover.growth(now, theme::prefers_reduced_motion(ctx));
    if growth < 1.0 {
        ctx.request_repaint();
    }
    let pin = pin_rect(app.canvas.cam.to_screen(canvas, item.transform.pos));
    let (at, pivot) = anchor(pin, ctx.content_rect());
    egui::Area::new(egui::Id::unique("fc-comment-preview"))
        .order(Order::Tooltip)
        .interactable(false)
        .pivot(pivot)
        .fixed_pos(at)
        .constrain(true)
        .show(ctx, |ui| {
            ui.set_opacity(growth);
            let width = PIN_SIDE + (WIDTH - PIN_SIDE) * growth;
            ui.set_clip_rect(ui.clip_rect().intersect(grown_clip(at, pivot, width)));
            card_frame().show(ui, |ui| {
                ui.set_width(WIDTH - 2.0 * f32::from(PADDING));
                content(app, ui, thread);
            });
        });
}

/// Where the preview hangs: right of the pin and level with its top, or left of it when there is no room.
fn anchor(pin: Rect, screen: Rect) -> (Pos2, Align2) {
    if pin.right() + PIN_GAP + WIDTH <= screen.right() {
        (pos2(pin.right() + PIN_GAP, pin.top()), Align2::LEFT_TOP)
    } else {
        (pos2(pin.left() - PIN_GAP, pin.top()), Align2::RIGHT_TOP)
    }
}

/// The part of the card that shows while it grows: `width` wide, from the side the pin is on.
fn grown_clip(at: Pos2, pivot: Align2, width: f32) -> Rect {
    if pivot == Align2::LEFT_TOP {
        Rect::from_min_size(at, vec2(width, CLIP_HEIGHT))
    } else {
        Rect::from_min_size(pos2(at.x - width, at.y), vec2(width, CLIP_HEIGHT))
    }
}

fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::overlay_bg())
        .stroke(egui::Stroke::new(1.0, theme::overlay_border()))
        .corner_radius(theme::RADIUS_XL)
        .shadow(egui::Shadow { offset: [0, 5], blur: 17, spread: 0, color: theme::overlay_shadow() })
        .inner_margin(Margin::same(PADDING))
}

fn content(app: &FrankApp, ui: &mut egui::Ui, thread: &CommentThread) {
    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
    let Some(first) = thread.messages.first() else {
        ui.label(
            egui::RichText::new("No messages yet")
                .font(theme::regular(theme::UI_SM))
                .color(theme::overlay_text_secondary()),
        );
        return;
    };
    let who = look::who(&app.ws.people, &first.posted.by);
    ui.horizontal(|ui| {
        let (disc, _) = ui.allocate_exact_size(egui::Vec2::splat(AVATAR_SIDE), egui::Sense::hover());
        look::paint_avatar(ui.painter(), disc.center(), AVATAR_SIDE, &who);
        ui.label(egui::RichText::new(&who.name).font(theme::semibold(theme::UI_SM)).color(theme::overlay_text()));
        let time = look::short_ago(first.posted.at_ms, unix_ms_now());
        ui.label(egui::RichText::new(time).font(theme::regular(theme::UI_XS)).color(theme::overlay_text_secondary()));
    });
    let text = fc_core::richtext::plain_text(&first.text);
    let width = ui.available_width();
    let mut job = super::mention::mention_job(&text, width, theme::regular(theme::UI_SM), theme::overlay_text());
    job.wrap.max_rows = MAX_LINES;
    job.wrap.break_anywhere = false;
    job.wrap.overflow_character = Some('…');
    ui.label(job);
    let replies = thread.messages.len().saturating_sub(1);
    if replies > 0 {
        let line = if replies == 1 { "1 reply".to_owned() } else { format!("{replies} replies") };
        ui.label(egui::RichText::new(line).font(theme::regular(theme::UI_XS)).color(theme::overlay_text_secondary()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_grows_over_about_a_tenth_of_a_second_and_not_at_all_under_reduced_motion() {
        let mut hover = Hover::default();
        hover.observe(Some(3), 10.0);
        assert_eq!(hover.growth(10.0, false), 0.0);
        assert!((hover.growth(10.06, false) - 0.5).abs() < 0.01);
        assert_eq!(hover.growth(10.5, false), 1.0);
        assert_eq!(hover.growth(10.0, true), 1.0, "reduced motion: full size at once");
    }

    #[test]
    fn the_clock_restarts_only_when_the_pin_under_the_pointer_changes() {
        let mut hover = Hover::default();
        hover.observe(Some(1), 5.0);
        hover.observe(Some(1), 9.0);
        assert_eq!(hover.since, 5.0);
        hover.observe(Some(2), 9.0);
        assert_eq!(hover.since, 9.0);
        hover.observe(None, 10.0);
        assert_eq!(hover.thread, None);
    }

    #[test]
    fn the_preview_flips_to_the_left_when_there_is_no_room_on_the_right() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        assert_eq!(anchor(pin_rect(pos2(100.0, 200.0)), screen).1, Align2::LEFT_TOP);
        assert_eq!(anchor(pin_rect(pos2(700.0, 200.0)), screen).1, Align2::RIGHT_TOP);
    }
}
