//! The list behind the top bar's bell (I3.12): the notices of this run, newest first, each with a dot while the person
//! hasn't looked at it. A click on a row opens what the notice is about and marks it read; "Mark all as read" clears
//! the dots. The bell shows a dot while anything is unread. Opening or dismissing a notice on the corner card reads
//! it here too.
//!
//! The list is a dark popover under the bell (menus are dark like Figma's), or, in a compact window where the bell
//! lives in the "⋮" menu, under the top-right corner of the window.
//!
//! These are the local person's notices: agents' replies, mentions, resolved threads, assignments, finished turns and
//! task reminders. Other people's notices need accounts and a server (DR10.7).
// ponytail: the list lives for one run, like the corner notices; keeping it in `view-state.json` (so unread survives
// a restart) is the upgrade when people ask for it.

use super::{Notice, NoticeTarget, describe};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui::{self, Align2, Id, Order, Rect, RichText, Sense, Ui, pos2, vec2};
use fc_core::author::unix_ms_now;

/// Notices kept; the oldest go first.
const MAX_ENTRIES: usize = 100;
/// The list's width and the height its rows scroll in (screen points).
const LIST_WIDTH: f32 = 320.0;
const LIST_HEIGHT: f32 = 360.0;
/// A row: the unread dot, the notice's icon, then its kind and time, title and detail.
const ROW_HEIGHT: f32 = 56.0;
const ROW_PADDING: f32 = 8.0;
const UNREAD_DOT: f32 = 8.0;
const ICON_GAP: f32 = 8.0;
/// Space between the bell and the list under it.
const LIST_GAP: f32 = 4.0;
/// Where the list hangs from the window's top-right corner when the bar has no bell: under the 44 px bar.
const COMPACT_TOP: f32 = 52.0;
const COMPACT_MARGIN: f32 = 16.0;
/// The unread dot on the bell: its diameter and how far it sits in from the button's top-right corner.
const BADGE_DIAMETER: f32 = 8.0;
const BADGE_INSET: f32 = 8.0;

/// One notice of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub notice: Notice,
    /// When it arrived, ms since the Unix epoch.
    pub at_ms: u64,
    pub is_unread: bool,
}

/// The notices of this run and the state of the list that shows them.
#[derive(Default)]
pub struct History {
    /// Oldest first.
    entries: Vec<Entry>,
    /// The list is showing.
    is_open: bool,
    /// The egui pass the list was opened in: the click that opened it must not close it again as a "click elsewhere".
    opened_pass: u64,
    /// Where the bell is, so the list hangs under it. `None` while the bar has no bell (a compact window).
    bell: Option<Rect>,
}

impl History {
    /// Adds a notice, unread.
    pub fn push(&mut self, notice: Notice, at_ms: u64) {
        self.entries.push(Entry { notice, at_ms, is_unread: true });
        if self.entries.len() > MAX_ENTRIES {
            self.entries.remove(0);
        }
    }

    pub fn unread_count(&self) -> usize {
        self.entries.iter().filter(|entry| entry.is_unread).count()
    }

    /// The entries, oldest first.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn mark_all_read(&mut self) {
        for entry in &mut self.entries {
            entry.is_unread = false;
        }
    }

    /// Reads the newest unread entry that is `notice` (the corner card carries no id of its own).
    pub fn mark_matching_read(&mut self, notice: &Notice) {
        let found = self.entries.iter_mut().rev().find(|entry| entry.is_unread && entry.notice == *notice);
        if let Some(entry) = found {
            entry.is_unread = false;
        }
    }

    fn open(&mut self, ctx: &egui::Context) {
        self.is_open = true;
        self.opened_pass = ctx.cumulative_pass_nr();
    }
}

/// How many notices the person hasn't looked at (the "⋮" menu's row says it).
pub fn unread_count(app: &FrankApp) -> usize {
    app.reminders_ui.history.unread_count()
}

/// Shows the list under the window's top-right corner, for the compact bar's "⋮" menu.
pub fn open_list(app: &mut FrankApp, ctx: &egui::Context) {
    let history = &mut app.reminders_ui.history;
    history.bell = None;
    history.open(ctx);
}

