//! Project labels in the app (DR7.4): the "Labels ▸" picker on the selection (find, tick, create on the fly), the
//! label manager window (rename, recolour, delete, usage per board, packs, tags without a label) and the label
//! filter that highlights matching items on the canvas and lists them across the project.
//!
//! Usage counts walk every board of the project and parse texts with a `#`, so they are worked out once per change
//! (keyed on `doc_revision` and the open board) and only while the manager is open. Filter matches are worked out the
//! same way for the open board.

use super::badges::label_colors;
use crate::app::FrankApp;
use crate::color_picker;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, RichText, Sense, Stroke, vec2};
use fc_core::color::ColorRef;
use fc_core::color::palette::PaletteColor;
use fc_core::command::Command;
use fc_core::ids::LabelId;
use fc_core::labels::{
    self, LabelAssign, LabelCommand, LabelCreate, LabelDelete, LabelPack, LabelPackAdd, LabelUnassign, LabelUpdate,
    LabelUsage, LabelledItems,
};
use fc_core::model::Id;
use fc_core::project_info::Label;
use fc_core::workspace::BoardId;
use std::collections::{HashMap, HashSet};

/// Width of the label picker submenu (points).
const PICKER_WIDTH: f32 = 220.0;
/// Height of one label row in the picker and the manager (points), on the 4 px grid.
const ROW_HEIGHT: f32 = 28.0;
/// Diameter of a label's colour dot (points).
const DOT_SIZE: f32 = 12.0;
/// Size of the row icons (points).
const ROW_ICON: f32 = 16.0;
/// Width of the label manager window (points).
const MANAGER_WIDTH: f32 = 360.0;
/// Most label rows the manager shows before it scrolls (rows of `ROW_HEIGHT`).
const MANAGER_LIST_HEIGHT: f32 = ROW_HEIGHT * 10.0;
/// Colours given to new labels in turn, so labels made on the fly differ.
// ponytail: the order is mine; the spec doesn't give label colours.
const NEW_LABEL_COLORS: [PaletteColor; 9] = [
    PaletteColor::Blue,
    PaletteColor::Teal,
    PaletteColor::Green,
    PaletteColor::Yellow,
    PaletteColor::Orange,
    PaletteColor::Red,
    PaletteColor::Pink,
    PaletteColor::Purple,
    PaletteColor::Brown,
];

/// The label manager's edits in progress.
#[derive(Default)]
pub(crate) struct ManagerState {
    /// The label whose name field is focused, and what it holds.
    renaming: Option<(LabelId, String)>,
    /// The "New label" field.
    new_name: String,
}

/// Derived label data, rebuilt when the key changes.
#[derive(Default)]
pub(crate) struct LabelCache {
    usage_key: Option<(u64, BoardId)>,
    usage: Vec<LabelUsage>,
    hashtags: Vec<String>,
    matches_key: Option<(u64, BoardId, LabelId)>,
    matches: HashSet<Id>,
    groups_key: Option<(u64, BoardId, LabelId)>,
    groups: Vec<LabelledItems>,
}

/// How many of the selected items have a label.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Coverage {
    None,
    Some,
    All,
}

// ------------------------------------------------------------------ picker

/// "Labels ▸" for the selection.
pub fn menu(app: &mut FrankApp, ui: &mut egui::Ui) {
    ui.menu_button("Labels", |ui| picker(app, ui));
}

fn picker(app: &mut FrankApp, ui: &mut egui::Ui) {
    ui.set_min_width(PICKER_WIDTH);
    let board = app.current;
    let items = app.sel.items.clone();
    let project_labels = app.ws.project_info(board).labels.clone();
    let field = egui::TextEdit::singleline(&mut app.organise_ui.label_query).hint_text("Find or create a label");
    let field = ui.add(field.desired_width(PICKER_WIDTH));
    if !field.has_focus() && app.organise_ui.label_query.is_empty() {
        field.request_focus();
    }
    let query = app.organise_ui.label_query.trim().to_owned();
    let mut commands = Vec::new();
    let labels_by_item: HashMap<Id, &[LabelId]> =
        app.doc.items.iter().map(|item| (item.id, item.labels.as_slice())).collect();
    let selected: Vec<&[LabelId]> = items.iter().filter_map(|id| labels_by_item.get(id).copied()).collect();
    let lowered = query.to_lowercase();
    for label in project_labels.iter().filter(|label| label.name.to_lowercase().contains(&lowered)) {
        let coverage = coverage(&selected, label.id);
        if label_row(ui, app, label, coverage).clicked() {
            let labels = vec![label.id];
            let items = items.clone();
            let command = match coverage {
                Coverage::All => LabelCommand::Unassign(LabelUnassign { board, items, labels }),
                Coverage::None | Coverage::Some => LabelCommand::Assign(LabelAssign { board, items, labels }),
            };
            commands.push(Command::Label(command));
        }
    }
    let is_new = !query.is_empty() && labels::find_by_name(&project_labels, &query).is_none();
    let wants_create = is_new && field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    if is_new && (ui.button(format!("Create \"{query}\"")).clicked() || wants_create) {
        create_and_assign(app, &query, &items);
        app.organise_ui.label_query.clear();
    }
    if project_labels.is_empty() && query.is_empty() {
        ui.label(RichText::new("Type a name to create the first label").color(theme::text_secondary()));
    }
    ui.separator();
    if ui.button("Manage labels…").clicked() {
        app.organise_ui.is_manager_open = true;
        ui.close();
    }
    for command in commands {
        crate::canvas::emit(app, command);
    }
}

