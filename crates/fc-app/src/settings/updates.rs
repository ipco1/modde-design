//! Looks for a newer version of the app (Settings › General › Updates, About › Updates): one GET of the latest
//! GitHub release on a worker, its tag compared with this build's version. Nothing is downloaded; a newer version
//! offers its release page.
//!
//! When "Check for updates automatically" is on, the first frame starts one check; "Check now" starts another. At
//! most one check runs at a time. UI-only (MCP parity): the check reads the network for this computer and changes
//! no shared data; the preference itself is `prefs_set` `checks_for_updates`.

use eframe::egui;
use serde::Deserialize;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

/// The release GitHub marks as latest (`tag_name` like `v0.1.2`, `html_url` its page).
const LATEST_RELEASE_API: &str = "https://api.github.com/repos/ipco1/modde-design/releases/latest";
/// Every release, for "What's new".
pub const RELEASES_PAGE: &str = "https://github.com/ipco1/modde-design/releases";
/// A release answer is a few kilobytes; 256 KB leaves room for long notes.
const MAX_ANSWER_BYTES: u64 = 256 * 1024;
const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
/// This build's version (`Cargo.toml`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What the last check found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateStatus {
    #[default]
    NotChecked,
    Checking,
    Latest,
    /// A newer release: its version (without the `v`) and its page.
    Newer { version: String, page: String },
    /// The check failed; the reason is for the user.
    Failed(String),
}

#[derive(Default)]
pub struct UpdatesState {
    pub status: UpdateStatus,
    answer: Option<Receiver<UpdateStatus>>,
    has_checked_on_start: bool,
}

/// Starts the check on start (when the preference is on) and picks up a finished check. Call once per frame.
pub fn poll(state: &mut UpdatesState, ctx: &egui::Context) {
    if !state.has_checked_on_start {
        state.has_checked_on_start = true;
        // Tests never reach the network.
        if !cfg!(test) && crate::prefs::get().checks_for_updates {
            check_now(state, ctx);
        }
    }
    let Some(answer) = &state.answer else { return };
    match answer.try_recv() {
        Ok(status) => {
            state.status = status;
            state.answer = None;
        }
        Err(mpsc::TryRecvError::Empty) => {}
        Err(mpsc::TryRecvError::Disconnected) => {
            state.status = UpdateStatus::Failed("the check stopped".to_owned());
            state.answer = None;
        }
    }
}

/// Starts a check on a worker unless one is running.
pub fn check_now(state: &mut UpdatesState, ctx: &egui::Context) {
    if state.answer.is_some() {
        return;
    }
    let (sender, receiver) = mpsc::channel();
    let repaint = ctx.clone();
    let spawned = std::thread::Builder::new().name("fc-updates".to_owned()).spawn(move || {
        let status = fetch_status();
        // The receiver only goes away with the window; then nobody needs the answer.
        let _ = sender.send(status);
        repaint.request_repaint();
    });
    match spawned {
        Ok(_) => {
            state.status = UpdateStatus::Checking;
            state.answer = Some(receiver);
        }
        Err(error) => state.status = UpdateStatus::Failed(format!("could not start the check: {error}")),
    }
}

/// The description under the version row: what the last check found.
pub fn status_text(status: &UpdateStatus) -> String {
    match status {
        UpdateStatus::NotChecked => "Not checked yet.".to_owned(),
        UpdateStatus::Checking => "Checking…".to_owned(),
        UpdateStatus::Latest => "You have the latest version.".to_owned(),
        UpdateStatus::Newer { version, .. } => format!("Version {version} is out."),
        UpdateStatus::Failed(reason) => format!("Could not check: {reason}."),
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
}

fn fetch_status() -> UpdateStatus {
    let limits = fc_net::Limits { timeout: CHECK_TIMEOUT, max_bytes: MAX_ANSWER_BYTES, ..fc_net::Limits::default() };
    let fetched = match fc_net::fetch(LATEST_RELEASE_API, limits) {
        Ok(fetched) => fetched,
        // GitHub answers 404 while no release is published: this build is then the newest there is.
        Err(fc_net::FetchError::Status(404)) => return UpdateStatus::Latest,
        Err(error) => return UpdateStatus::Failed(error.to_string()),
    };
    let Ok(release) = serde_json::from_slice::<Release>(&fetched.body) else {
        return UpdateStatus::Failed("GitHub's answer was not a release".to_owned());
    };
    status_for(&release.tag_name, release.html_url, VERSION)
}

/// Compares the release's tag with `current`. A tag that isn't a version reads as no newer release.
fn status_for(tag: &str, page: String, current: &str) -> UpdateStatus {
    match (parse_version(tag), parse_version(current)) {
        (Some(released), Some(running)) if released > running => {
            let version = tag.trim().trim_start_matches('v').to_owned();
            UpdateStatus::Newer { version, page }
        }
        _ => UpdateStatus::Latest,
    }
}

/// `v1.2.3` or `1.2.3` (a `-beta` suffix is dropped) as numbers that compare in release order.
fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let text = text.trim().trim_start_matches('v');
    let core = text.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|part| part.parse::<u64>().ok());
    let major = parts.next()??;
    let minor = parts.next().unwrap_or(Some(0))?;
    let patch = parts.next().unwrap_or(Some(0))?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_higher_tag_is_newer_and_an_equal_or_lower_one_is_the_latest() {
        let page = || "https://example.com/r".to_owned();
        let newer = UpdateStatus::Newer { version: "0.2.0".to_owned(), page: page() };
        assert_eq!(status_for("v0.2.0", page(), "0.1.2"), newer);
        assert_eq!(status_for("v0.1.2", page(), "0.1.2"), UpdateStatus::Latest);
        assert_eq!(status_for("v0.1.10", page(), "0.1.9"), UpdateStatus::Newer {
            version: "0.1.10".to_owned(),
            page: page()
        });
        assert_eq!(status_for("v0.0.9", page(), "0.1.2"), UpdateStatus::Latest);
    }

    #[test]
    fn a_tag_that_is_not_a_version_never_offers_an_update() {
        for tag in ["", "latest", "v", "vé.1", "1.2.3.4", "v1..2", "nightly-2026"] {
            assert_eq!(status_for(tag, String::new(), "0.1.2"), UpdateStatus::Latest, "{tag:?}");
        }
        assert_eq!(parse_version("v1.2.3-beta.1"), Some((1, 2, 3)));
        assert_eq!(parse_version("2"), Some((2, 0, 0)));
    }
}
