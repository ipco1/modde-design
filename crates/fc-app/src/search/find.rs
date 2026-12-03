//! Find in the board (DR12.2, Ctrl+F): a small bar at the top right of the canvas that searches only the open
//! board and steps through the matches one by one, moving the camera to each and ringing it (`mark.rs`). Enter or
//! the right arrow button goes to the next match, Shift+Enter or the left one to the previous, Escape closes.
//!
//! The matches are the `search` tool's with `board` set, so an agent finds the same cards. Stepping is view
//! feedback (UI-only); an agent moves the camera with `view_set`.
//!
//! ponytail: my layout (the v3 frame has no find bar); a bar like a browser's find, top right of the canvas.

use super::mark;
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui::{self, Align2, Key, RichText, vec2};
use fc_core::search::args::MAX_LIMIT;
use fc_core::search::{LastSeen, SearchArgs, SearchSort};
use fc_core::{BoardId, Id};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use crate::i18n::tr;

mod replace;

/// Where the bar sits: below the breadcrumb row, at the right edge (points).
/// From the canvas's top-right corner to the bar's (points).
const BAR_OFFSET: egui::Vec2 = vec2(-16.0, 16.0);
const FIELD_WIDTH: f32 = 200.0;
const TEXT_SIZE: f32 = theme::UI_MD;
/// The bar's row, as tall as its buttons.
const BAR_ROW_HEIGHT: f32 = theme::ICON_BUTTON_SIZE;

/// The find bar's state.
pub struct Find {
    pub(super) query: String,
    /// Focus the field on the next frame.
    wants_focus: bool,
    /// Matching items and where they were in `doc.items`, in reading order (top to bottom, left to right).
    matches: Vec<(Id, usize)>,
    current: usize,
    /// The query, board and revision the matches were found for.
    found_for: Option<(String, BoardId, u64)>,
    replace: replace::State,
    /// The query's words (folded) and the matching items, for marking the words inside the cards (highlight.rs).
    terms: Vec<String>,
    matched: Arc<HashSet<Id>>,
}

impl Find {
    fn new() -> Find {
        Find {
            query: String::new(),
            wants_focus: true,
            matches: Vec::new(),
            current: 0,
            found_for: None,
            replace: replace::State::default(),
            terms: Vec::new(),
            matched: Arc::default(),
        }
    }

    /// Every match on the open board, with its index in `doc.items` when found.
    pub(super) fn matches(&self) -> &[(Id, usize)] {
        &self.matches
    }

    /// The query's words, folded.
    pub(super) fn terms(&self) -> &[String] {
        &self.terms
    }

    /// The ids of the matching items.
    pub(super) fn matched(&self) -> Arc<HashSet<Id>> {
        self.matched.clone()
    }

    /// The match the camera is on.
    pub(super) fn current_item(&self) -> Option<Id> {
        self.matches.get(self.current).map(|(item, _)| *item)
    }
}

/// Ctrl+F: opens the bar (or focuses it again).
pub fn open(app: &mut FrankApp) {
    let find = app.search_ui.find.get_or_insert_with(Find::new);
    find.wants_focus = true;
}

/// The bar, while it is open.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    if app.dashboard_ui.is_open {
        return;
    }
    let Some(mut find) = app.search_ui.find.take() else { return };
    let is_design = crate::design::is_design_board(app);
    if !is_design && find.replace.is_open {
        find.replace.is_open = false;
        find.found_for = None;
    }
    if update_matches(app, &mut find) {
        find.current = 0;
        go_to_current(app, &find);
    }
    let mut step = Step::Stay;
    let mut is_closed = false;
    let mut replace = None;
    // Over the canvas's top-right corner, clear of the top bar and the right panel.
    let corner = app.canvas.rect.right_top() + BAR_OFFSET;
    let area = egui::Area::new(egui::Id::unique("fc-find-bar")).pivot(Align2::RIGHT_TOP).fixed_pos(corner);
    area.show(ctx, |ui| {
        let frame = if is_design {
            widgets::overlay::menu_style().apply(ui.style_mut());
            widgets::overlay::menu_frame()
        } else {
            widgets::popover_frame()
        };
        frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(BAR_ROW_HEIGHT);
                bar_contents(ui, &mut find, &mut step, &mut is_closed);
                if is_design && ui.selectable_label(find.replace.is_open, tr("Replace…")).clicked() {
                    find.replace.is_open = !find.replace.is_open;
                    find.found_for = None;
                }
            });
            if find.replace.is_open {
                replace = replace::controls(ui, &mut find, &mut is_closed);
            }
        });
    });
    step_to(app, &mut find, step);
    if let Some(action) = replace {
        // The text field can change in the same frame as the action.
        if update_matches(app, &mut find) {
            find.current = 0;
        }
        replace::apply(app, &mut find, action);
    }
    if !is_closed {
        app.search_ui.find = Some(find);
    }
}

/// Which way to move through the matches this frame.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Stay,
    Next,
    Previous,
}