fn coverage(selected: &[&[LabelId]], label: LabelId) -> Coverage {
    let count = selected.iter().filter(|labels| labels.contains(&label)).count();
    match count {
        0 => Coverage::None,
        count if count == selected.len() => Coverage::All,
        _ => Coverage::Some,
    }
}

/// One clickable label row: colour dot, name, and a check (all) or a dash (some) on the right.
fn label_row(ui: &mut egui::Ui, app: &FrankApp, label: &Label, coverage: Coverage) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, 6.0, theme::bg_hover());
    }
    let (fill, _) = label_colors(label.color, app.ws.project_info(app.current));
    let dot = egui::pos2(rect.left() + 8.0 + DOT_SIZE * 0.5, rect.center().y);
    painter.circle(dot, DOT_SIZE * 0.5, fill, Stroke::new(1.0, theme::border_strong()));
    let text = painter.layout_no_wrap(label.name.clone(), theme::regular(13.0), theme::text_primary());
    painter.galley(egui::pos2(dot.x + DOT_SIZE, rect.center().y - text.size().y * 0.5), text, theme::text_primary());
    let mark_center = egui::pos2(rect.right() - 16.0, rect.center().y);
    let mark_rect = egui::Rect::from_center_size(mark_center, vec2(ROW_ICON, ROW_ICON));
    match coverage {
        Coverage::All => icons::paint(painter, mark_rect, Icon::Check, theme::accent()),
        Coverage::Some => {
            let half = vec2(4.0, 0.0);
            let dash = [mark_rect.center() - half, mark_rect.center() + half];
            painter.line_segment(dash, Stroke::new(2.0, theme::text_secondary()));
        }
        Coverage::None => {}
    }
    response
}

/// Creates a label named `name` in the open board's project and puts it on `items`.
pub fn create_and_assign(app: &mut FrankApp, name: &str, items: &[Id]) {
    let board = app.current;
    let count = app.ws.project_info(board).labels.len();
    let color = ColorRef::Palette { name: NEW_LABEL_COLORS[count % NEW_LABEL_COLORS.len()] };
    let create = LabelCreate { project: board, name: name.to_owned(), color: Some(color) };
    let Ok(outcome) = app.dispatch(Command::Label(LabelCommand::Create(create))) else { return };
    if items.is_empty() {
        return;
    }
    let assign = LabelAssign { board, items: items.to_vec(), labels: outcome.labels };
    crate::canvas::emit(app, Command::Label(LabelCommand::Assign(assign)));
}

// ------------------------------------------------------------------ filter

/// The items on the open board that the label filter highlights; `None` without a filter.
pub fn filter_matches(app: &mut FrankApp) -> Option<&HashSet<Id>> {
    let label = app.organise_ui.filter?;
    let info = app.ws.project_info(app.current);
    if !info.labels.iter().any(|known| known.id == label) {
        app.organise_ui.filter = None;
        return None;
    }
    let key = (app.doc_revision, app.current, label);
    let cache = &mut app.organise_ui.cache;
    if cache.matches_key != Some(key) {
        cache.matches = labels::matching(&app.doc, label, &info.labels, info.uses_hashtags).into_iter().collect();
        cache.matches_key = Some(key);
    }
    Some(&app.organise_ui.cache.matches)
}

/// Turns the filter on for `label`, or off when it is already on.
pub fn toggle_filter(app: &mut FrankApp, label: LabelId) {
    let filter = &mut app.organise_ui.filter;
    *filter = if *filter == Some(label) { None } else { Some(label) };
}

