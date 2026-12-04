//! The small drawing pieces the comment pins, preview, popover and panel share: the avatar disc, the dark icon
//! button (`Collab/CommentIconButton`), the short time label and who a message is from.

use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align2, Color32, Painter, Pos2, Rect, Response, Sense, Ui, Vec2};
use fc_core::Author;
use fc_core::ids::PersonId;
use fc_core::kinds::comment::author_name;
use fc_core::project_info::Person;

/// Side of a `Collab/CommentPin` on screen, at every zoom.
pub(super) const PIN_SIDE: f32 = 32.0;
/// Avatar disc inside a pin, a message and a row.
pub(super) const AVATAR_SIDE: f32 = 24.0;
/// Side of a `Collab/CommentIconButton` and of the icon inside it.
const ICON_BUTTON_SIDE: f32 = 24.0;
const ICON_SIDE: f32 = 16.0;
const MINUTE_MS: u64 = 60_000;
const HOUR_MS: u64 = 60 * MINUTE_MS;
const DAY_MS: u64 = 24 * HOUR_MS;
const WEEK_MS: u64 = 7 * DAY_MS;

/// Who wrote something: the name shown, the initials in their avatar and their colour.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Who {
    pub name: String,
    pub initial: String,
    pub color: Color32,
}

/// The name, initial and colour of `author`. An agent works for the local person, so it shares their colour.
pub(super) fn who(people: &[Person], author: &Author) -> Who {
    let name = author_name(author, people);
    let avatar = crate::widgets::person_avatar(people, PersonId::LOCAL, &name);
    // Two letters as the kit's avatars (`MA`), the one letter of a one-word name.
    Who { name, initial: avatar.initials, color: avatar.color }
}

/// A round avatar: `initial` in white on `color`.
pub(super) fn paint_avatar(painter: &Painter, center: Pos2, diameter: f32, who: &Who) {
    painter.circle_filled(center, diameter / 2.0, who.color);
    let font = theme::semibold(if diameter >= AVATAR_SIDE { theme::UI_XS } else { 10.0 });
    painter.text(center, Align2::CENTER_CENTER, &who.initial, font, theme::text_on_accent());
}

/// "now", "5m", "3h", "2d" or "3w": how long ago, as short as the kit's message line.
pub(super) fn short_ago(then_ms: u64, now_ms: u64) -> String {
    let age = now_ms.saturating_sub(then_ms);
    match age {
        age if age < MINUTE_MS => "now".to_owned(),
        age if age < HOUR_MS => format!("{}m", age / MINUTE_MS),
        age if age < DAY_MS => format!("{}h", age / HOUR_MS),
        age if age < WEEK_MS => format!("{}d", age / DAY_MS),
        age => format!("{}w", age / WEEK_MS),
    }
}

/// A 24 px icon button on the dark surface (`Collab/CommentIconButton`: default, hover, pressed, disabled).
/// `tooltip` names it; a disabled one still shows it.
pub(super) fn icon_button(ui: &mut Ui, icon: Icon, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(ICON_BUTTON_SIDE), Sense::click());
    let response = crate::widgets::TooltipExt::tooltip(response, tooltip);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tooltip));
    paint_icon_button(ui, rect, &response, icon);
    response
}

/// The fill and icon of an icon button, for one that has to lay itself out (a message's hover buttons).
pub(super) fn paint_icon_button(ui: &Ui, rect: Rect, response: &Response, icon: Icon) {
    let is_enabled = ui.is_enabled();
    let fill = match (is_enabled, response.is_pointer_button_down_on(), response.hovered()) {
        (false, _, _) => egui::Color32::TRANSPARENT,
        (true, true, _) => theme::overlay_pressed(),
        (true, false, true) => theme::overlay_hover(),
        (true, false, false) => egui::Color32::TRANSPARENT,
    };
    ui.painter().rect_filled(rect, theme::RADIUS_SM, fill);
    crate::widgets::focus_ring(ui, response, rect, theme::RADIUS_SM);
    let color = if is_enabled { theme::overlay_text() } else { theme::overlay_text_disabled() };
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(ICON_SIDE));
    icons::paint(ui.painter(), icon_rect, icon, color);
}

/// The icon button's side, for layouts that reserve room for one.
pub(super) fn icon_button_side() -> f32 {
    ICON_BUTTON_SIDE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_label_is_as_short_as_the_kits() {
        assert_eq!(short_ago(1_000, 1_000), "now");
        assert_eq!(short_ago(0, 5 * MINUTE_MS), "5m");
        assert_eq!(short_ago(0, 3 * HOUR_MS + 5), "3h");
        assert_eq!(short_ago(0, 2 * DAY_MS), "2d");
        assert_eq!(short_ago(0, 15 * DAY_MS), "2w");
        assert_eq!(short_ago(10, 5), "now", "a message from the future is not negative");
    }
}
