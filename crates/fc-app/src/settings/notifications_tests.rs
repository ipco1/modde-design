//! Settings › Notifications in a whole app frame: every switch writes its preference, Send a test answers, and
//! the email row stays disabled until there are accounts.

use super::super::agent::full_app::{AppHarness, SHARED_PREFERENCES};
use crate::settings::Section;
use fc_core::remote::PrefsSet;

fn lock() -> std::sync::MutexGuard<'static, ()> {
    SHARED_PREFERENCES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn reset_notification_prefs() {
    let set = PrefsSet {
        notifies_task_reminders: Some(true),
        notifies_agent_finished: Some(true),
        notifies_comments: Some(true),
        plays_notification_sound: Some(false),
        shows_desktop_notifications: Some(true),
        ..Default::default()
    };
    crate::prefs::apply_set(&set).expect("valid");
}

#[test]
fn the_page_shows_the_pens_rows_in_order() {
    let mut harness = AppHarness::open_at("notifications-rows", Section::Notifications);
    let texts: Vec<String> = harness.settle().into_iter().map(|text| text.text).collect();
    let wanted = [
        "In the app",
        "Task reminders",
        "When a task you own is due.",
        "Agent finished",
        "When an agent ends a job it started from your request.",
        "Comments and mentions",
        "When someone comments on your board or mentions you.",
        "Play a sound",
        "On this computer",
        "Desktop notifications",
        "Show them even when the app is in the background.",
        "Email",
        "Email me about mentions",
        "Sign in to get email.",
        "Daily summary",
    ];
    let mut last = 0;
    for label in wanted {
        let at = texts.iter().position(|text| text == label).unwrap_or_else(|| panic!("{label} in {texts:?}"));
        assert!(at >= last, "{label} comes in the pen's order");
        last = at;
    }
    let (send, switch_label) = (harness.find("Send a test"), harness.find("Desktop notifications"));
    assert!(send.rect.left() > switch_label.rect.right(), "Send a test sits on the right, before the switch");
}

#[test]
fn every_switch_writes_its_preference_and_never_reaches_the_board() {
    let _turn = lock();
    reset_notification_prefs();
    let mut harness = AppHarness::open_at("notifications-switches", Section::Notifications);
    harness.click_row_control("Task reminders");
    assert!(!crate::prefs::get().notifies_task_reminders);
    harness.click_row_control("Agent finished");
    assert!(!crate::prefs::get().notifies_agent_finished);
    harness.click_row_control("Comments and mentions");
    assert!(!crate::prefs::get().notifies_comments);
    harness.click_row_control("Play a sound");
    assert!(crate::prefs::get().plays_notification_sound);
    harness.click_row_control("Desktop notifications");
    assert!(!crate::prefs::get().shows_desktop_notifications);
    assert!(!harness.board_was_clicked());
    reset_notification_prefs();
}

#[test]
fn send_a_test_says_it_sent_one() {
    let mut harness = AppHarness::open_at("notifications-test", Section::Notifications);
    harness.click_text("Send a test");
    let wanted = if cfg!(target_os = "linux") {
        "Sent a test notification."
    } else {
        "This computer doesn’t get desktop notifications from the app yet."
    };
    assert!(harness.shows(wanted));
    assert!(harness.app.settings.is_open, "the toast doesn't close Settings");
}

#[test]
fn the_email_row_is_disabled_until_there_are_accounts() {
    let mut harness = AppHarness::open_at("notifications-email", Section::Notifications);
    let select = harness.find("Daily summary");
    harness.click(select.rect.center());
    let count = harness.settle().iter().filter(|text| text.text == "Daily summary").count();
    assert_eq!(count, 1, "no menu opened");
    assert_eq!(select.color, crate::theme::text_tertiary(), "the select reads as disabled");
    assert!(!harness.board_was_clicked());
}

#[test]
fn the_notification_preferences_patch_and_old_files_keep_the_defaults() {
    let mut prefs = crate::prefs::Prefs::default();
    assert!(prefs.notifies_task_reminders && prefs.notifies_agent_finished && prefs.notifies_comments);
    assert!(!prefs.plays_notification_sound && prefs.shows_desktop_notifications);
    let set = PrefsSet {
        notifies_task_reminders: Some(false),
        notifies_agent_finished: Some(false),
        notifies_comments: Some(false),
        plays_notification_sound: Some(true),
        shows_desktop_notifications: Some(false),
        ..Default::default()
    };
    assert_eq!(crate::prefs::check(&set), Ok(()));
    crate::prefs::patch(&mut prefs, &set);
    assert!(!prefs.notifies_task_reminders && !prefs.notifies_agent_finished && !prefs.notifies_comments);
    assert!(prefs.plays_notification_sound && !prefs.shows_desktop_notifications);
    let old: crate::prefs::Prefs = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
    assert!(old.notifies_task_reminders && !old.plays_notification_sound);
}
