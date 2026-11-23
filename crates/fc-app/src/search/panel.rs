//! The search box (DR12.1, Ctrl+K): one field over every project, filter menus (kind, label, person, date,
//! project), the order, and the results with their board path, kind and a snippet with the matches marked. Empty,
//! it lists what the user opened lately (DR12.1.6). Pasting a search link (`fc://search?…`) runs that search, and
//! the link button copies the current one (DR12.1.5). Up and Down pick a result, Enter or a click opens it, Escape
//! or a click outside closes the box.
//!
//! ponytail: my layout (the v3 frame has no search screen): a command-palette box at the top of the window, in the
//! island style, the matches marked with the accent's soft fill.

use super::Facets;
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::projects::icon_button;
use crate::theme;
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{self, Align2, Key, Modifiers, Rect, RichText, Sense, vec2};
use fc_core::author::{Author, unix_ms_now};
use fc_core::search::link::from_link;
use fc_core::search::{LastSeen, PersonFilter, SearchArgs, SearchHit, SearchResults, SearchSort};
use fc_core::workspace::Workspace;

/// Distance from the top of the window (points).
const PANEL_TOP: f32 = 64.0;
const PANEL_WIDTH: f32 = 640.0;
const LIST_MAX_HEIGHT: f32 = 432.0;
const ROW_HEIGHT: f32 = 48.0;
const ROW_PADDING: f32 = 8.0;
const ROW_RADIUS: f32 = 6.0;
const FIELD_TEXT_SIZE: f32 = 15.0;
const SNIPPET_TEXT_SIZE: f32 = 13.0;
const META_TEXT_SIZE: f32 = 12.0;
const ICON_SIZE: f32 = 16.0;
/// Results the box lists; the list scrolls and only the visible rows are drawn.
const LIST_LIMIT: usize = 200;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// The search box's state.
pub struct Panel {
    pub(super) args: SearchArgs,
    /// Focus the field on the next frame.
    wants_focus: bool,
    results: SearchResults,
    /// What the results were found for; a change runs the search again.
    ran_for: Option<RunKey>,
    /// The row Up, Down and Enter act on.
    selected: usize,
    date: DateChoice,
}

/// The inputs of one search run.
#[derive(Clone, PartialEq)]
struct RunKey {
    args: SearchArgs,
    revision: u64,
    newest_recent_ms: Option<u64>,
}

/// The date menu's choices. A shared link's own range shows as "Custom range".
#[derive(Clone, Copy, PartialEq, Eq)]
enum DateChoice {
    Any,
    Day,
    Week,
    Month,
    Custom,
}

impl DateChoice {
    const MENU: [DateChoice; 4] = [DateChoice::Any, DateChoice::Day, DateChoice::Week, DateChoice::Month];

    fn label(self) -> &'static str {
        match self {
            DateChoice::Any => "Any time",
            DateChoice::Day => "Last 24 hours",
            DateChoice::Week => "Last 7 days",
            DateChoice::Month => "Last 30 days",
            DateChoice::Custom => "Custom range",
        }
    }

    fn days(self) -> Option<u64> {
        match self {
            DateChoice::Day => Some(1),
            DateChoice::Week => Some(7),
            DateChoice::Month => Some(30),
            DateChoice::Any | DateChoice::Custom => None,
        }
    }

    fn of(args: &SearchArgs) -> DateChoice {
        let has_range = args.changed_after_ms.is_some() || args.changed_before_ms.is_some();
        if has_range { DateChoice::Custom } else { DateChoice::Any }
    }
}

/// What the user did in the box this frame.
enum Action {
    Open(usize),
    Close,
    CopyLink,
}

impl Panel {
    pub fn new(args: SearchArgs) -> Panel {
        let date = DateChoice::of(&args);
        let args = SearchArgs { limit: Some(LIST_LIMIT), ..args };
        Panel { args, wants_focus: true, results: SearchResults::default(), ran_for: None, selected: 0, date }
    }

    pub fn focus(&mut self) {
        self.wants_focus = true;
    }
}

/// The box, while it is open.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut panel) = app.search_ui.panel.take() else { return };
    read_pasted_link(&mut panel);
    run_if_changed(app, &mut panel);
    let mut action = None;
    let window = egui::Window::new("Search")
        .id(egui::Id::unique("fc-search-panel"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, vec2(0.0, PANEL_TOP))
        .fixed_size(vec2(PANEL_WIDTH, 0.0))
        .frame(theme::island_frame());
    let shown = window.show(ctx, |ui| {
        let facets = &app.search_ui.facets;
        action = contents(ui, &mut panel, facets, &app.ws, app.current);
    });
    let was_clicked_outside = shown.is_some_and(|shown| shown.response.clicked_elsewhere());
    if was_clicked_outside {
        action = Some(Action::Close);
    }
    match action {
        Some(Action::Open(index)) => open(app, &panel, index),
        Some(Action::Close) => {}
        Some(Action::CopyLink) => {
            ctx.copy_text(panel.results.link.clone());
            app.status = "Search link copied".into();
            app.search_ui.panel = Some(panel);
        }
        None => app.search_ui.panel = Some(panel),
    }
}

