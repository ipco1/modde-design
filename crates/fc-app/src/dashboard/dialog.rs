//! Home's dialogs, in the kit's modal (title bar, content, footer with Cancel and the primary action):
//! - New project (pen H-05, DR1.1): name, optional description, the starting point (empty, a featured template or
//!   any other template), and under "More options" the status and the cover. Create opens the project (D-01).
//! - Project details (DR1.3): name, description, status, cover.
//! - Rename (the project menu's Rename).
//! - Move to trash, with the project's board count. The trash brings it back, and so does undo.
//!
//! The cover is picked from the images and GIFs already on the boards (the asset folder is shared by every
//! project), or left automatic, which shows a thumbnail of the root board.
// ponytail: no "upload a new cover" yet; import an image to a board first (or `media_import` + `project_update`).

use super::card::{self, TileLook, paint_image_filling};
use super::create_project;
use super::shelf::FEATURED;
use crate::app::FrankApp;
use crate::media::MediaFrame;
use crate::projects::View;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, FieldSize, MenuRowKind, SelectOption};
use eframe::egui::{self, CornerRadius, Id, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use fc_core::command::{BoardDelete, BoardRename};
use fc_core::project_info::{ProjectCommand, ProjectStatus, ProjectUpdate};
use fc_core::templates::TemplateRef;
use fc_core::{AssetId, BoardId, Command, ItemKind, MediaKind};
use std::collections::HashSet;
use crate::i18n::tr;

/// Images offered as covers, the project's own first.
const MAX_COVER_CHOICES: usize = 40;
const COVER_TILE: f32 = 56.0;
/// The modal's content width (pen H-05: 640 wide with 24 px padding).
const DIALOG_WIDTH: f32 = 592.0;
const SMALL_DIALOG_WIDTH: f32 = 360.0;
const FIELD_GAP: f32 = 16.0;
const LABEL_GAP: f32 = 6.0;
const DESCRIPTION_ROWS: usize = 3;
/// The starting points in a row: Empty and the featured templates.
const START_TILE_GAP: f32 = 8.0;
const START_TILE_HEIGHT: f32 = 108.0;
const OTHER_TEMPLATES_WIDTH: f32 = 240.0;

/// The fields the dialog edits.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Fields {
    pub name: String,
    pub description: String,
    pub status: ProjectStatus,
    pub cover: Option<AssetId>,
    /// The template the new project's root board starts from (DR1.1.1). `None` = empty.
    pub template: Option<TemplateRef>,
}

pub(super) struct ProjectDialog {
    /// `None` = a new project.
    project: Option<BoardId>,
    fields: Fields,
    /// The fields as they were when the dialog opened, to send only what changed.
    original: Fields,
    /// Cover choices: (asset, kind), collected once when the dialog opens.
    covers: Vec<(AssetId, MediaKind)>,
    is_name_focus_pending: bool,
}

pub(super) fn open_new(app: &mut FrankApp, template: Option<TemplateRef>) {
    let fields = Fields {
        name: String::new(),
        description: String::new(),
        status: ProjectStatus::default(),
        cover: None,
        template,
    };
    let covers = cover_choices(app, None);
    app.dashboard_ui.dialog = Some(ProjectDialog {
        project: None,
        original: fields.clone(),
        fields,
        covers,
        is_name_focus_pending: true,
    });
}

pub(super) fn open_details(app: &mut FrankApp, project: BoardId) {
    let Some(board) = app.ws.board(project) else { return };
    let info = app.ws.project_info(project);
    let fields = Fields {
        name: board.name.clone(),
        description: info.description.clone(),
        status: info.status,
        cover: info.cover.clone(),
        template: None,
    };
    let covers = cover_choices(app, Some(project));
    app.dashboard_ui.dialog = Some(ProjectDialog {
        project: Some(project),
        original: fields.clone(),
        fields,
        covers,
        is_name_focus_pending: false,
    });
}

