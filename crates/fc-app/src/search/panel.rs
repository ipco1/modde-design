//! The search box (DR12.1, Ctrl+K; pen D-12 over a board, H-06 under Home's search field): one field over every
//! project, the type filter (all, notes, images, colours, tasks), the scope (every project, this project, this
//! board), more filters behind the funnel (kind, label, person, date, order), and the results grouped with their
//! board path and the matches marked (`results.rs`). Empty, it lists what the user opened lately (DR12.1.6).
//! Pasting a search link (`fc://search?…`) runs that search, and the link button copies the current one
//! (DR12.1.5). Up and Down pick a result, Enter or a click opens it, Escape or a click outside closes the box.

use super::Facets;
use super::results::{self, Arranged, COLOUR_KINDS, IMAGE_KINDS, ListPaint, NOTE_KINDS, TASK_KINDS};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::media::MediaCache;
use crate::theme;
use crate::widgets::{self, IconButtonSize, MenuRowKind, Segment, SegmentContent};
use eframe::egui::{self, Align, Align2, Key, Layout, Modifiers, Rect, RichText, Sense, UiBuilder, Vec2, vec2};
use fc_core::author::{Author, unix_ms_now};
use fc_core::search::link::from_link;
use fc_core::search::{LastSeen, PersonFilter, SearchArgs, SearchResults, SearchSort};
use fc_core::workspace::Workspace;
use fc_core::BoardId;
use crate::i18n::tr;

/// Distance from the window's top on the board screen (pen D-12: 96 with the 44 px top bar above).
const PANEL_TOP: f32 = 52.0;
/// Width on the board screen (pen D-12: 640), and at least this under Home's field.
const PANEL_WIDTH: f32 = 640.0;
const HOME_PANEL_MIN_WIDTH: f32 = 560.0;
/// The frame's padding (`popover_frame`): the box sits that much outside Home's field so the fields line up.
const FRAME_PADDING: f32 = 12.0;
const FIELD_HEIGHT: f32 = 32.0;
const SCOPE_WIDTH: f32 = 200.0;
const FILTER_WIDTH: f32 = 148.0;
const ROW_GAP: f32 = 8.0;
/// Results the box lists; the list scrolls and only the visible rows are painted.
const LIST_LIMIT: usize = 200;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// The search box's state.
pub struct Panel {
    pub(super) args: SearchArgs,
    /// Focus the field on the next frame.
    wants_focus: bool,
    results: SearchResults,
    /// The results grouped and with their tiles, worked out with each run.
    arranged: Arranged,
    /// What the results were found for; a change runs the search again.
    ran_for: Option<RunKey>,
    /// The row Up, Down and Enter act on, as a position in `arranged.order`.
    selected: usize,
    date: DateChoice,
    /// The funnel's row of filters is open.
    shows_filters: bool,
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

/// The type filter's tabs. `Mixed` stands for a kind list no tab has (picked in the kind menu or from a link).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TypeTab {
    All,
    Notes,
    Images,
    Colours,
    Tasks,
    Mixed,
}

impl TypeTab {
    fn kinds(self) -> &'static [&'static str] {
        match self {
            TypeTab::All | TypeTab::Mixed => &[],
            TypeTab::Notes => NOTE_KINDS,
            TypeTab::Images => IMAGE_KINDS,
            TypeTab::Colours => COLOUR_KINDS,
            TypeTab::Tasks => TASK_KINDS,
        }
    }

    /// The tab whose kinds are exactly `kinds` (case doesn't matter, nor the order).
    fn of(kinds: &[String]) -> TypeTab {
        if kinds.is_empty() {
            return TypeTab::All;
        }
        let tabs = [TypeTab::Notes, TypeTab::Images, TypeTab::Colours, TypeTab::Tasks];
        let is_same = |tab: TypeTab| {
            tab.kinds().len() == kinds.len()
                && kinds.iter().all(|kind| tab.kinds().iter().any(|known| known.eq_ignore_ascii_case(kind)))
        };
        tabs.into_iter().find(|tab| is_same(*tab)).unwrap_or(TypeTab::Mixed)
    }
}

/// Where the box searches (pen D-12's scope menu).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    Everywhere,
    Project(BoardId),
    Board(BoardId),
}

impl Scope {
    fn of(args: &SearchArgs) -> Scope {
        match (args.board, args.project) {
            (Some(board), _) => Scope::Board(board),
            (None, Some(project)) => Scope::Project(project),
            (None, None) => Scope::Everywhere,
        }
    }

