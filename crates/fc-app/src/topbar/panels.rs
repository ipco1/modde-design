//! When the side panels go away and come back on their own: the hidden interface (D-13, Ctrl+\) and the compact
//! window (E-05).
//!
//! - Hiding the interface closes both panels and the top bar; showing it opens again the panels that were open.
//!   The Share modal closes with it, so nothing invisible keeps the canvas keys blocked.
//! - A window that becomes compact ([`theme::is_compact`]) closes the docked panels: there they open as sheets over
//!   the canvas from the top bar's toggles. A window that grows wide again opens the panels that were docked.
//!
//! Both remember panels the same way, and a panel opened meanwhile (an agent's `view_set`, a font card opening the
//! inspector) stays open. This is view state; the live `view_set` reaches it through `interface_hidden`.

use super::TopBarState;
use crate::app::FrankApp;

/// The panels that were open when they were put away, opened again when they come back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PutAway {
    had_projects: bool,
    had_inspector: bool,
}

impl PutAway {
    /// Remembers the open panels and closes them.
    fn take(app: &mut FrankApp) -> Self {
        let put_away = PutAway { had_projects: app.show_projects, had_inspector: app.show_inspector };
        app.show_projects = false;
        app.show_inspector = false;
        put_away
    }

    /// Opens the remembered panels again; open ones stay open.
    fn restore(self, app: &mut FrankApp) {
        app.show_projects |= self.had_projects;
        app.show_inspector |= self.had_inspector;
    }
}

/// Which side panels the person has open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenPanels {
    pub projects: bool,
    pub inspector: bool,
}

/// The panels the person has open, counting the ones the hidden interface or a compact window put away, which
/// come back with it: what the next run opens with (`resume`).
pub fn open_panels(app: &FrankApp) -> OpenPanels {
    let mut panels = OpenPanels { projects: app.show_projects, inspector: app.show_inspector };
    for put_away in [app.topbar_ui.hidden, app.topbar_ui.compact].into_iter().flatten() {
        panels.projects |= put_away.had_projects;
        panels.inspector |= put_away.had_inspector;
    }
    panels
}

/// Whether the interface is hidden (D-13). The shell skips the top bar while it is.
pub fn is_interface_hidden(app: &FrankApp) -> bool {
    app.topbar_ui.hidden.is_some()
}

/// Ctrl+\: hides the top bar and both panels, or brings them back.
pub fn toggle_interface(app: &mut FrankApp) {
    let is_hidden = is_interface_hidden(app);
    set_interface_hidden(app, !is_hidden);
}

/// Hides or shows the interface (the app menu, the restore pill, the live `view_set`'s `interface_hidden`).
pub fn set_interface_hidden(app: &mut FrankApp, is_hidden: bool) {
    match (is_hidden, app.topbar_ui.hidden) {
        (true, None) => {
            app.topbar_ui.hidden = Some(PutAway::take(app));
            app.topbar_ui.share.close();
        }
        (false, Some(put_away)) => {
            app.topbar_ui.hidden = None;
            put_away.restore(app);
        }
        (true, Some(_)) | (false, None) => {}
    }
}

/// Call once per frame with whether the window is compact (E-05): closes the docked panels when it becomes compact
/// and opens them again when it is wide again.
pub fn follow_window_width(app: &mut FrankApp, is_compact: bool) {
    match (is_compact, app.topbar_ui.compact) {
        (true, None) => app.topbar_ui.compact = Some(PutAway::take(app)),
        (false, Some(put_away)) => {
            app.topbar_ui.compact = None;
            put_away.restore(app);
        }
        (true, Some(_)) | (false, None) => {}
    }
}

impl TopBarState {
    /// Nothing hidden, nothing put away, Share closed.
    pub(super) fn new() -> Self {
        TopBarState { hidden: None, compact: None, share: super::share::ShareState::CLOSED, is_quit_requested: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> FrankApp {
        let dir = std::env::temp_dir().join(format!("fc-topbar-{name}-{}", std::process::id()));
        FrankApp::new(Some(dir))
    }

    #[test]
    fn hiding_the_interface_closes_both_panels_and_showing_it_reopens_the_ones_that_were_open() {
        let mut app = app("hide");
        app.show_projects = true;
        app.show_inspector = false;
        set_interface_hidden(&mut app, true);
        assert!(!app.show_projects && !app.show_inspector);
        assert!(is_interface_hidden(&app));
        set_interface_hidden(&mut app, false);
        assert!(app.show_projects, "the projects panel was open");
        assert!(!app.show_inspector, "the inspector was closed and stays closed");
        assert!(!is_interface_hidden(&app));
    }

    #[test]
    fn the_open_panels_count_the_ones_put_away_by_a_hidden_interface_or_a_compact_window() {
        let mut app = app("open-panels");
        app.show_projects = true;
        app.show_inspector = false;
        assert_eq!(open_panels(&app), OpenPanels { projects: true, inspector: false });
        set_interface_hidden(&mut app, true);
        assert_eq!(open_panels(&app), OpenPanels { projects: true, inspector: false }, "hidden, still the person's");
        set_interface_hidden(&mut app, false);
        follow_window_width(&mut app, true);
        assert!(!app.show_projects, "a compact window docks nothing");
        assert_eq!(open_panels(&app), OpenPanels { projects: true, inspector: false });
        app.show_inspector = true; // a sheet opened from the top bar
        assert_eq!(open_panels(&app), OpenPanels { projects: true, inspector: true });
    }

    #[test]
    fn hiding_twice_keeps_the_panels_of_the_first_time() {
        let mut app = app("hide-twice");
        app.show_projects = true;
        set_interface_hidden(&mut app, true);
        set_interface_hidden(&mut app, true);
        set_interface_hidden(&mut app, false);
        assert!(app.show_projects);
    }

    #[test]
    fn a_panel_opened_while_hidden_stays_open_when_the_interface_comes_back() {
        let mut app = app("hide-agent");
        app.show_projects = false;
        app.show_inspector = false;
        set_interface_hidden(&mut app, true);
        app.show_inspector = true; // an agent's view_set
        set_interface_hidden(&mut app, false);
        assert!(app.show_inspector);
        assert!(!app.show_projects);
    }

    #[test]
    fn hiding_the_interface_closes_the_share_modal_so_it_cannot_block_keys_unseen() {
        let mut app = app("hide-share");
        let mut share = std::mem::take(&mut app.topbar_ui.share);
        share.open(&app);
        app.topbar_ui.share = share;
        assert!(super::super::covers_canvas(&app));
        set_interface_hidden(&mut app, true);
        assert!(!super::super::covers_canvas(&app), "the modal closed with the interface");
    }

    #[test]
    fn a_compact_window_puts_the_docked_panels_away_and_a_wide_one_brings_them_back() {
        let mut app = app("compact");
        app.show_projects = true;
        app.show_inspector = true;
        follow_window_width(&mut app, true);
        assert!(!app.show_projects && !app.show_inspector, "compact starts with the sheets closed");
        app.show_projects = true; // the user opens the projects sheet
        follow_window_width(&mut app, true);
        assert!(app.show_projects, "a sheet opened while compact stays open");
        follow_window_width(&mut app, false);
        assert!(app.show_projects && app.show_inspector, "both docked panels are back");
    }
}