/// What the user decided in a dialog this frame.
enum Decision {
    Open,
    Confirm,
    Cancel,
}

/// The kit's modal over a scrim.
fn modal(id: &str) -> egui::Modal {
    egui::Modal::new(Id::unique(id)).frame(widgets::modal_frame()).backdrop_color(theme::overlay_scrim())
}

/// The new project or details dialog, while it is open.
pub(super) fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut dialog) = app.dashboard_ui.dialog.take() else { return };
    let title = if dialog.project.is_some() { "Project details" } else { "New project" };
    let mut decision = Decision::Open;
    let shelf = &mut app.dashboard_ui.shelf;
    let media = &mut app.media;
    let ws = &app.ws;
    let shown = modal("fc-project-dialog").show(ctx, |ui| {
        ui.set_width(DIALOG_WIDTH);
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        if widgets::modal_title_bar(ui, title).clicked() {
            decision = Decision::Cancel;
        }
        let name = name_field(ui, &mut dialog);
        ui.add_space(FIELD_GAP);
        let label = if dialog.project.is_some() { "Description" } else { "Description (optional)" };
        field_label(ui, label);
        let description = egui::TextEdit::multiline(&mut dialog.fields.description)
            .desired_rows(DESCRIPTION_ROWS)
            .desired_width(f32::INFINITY)
            .font(theme::regular(theme::UI_MD))
            .hint_text(RichText::new(tr("What this project is about")).color(theme::text_secondary()));
        ui.add(description);
        ui.add_space(FIELD_GAP);
        if dialog.project.is_none() {
            starting_point(ui, media, shelf, ws, &mut dialog.fields.template);
            ui.add_space(FIELD_GAP);
            widgets::collapsible_section(ui, "fc-new-project-more", "More options", false, |ui| {
                ui.add_space(LABEL_GAP);
                status_and_cover(ui, media, &mut dialog);
            });
        } else {
            status_and_cover(ui, media, &mut dialog);
        }
        let pressed_enter = name.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let confirm = if dialog.project.is_some() { "Save" } else { "Create" };
        widgets::modal_footer(ui, |ui| {
            if widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, confirm).clicked() || pressed_enter {
                decision = Decision::Confirm;
            }
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked() {
                decision = Decision::Cancel;
            }
        });
    });
    if shown.should_close() && matches!(decision, Decision::Open) {
        decision = Decision::Cancel;
    }
    match decision {
        Decision::Open => app.dashboard_ui.dialog = Some(dialog),
        Decision::Cancel => {}
        Decision::Confirm => save(app, dialog),
    }
}

fn name_field(ui: &mut Ui, dialog: &mut ProjectDialog) -> egui::Response {
    field_label(ui, "Name");
    let width = ui.available_width();
    let name = widgets::Input::new(&mut dialog.fields.name)
        .size(FieldSize::Large)
        .hint("Untitled project")
        .width(width)
        .id_salt("fc-project-name");
    let response = name.show(ui);
    if dialog.is_name_focus_pending {
        dialog.is_name_focus_pending = false;
        response.request_focus();
    }
    response
}

fn field_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::medium(theme::UI_MD)).color(theme::text_primary()));
    ui.add_space(LABEL_GAP);
}

