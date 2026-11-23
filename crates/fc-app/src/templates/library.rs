//! The template library window (DR9.1): categories, search, a grid of templates with thumbnails, and the chosen
//! template's details with "Keep sample content" and "Use template". Choosing a template while the board is empty
//! previews it on the board (DR9.1.2). The user's own templates can be renamed or deleted here.

use super::preview::{self, Action};
use super::thumbnail;
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use fc_core::ids::TemplateId;
use fc_core::templates::query::{TemplateListArgs, TemplateSummary, list};
use fc_core::templates::{
    TemplateCategory, TemplateCommand, TemplateDelete, TemplateOrigin, TemplateRef, TemplateUpdate, content_of,
    place::root_preview,
};
use fc_core::{BoardId, Command, Document};
use std::collections::HashMap;

const WINDOW_WIDTH: f32 = 560.0;
const WINDOW_HEIGHT: f32 = 520.0;
/// Gap between the window and the canvas's top-right corner (points).
const WINDOW_GAP: f32 = 16.0;
const SIDEBAR_WIDTH: f32 = 128.0;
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
    egui::Window::new("Templates")
        .id(egui::Id::unique("fc-template-library"))
        .open(&mut is_open)
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::RIGHT_TOP)
        .default_pos(anchor)
        .fixed_size(vec2(WINDOW_WIDTH, WINDOW_HEIGHT))
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(SIDEBAR_WIDTH);
                    shelves(ui, &mut library);
                });
                ui.separator();
                ui.vertical(|ui| {
                    let search = egui::TextEdit::singleline(&mut library.search).hint_text("Search templates");
                    ui.add(search.desired_width(f32::INFINITY));
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical().max_height(WINDOW_HEIGHT * 0.5).show(ui, |ui| {
                        request = grid(ui, &mut library);
                    });
                    ui.separator();
                    let detail = details(ui, &mut library);
                    if !matches!(detail, Request::None) {
                        request = detail;
                    }
                });
            });
        });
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
    ui.selectable_value(&mut library.shelf, Shelf::All, "All");
    for category in TemplateCategory::ALL {
        ui.selectable_value(&mut library.shelf, Shelf::Category(category), category.label());
    }
    ui.separator();
    ui.selectable_value(&mut library.shelf, Shelf::Mine, "My templates");
}

fn grid(ui: &mut Ui, library: &mut Library) -> Request {
    let Some((_, found)) = &library.listed else { return Request::None };
    if found.is_empty() {
        let hint = if library.shelf == Shelf::Mine {
            "No templates yet. Save a board as a template from its settings."
        } else {
            "No template matches."
        };
        ui.label(RichText::new(hint).color(theme::text_secondary()));
        return Request::None;
    }
    let mut request = Request::None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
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

fn tile(ui: &mut Ui, summary: &TemplateSummary, doc: Option<&Document>, is_chosen: bool) -> egui::Response {
    let height = TILE_THUMB_HEIGHT + 24.0;
    let (rect, response) = ui.allocate_exact_size(vec2(TILE_WIDTH, height), Sense::click());
    let thumb = egui::Rect::from_min_size(rect.min, vec2(TILE_WIDTH, TILE_THUMB_HEIGHT));
    if let Some(doc) = doc {
        thumbnail::paint(ui.painter(), thumb, doc);
    }
    let ring = if is_chosen { theme::accent() } else if response.hovered() { theme::border_strong() } else { theme::border() };
    let width = if is_chosen { 2.0 } else { 1.0 };
    ui.painter().rect_stroke(thumb, 8.0, Stroke::new(width, ring), StrokeKind::Inside);
    let name_at = egui::pos2(rect.left(), thumb.bottom() + 6.0);
    let name = ui.painter().layout(summary.name.clone(), theme::medium(13.0), theme::text_primary(), TILE_WIDTH);
    ui.painter().galley(name_at, name, theme::text_primary());
    response.on_hover_text(&summary.description)
}

fn details(ui: &mut Ui, library: &mut Library) -> Request {
    let Some(template) = library.chosen else {
        ui.label(RichText::new("Choose a template to see it here.").color(theme::text_secondary()));
        return Request::None;
    };
    let Some((_, found)) = &library.listed else { return Request::None };
    let Some(summary) = found.iter().find(|summary| summary.template == template).cloned() else {
        return Request::None;
    };
    let mut request = Request::None;
    ui.horizontal_top(|ui| {
        let (thumb, _) = ui.allocate_exact_size(vec2(TILE_WIDTH, DETAIL_THUMB_HEIGHT), Sense::hover());
        if let Some(doc) = library.thumbnails.get(&template) {
            thumbnail::paint(ui.painter(), thumb, doc);
        }
        ui.vertical(|ui| {
            ui.label(RichText::new(&summary.name).font(theme::semibold(15.0)).color(theme::text_primary()));
            ui.label(RichText::new(&summary.description).color(theme::text_secondary()));
            ui.label(RichText::new(counts(&summary)).color(theme::text_secondary()));
            if summary.sample_cards > 0 {
                ui.checkbox(&mut library.keeps_sample, "Keep sample content")
                    .on_hover_text("Off: only the structure and the help texts");
            }
            if crate::dashboard::primary_button(ui, "Use template").clicked() {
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
        let field = ui.text_edit_singleline(text);
        let is_done = field.lost_focus() || ui.button("Save name").clicked();
        if is_done {
            return Some(Request::Rename(id, text.clone()));
        }
        return None;
    }
    let mut request = None;
    ui.horizontal(|ui| {
        if ui.button("Rename").clicked() {
            library.rename = Some((id, name.to_owned()));
        }
        if ui.button("Delete").clicked() {
            request = Some(Request::Delete(id));
        }
    });
    request
}