/// A search link typed or pasted in the field becomes that search.
fn read_pasted_link(panel: &mut Panel) {
    if let Some(args) = from_link(&panel.args.query) {
        panel.date = DateChoice::of(&args);
        panel.args = SearchArgs { limit: Some(LIST_LIMIT), ..args };
    }
}

fn run_if_changed(app: &mut FrankApp, panel: &mut Panel) {
    let recent = crate::resume::recent(app);
    let key = RunKey {
        args: panel.args.clone(),
        revision: app.doc_revision,
        newest_recent_ms: recent.first().map(|entry| entry.at_ms),
    };
    if panel.ran_for.as_ref() == Some(&key) {
        return;
    }
    let is_new_query = panel.ran_for.as_ref().is_none_or(|ran| ran.args != key.args);
    let seen = LastSeen::from_recent(recent);
    super::refresh_index(app);
    panel.results = fc_core::search::run(&app.search_ui.index, &panel.args, &seen);
    panel.ran_for = Some(key);
    if is_new_query {
        panel.selected = 0;
    }
    panel.selected = panel.selected.min(panel.results.hits.len().saturating_sub(1));
}

fn contents(
    ui: &mut egui::Ui,
    panel: &mut Panel,
    facets: &Facets,
    ws: &Workspace,
    current: fc_core::BoardId,
) -> Option<Action> {
    let mut action = None;
    let moved = arrow_keys(ui, panel);
    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(vec2(ICON_SIZE, ICON_SIZE), Sense::hover());
        icons::paint(ui.painter(), icon_rect, Icon::MagnifyingGlass, theme::text_secondary());
        let field_width = ui.available_width() - 2.0 * 32.0;
        let field = egui::TextEdit::singleline(&mut panel.args.query)
            .hint_text(RichText::new("Search every board, card and document, or paste a search link").color(theme::text_secondary()))
            .font(theme::regular(FIELD_TEXT_SIZE))
            .frame(egui::Frame::NONE)
            .desired_width(field_width);
        let response = ui.add(field);
        if panel.wants_focus {
            response.request_focus();
            panel.wants_focus = false;
        }
        if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) && !panel.results.hits.is_empty() {
            action = Some(Action::Open(panel.selected));
        }
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            action = Some(Action::Close);
        }
        if icon_button(ui, Icon::Link, "Copy a link to this search", true).clicked() {
            action = Some(Action::CopyLink);
        }
        if icon_button(ui, Icon::X, "Close (Esc)", true).clicked() {
            action = Some(Action::Close);
        }
    });
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| filters(ui, panel, facets, ws, current));
    ui.add_space(8.0);
    ui.separator();
    ui.label(RichText::new(summary(panel)).font(theme::medium(META_TEXT_SIZE)).color(theme::text_secondary()));
    ui.add_space(4.0);
    if let Some(index) = result_list(ui, panel, moved) {
        action = Some(Action::Open(index));
    }
    action
}

/// Up and Down move the picked row (taken before the field sees them). Returns true when they did.
fn arrow_keys(ui: &mut egui::Ui, panel: &mut Panel) -> bool {
    let count = panel.results.hits.len();
    let (down, up) = ui.input_mut(|input| {
        (input.consume_key(Modifiers::NONE, Key::ArrowDown), input.consume_key(Modifiers::NONE, Key::ArrowUp))
    });
    if count == 0 {
        return false;
    }
    if down {
        panel.selected = (panel.selected + 1).min(count - 1);
    }
    if up {
        panel.selected = panel.selected.saturating_sub(1);
    }
    down || up
}