/// The bell (`IconButton/32`) with a dot while something is unread; a click opens or closes the list.
pub fn bell(app: &mut FrankApp, ui: &mut Ui) {
    let history = &mut app.reminders_ui.history;
    let unread = history.unread_count();
    let tooltip = match unread {
        0 => "Notifications".to_owned(),
        1 => "Notifications · 1 unread".to_owned(),
        count => format!("Notifications · {count} unread"),
    };
    let response = widgets::icon_button(ui, Icon::Bell, IconButtonSize::Large, history.is_open, &tooltip);
    if unread > 0 {
        let center = response.rect.right_top() + vec2(-BADGE_INSET, BADGE_INSET);
        ui.painter().circle_filled(center, BADGE_DIAMETER * 0.5, theme::accent());
    }
    history.bell = Some(response.rect);
    if response.clicked() {
        if history.is_open {
            history.is_open = false;
        } else {
            history.open(ui.ctx());
        }
    }
}

/// What the person did in the list this frame.
enum Choice {
    Open { entry: usize },
    MarkAllRead,
}

/// Draws the list while it is open. Returns what a clicked row opens. Escape or a click outside closes the list.
pub(super) fn show_list(ctx: &egui::Context, history: &mut History) -> Option<NoticeTarget> {
    if !history.is_open {
        return None;
    }
    let now_ms = unix_ms_now();
    let anchor = match history.bell {
        Some(bell) => pos2(bell.right(), bell.bottom() + LIST_GAP),
        None => ctx.content_rect().right_top() + vec2(-COMPACT_MARGIN, COMPACT_TOP),
    };
    let mut choice = None;
    let area = egui::Area::new(Id::unique("fc-notification-list"))
        .order(Order::Foreground)
        .pivot(Align2::RIGHT_TOP)
        .fixed_pos(anchor)
        .constrain(true)
        .show(ctx, |ui| {
            widgets::overlay::menu_style().apply(ui.style_mut());
            widgets::overlay::menu_frame().show(ui, |ui| {
                ui.set_width(LIST_WIDTH);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                choice = contents(ui, history, now_ms);
            });
        });
    let is_opening_click = ctx.cumulative_pass_nr() == history.opened_pass;
    // A click on the bell toggles the list itself; it must not also count as a click outside it.
    let pointer = ctx.input(|input| input.pointer.interact_pos());
    let is_on_bell = history.bell.zip(pointer).is_some_and(|(bell, at)| bell.contains(at));
    let is_dismissed = ctx.input(|input| input.key_pressed(egui::Key::Escape))
        || (!is_opening_click && !is_on_bell && area.response.clicked_elsewhere());
    if is_dismissed {
        history.is_open = false;
    }
    match choice {
        Some(Choice::MarkAllRead) => {
            history.mark_all_read();
            None
        }
        Some(Choice::Open { entry }) => {
            let found = history.entries.get_mut(entry)?;
            found.is_unread = false;
            let target = found.notice.target;
            history.is_open = false;
            Some(target)
        }
        None => None,
    }
}

/// The list's title row and its rows, newest first.
fn contents(ui: &mut Ui, history: &History, now_ms: u64) -> Option<Choice> {
    let mut choice = None;
    ui.horizontal(|ui| {
        let title = RichText::new("Notifications").font(theme::medium(theme::UI_SM)).color(theme::overlay_text());
        ui.label(title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let has_unread = history.unread_count() > 0;
            let color = if has_unread { theme::overlay_text() } else { theme::overlay_text_disabled() };
            let label = RichText::new("Mark all as read").font(theme::regular(theme::UI_SM)).color(color);
            let button = ui.add_enabled(has_unread, egui::Label::new(label).sense(Sense::click()));
            if button.clicked() {
                choice = Some(Choice::MarkAllRead);
            }
        });
    });
    widgets::menu_separator(ui);
    let entries = history.entries();
    if entries.is_empty() {
        let text = "Reminders, agents' replies and mentions show up here.";
        ui.label(RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::overlay_text_secondary()));
        return choice;
    }
    let scroll = egui::ScrollArea::vertical().id_salt("fc-notification-rows").auto_shrink([false, true]);
    scroll.max_height(LIST_HEIGHT).show_rows(ui, ROW_HEIGHT, entries.len(), |ui, rows| {
        for position in rows {
            // Newest first: the first row is the last entry.
            let index = entries.len() - 1 - position;
            if row(ui, &entries[index], now_ms).clicked() {
                choice = Some(Choice::Open { entry: index });
            }
        }
    });
    choice
}