/// "Starting point" (pen H-05): Empty and the featured templates as tiles, any other template in a menu, and a
/// line that says what the chosen one gives.
fn starting_point(
    ui: &mut Ui,
    media: &mut crate::media::MediaCache,
    shelf: &mut super::shelf::TemplateShelf,
    ws: &fc_core::Workspace,
    template: &mut Option<TemplateRef>,
) {
    field_label(ui, "Starting point");
    let featured = shelf.featured(ws);
    let count = featured.len() as f32 + 1.0;
    let tile_width = ((ui.available_width() - START_TILE_GAP * (count - 1.0)) / count).floor();
    let tile_size = vec2(tile_width, START_TILE_HEIGHT);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = START_TILE_GAP;
        let empty = card::template_tile(ui, media, None, tile_size, TileLook::Choice { is_selected: template.is_none() });
        if empty.clicked() {
            *template = None;
        }
        for entry in &featured {
            let is_selected = *template == Some(entry.summary.template);
            let tile = card::template_tile(ui, media, Some(entry), tile_size, TileLook::Choice { is_selected });
            if tile.clicked() {
                *template = Some(entry.summary.template);
            }
        }
    });
    ui.add_space(8.0);
    let all = shelf.all(ws);
    let is_featured = |chosen: TemplateRef| FEATURED.iter().any(|system| TemplateRef::System(*system) == chosen);
    let other_label = match *template {
        Some(chosen) if !is_featured(chosen) => {
            all.iter().find(|entry| entry.summary.template == chosen).map_or("Other template", |entry| &entry.summary.name)
        }
        _ => "Other templates…",
    };
    let mut picked = None;
    ui.horizontal(|ui| {
        widgets::select_menu(ui, "fc-new-project-other", other_label, OTHER_TEMPLATES_WIDTH, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            for entry in all.iter().filter(|entry| !is_featured(entry.summary.template)) {
                let kind =
                    if *template == Some(entry.summary.template) { MenuRowKind::Checked } else { MenuRowKind::Default };
                if widgets::menu_row(ui, kind, None, &entry.summary.name, "").clicked() {
                    picked = Some(entry.summary.template);
                    ui.close();
                }
            }
        });
    });
    if let Some(chosen) = picked {
        *template = Some(chosen);
    }
    ui.add_space(8.0);
    let hint = match *template {
        None => "An empty root board, ready for your first note or image.".to_owned(),
        Some(chosen) => match all.iter().find(|entry| entry.summary.template == chosen) {
            Some(entry) => format!("\u{201c}{}\u{201d}: {}", entry.summary.name, entry.summary.description),
            None => String::new(),
        },
    };
    let text = RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
    ui.add(egui::Label::new(text).wrap());
}

/// Status and cover: the details dialog's last fields, and the new project's "More options".
fn status_and_cover(ui: &mut Ui, media: &mut crate::media::MediaCache, dialog: &mut ProjectDialog) {
    field_label(ui, "Status");
    let options: Vec<SelectOption<'_, ProjectStatus>> =
        ProjectStatus::ALL.iter().map(|status| SelectOption { value: *status, label: status.label() }).collect();
    ui.horizontal(|ui| {
        widgets::select(ui, "fc-project-dialog-status", &mut dialog.fields.status, &options, OTHER_TEMPLATES_WIDTH);
    });
    ui.add_space(FIELD_GAP);
    field_label(ui, "Cover");
    cover_picker(ui, media, &dialog.covers, &mut dialog.fields.cover);
}

fn save(app: &mut FrankApp, dialog: ProjectDialog) {
    let mut fields = dialog.fields;
    fields.name = fields.name.trim().to_owned();
    let Some(project) = dialog.project else {
        if fields.name.is_empty() {
            fields.name = "Untitled project".to_owned();
        }
        if let Some(project) = create_project(app, fields) {
            app.dashboard_ui.is_open = false;
            app.open_board(project);
        }
        return;
    };
    let original = dialog.original;
    if !fields.name.is_empty() && fields.name != original.name {
        // An error (the project was deleted meanwhile) is already on the status line.
        let _ = app.dispatch(Command::BoardRename(BoardRename { board: project, name: fields.name.clone() }));
    }
    let update = ProjectUpdate {
        project,
        description: Some(fields.description.clone()).filter(|text| *text != original.description),
        cover: Some(fields.cover.clone()).filter(|cover| *cover != original.cover),
        status: Some(fields.status).filter(|status| *status != original.status),
        ..ProjectUpdate::default()
    };
    if update.description.is_some() || update.cover.is_some() || update.status.is_some() {
        let _ = app.dispatch(Command::Project(ProjectCommand::Update(update)));
    }
}