/// A bar button, disabled when `is_enabled` is false.
fn icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str, is_enabled: bool) -> egui::Response {
    ui.add_enabled_ui(is_enabled, |ui| widgets::icon_button(ui, icon, IconButtonSize::Small, false, tooltip)).inner
}

fn bar_contents(ui: &mut egui::Ui, find: &mut Find, step: &mut Step, is_closed: &mut bool) {
    let field = widgets::Input::search(&mut find.query).hint("Find in this board").width(FIELD_WIDTH);
    let response = field.id_salt("fc-find-query").show(ui);
    if find.wants_focus {
        response.request_focus();
        find.wants_focus = false;
    }
    let pressed_enter = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    if pressed_enter {
        let is_shift = ui.input(|input| input.modifiers.shift);
        *step = if is_shift { Step::Previous } else { Step::Next };
        response.request_focus();
    }
    let has_escape = ui.input(|input| input.key_pressed(Key::Escape));
    if has_escape && (response.has_focus() || response.lost_focus()) {
        *is_closed = true;
    }
    ui.label(RichText::new(count_text(find)).font(theme::regular(TEXT_SIZE)).color(widgets::overlay::secondary_text(ui)));
    let has_matches = !find.matches.is_empty();
    if icon_button(ui, Icon::CaretLeft, "Previous match (Shift+Enter)", has_matches).clicked() {
        *step = Step::Previous;
    }
    if icon_button(ui, Icon::CaretRight, "Next match (Enter)", has_matches).clicked() {
        *step = Step::Next;
    }
    if icon_button(ui, Icon::X, "Close (Esc)", true).clicked() {
        *is_closed = true;
    }
}

/// "3 of 12", "No matches", or nothing before typing.
fn count_text(find: &Find) -> String {
    if find.query.is_empty() || (!find.replace.is_open && find.query.trim().is_empty()) {
        return String::new();
    }
    match find.matches.len() {
        0 => "No matches".to_owned(),
        count => format!("{} of {count}", find.current + 1),
    }
}

/// Finds the matches again when the query, the board or the board's content changed. Returns true when it did.
fn update_matches(app: &mut FrankApp, find: &mut Find) -> bool {
    let key = (find.query.clone(), app.current, app.doc_revision);
    if find.found_for.as_ref() == Some(&key) {
        return false;
    }
    let is_same_query = find.found_for.as_ref().is_some_and(|(query, board, _)| *query == key.0 && *board == key.1);
    let current = find.current_item();
    find.found_for = Some(key);
    find.matches = if find.replace.is_open {
        replace::matches(app, &find.query)
    } else if find.query.trim().is_empty() {
        Vec::new()
    } else {
        board_matches(app, &find.query)
    };
    find.terms = fc_core::search::query_terms(&find.query);
    find.matched = Arc::new(find.matches.iter().map(|(item, _)| *item).collect());
    find.current = find.current.min(find.matches.len().saturating_sub(1));
    // An edit on the board keeps the camera where it is; a new query jumps to its first match.
    if is_same_query {
        if let Some(index) = current.and_then(|item| find.matches.iter().position(|(found, _)| *found == item)) {
            find.current = index;
        }
        return false;
    }
    true
}

/// Items of the open board that match `query`, in reading order.
fn board_matches(app: &mut FrankApp, query: &str) -> Vec<(Id, usize)> {
    super::refresh_index(app);
    let args = SearchArgs {
        query: query.to_owned(),
        board: Some(app.current),
        sort: SearchSort::Relevance,
        limit: Some(MAX_LIMIT),
        ..Default::default()
    };
    let results = fc_core::search::run(&app.search_ui.index, &args, &LastSeen::default());
    let positions: HashMap<Id, usize> = app.doc.items.iter().enumerate().map(|(at, item)| (item.id, at)).collect();
    let top_left = |at: usize| {
        let bounds = app.doc.transform_at(&app.doc.items[at], app.time).aabb();
        (bounds.min.y, bounds.min.x)
    };
    let mut matches: Vec<((f32, f32), Id, usize)> = results
        .hits
        .iter()
        .filter_map(|hit| hit.item)
        .filter_map(|item| positions.get(&item).map(|at| (top_left(*at), item, *at)))
        .collect();
    matches.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    matches.into_iter().map(|(_, item, at)| (item, at)).collect()
}

pub(super) fn step_to(app: &mut FrankApp, find: &mut Find, step: Step) {
    let count = find.matches.len();
    if count == 0 || step == Step::Stay {
        return;
    }
    find.current = match step {
        Step::Next => (find.current + 1) % count,
        Step::Previous => (find.current + count - 1) % count,
        Step::Stay => find.current,
    };
    go_to_current(app, find);
}

/// Moves the camera to the current match.
fn go_to_current(app: &mut FrankApp, find: &Find) {
    let Some(&(item, at)) = find.matches.get(find.current) else { return };
    let Some(found) = app.doc.items.get(at).filter(|found| found.id == item) else { return };
    let bounds = app.doc.transform_at(found, app.time).aabb();
    mark::focus_camera(&mut app.canvas.cam, app.canvas.rect, bounds);
}