/// One row: the unread dot, the notice's icon, its kind and how long ago, its title and its detail.
fn row(ui: &mut Ui, entry: &Entry, now_ms: u64) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, theme::RADIUS_SM, theme::overlay_line());
    }
    let dot_center = pos2(rect.left() + ROW_PADDING + UNREAD_DOT * 0.5, rect.top() + ROW_PADDING + 8.0);
    if entry.is_unread {
        painter.circle_filled(dot_center, UNREAD_DOT * 0.5, theme::accent());
    }
    let (kind_label, detail, icon) = describe(&entry.notice);
    let icon_rect = Rect::from_min_size(
        pos2(rect.left() + ROW_PADDING + UNREAD_DOT + ICON_GAP, rect.top() + ROW_PADDING),
        vec2(theme::ICON_SIZE, theme::ICON_SIZE),
    );
    icons::paint(painter, icon_rect, icon, theme::overlay_text_secondary());
    let text_left = icon_rect.right() + ICON_GAP;
    let text_width = (rect.right() - ROW_PADDING - text_left).max(0.0);
    let when = crate::versions::ago(entry.at_ms, now_ms);
    let lines = [
        (format!("{kind_label} · {when}"), theme::regular(theme::UI_XS), theme::overlay_text_secondary(), 6.0),
        (entry.notice.title.clone(), theme::semibold(theme::UI_SM), theme::overlay_text(), 20.0),
        (detail.unwrap_or_default(), theme::regular(theme::UI_XS), theme::overlay_text_secondary(), 38.0),
    ];
    for (text, font, color, top) in lines {
        let galley = crate::projects::truncated(ui, &text, font, color, text_width);
        ui.painter().galley(pos2(text_left, rect.top() + top), galley, color);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reminders::NoticeKind;

    fn notice(title: &str) -> Notice {
        Notice {
            kind: NoticeKind::Replied { by: "kiro".into() },
            target: NoticeTarget::Item { board: 1, item: 2 },
            title: title.into(),
        }
    }

    #[test]
    fn a_new_notice_is_unread_until_it_is_read_or_everything_is() {
        let mut history = History::default();
        history.push(notice("one"), 10);
        history.push(notice("two"), 20);
        assert_eq!(history.unread_count(), 2);
        history.mark_matching_read(&notice("one"));
        assert_eq!(history.unread_count(), 1);
        assert!(history.entries()[1].is_unread, "only the one that matched is read");
        history.mark_all_read();
        assert_eq!(history.unread_count(), 0);
    }

    #[test]
    fn two_equal_notices_are_read_newest_first_one_at_a_time() {
        let mut history = History::default();
        history.push(notice("same"), 10);
        history.push(notice("same"), 20);
        history.mark_matching_read(&notice("same"));
        let unread: Vec<bool> = history.entries().iter().map(|entry| entry.is_unread).collect();
        assert_eq!(unread, [true, false]);
        history.mark_matching_read(&notice("other"));
        assert_eq!(history.unread_count(), 1, "a notice that isn't in the list changes nothing");
    }

    #[test]
    fn the_list_forgets_the_oldest_notices_past_its_limit() {
        let mut history = History::default();
        for number in 0..(MAX_ENTRIES + 3) {
            history.push(notice(&number.to_string()), number as u64);
        }
        assert_eq!(history.entries().len(), MAX_ENTRIES);
        assert_eq!(history.entries()[0].notice.title, "3");
    }

    /// Runs the list for a frame and returns what a click on its first row opens, with the list's state after it.
    fn first_row_target(history: &mut History) -> Option<NoticeTarget> {
        let ctx = egui::Context::default();
        let mut opened = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let ctx = ui.ctx().clone();
            opened = show_list(&ctx, history);
        });
        output.textures_delta.clear();
        opened
    }

    #[test]
    fn a_closed_list_draws_and_opens_nothing_and_an_open_one_without_a_click_opens_nothing_too() {
        let mut history = History::default();
        history.push(notice("one"), 10);
        assert_eq!(first_row_target(&mut history), None);
        history.is_open = true;
        assert_eq!(first_row_target(&mut history), None);
        assert_eq!(history.unread_count(), 1, "showing the list reads nothing");
    }
}