    fn set(self, args: &mut SearchArgs) {
        match self {
            Scope::Everywhere => {
                args.board = None;
                args.project = None;
            }
            Scope::Project(project) => {
                args.board = None;
                args.project = Some(project);
            }
            Scope::Board(board) => {
                args.board = Some(board);
                args.project = None;
            }
        }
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
        Panel {
            args,
            wants_focus: true,
            results: SearchResults::default(),
            arranged: Arranged::default(),
            ran_for: None,
            selected: 0,
            date,
            shows_filters: false,
        }
    }

    pub fn focus(&mut self) {
        self.wants_focus = true;
    }
}

/// Where the box goes: under the window's top on the board screen, or over Home's search field.
struct Placement {
    area: egui::Area,
    width: f32,
    is_over_home: bool,
}

fn placement(app: &FrankApp) -> Placement {
    let id = egui::Id::unique("fc-search-panel");
    let area = egui::Modal::default_area(id);
    if app.dashboard_ui.is_open
        && let Some(field) = app.search_ui.home_field
    {
        let width = field.width().max(HOME_PANEL_MIN_WIDTH);
        let left = field.center().x - width / 2.0 - FRAME_PADDING;
        let top = field.top() - FRAME_PADDING;
        let area = area.anchor(Align2::LEFT_TOP, vec2(left, top));
        return Placement { area, width, is_over_home: true };
    }
    let area = area.anchor(Align2::CENTER_TOP, vec2(0.0, theme::TOPBAR_HEIGHT + PANEL_TOP));
    Placement { area, width: PANEL_WIDTH, is_over_home: false }
}

/// The box, while it is open.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut panel) = app.search_ui.panel.take() else { return };
    read_pasted_link(&mut panel);
    run_if_changed(app, &mut panel);
    let placement = placement(app);
    // Over a board the box dims it (D-12); over Home it drops from the field like a menu (H-06).
    let backdrop = if placement.is_over_home { egui::Color32::TRANSPARENT } else { theme::overlay_scrim() };
    let modal = egui::Modal::new(egui::Id::unique("fc-search-panel"))
        .area(placement.area)
        .frame(widgets::popover_frame())
        .backdrop_color(backdrop);
    let context = Context { facets: &app.search_ui.facets, ws: &app.ws, current: app.current };
    let media = &mut app.media;
    let shown = modal.show(ctx, |ui| {
        ui.set_width(placement.width);
        contents(ui, &mut panel, &context, media)
    });
    let should_close = shown.should_close();
    let mut action = shown.inner;
    if should_close {
        action = Some(Action::Close);
    }
    match action {
        Some(Action::Open(position)) => open(app, &panel, position),
        Some(Action::Close) => {}
        Some(Action::CopyLink) => {
            ctx.copy_text(panel.results.link.clone());
            app.status = "Search link copied".into();
            app.search_ui.panel = Some(panel);
        }
        None => app.search_ui.panel = Some(panel),
    }
}

/// What the box reads besides its own state.
struct Context<'a> {
    facets: &'a Facets,
    ws: &'a Workspace,
    current: BoardId,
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
    panel.arranged = results::arrange(&panel.results, &app.ws, (app.current, &app.doc));
    panel.ran_for = Some(key);
    if is_new_query {
        panel.selected = 0;
    }
    panel.selected = panel.selected.min(panel.arranged.order.len().saturating_sub(1));
}

fn contents(ui: &mut egui::Ui, panel: &mut Panel, context: &Context<'_>, media: &mut MediaCache) -> Option<Action> {
    let mut action = None;
    ui.spacing_mut().item_spacing = vec2(ROW_GAP, 0.0);
    let has_moved = arrow_keys(ui, panel);
    if let Some(field_action) = field_row(ui, panel) {
        action = Some(field_action);
    }
    ui.add_space(ROW_GAP);
    type_and_scope_row(ui, panel, context);
    if panel.shows_filters {
        ui.add_space(ROW_GAP);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(ROW_GAP, ROW_GAP);
            filters(ui, panel, context);
        });
    }
    ui.add_space(4.0);
    let paint = ListPaint {
        hits: &panel.results.hits,
        arranged: &panel.arranged,
        selected: panel.selected,
        has_moved,
        media,
    };
    if panel.results.hits.is_empty() {
        empty_line(ui, panel);
    } else if let Some(position) = results::show(ui, paint) {
        panel.selected = position;
        action = Some(Action::Open(position));
    }
    footer(ui, panel);
    action
}

