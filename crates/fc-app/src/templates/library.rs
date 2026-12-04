//! The template library window (DR9.1): categories, search, a grid of templates with thumbnails, and the chosen
//! template's details with "Keep sample content" and "Use template". Choosing a template while the board is empty
//! previews it on the board (DR9.1.2). The user's own templates can be renamed or deleted here.

use super::preview::{self, Action};
use super::thumbnail;
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, TooltipExt};
use eframe::egui::{self, Align2, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use fc_core::ids::TemplateId;
use fc_core::templates::query::{TemplateListArgs, TemplateSummary, list};
use fc_core::templates::{
    TemplateCategory, TemplateCommand, TemplateDelete, TemplateOrigin, TemplateRef, TemplateUpdate, content_of,
    place::root_preview,
};
use fc_core::{BoardId, Command, Document};
use std::collections::HashMap;
use crate::i18n::tr;

/// The window's content: its width and the height the grid scrolls in (points).
const CONTENT_WIDTH: f32 = 560.0;
const GRID_HEIGHT: f32 = 280.0;
/// Gap between the window and the canvas's top-right corner (points).
const WINDOW_GAP: f32 = 16.0;
const SIDEBAR_WIDTH: f32 = 140.0;
/// The sidebar's rows, as the left panel's.
const SHELF_ROW_HEIGHT: f32 = theme::LAYER_ROW_HEIGHT;
const SHELF_ROW_PADDING_X: f32 = 8.0;
/// Gap between the sidebar and the grid, and between the window's parts.
const SECTION_GAP: f32 = 16.0;
const TILE_GAP: f32 = 12.0;
/// Space between a tile's thumbnail and its name, and the name's line.
const TILE_NAME_GAP: f32 = 8.0;
const TILE_NAME_HEIGHT: f32 = 16.0;
const DETAIL_GAP: f32 = 8.0;
/// A tile's thumbnail (points), on the 4 px grid.
const TILE_WIDTH: f32 = 180.0;
const TILE_THUMB_HEIGHT: f32 = 100.0;
const DETAIL_THUMB_HEIGHT: f32 = 140.0;
/// Thumbnails kept at most; the library holds a few dozen templates.
const MAX_THUMBNAILS: usize = 64;

/// Which part of the library the sidebar shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shelf {
    All,
    Category(TemplateCategory),
    Mine,
}

pub struct Library {
    /// The board "Use template" applies to.
    board: BoardId,
    shelf: Shelf,
    search: String,
    chosen: Option<TemplateRef>,
    keeps_sample: bool,
    /// The name being typed for the chosen user template.
    rename: Option<(TemplateId, String)>,
    /// The list for the current filter and the user's templates as they were when it was built.
    listed: Option<(ListKey, Vec<TemplateSummary>)>,
    /// Root boards of templates, laid out for thumbnails, built when first shown.
    thumbnails: HashMap<TemplateRef, Document>,
}

/// What the cached list depends on.
#[derive(Clone, PartialEq)]
struct ListKey {
    shelf: Shelf,
    search: String,
    user_templates: Vec<(TemplateId, String, TemplateCategory)>,
}

impl Library {
    pub fn new(board: BoardId) -> Library {
        Library {
            board,
            shelf: Shelf::All,
            search: String::new(),
            chosen: None,
            keeps_sample: true,
            rename: None,
            listed: None,
            thumbnails: HashMap::new(),
        }
    }
}

/// What the user did in the window this frame.
pub(super) enum Request {
    None,
    Close,
    Choose(TemplateRef),
    Use,
    Rename(TemplateId, String),
    Delete(TemplateId),
}

pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut library) = app.templates_ui.library.take() else { return };
    refresh_list(app, &mut library);
    let mut request = Request::None;
    let mut is_open = true;
    let anchor = app.canvas.rect.right_top() + vec2(-WINDOW_GAP, WINDOW_GAP);
    // A window, not a modal: choosing a template previews it on the board behind (DR9.1.2).
    egui::Window::new("Templates")
        .id(egui::Id::unique("fc-template-library"))
        .title_bar(false)
        .frame(widgets::modal_frame())
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::RIGHT_TOP)
        .default_pos(anchor)
        // Over the canvas, never over the top bar or the side panels.
        .constrain_to(app.canvas.rect)
        .show(ctx, |ui| {
            ui.set_width(CONTENT_WIDTH);
            if widgets::modal_title_bar(ui, "Templates").clicked() {
                is_open = false;
            }
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = SECTION_GAP;
                ui.vertical(|ui| {
                    ui.set_width(SIDEBAR_WIDTH);
                    shelves(ui, &mut library);
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let width = ui.available_width();
                    let search = widgets::Input::search(&mut library.search).hint("Search templates").width(width);
                    search.id_salt("fc-template-search").show(ui);
                    ui.add_space(SECTION_GAP);
                    egui::ScrollArea::vertical().max_height(GRID_HEIGHT).auto_shrink([false, true]).show(ui, |ui| {
                        request = grid(ui, &mut library);
                    });
                    ui.add_space(SECTION_GAP);
                    widgets::separator(ui);
                    ui.add_space(SECTION_GAP);
                    let detail = details(ui, &mut library);
                    if !matches!(detail, Request::None) {
                        request = detail;
                    }
                });
            });
        });
    if ctx.input(|input| input.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input() {
        is_open = false;
    }
    if !is_open {
        request = Request::Close;
    }
    handle(app, library, request);
}

pub(super) fn handle(app: &mut FrankApp, mut library: Library, request: Request) {
    match request {
        Request::None => {}
        Request::Close => {
            preview::finish(app, Action::Cancel, library.keeps_sample);
            return;
        }
        Request::Choose(template) => {
            library.chosen = Some(template);
            library.rename = None;
            if library.board == app.current {
                preview::start(app, template, library.keeps_sample);
            }
        }
        Request::Use => {
            if let Some(template) = library.chosen {
                app.templates_ui.preview = None;
                if super::apply(app, template, library.board, library.keeps_sample) {
                    return;
                }
            }
        }
        Request::Rename(template, name) => {
            let update = TemplateUpdate { template, name: Some(name), ..Default::default() };
            // A refused name (empty) is on the status line.
            let _ = app.dispatch(Command::Template(TemplateCommand::Update(update)));
            library.rename = None;
        }
        Request::Delete(template) => {
            let _ = app.dispatch(Command::Template(TemplateCommand::Delete(TemplateDelete { template })));
            library.chosen = None;
            app.templates_ui.preview = None;
        }
    }
    if app.templates_ui.preview.as_ref().is_some_and(|shown| shown.keeps_sample != library.keeps_sample) {
        preview::finish(app, Action::None, library.keeps_sample);
    }
    app.templates_ui.library = Some(library);
}

/// Rebuilds the cached list when the filter or the user's templates changed.
fn refresh_list(app: &FrankApp, library: &mut Library) {
    let user_templates = app.ws.templates.templates.iter().map(|found| (found.id, found.name.clone(), found.category));
    let search = library.search.clone();
    let key = ListKey { shelf: library.shelf, search, user_templates: user_templates.collect() };
    if library.listed.as_ref().is_some_and(|(listed, _)| *listed == key) {
        return;
    }
    let mut args = TemplateListArgs { search: library.search.clone(), ..Default::default() };
    match library.shelf {
        Shelf::All => {}
        Shelf::Category(category) => args.category = Some(category),
        Shelf::Mine => args.origin = Some(TemplateOrigin::User),
    }
    let found = list(&app.ws, &args);
    let is_listed = |template: &TemplateRef| found.iter().any(|summary| summary.template == *template);
    library.thumbnails.retain(|template, _| is_listed(template));
    if library.thumbnails.len() > MAX_THUMBNAILS {
        library.thumbnails.clear();
    }
    for summary in &found {
        if let Some(content) = content_of(&app.ws, summary.template)
            && let Some(doc) = root_preview(&content, true)
        {
            library.thumbnails.entry(summary.template).or_insert(doc);
        }
    }
    library.listed = Some((key, found));
}