fn summary(panel: &Panel) -> String {
    let results = &panel.results;
    if results.is_recent {
        return if results.hits.is_empty() { "Type to search every project".into() } else { "Recent".into() };
    }
    match (results.hits.len(), results.total) {
        (0, _) => "No results".into(),
        (shown, total) if shown < total => format!("{shown} of {total} results"),
        (_, 1) => "1 result".into(),
        (_, total) => format!("{total} results"),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Filters

fn filters(ui: &mut egui::Ui, panel: &mut Panel, facets: &Facets, ws: &Workspace, current: fc_core::BoardId) {
    kind_menu(ui, &mut panel.args, facets);
    label_menu(ui, &mut panel.args, ws);
    person_menu(ui, &mut panel.args, facets, ws);
    date_menu(ui, panel);
    project_menu(ui, &mut panel.args, ws, current);
    sort_menu(ui, &mut panel.args);
}

fn kind_menu(ui: &mut egui::Ui, args: &mut SearchArgs, facets: &Facets) {
    let shown = match args.kinds.as_slice() {
        [] => "Any kind".to_owned(),
        [kind] => kind.clone(),
        several => format!("{} kinds", several.len()),
    };
    egui::ComboBox::from_id_salt("fc-search-kind").selected_text(shown).show_ui(ui, |ui| {
        if ui.selectable_label(args.kinds.is_empty(), "Any kind").clicked() {
            args.kinds.clear();
        }
        for kind in &facets.kinds {
            let is_on = args.kinds.len() == 1 && args.kinds[0].eq_ignore_ascii_case(kind);
            if ui.selectable_label(is_on, *kind).clicked() {
                args.kinds = vec![(*kind).to_owned()];
            }
        }
    });
}

fn label_menu(ui: &mut egui::Ui, args: &mut SearchArgs, ws: &Workspace) {
    let labels: Vec<&fc_core::project_info::Label> =
        ws.boards.values().filter_map(|board| board.project.as_ref()).flat_map(|info| &info.labels).collect();
    if labels.is_empty() {
        return;
    }
    let shown = match args.labels.as_slice() {
        [] => "Any label".to_owned(),
        [label] => labels.iter().find(|known| known.id == *label).map_or("Label".to_owned(), |known| known.name.clone()),
        several => format!("{} labels", several.len()),
    };
    egui::ComboBox::from_id_salt("fc-search-label").selected_text(shown).show_ui(ui, |ui| {
        if ui.selectable_label(args.labels.is_empty(), "Any label").clicked() {
            args.labels.clear();
        }
        for label in labels {
            if ui.selectable_label(args.labels == [label.id], &label.name).clicked() {
                args.labels = vec![label.id];
            }
        }
    });
}

fn person_menu(ui: &mut egui::Ui, args: &mut SearchArgs, facets: &Facets, ws: &Workspace) {
    let mut choices: Vec<(Option<PersonFilter>, String)> = vec![(None, "Anyone".to_owned())];
    choices.push((Some(PersonFilter::ChangedBy { author: Author::User }), "Changed by me".to_owned()));
    for client in &facets.agents {
        let author = Author::Agent { client: client.clone() };
        choices.push((Some(PersonFilter::ChangedBy { author }), format!("Changed by {client} (agent)")));
    }
    for person in &ws.people {
        let filter = PersonFilter::AssignedTo { person: person.id };
        choices.push((Some(filter), format!("Assigned to {}", person.name)));
    }
    let shown = choices.iter().find(|(filter, _)| *filter == args.person).map_or("Person", |(_, name)| name.as_str());
    egui::ComboBox::from_id_salt("fc-search-person").selected_text(shown.to_owned()).show_ui(ui, |ui| {
        for (filter, name) in &choices {
            if ui.selectable_label(*filter == args.person, name).clicked() {
                args.person = filter.clone();
            }
        }
    });
}

fn date_menu(ui: &mut egui::Ui, panel: &mut Panel) {
    egui::ComboBox::from_id_salt("fc-search-date").selected_text(panel.date.label()).show_ui(ui, |ui| {
        for choice in DateChoice::MENU {
            if ui.selectable_label(panel.date == choice, choice.label()).clicked() {
                panel.date = choice;
                // The range is fixed when picked, so the search doesn't change under the user every frame.
                let now_ms = unix_ms_now();
                panel.args.changed_after_ms = choice.days().map(|days| now_ms.saturating_sub(days * DAY_MS));
                panel.args.changed_before_ms = None;
            }
        }
    });
}

fn project_menu(ui: &mut egui::Ui, args: &mut SearchArgs, ws: &Workspace, current: fc_core::BoardId) {
    let project_name = |id: fc_core::BoardId| ws.board(id).map_or_else(|| format!("Project {id}"), |board| board.name.clone());
    let shown = match args.project {
        None => "All projects".to_owned(),
        Some(project) => project_name(project),
    };
    let this_project = ws.project_of(current);
    egui::ComboBox::from_id_salt("fc-search-project").selected_text(shown).show_ui(ui, |ui| {
        if ui.selectable_label(args.project.is_none(), "All projects").clicked() {
            args.project = None;
        }
        let this_label = format!("This project ({})", project_name(this_project));
        if ui.selectable_label(args.project == Some(this_project), this_label).clicked() {
            args.project = Some(this_project);
        }
        ui.separator();
        for project in ws.projects.iter().copied().filter(|project| *project != this_project) {
            if ui.selectable_label(args.project == Some(project), project_name(project)).clicked() {
                args.project = Some(project);
            }
        }
    });
}

fn sort_menu(ui: &mut egui::Ui, args: &mut SearchArgs) {
    let shown = format!("Sort: {}", args.sort.label());
    egui::ComboBox::from_id_salt("fc-search-sort").selected_text(shown).show_ui(ui, |ui| {
        for sort in SearchSort::ALL {
            ui.selectable_value(&mut args.sort, sort, sort.label());
        }
    });
}

// ---------------------------------------------------------------------------------------------------------------
// Results

/// The rows, only the visible ones drawn. Returns the row clicked.
fn result_list(ui: &mut egui::Ui, panel: &mut Panel, has_moved: bool) -> Option<usize> {
    let mut clicked = None;
    let hits = &panel.results.hits;
    let selected = panel.selected;
    // The window has no height of its own, so the list asks for the height of its rows (up to the maximum).
    let list_height = (hits.len() as f32 * ROW_HEIGHT).min(LIST_MAX_HEIGHT);
    let scroll = egui::ScrollArea::vertical().max_height(list_height).min_scrolled_height(list_height);
    scroll.auto_shrink([false, true]).show_rows(
        ui,
        ROW_HEIGHT,
        hits.len(),
        |ui, rows| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for index in rows {
                let response = result_row(ui, &hits[index], index == selected);
                if response.clicked() {
                    clicked = Some(index);
                }
                if has_moved && index == selected {
                    response.scroll_to_me(None);
                }
            }
        },
    );
    if let Some(index) = clicked {
        panel.selected = index;
    }
    clicked
}

fn result_row(ui: &mut egui::Ui, hit: &SearchHit, is_selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    if is_selected {
        ui.painter().rect_filled(rect, ROW_RADIUS, theme::bg_pressed());
    } else if response.hovered() {
        ui.painter().rect_filled(rect, ROW_RADIUS, theme::bg_hover());
    }
    let inner = rect.shrink(ROW_PADDING);
    let snippet = snippet_job(hit, inner.width());
    let snippet = ui.painter().layout_job(snippet);
    ui.painter().galley(inner.left_top(), snippet, theme::text_primary());
    let meta = meta_job(hit, inner.width());
    let meta = ui.painter().layout_job(meta);
    let meta_top = Rect::from_min_max(inner.left_bottom() - vec2(0.0, meta.size().y), inner.right_bottom());
    ui.painter().galley(meta_top.left_top(), meta, theme::text_secondary());
    response
}

/// The snippet on one line, its matches on the accent's soft fill.
fn snippet_job(hit: &SearchHit, width: f32) -> LayoutJob {
    let plain = TextFormat { font_id: theme::regular(SNIPPET_TEXT_SIZE), color: theme::text_primary(), ..Default::default() };
    let marked = TextFormat {
        font_id: theme::medium(SNIPPET_TEXT_SIZE),
        background: theme::accent_subtle(),
        ..plain.clone()
    };
    let mut job = LayoutJob::default();
    let text = hit.snippet.as_str();
    let mut at = 0;
    for highlight in &hit.highlights {
        let (start, end) = (highlight.start.min(text.len()), highlight.end.min(text.len()));
        if start < at || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            continue;
        }
        job.append(&text[at..start], 0.0, plain.clone());
        job.append(&text[start..end], 0.0, marked.clone());
        at = end;
    }
    job.append(&text[at..], 0.0, plain);
    job.wrap = TextWrapping::truncate_at_width(width);
    job
}

/// "Note · Manor › Cellar".
fn meta_job(hit: &SearchHit, width: f32) -> LayoutJob {
    let path: Vec<&str> = hit.path.iter().map(|crumb| crumb.name.as_str()).collect();
    let text = format!("{} · {}", hit.kind, path.join(" › "));
    // TEXT_2, not TEXT_3: the picked row's grey fill would take TEXT_3 under 4.5:1.
    let mut job = LayoutJob::simple_singleline(text, theme::regular(META_TEXT_SIZE), theme::text_secondary());
    job.wrap = TextWrapping::truncate_at_width(width);
    job
}

fn open(app: &mut FrankApp, panel: &Panel, index: usize) {
    let Some(hit) = panel.results.hits.get(index) else { return };
    let opens_page_editor = panel.results.is_recent && hit.item.is_some();
    super::open_result(app, hit.board, hit.item, opens_page_editor);
}