/// The magnifying glass, the field, then "Esc", the link button and the filters toggle.
fn field_row(ui: &mut egui::Ui, panel: &mut Panel) -> Option<Action> {
    let mut action = None;
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), FIELD_HEIGHT), Sense::hover());
    let mut right = ui.new_child(UiBuilder::new().max_rect(row).layout(Layout::right_to_left(Align::Center)));
    right.spacing_mut().item_spacing.x = 4.0;
    let filters_tip = if panel.shows_filters { "Hide filters" } else { "More filters" };
    if widgets::icon_button(&mut right, Icon::FunnelSimple, IconButtonSize::Small, panel.shows_filters, filters_tip)
        .clicked()
    {
        panel.shows_filters = !panel.shows_filters;
    }
    let link_tip = "Copy a link to this search";
    if widgets::icon_button(&mut right, Icon::Link, IconButtonSize::Small, false, link_tip).clicked() {
        action = Some(Action::CopyLink);
    }
    right.add_space(4.0);
    // ponytail: the pen shows the Esc key where the box had a Close button; a click outside the box closes it too.
    // Bring the button back if mouse users look for it.
    widgets::shortcut_keys(&mut right, "Esc");
    let field_right = right.min_rect().left() - ROW_GAP;
    let icon_rect = Rect::from_min_size(
        egui::pos2(row.left() + 4.0, row.center().y - theme::ICON_SIZE_LG / 2.0),
        Vec2::splat(theme::ICON_SIZE_LG),
    );
    icons::paint(ui.painter(), icon_rect, Icon::MagnifyingGlass, theme::icon_secondary());
    let field_left = icon_rect.right() + ROW_GAP;
    let field_rect = Rect::from_min_max(egui::pos2(field_left, row.top()), egui::pos2(field_right, row.bottom()));
    let hint = RichText::new(tr("Search every board, card and document, or paste a search link"))
        .color(theme::text_secondary());
    let field = egui::TextEdit::singleline(&mut panel.args.query)
        .hint_text(hint)
        .font(theme::regular(theme::UI_LG))
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .align(Align2::LEFT_CENTER)
        .desired_width(field_rect.width());
    let response = ui.place(field_rect, field);
    if panel.wants_focus {
        response.request_focus();
        panel.wants_focus = false;
    }
    let has_results = !panel.arranged.order.is_empty();
    if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) && has_results {
        action = Some(Action::Open(panel.selected));
    }
    if ui.input(|input| input.key_pressed(Key::Escape)) {
        action = Some(Action::Close);
    }
    action
}

/// Up and Down move the picked row (taken before the field sees them). Returns true when they did.
fn arrow_keys(ui: &mut egui::Ui, panel: &mut Panel) -> bool {
    let count = panel.arranged.order.len();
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

/// The type tabs on the left (pen D-12: Todo · Notas · Imágenes · Colores, plus tasks), the scope on the right.
fn type_and_scope_row(ui: &mut egui::Ui, panel: &mut Panel, context: &Context<'_>) {
    ui.horizontal(|ui| {
        let mut tab = TypeTab::of(&panel.args.kinds);
        let segments = [
            Segment::new(TypeTab::All, SegmentContent::Text("All")),
            Segment::new(TypeTab::Notes, SegmentContent::Text("Notes")),
            Segment::new(TypeTab::Images, SegmentContent::Text("Images")),
            Segment::new(TypeTab::Colours, SegmentContent::Text("Colours")),
            Segment::new(TypeTab::Tasks, SegmentContent::Text("Tasks")),
        ];
        if widgets::segmented(ui, &mut tab, &segments).changed() {
            panel.args.kinds = tab.kinds().iter().map(|kind| (*kind).to_owned()).collect();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| scope_menu(ui, &mut panel.args, context));
    });
}

fn scope_menu(ui: &mut egui::Ui, args: &mut SearchArgs, context: &Context<'_>) {
    let ws = context.ws;
    let name_of = |board: BoardId| ws.board(board).map_or_else(|| format!("Board {board}"), |found| found.name.clone());
    let this_project = ws.project_of(context.current);
    let scope = Scope::of(args);
    let label = match scope {
        Scope::Everywhere => "Every project".to_owned(),
        Scope::Project(project) if project == this_project => "This project".to_owned(),
        Scope::Project(project) => name_of(project),
        Scope::Board(board) if board == context.current => "This board".to_owned(),
        Scope::Board(board) => name_of(board),
    };
    let mut picked = None;
    widgets::select_menu(ui, "fc-search-scope", &label, SCOPE_WIDTH, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let mut choice = |ui: &mut egui::Ui, value: Scope, label: &str| {
            let kind = if scope == value { MenuRowKind::Checked } else { MenuRowKind::Default };
            if widgets::menu_row(ui, kind, None, label, "").clicked() {
                picked = Some(value);
                ui.close();
            }
        };
        choice(ui, Scope::Everywhere, "Every project");
        choice(ui, Scope::Project(this_project), &format!("This project ({})", name_of(this_project)));
        if context.current != this_project {
            choice(ui, Scope::Board(context.current), &format!("This board ({})", name_of(context.current)));
        }
        let others: Vec<BoardId> = ws.projects.iter().copied().filter(|project| *project != this_project).collect();
        if !others.is_empty() {
            widgets::menu_separator(ui);
            widgets::menu_header(ui, "Other projects");
            for project in others {
                choice(ui, Scope::Project(project), &name_of(project));
            }
        }
    });
    if let Some(scope) = picked {
        scope.set(args);
    }
}