fn shelves(ui: &mut Ui, library: &mut Library) {
    ui.spacing_mut().item_spacing.y = 0.0;
    shelf_row(ui, &mut library.shelf, Shelf::All, "All");
    for category in TemplateCategory::ALL {
        shelf_row(ui, &mut library.shelf, Shelf::Category(category), category.label());
    }
    widgets::menu_separator(ui);
    shelf_row(ui, &mut library.shelf, Shelf::Mine, "My templates");
}

/// One sidebar row: grey on hover, `accent_subtle` when it is the shelf on show (the left panel's tree rows).
fn shelf_row(ui: &mut Ui, current: &mut Shelf, shelf: Shelf, label: &str) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), SHELF_ROW_HEIGHT), Sense::click());
    let is_current = *current == shelf;
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, ui.is_enabled(), is_current, label));
    let fill = match (is_current, response.hovered()) {
        (true, _) => Some(theme::accent_subtle()),
        (false, true) => Some(theme::bg_hover()),
        (false, false) => None,
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, fill);
    }
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let pos = pos2(rect.left() + SHELF_ROW_PADDING_X, rect.center().y);
    ui.painter().text(pos, Align2::LEFT_CENTER, label, theme::regular(theme::UI_MD), theme::text_primary());
    if response.clicked() {
        *current = shelf;
    }
}

fn grid(ui: &mut Ui, library: &mut Library) -> Request {
    let Some((_, found)) = &library.listed else { return Request::None };
    if found.is_empty() {
        ui.add_space(SECTION_GAP);
        if library.shelf == Shelf::Mine {
            let text = "Save a board as a template from its settings.";
            widgets::empty_state(ui, Icon::Layout, "No templates of yours yet", text, "");
        } else {
            widgets::empty_state(ui, Icon::MagnifyingGlass, "No template matches", "Try another word.", "");
        }
        return Request::None;
    }
    let mut request = Request::None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(TILE_GAP, TILE_GAP);
        for summary in found {
            let is_chosen = library.chosen == Some(summary.template);
            let doc = library.thumbnails.get(&summary.template);
            if tile(ui, summary, doc, is_chosen).clicked() {
                request = Request::Choose(summary.template);
            }
        }
    });
    request
}

/// A template: its thumbnail (accent ring when chosen) and its name on one line under it.
fn tile(ui: &mut Ui, summary: &TemplateSummary, doc: Option<&Document>, is_chosen: bool) -> egui::Response {
    let height = TILE_THUMB_HEIGHT + TILE_NAME_GAP + TILE_NAME_HEIGHT;
    let (rect, response) = ui.allocate_exact_size(vec2(TILE_WIDTH, height), Sense::click());
    let thumb = egui::Rect::from_min_size(rect.min, vec2(TILE_WIDTH, TILE_THUMB_HEIGHT));
    match doc {
        Some(doc) => thumbnail::paint(ui.painter(), thumb, doc),
        None => widgets::paint_skeleton(ui.painter(), thumb, theme::RADIUS_LG),
    }
    let ring = tile_ring(is_chosen, response.hovered());
    let width = if is_chosen { 2.0 } else { 1.0 };
    ui.painter().rect_stroke(thumb, theme::RADIUS_LG, Stroke::new(width, ring), StrokeKind::Inside);
    let name_at = pos2(rect.left(), thumb.bottom() + TILE_NAME_GAP);
    let font = theme::medium(theme::UI_MD);
    let name = crate::projects::truncated(ui, &summary.name, font, theme::text_primary(), TILE_WIDTH);
    ui.painter().galley(name_at, name, theme::text_primary());
    response.tooltip(&summary.description)
}