/// Opens `board` with `items` selected and in view (a row of the filter's list).
fn show_items(app: &mut FrankApp, board: BoardId, items: &[Id]) {
    if board != app.current {
        app.open_board(board);
    }
    app.sel.items = items.to_vec();
    app.sel.link = None;
    app.canvas.view.fit_selection_requested = true;
}

// ------------------------------------------------------------------ manager

pub fn manager_window(app: &mut FrankApp, ctx: &egui::Context) {
    if !app.organise_ui.is_manager_open {
        return;
    }
    refresh_usage(app);
    let project = app.ws.project_of(app.current);
    let project_name = app.ws.board(project).map(|board| board.name.clone()).unwrap_or_default();
    let mut is_open = true;
    let mut commands: Vec<Command> = Vec::new();
    let mut go_to: Option<(BoardId, Vec<Id>)> = None;
    egui::Window::new(format!("Labels in {project_name}"))
        .id(egui::Id::unique("fc-label-manager"))
        .open(&mut is_open)
        .collapsible(false)
        .resizable(false)
        .default_width(MANAGER_WIDTH)
        .show(ctx, |ui| {
            ui.set_width(MANAGER_WIDTH);
            label_list(app, ui, &mut commands);
            ui.add_space(8.0);
            new_label_row(app, ui, &mut commands);
            packs_row(app, ui, &mut commands);
            hashtag_row(app, ui, &mut commands);
            filter_list(app, ui, &mut go_to);
        });
    if !is_open {
        app.organise_ui.is_manager_open = false;
    }
    for command in commands {
        // A refusal (a name in use) shows in the status line.
        let _ = app.dispatch(command);
    }
    if let Some((board, items)) = go_to {
        show_items(app, board, &items);
    }
}

fn refresh_usage(app: &mut FrankApp) {
    let key = (app.doc_revision, app.current);
    if app.organise_ui.cache.usage_key == Some(key) {
        return;
    }
    let open = Some((app.current, &app.doc));
    app.organise_ui.cache.usage = labels::usage(&app.ws, app.current, open);
    app.organise_ui.cache.hashtags = labels::unlabelled_hashtags(&app.ws, app.current, open);
    app.organise_ui.cache.usage_key = Some(key);
}

/// One row per label: colour, name, usage, filter and delete.
fn label_list(app: &mut FrankApp, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
    let rows = app.organise_ui.cache.usage.clone();
    if rows.is_empty() {
        ui.label(RichText::new("No labels yet. Add one below, or a ready-made pack.").color(theme::text_secondary()));
        return;
    }
    let project = app.ws.project_info(app.current).clone();
    egui::ScrollArea::vertical().max_height(MANAGER_LIST_HEIGHT).show(ui, |ui| {
        for row in &rows {
            ui.horizontal(|ui| {
                ui.set_height(ROW_HEIGHT);
                color_button(ui, &row.label, &project, commands);
                name_field(app, ui, &row.label, commands);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let delete = icons::icon_button(ui, Icon::Trash, ROW_ICON, false).on_hover_text("Delete label");
                    if delete.clicked() {
                        commands.push(Command::Label(LabelCommand::Delete(LabelDelete { label: row.label.id })));
                    }
                    let is_filtered = app.organise_ui.filter == Some(row.label.id);
                    let filter = icons::icon_button(ui, Icon::Eye, ROW_ICON, is_filtered);
                    if filter.on_hover_text("Highlight the items with this label").clicked() {
                        toggle_filter(app, row.label.id);
                    }
                    let count = ui.label(RichText::new(row.count.to_string()).color(theme::text_secondary()));
                    count.on_hover_text(usage_tooltip(row));
                });
            });
        }
    });
}

fn usage_tooltip(row: &LabelUsage) -> String {
    if row.boards.is_empty() {
        return "Not used yet".to_owned();
    }
    let lines: Vec<String> = row.boards.iter().map(|board| format!("{}: {}", board.name, board.count)).collect();
    lines.join("\n")
}

fn color_button(
    ui: &mut egui::Ui,
    label: &Label,
    project: &fc_core::project_info::ProjectInfo,
    commands: &mut Vec<Command>,
) {
    let (fill, _) = label_colors(label.color, project);
    let (rect, response) = ui.allocate_exact_size(vec2(ROW_HEIGHT, ROW_HEIGHT), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, theme::bg_hover());
    }
    ui.painter().circle(rect.center(), DOT_SIZE * 0.5, fill, Stroke::new(1.0, theme::border_strong()));
    let response = response.on_hover_text("Change colour");
    egui::Popup::menu(&response).show(|ui| {
        let mut color = label.color;
        if color_picker::pick(ui, &mut color, project) {
            let update = LabelUpdate { label: label.id, name: None, color: Some(color) };
            commands.push(Command::Label(LabelCommand::Update(update)));
        }
    });
}