/// The funnel's filters: kind, label, person, date and order.
fn filters(ui: &mut egui::Ui, panel: &mut Panel, context: &Context<'_>) {
    kind_menu(ui, &mut panel.args, context.facets);
    label_menu(ui, &mut panel.args, context.ws);
    person_menu(ui, &mut panel.args, context.facets, context.ws);
    date_menu(ui, panel);
    sort_menu(ui, &mut panel.args);
}

/// A select field whose menu lists `choices`; returns the one picked.
fn choice_menu<T: Clone + PartialEq>(ui: &mut egui::Ui, id: &str, current: &T, choices: &[(T, String)]) -> Option<T> {
    let label = choices.iter().find(|(value, _)| value == current).map_or("", |(_, label)| label.as_str());
    let mut picked = None;
    widgets::select_menu(ui, id, label, FILTER_WIDTH, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for (value, label) in choices {
            let kind = if value == current { MenuRowKind::Checked } else { MenuRowKind::Default };
            if widgets::menu_row(ui, kind, None, label, "").clicked() {
                picked = Some(value.clone());
                ui.close();
            }
        }
    });
    picked
}

fn kind_menu(ui: &mut egui::Ui, args: &mut SearchArgs, facets: &Facets) {
    let current: Option<String> = match args.kinds.as_slice() {
        [] => None,
        [kind] => Some(kind.clone()),
        _ => Some(String::new()),
    };
    let mut choices: Vec<(Option<String>, String)> = vec![(None, "Any kind".to_owned())];
    if current.as_deref() == Some("") {
        choices.push((Some(String::new()), format!("{} kinds", args.kinds.len())));
    }
    choices.extend(facets.kinds.iter().map(|kind| (Some((*kind).to_owned()), (*kind).to_owned())));
    // A kind from a link may differ in case from the facet's; show it as the facet.
    let as_facet = |kind: String| {
        let known = facets.kinds.iter().find(|known| known.eq_ignore_ascii_case(&kind));
        known.map_or(kind, |known| (*known).to_owned())
    };
    let current = current.map(as_facet);
    if let Some(picked) = choice_menu(ui, "fc-search-kind", &current, &choices) {
        args.kinds = picked.filter(|kind| !kind.is_empty()).into_iter().collect();
    }
}

fn label_menu(ui: &mut egui::Ui, args: &mut SearchArgs, ws: &Workspace) {
    let labels: Vec<&fc_core::project_info::Label> =
        ws.boards.values().filter_map(|board| board.project.as_ref()).flat_map(|info| &info.labels).collect();
    if labels.is_empty() {
        return;
    }
    // Each choice is the label list it sets; a search with several labels (from a link or an agent) shows as
    // "N labels" until one is picked.
    let current = args.labels.clone();
    let mut choices = vec![(Vec::new(), "Any label".to_owned())];
    if current.len() > 1 {
        choices.push((current.clone(), format!("{} labels", current.len())));
    }
    choices.extend(labels.iter().map(|label| (vec![label.id], label.name.clone())));
    if let Some(picked) = choice_menu(ui, "fc-search-label", &current, &choices) {
        args.labels = picked;
    }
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
    if let Some(picked) = choice_menu(ui, "fc-search-person", &args.person, &choices) {
        args.person = picked;
    }
}