fn tile_ring(is_chosen: bool, is_hovered: bool) -> egui::Color32 {
    if is_chosen {
        return theme::accent();
    }
    if is_hovered {
        return theme::border_strong();
    }
    theme::border()
}

fn details(ui: &mut Ui, library: &mut Library) -> Request {
    let Some(template) = library.chosen else {
        let hint = RichText::new(tr("Choose a template to see it here.")).font(theme::regular(theme::UI_SM));
        ui.label(hint.color(theme::text_secondary()));
        return Request::None;
    };
    let Some((_, found)) = &library.listed else { return Request::None };
    let Some(summary) = found.iter().find(|summary| summary.template == template).cloned() else {
        return Request::None;
    };
    let mut request = Request::None;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = SECTION_GAP;
        let (thumb, _) = ui.allocate_exact_size(vec2(TILE_WIDTH, DETAIL_THUMB_HEIGHT), Sense::hover());
        if let Some(doc) = library.thumbnails.get(&template) {
            thumbnail::paint(ui.painter(), thumb, doc);
        }
        ui.painter().rect_stroke(thumb, theme::RADIUS_LG, Stroke::new(1.0, theme::border()), StrokeKind::Inside);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = DETAIL_GAP;
            let name = RichText::new(&summary.name).font(theme::semibold(theme::UI_LG)).color(theme::text_primary());
            ui.add(egui::Label::new(name).wrap());
            let small = theme::regular(theme::UI_SM);
            if !summary.description.is_empty() {
                let description = RichText::new(&summary.description).font(small.clone());
                let description = description.color(theme::text_secondary());
                ui.add(egui::Label::new(description).wrap());
            }
            ui.label(RichText::new(counts(&summary)).font(small).color(theme::text_secondary()));
            if summary.sample_cards > 0 {
                widgets::checkbox(ui, &mut library.keeps_sample, "Keep sample content")
                    .tooltip("Off: only the structure and the help texts");
            }
            if widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Use template").clicked() {
                request = Request::Use;
            }
            if let TemplateRef::User(id) = template
                && let Some(action) = user_actions(ui, library, id, &summary.name)
            {
                request = action;
            }
        });
    });
    request
}

/// "3 cards, 1 board inside, 2 sample cards" for a template.
fn counts(summary: &TemplateSummary) -> String {
    let mut parts = vec![plural(summary.cards, "card", "cards")];
    if summary.boards > 1 {
        parts.push(plural(summary.boards - 1, "board inside", "boards inside"));
    }
    if summary.steps > 0 {
        parts.push(plural(summary.steps, "step", "steps"));
    }
    if summary.sample_cards > 0 {
        parts.push(plural(summary.sample_cards, "sample card", "sample cards"));
    }
    parts.join(", ")
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 { format!("1 {one}") } else { format!("{count} {many}") }
}

/// Rename and delete for one of the user's templates.
fn user_actions(ui: &mut Ui, library: &mut Library, id: TemplateId, name: &str) -> Option<Request> {
    if let Some((renamed, text)) = &mut library.rename
        && *renamed == id
    {
        let mut is_done = false;
        ui.horizontal(|ui| {
            let save = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Save name");
            let width = ui.available_width();
            let field = widgets::Input::new(text).width(width).id_salt(("fc-template-rename", id)).show(ui);
            is_done = field.lost_focus() || save.clicked();
        });
        if is_done {
            return Some(Request::Rename(id, text.clone()));
        }
        return None;
    }
    let mut request = None;
    ui.horizontal(|ui| {
        if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Rename").clicked() {
            library.rename = Some((id, name.to_owned()));
        }
        if widgets::button(ui, ButtonKind::Danger, ButtonSize::Small, None, "Delete").clicked() {
            request = Some(Request::Delete(id));
        }
    });
    request
}
