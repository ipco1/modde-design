//! The banner under the top bar (E-03 "offline"): a full-width warning strip with an icon, one line of text and an
//! optional text action on the right ("Retry now"). It stays while its condition lasts, unlike a toast.
//!
//! The frame loop shows it as a docked top panel right after the top bar, only while something calls for it, so
//! the canvas moves down by its height and nothing is covered. It is drawn in the pen's `highlight/yellow`, the
//! one place chrome takes a state colour, because the state is the message. UI-only: nothing here changes the model.
//!
//! Nothing shows it yet: the app has no offline signal (link previews fail one by one). The items that wait for it
//! carry an `expect(dead_code)`, so the compiler says so the day it is wired.


use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets;
use eframe::egui::{self, Align2, Rect, Sense, Ui, Vec2, pos2, vec2};

/// Banner height (E-03): one 12 px line with 12 px above and below.
pub const BANNER_HEIGHT: f32 = 36.0;
/// Text inset from the window's left and right edges.
const BANNER_PADDING_X: f32 = 16.0;
/// Gap between the icon and the text.
const BANNER_ICON_GAP: f32 = 8.0;

/// The offline banner's text. Projects are local files, so only link previews and maps wait for the network (the
/// pen's "changes sync when the network is back" would promise a sync the app doesn't have).
pub const OFFLINE_MESSAGE: &str =
    "You're offline. Keep working: changes are saved on this computer. Link previews and maps load when the network \
     is back.";

/// What a banner says.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(dead_code, reason = "no offline signal yet; `app.rs` shows the banner once `fc-net` reports one")]
pub struct Banner<'a> {
    pub icon: Icon,
    pub message: &'a str,
    /// The text action on the right ("Retry now"); empty for none.
    pub action: &'a str,
}

impl<'a> Banner<'a> {
    /// The offline banner (E-03): work goes on, only what needs the network waits.
    #[expect(dead_code, reason = "no offline signal yet; `app.rs` shows the banner once `fc-net` reports one")]
    pub fn offline(action: &'a str) -> Self {
        Banner { icon: Icon::WifiSlash, message: OFFLINE_MESSAGE, action }
    }
}

/// Shows `banner` as a top panel (call right after the top bar's panel). Returns whether its action was pressed.
#[expect(dead_code, reason = "no offline signal yet; `app.rs` shows the banner once `fc-net` reports one")]
pub fn show(ui: &mut Ui, banner: &Banner<'_>) -> bool {
    let frame = egui::Frame::new().fill(theme::palette().bg_banner_warning);
    egui::Panel::top("fc-banner")
        .exact_size(BANNER_HEIGHT)
        .resizable(false)
        .show_separator_line(false)
        .frame(frame)
        .show(ui, |ui| paint(ui, banner))
        .inner
}

/// The banner's content inside the panel; returns whether the action was pressed.
fn paint(ui: &mut Ui, banner: &Banner<'_>) -> bool {
    let rect = ui.max_rect();
    let palette = theme::palette();
    let icon_rect = Rect::from_min_size(
        pos2(rect.left() + BANNER_PADDING_X, rect.center().y - theme::ICON_SIZE / 2.0),
        Vec2::splat(theme::ICON_SIZE),
    );
    icons::paint(ui.painter(), icon_rect, banner.icon, palette.icon_banner_warning);
    let mut text_right = rect.right() - BANNER_PADDING_X;
    let mut is_pressed = false;
    if !banner.action.is_empty() {
        let font = theme::medium(theme::UI_SM);
        let galley = ui.painter().layout_no_wrap(banner.action.to_owned(), font, palette.text_primary);
        let action_rect = Rect::from_min_size(
            pos2(text_right - galley.size().x, rect.top()),
            vec2(galley.size().x, rect.height()),
        );
        let response = ui.interact(action_rect, ui.scope_id().with("fc-banner-action"), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), banner.action));
        let text_pos = pos2(action_rect.left(), rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(text_pos, galley, palette.text_primary);
        if response.hovered() {
            let underline_y = rect.center().y + theme::UI_SM / 2.0 + 1.0;
            let stroke = egui::Stroke::new(1.0, palette.text_primary);
            ui.painter().hline(action_rect.x_range(), underline_y, stroke);
        }
        widgets::focus_ring(ui, &response, action_rect, theme::RADIUS_SM);
        is_pressed = response.clicked();
        text_right = action_rect.left() - BANNER_PADDING_X;
    }
    let text_left = icon_rect.right() + BANNER_ICON_GAP;
    let clip = Rect::from_x_y_ranges(text_left..=text_right, rect.y_range());
    let text_pos = pos2(text_left, rect.center().y);
    ui.painter().with_clip_rect(clip).text(
        text_pos,
        Align2::LEFT_CENTER,
        banner.message,
        theme::regular(theme::UI_SM),
        palette.text_primary,
    );
    is_pressed
}
