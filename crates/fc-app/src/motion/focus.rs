//! Which Motion panel has the keyboard (MO27.1.3). Shortcuts come in three levels, and the most specific one that has
//! the focus wins: the app's (undo, the shortcut editor), the mode's (Motion's own map: playback, compositions) and a
//! panel's (the viewer's tools, the timeline's layers, properties and keys). A panel's shortcut fires only while its
//! panel has the focus, as in After Effects, where a panel shortcut overrides the app's while that panel is active.
//!
//! A click in a panel gives it the focus; `\` hands it between the viewer and the timeline. Before anything is
//! clicked nothing has the focus and every panel's shortcuts fire, so a fresh Motion screen answers its keys.
//!
//! The focus is view state (MO26: `view_set` `motion_focus` sets it). The panels' rects come from `shell`, which
//! notes each one as it draws it.

use super::MotionState;
use eframe::egui::{self, Pos2, Rect};
use fc_core::remote::MotionFocus;

/// The Motion panels a shortcut can belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MotionPanel {
    /// The viewer (the centre), with its toolbar and transport.
    Viewer,
    /// The timeline: layer list, time area and graph editor.
    Timeline,
    /// The browser of pages and frames, on the left.
    Browser,
    /// The render queue tab of the bottom panel.
    Queue,
}

impl MotionPanel {
    /// The panel's name in the shortcut list's scope ("Viewer").
    pub fn label(self) -> &'static str {
        match self {
            MotionPanel::Viewer => "Viewer",
            MotionPanel::Timeline => "Timeline",
            MotionPanel::Browser => "Browser",
            MotionPanel::Queue => "Render queue",
        }
    }

    pub fn from_focus(focus: MotionFocus) -> Option<Self> {
        match focus {
            MotionFocus::Viewer => Some(MotionPanel::Viewer),
            MotionFocus::Timeline => Some(MotionPanel::Timeline),
            MotionFocus::Browser => Some(MotionPanel::Browser),
            MotionFocus::Queue => Some(MotionPanel::Queue),
            MotionFocus::None => None,
        }
    }
}

/// The focus and where the panels are, as of the last frame.
#[derive(Clone, Debug, Default)]
pub struct PanelFocus {
    /// The panel clicked last, or set by `\` or `view_set`. `None` before the first click.
    focused: Option<MotionPanel>,
    viewer: Option<Rect>,
    timeline: Option<Rect>,
    browser: Option<Rect>,
}

impl PanelFocus {
    pub fn focused(&self) -> Option<MotionPanel> {
        self.focused
    }

    pub fn set(&mut self, panel: Option<MotionPanel>) {
        self.focused = panel;
    }

    /// Remembers where `panel` was drawn. The queue is the timeline's rect: it is a tab of the bottom panel, so
    /// [`PanelFocus::panel_at`] tells them apart with `is_queue_shown`.
    pub fn note_rect(&mut self, panel: MotionPanel, rect: Rect) {
        match panel {
            MotionPanel::Viewer => self.viewer = Some(rect),
            MotionPanel::Timeline | MotionPanel::Queue => self.timeline = Some(rect),
            MotionPanel::Browser => self.browser = Some(rect),
        }
    }

    /// The panel under `point`.
    pub fn panel_at(&self, point: Pos2, is_queue_shown: bool) -> Option<MotionPanel> {
        let contains = |rect: Option<Rect>| rect.is_some_and(|rect| rect.contains(point));
        if contains(self.timeline) {
            return Some(if is_queue_shown { MotionPanel::Queue } else { MotionPanel::Timeline });
        }
        if contains(self.viewer) {
            return Some(MotionPanel::Viewer);
        }
        contains(self.browser).then_some(MotionPanel::Browser)
    }

    /// `\`: the viewer's turn when the timeline has the focus, the timeline's otherwise (After Effects).
    pub fn toggle_viewer_timeline(&mut self) {
        self.focused =
            Some(if self.focused == Some(MotionPanel::Timeline) { MotionPanel::Viewer } else { MotionPanel::Timeline });
    }
}

/// Whether a shortcut that belongs to `panels` may fire with `focused` having the keyboard: with nothing focused,
/// always; else only when the focused panel is one of them.
pub fn allows(focused: Option<MotionPanel>, panels: &[MotionPanel]) -> bool {
    focused.is_none_or(|focused| panels.contains(&focused))
}

/// Moves the focus to the panel a click landed in. Call once per frame while Motion shows, before the shortcuts run.
pub fn follow_clicks(motion: &mut MotionState, ctx: &egui::Context) {
    let click = ctx.input(|input| input.pointer.any_pressed().then(|| input.pointer.interact_pos()).flatten());
    let Some(point) = click else { return };
    let is_queue_shown = motion.bottom_tab == super::BottomTab::RenderQueue;
    if let Some(panel) = motion.focus.panel_at(point, is_queue_shown) {
        motion.focus.set(Some(panel));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn focus_with_panels() -> PanelFocus {
        let mut focus = PanelFocus::default();
        focus.note_rect(MotionPanel::Browser, Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 500.0)));
        focus.note_rect(MotionPanel::Viewer, Rect::from_min_size(pos2(300.0, 0.0), vec2(500.0, 500.0)));
        focus.note_rect(MotionPanel::Timeline, Rect::from_min_size(pos2(0.0, 500.0), vec2(800.0, 300.0)));
        focus
    }

    #[test]
    fn nothing_is_focused_until_a_click_and_every_panel_may_fire() {
        assert!(allows(None, &[MotionPanel::Viewer]) && allows(None, &[MotionPanel::Timeline]));
    }

    #[test]
    fn a_panel_shortcut_fires_only_while_its_panel_is_focused() {
        let viewer = Some(MotionPanel::Viewer);
        assert!(allows(viewer, &[MotionPanel::Viewer]));
        assert!(!allows(viewer, &[MotionPanel::Timeline]));
        assert!(allows(viewer, &[MotionPanel::Timeline, MotionPanel::Viewer]));
    }

    #[test]
    fn the_point_picks_the_panel_and_the_queue_tab_is_the_bottom_panel() {
        let focus = focus_with_panels();
        assert_eq!(focus.panel_at(pos2(10.0, 10.0), false), Some(MotionPanel::Browser));
        assert_eq!(focus.panel_at(pos2(400.0, 10.0), false), Some(MotionPanel::Viewer));
        assert_eq!(focus.panel_at(pos2(400.0, 600.0), false), Some(MotionPanel::Timeline));
        assert_eq!(focus.panel_at(pos2(400.0, 600.0), true), Some(MotionPanel::Queue));
        assert_eq!(focus.panel_at(pos2(900.0, 900.0), false), None);
    }

    #[test]
    fn the_backslash_hands_the_focus_between_the_viewer_and_the_timeline() {
        let mut focus = PanelFocus::default();
        focus.toggle_viewer_timeline();
        assert_eq!(focus.focused(), Some(MotionPanel::Timeline));
        focus.toggle_viewer_timeline();
        assert_eq!(focus.focused(), Some(MotionPanel::Viewer));
        focus.set(Some(MotionPanel::Browser));
        focus.toggle_viewer_timeline();
        assert_eq!(focus.focused(), Some(MotionPanel::Timeline), "from the browser it goes to the timeline");
    }
}