fn date_menu(ui: &mut egui::Ui, panel: &mut Panel) {
    let mut choices: Vec<(DateChoice, String)> =
        DateChoice::MENU.iter().map(|choice| (*choice, choice.label().to_owned())).collect();
    if panel.date == DateChoice::Custom {
        choices.push((DateChoice::Custom, DateChoice::Custom.label().to_owned()));
    }
    if let Some(choice) = choice_menu(ui, "fc-search-date", &panel.date, &choices)
        && choice != DateChoice::Custom
    {
        panel.date = choice;
        // The range is fixed when picked, so the search doesn't change under the user every frame.
        let now_ms = unix_ms_now();
        panel.args.changed_after_ms = choice.days().map(|days| now_ms.saturating_sub(days * DAY_MS));
        panel.args.changed_before_ms = None;
    }
}

fn sort_menu(ui: &mut egui::Ui, args: &mut SearchArgs) {
    let choices: Vec<(SearchSort, String)> =
        SearchSort::ALL.iter().map(|sort| (*sort, format!("Sort: {}", sort.label()))).collect();
    if let Some(sort) = choice_menu(ui, "fc-search-sort", &args.sort, &choices) {
        args.sort = sort;
    }
}

/// What an empty list says.
fn empty_line(ui: &mut egui::Ui, panel: &Panel) {
    let text = if panel.results.is_recent { "Type to search every project" } else { "No results" };
    ui.add_space(12.0);
    ui.label(RichText::new(text).font(theme::regular(theme::UI_MD)).color(theme::text_secondary()));
    ui.add_space(12.0);
}

/// The keys on the left (pen: "↑ ↓ to move · Enter to open · Esc to close"), the count on the right.
fn footer(ui: &mut egui::Ui, panel: &Panel) {
    ui.add_space(4.0);
    widgets::separator(ui);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    let font = theme::regular(theme::UI_SM);
    let left = egui::pos2(row.left() + 4.0, row.center().y);
    let keys = "\u{2191} \u{2193} to move \u{b7} Enter to open \u{b7} Esc to close";
    ui.painter().text(left, Align2::LEFT_CENTER, keys, font.clone(), theme::text_secondary());
    let right = egui::pos2(row.right() - 4.0, row.center().y);
    ui.painter().text(right, Align2::RIGHT_CENTER, summary(panel), font, theme::text_secondary());
}

fn summary(panel: &Panel) -> String {
    let results = &panel.results;
    if results.is_recent {
        return if results.hits.is_empty() { String::new() } else { "Recent".into() };
    }
    match (results.hits.len(), results.total) {
        (0, _) => String::new(),
        (shown, total) if shown < total => format!("{shown} of {total} results"),
        (_, 1) => "1 result".into(),
        (_, total) => format!("{total} results"),
    }
}

fn open(app: &mut FrankApp, panel: &Panel, position: usize) {
    let Some(hit) = panel.arranged.order.get(position).and_then(|index| panel.results.hits.get(*index)) else {
        return;
    };
    let opens_page_editor = panel.results.is_recent && hit.item.is_some();
    let terms = fc_core::search::query_terms(&panel.args.query);
    super::open_result(app, hit.board, hit.item, opens_page_editor, terms);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_type_tab_is_found_from_its_kinds_in_any_order_or_case() {
        assert_eq!(TypeTab::of(&[]), TypeTab::All);
        let images = ["image stack".to_owned(), "GIF".to_owned(), "Image".to_owned()];
        assert_eq!(TypeTab::of(&images), TypeTab::Images);
        assert_eq!(TypeTab::of(&["Note".to_owned()]), TypeTab::Mixed, "one kind of a tab is not the tab");
        assert_eq!(TypeTab::of(&["Swatch".to_owned()]), TypeTab::Colours);
    }

    #[test]
    fn the_scope_sets_either_the_board_or_the_project() {
        let mut args = SearchArgs { project: Some(3), ..Default::default() };
        Scope::Board(7).set(&mut args);
        assert_eq!((args.board, args.project), (Some(7), None));
        assert_eq!(Scope::of(&args), Scope::Board(7));
        Scope::Everywhere.set(&mut args);
        assert_eq!((args.board, args.project), (None, None));
    }
}
