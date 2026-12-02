//! Settings › Notifications (pen `xK3Sb`): which notices show in the app, a sound, desktop notifications, email.
//!
//! MCP parity: every switch is a preference (`prefs_set`: `notifies_task_reminders`, `notifies_agent_finished`,
//! `notifies_comments`, `plays_notification_sound`, `shows_desktop_notifications`). "Send a test" is UI-only: it
//! checks this computer's notifications and changes no shared data. Email needs an account and a server, so its
//! row is disabled ("Sign in to get email.") and saves nothing.
//!
//! Where they take effect: `reminders.rs`, which shows every notice (task reminders and assignments, agent
//! finished, agents' comments), sends it to the desktop and plays the chime.

use super::rows;
use crate::app::FrankApp;
use crate::toast::{self, Toast};
use crate::widgets::{self, ButtonKind, ButtonSize, SelectOption};
use eframe::egui::{self, Response, Ui, vec2};
use fc_core::remote::PrefsSet;

/// The switch as the pen draws it in a row: 28 × 16 (`widgets::switch` keeps a 24 px tall hit target).
const SWITCH_WIDTH: f32 = 28.0;
const SWITCH_HEIGHT: f32 = 16.0;

/// Width of the email select (pen: 160 px).
const SELECT_WIDTH: f32 = 160.0;

/// What email would send, once there are accounts. The row is disabled, so nothing is picked or saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EmailDigest {
    DailySummary,
}

const EMAIL_DIGESTS: [SelectOption<'static, EmailDigest>; 1] =
    [SelectOption { value: EmailDigest::DailySummary, label: "Daily summary" }];

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let prefs = crate::prefs::get();
    let mut set = PrefsSet::default();

    rows::section_title(ui, "In the app");
    switch_row(ui, "Task reminders", "When a task you own is due.", prefs.notifies_task_reminders, |is_on| {
        set.notifies_task_reminders = Some(is_on);
    });
    let description = "When an agent ends a job it started from your request.";
    switch_row(ui, "Agent finished", description, prefs.notifies_agent_finished, |is_on| {
        set.notifies_agent_finished = Some(is_on);
    });
    let description = "When someone comments on your board or mentions you.";
    switch_row(ui, "Comments and mentions", description, prefs.notifies_comments, |is_on| {
        set.notifies_comments = Some(is_on);
    });
    switch_row(ui, "Play a sound", "", prefs.plays_notification_sound, |is_on| {
        set.plays_notification_sound = Some(is_on);
    });

    rows::section_title(ui, "On this computer");
    desktop_row(app, ui, prefs.shows_desktop_notifications, &mut set);

    rows::section_title(ui, "Email");
    ui.add_enabled_ui(false, |ui| {
        rows::row(ui, "Email me about mentions", "Sign in to get email.", |ui| {
            let mut digest = EmailDigest::DailySummary;
            widgets::select(ui, "fc-settings-email-digest", &mut digest, &EMAIL_DIGESTS, SELECT_WIDTH);
        });
    });
    super::apply(app, &set);
}

/// A row with a switch on the right; `on_change` gets the new value when the user flips it.
fn switch_row(ui: &mut Ui, label: &str, description: &str, is_on: bool, on_change: impl FnOnce(bool)) {
    let mut value = is_on;
    rows::row(ui, label, description, |ui| {
        if switch(ui, &mut value).changed() {
            on_change(value);
        }
    });
}

/// A row's switch: it takes the pen's 16 px of the row's height, and its 24 px hit target reaches into the row's
/// padding, so a row with a switch is as tall as the pen draws it (41 px without a description).
// ponytail: belongs in `rows.rs` next to `row`, for every section's switches (General, Appearance, Canvas too).
pub(super) fn switch(ui: &mut Ui, is_on: &mut bool) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(SWITCH_WIDTH, SWITCH_HEIGHT), egui::Sense::hover());
    let target = rect.expand2(vec2(0.0, (crate::theme::FIELD_HEIGHT - SWITCH_HEIGHT) / 2.0));
    let builder = egui::UiBuilder::new().max_rect(target).layout(egui::Layout::left_to_right(egui::Align::Center));
    let mut switch_ui = ui.new_child(builder);
    widgets::switch(&mut switch_ui, is_on, "")
}

/// Desktop notifications: the switch, and "Send a test" before it.
fn desktop_row(app: &mut FrankApp, ui: &mut Ui, is_on: bool, set: &mut PrefsSet) {
    let mut value = is_on;
    let description = "Show them even when the app is in the background.";
    rows::row(ui, "Desktop notifications", description, |ui| {
        if switch(ui, &mut value).changed() {
            set.shows_desktop_notifications = Some(value);
        }
        if widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, "Send a test").clicked() {
            let is_available = crate::reminders::send_test(app);
            // ponytail: the pen shows no feedback for the test; a toast says it went (or why nothing shows).
            let message = if is_available {
                "Sent a test notification."
            } else {
                "This computer doesn’t get desktop notifications from the app yet."
            };
            toast::push(ui.ctx(), Toast::info(message));
        }
    });
}

#[cfg(test)]
#[path = "notifications_tests.rs"]
mod tests;