/// "Automatic" plus one tile per image; the chosen one has a blue ring.
fn cover_picker(
    ui: &mut Ui,
    media: &mut crate::media::MediaCache,
    covers: &[(AssetId, MediaKind)],
    cover: &mut Option<AssetId>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let (rect, response) = ui.allocate_exact_size(vec2(COVER_TILE, COVER_TILE), Sense::click());
        ui.painter().rect_filled(rect, CornerRadius::same(theme::RADIUS_LG), theme::bg_canvas());
        let auto = ui.painter().layout(
            "Auto".to_owned(),
            theme::regular(theme::UI_SM),
            theme::text_secondary(),
            COVER_TILE,
        );
        ui.painter().galley(rect.center() - auto.size() * 0.5, auto, theme::text_secondary());
        ring(ui, rect, cover.is_none(), response.hovered());
        if widgets::TooltipExt::tooltip(response, "A thumbnail of the root board").clicked() {
            *cover = None;
        }
        let display_px = COVER_TILE * ui.ctx().pixels_per_point();
        for (asset, kind) in covers {
            let (rect, response) = ui.allocate_exact_size(vec2(COVER_TILE, COVER_TILE), Sense::click());
            // Stills: a GIF cover doesn't animate the picker.
            match media.still_sized(ui.ctx(), asset, *kind, display_px) {
                MediaFrame::Ready { texture, size } => paint_image_filling(ui, texture, size, rect, theme::RADIUS_LG),
                MediaFrame::Loading | MediaFrame::Failed(_) => {
                    widgets::paint_skeleton(ui.painter(), rect, theme::RADIUS_LG);
                }
            }
            ring(ui, rect, cover.as_ref() == Some(asset), response.hovered());
            if response.clicked() {
                *cover = Some(asset.clone());
            }
        }
    });
    if covers.is_empty() {
        ui.add_space(LABEL_GAP);
        let hint = "Images you add to a board can be used as the cover.";
        ui.label(RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    }
}

fn ring(ui: &Ui, rect: egui::Rect, is_chosen: bool, is_hovered: bool) {
    let stroke = match (is_chosen, is_hovered) {
        (true, _) => Stroke::new(2.0, theme::accent()),
        (false, true) => Stroke::new(1.0, theme::border_strong()),
        (false, false) => Stroke::new(1.0, theme::border()),
    };
    ui.painter().rect_stroke(rect, CornerRadius::same(theme::RADIUS_LG), stroke, StrokeKind::Inside);
}

/// Images and GIFs on the boards: `project`'s own boards first, then the others, each once.
fn cover_choices(app: &FrankApp, project: Option<BoardId>) -> Vec<(AssetId, MediaKind)> {
    let view = View::of(app);
    let mut boards: Vec<BoardId> = app.ws.boards.keys().copied().collect();
    if let Some(project) = project {
        boards.sort_by_key(|board| app.ws.project_of(*board) != project);
    }
    let mut seen = HashSet::new();
    let mut covers = Vec::new();
    for board in boards {
        let Some(doc) = view.doc_of(board) else { continue };
        for item in &doc.items {
            if let ItemKind::Media { asset, media: kind @ (MediaKind::Image | MediaKind::Gif) } = &item.kind
                && seen.insert(asset.clone())
            {
                covers.push((asset.clone(), *kind));
                if covers.len() == MAX_COVER_CHOICES {
                    return covers;
                }
            }
        }
    }
    covers
}

// ---------------------------------------------------------------------------------------------------------------
// Rename

/// The rename dialog's draft.
pub(super) struct RenameDialog {
    project: BoardId,
    name: String,
    is_focus_pending: bool,
}