/// The label's name, editable in place; the rename is sent when the field loses focus.
fn name_field(app: &mut FrankApp, ui: &mut egui::Ui, label: &Label, commands: &mut Vec<Command>) {
    let manager = &mut app.organise_ui.manager;
    let mut text = match &manager.renaming {
        Some((id, text)) if *id == label.id => text.clone(),
        _ => label.name.clone(),
    };
    let field = egui::TextEdit::singleline(&mut text).desired_width(MANAGER_WIDTH * 0.5);
    let response = ui.add(field);
    if response.gained_focus() || response.changed() {
        manager.renaming = Some((label.id, text.clone()));
    }
    if response.lost_focus() {
        manager.renaming = None;
        if text.trim() != label.name && !text.trim().is_empty() {
            let update = LabelUpdate { label: label.id, name: Some(text), color: None };
            commands.push(Command::Label(LabelCommand::Update(update)));
        }
    }
}

fn new_label_row(app: &mut FrankApp, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
    ui.horizontal(|ui| {
        let field = egui::TextEdit::singleline(&mut app.organise_ui.manager.new_name).hint_text("New label");
        let response = ui.add(field.desired_width(MANAGER_WIDTH * 0.6));
        let is_entered = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let name = app.organise_ui.manager.new_name.trim().to_owned();
        if (ui.add_enabled(!name.is_empty(), egui::Button::new("Add")).clicked() || is_entered) && !name.is_empty() {
            let count = app.ws.project_info(app.current).labels.len();
            let color = ColorRef::Palette { name: NEW_LABEL_COLORS[count % NEW_LABEL_COLORS.len()] };
            let create = LabelCreate { project: app.current, name, color: Some(color) };
            commands.push(Command::Label(LabelCommand::Create(create)));
            app.organise_ui.manager.new_name.clear();
        }
    });
}

fn packs_row(app: &FrankApp, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Add a pack:").color(theme::text_secondary()));
        for pack in LabelPack::ALL {
            let names: Vec<&str> = pack.labels().iter().map(|(name, _)| *name).collect();
            if ui.button(pack.title()).on_hover_text(names.join(", ")).clicked() {
                commands.push(Command::Label(LabelCommand::PackAdd(LabelPackAdd { project: app.current, pack })));
            }
        }
    });
}

/// With hashtags on, the project's `#tags` that no label is named after, each a button that creates the label.
fn hashtag_row(app: &FrankApp, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
    let tags = &app.organise_ui.cache.hashtags;
    if tags.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Tags without a label:").color(theme::text_secondary()));
        for tag in tags {
            if ui.button(format!("#{tag}")).on_hover_text("Create this label").clicked() {
                let create = LabelCreate { project: app.current, name: tag.clone(), color: None };
                commands.push(Command::Label(LabelCommand::Create(create)));
            }
        }
    });
}

/// While a filter is on: the items with that label on each board of the project, a button per board.
fn filter_list(app: &mut FrankApp, ui: &mut egui::Ui, go_to: &mut Option<(BoardId, Vec<Id>)>) {
    let Some(label) = app.organise_ui.filter else { return };
    let key = (app.doc_revision, app.current, label);
    if app.organise_ui.cache.groups_key != Some(key) {
        app.organise_ui.cache.groups = labels::items_with(&app.ws, app.current, label, Some((app.current, &app.doc)));
        app.organise_ui.cache.groups_key = Some(key);
    }
    ui.separator();
    let labels = &app.ws.project_info(app.current).labels;
    let name = labels.iter().find(|known| known.id == label).map(|known| known.name.clone());
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("Items with {}", name.unwrap_or_default())).strong());
        if ui.small_button("Clear filter").clicked() {
            app.organise_ui.filter = None;
        }
    });
    let groups = &app.organise_ui.cache.groups;
    if groups.is_empty() {
        ui.label(RichText::new("No items have this label").color(theme::text_secondary()));
    }
    for group in groups {
        let text = format!("{} · {}", group.name, group.items.len());
        let response = ui.add(egui::Button::new(text).frame(false));
        if response.on_hover_text("Open the board with these items selected").clicked() {
            *go_to = Some((group.board, group.items.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_tells_none_some_and_all_apart() {
        let fog = LabelId(1);
        let with: &[LabelId] = &[fog];
        let without: &[LabelId] = &[];
        assert_eq!(coverage(&[with, with], fog), Coverage::All);
        assert_eq!(coverage(&[with, without], fog), Coverage::Some);
        assert_eq!(coverage(&[without], fog), Coverage::None);
    }
}
