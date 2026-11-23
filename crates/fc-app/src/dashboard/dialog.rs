//! The project dialog: a new project with its name, description, status and cover (DR1.1), or the details of an
//! existing one (DR1.3 status, description, cover, name).
//!
//! The cover is picked from the images and GIFs already on the boards (the asset folder is shared by every
//! project), or left automatic, which shows a thumbnail of the root board.
// ponytail: no "upload a new cover" yet; import an image to a board first (or `media_import` + `project_update`).

use super::{TEXT_SIZE, SMALL_SIZE, create_project, primary_button};
use super::card::paint_image_filling;
use crate::app::FrankApp;
use crate::media::MediaFrame;
use crate::projects::View;
use crate::theme;
use eframe::egui::{self, CornerRadius, Id, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use fc_core::command::BoardRename;
use fc_core::project_info::{ProjectCommand, ProjectStatus, ProjectUpdate};
use fc_core::{AssetId, BoardId, Command, ItemKind, MediaKind};
use std::collections::HashSet;

/// Images offered as covers, the project's own first.
const MAX_COVER_CHOICES: usize = 40;
const COVER_TILE: f32 = 56.0;
const DIALOG_WIDTH: f32 = 400.0;

/// The fields the dialog edits.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Fields {
    pub name: String,
    pub description: String,
    pub status: ProjectStatus,
    pub cover: Option<AssetId>,
    /// The template the new project's root board starts from (DR1.1.1). `None` = blank.
    pub template: Option<fc_core::templates::TemplateRef>,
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
    /// Template choices for a new project, collected once when the dialog opens.
    templates: Vec<fc_core::templates::query::TemplateSummary>,
}

pub(super) fn open_new(app: &mut FrankApp) {
    let fields = Fields {
        name: String::new(),
        description: String::new(),
        status: ProjectStatus::default(),
        cover: None,
        template: None,
    };
    let covers = cover_choices(app, None);
    let templates = crate::templates::choices(app);
    app.dashboard_ui.dialog = Some(ProjectDialog {
        project: None,
        original: fields.clone(),
        fields,
        covers,
        is_name_focus_pending: true,
        templates,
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
        templates: Vec::new(),
    });
}

/// What the user decided in the dialog this frame.
enum Outcome {
    Open,
    Save,
    Cancel,
}

pub(super) fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut dialog) = app.dashboard_ui.dialog.take() else { return };
    let title = if dialog.project.is_some() { "Project details" } else { "New project" };
    let mut outcome = Outcome::Open;
    let media = &mut app.media;
    let modal = egui::Modal::new(Id::unique("fc-project-dialog")).show(ctx, |ui| {
        ui.set_width(DIALOG_WIDTH);
        ui.label(RichText::new(title).font(theme::semibold(TEXT_SIZE + 3.0)).color(theme::text_primary()));
        ui.add_space(12.0);
        field_label(ui, "Name");
        let name_field = egui::TextEdit::singleline(&mut dialog.fields.name).hint_text("Untitled project");
        let name = ui.add(name_field.desired_width(f32::INFINITY));
        if dialog.is_name_focus_pending {
            dialog.is_name_focus_pending = false;
            name.request_focus();
        }
        ui.add_space(8.0);
        field_label(ui, "Description");
        let description = egui::TextEdit::multiline(&mut dialog.fields.description)
            .desired_rows(3)
            .desired_width(f32::INFINITY);
        ui.add(description.hint_text("What this project is about"));
        ui.add_space(8.0);
        field_label(ui, "Status");
        let status_box = egui::ComboBox::from_id_salt("fc-project-dialog-status");
        status_box.selected_text(dialog.fields.status.label()).show_ui(ui, |ui| {
            for status in ProjectStatus::ALL {
                ui.selectable_value(&mut dialog.fields.status, status, status.label());
            }
        });
        ui.add_space(8.0);
        field_label(ui, "Cover");
        cover_picker(ui, media, &dialog.covers, &mut dialog.fields.cover);
        if dialog.project.is_none() {
            ui.add_space(8.0);
            field_label(ui, "Start from");
            crate::templates::picker(ui, &dialog.templates, &mut dialog.fields.template);
        }
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            let confirm = if dialog.project.is_some() { "Save" } else { "Create" };
            let pressed_enter = name.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if primary_button(ui, confirm).clicked() || pressed_enter {
                outcome = Outcome::Save;
            }
            if ui.button("Cancel").clicked() {
                outcome = Outcome::Cancel;
            }
        });
    });
    if modal.should_close() && matches!(outcome, Outcome::Open) {
        outcome = Outcome::Cancel;
    }
    match outcome {
        Outcome::Open => app.dashboard_ui.dialog = Some(dialog),
        Outcome::Cancel => {}
        Outcome::Save => save(app, dialog),
    }
}

fn field_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::medium(SMALL_SIZE)).color(theme::text_secondary()));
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
        ui.painter().rect_filled(rect, CornerRadius::same(8), theme::bg_canvas());
        let auto = ui.painter().layout(
            "Auto".to_owned(),
            theme::regular(SMALL_SIZE),
            theme::text_secondary(),
            COVER_TILE,
        );
        ui.painter().galley(rect.center() - auto.size() * 0.5, auto, theme::text_secondary());
        ring(ui, rect, cover.is_none(), response.hovered());
        if response.on_hover_text("A thumbnail of the root board").clicked() {
            *cover = None;
        }
        let display_px = COVER_TILE * ui.ctx().pixels_per_point();
        for (asset, kind) in covers {
            let (rect, response) = ui.allocate_exact_size(vec2(COVER_TILE, COVER_TILE), Sense::click());
            match media.frame_sized(ui.ctx(), asset, *kind, false, false, display_px) {
                MediaFrame::Ready { texture, size } => paint_image_filling(ui, texture, size, rect, 8),
                MediaFrame::Loading | MediaFrame::Failed(_) => {
                    ui.painter().rect_filled(rect, CornerRadius::same(8), theme::bg_section());
                }
            }
            ring(ui, rect, cover.as_ref() == Some(asset), response.hovered());
            if response.clicked() {
                *cover = Some(asset.clone());
            }
        }
    });
    if covers.is_empty() {
        let hint = "Images you add to a board can be used as the cover.";
        ui.label(RichText::new(hint).font(theme::regular(SMALL_SIZE)).color(theme::text_secondary()));
    }
}

fn ring(ui: &Ui, rect: egui::Rect, is_chosen: bool, is_hovered: bool) {
    let stroke = match (is_chosen, is_hovered) {
        (true, _) => Stroke::new(2.0, theme::accent()),
        (false, true) => Stroke::new(1.0, theme::border_strong()),
        (false, false) => Stroke::new(1.0, theme::border()),
    };
    ui.painter().rect_stroke(rect, CornerRadius::same(8), stroke, StrokeKind::Inside);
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