pub(super) fn open_rename(app: &mut FrankApp, project: BoardId) {
    let Some(board) = app.ws.board(project) else { return };
    app.dashboard_ui.rename = Some(RenameDialog { project, name: board.name.clone(), is_focus_pending: true });
}

/// "Rename project": one field; Enter or Rename sends `board_rename`.
pub(super) fn show_rename(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut rename) = app.dashboard_ui.rename.take() else { return };
    let mut decision = Decision::Open;
    let shown = modal("fc-project-rename").show(ctx, |ui| {
        ui.set_width(SMALL_DIALOG_WIDTH);
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        if widgets::modal_title_bar(ui, "Rename project").clicked() {
            decision = Decision::Cancel;
        }
        let width = ui.available_width();
        let field = widgets::Input::new(&mut rename.name)
            .size(FieldSize::Large)
            .hint("Project name")
            .width(width)
            .id_salt("fc-rename-project");
        let response = field.show(ui);
        if rename.is_focus_pending {
            rename.is_focus_pending = false;
            response.request_focus();
        }
        let pressed_enter = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        widgets::modal_footer(ui, |ui| {
            if widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Rename").clicked() || pressed_enter {
                decision = Decision::Confirm;
            }
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked() {
                decision = Decision::Cancel;
            }
        });
    });
    if shown.should_close() && matches!(decision, Decision::Open) {
        decision = Decision::Cancel;
    }
    match decision {
        Decision::Open => app.dashboard_ui.rename = Some(rename),
        Decision::Cancel => {}
        Decision::Confirm => {
            let name = rename.name.trim().to_owned();
            let is_new_name = app.ws.board(rename.project).is_some_and(|board| board.name != name);
            if !name.is_empty() && is_new_name {
                // An error (the project was deleted meanwhile) is already on the status line.
                let _ = app.dispatch(Command::BoardRename(BoardRename { board: rename.project, name }));
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Move to trash

/// "Move "Manor" and its 3 boards to the trash?" (DR1.6). The trash and undo bring it back.
pub(super) fn delete_confirmation(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(project) = app.dashboard_ui.confirm_delete else { return };
    let Some(board) = app.ws.board(project) else {
        app.dashboard_ui.confirm_delete = None;
        return;
    };
    let question = match View::of(app).descendants(project) {
        0 => format!("Move \u{201c}{}\u{201d} to the trash?", board.name),
        1 => format!("Move \u{201c}{}\u{201d} and its board to the trash?", board.name),
        count => format!("Move \u{201c}{}\u{201d} and its {count} boards to the trash?", board.name),
    };
    let mut decision = Decision::Open;
    let shown = modal("fc-project-trash").show(ctx, |ui| {
        ui.set_width(SMALL_DIALOG_WIDTH);
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        if widgets::modal_title_bar(ui, "Move to trash").clicked() {
            decision = Decision::Cancel;
        }
        let text = RichText::new(question).font(theme::medium(theme::UI_MD)).color(theme::text_primary());
        ui.add(egui::Label::new(text).wrap());
        ui.add_space(LABEL_GAP);
        let note = "Everything inside it goes too. Restore it from the Trash, or undo with Ctrl+Z.";
        let note = RichText::new(note).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
        ui.add(egui::Label::new(note).wrap());
        widgets::modal_footer(ui, |ui| {
            if widgets::button(ui, ButtonKind::Danger, ButtonSize::Medium, None, "Move to trash").clicked() {
                decision = Decision::Confirm;
            }
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked() {
                decision = Decision::Cancel;
            }
        });
    });
    if shown.should_close() && matches!(decision, Decision::Open) {
        decision = Decision::Cancel;
    }
    match decision {
        Decision::Open => {}
        Decision::Cancel => app.dashboard_ui.confirm_delete = None,
        Decision::Confirm => {
            app.dashboard_ui.confirm_delete = None;
            // An error is already on the status line.
            let _ = app.dispatch(Command::BoardDelete(BoardDelete { board: project }));
        }
    }
}
