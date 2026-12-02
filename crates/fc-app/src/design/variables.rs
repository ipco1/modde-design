//! The Variables window (kit G-11, "Local variables"): the project's design variables (tokens, `fc_core::variables`)
//! by collection, with a column per mode of the collection. The left column lists the collections (the default one
//! and the project's own, with "New collection"); the table lists the collection's variables grouped by their
//! `group/` prefix, with "Create variable" (colour, number, string or boolean). A colour opens a picker with its
//! hex and the colour variables to alias; a number drags or types; a string types; a boolean switches. An alias
//! shows the variable it follows. A double-click on a name renames the variable (bound items follow it), on a mode's
//! header renames the mode; the header's plus adds a mode; a row's minus removes the variable (items bound to it
//! keep their last value).
//!
//! Every change is one `variables_set` Command (`Command::Variables`), which also re-resolves the items bound to
//! the variable on every board of the project. The window itself is view state (`DesignState::variables`).

use crate::app::FrankApp;
use crate::canvas;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, IconButtonSize, NavRow, NavTrailing};
use eframe::egui::{self, Margin, RectAlign, Sense, Ui, pos2, vec2};
use fc_core::variables::{
    self, CollectionSpec, ModeRename, Variable, VariableKind, VariableRename, VariableSpec, VariableValue,
    VariablesCommand, VariablesSet,
};
use fc_core::variables::Palette;
use fc_core::{BoardId, Command, Id, Rgba};
use std::sync::Arc;
use std::collections::BTreeMap;

/// The window's size, the collections column and a value column (kit G-11, 880 wide).
const WINDOW_WIDTH: f32 = 880.0;
const TABLE_HEIGHT: f32 = 360.0;
const COLLECTIONS_WIDTH: f32 = 184.0;
const NAME_COLUMN_WIDTH: f32 = 192.0;
const VALUE_COLUMN_WIDTH: f32 = 200.0;
const ROW_HEIGHT: f32 = 36.0;
const COLUMN_GAP: f32 = 12.0;
const PICKER_WIDTH: f32 = 220.0;
/// Height of the colour picker's list of variables to alias (screen points).
const ALIAS_LIST_HEIGHT: f32 = 160.0;
/// Where a name's icon centre and its text start in the name cell (screen points).
const NAME_ICON_INSET: f32 = 12.0;
const NAME_TEXT_INSET: f32 = 28.0;
/// The kinds "Create variable" offers, and the name a new one starts with, numbered when taken ("color-2").
const NEW_NAMES: [(VariableKind, &str, &str); 6] = [
    (VariableKind::Color, "color", "Colour"),
    (VariableKind::Number, "number", "Number"),
    (VariableKind::String, "text", "String"),
    (VariableKind::Boolean, "flag", "Boolean"),
    (VariableKind::Duration, "duration", "Duration"),
    (VariableKind::Easing, "easing", "Easing"),
];
/// The longest a duration field drags to (milliseconds); typing allows up to the variable kind's cap.
const DURATION_DRAG_MAX_MS: f64 = 10_000.0;
/// The left column's name for the project's default collection.
const DEFAULT_COLLECTION_LABEL: &str = "Default";

/// What the user changed in the window this frame, sent as one `variables_set`.
#[derive(Default)]
struct Edits {
    specs: Vec<VariableSpec>,
    removed: Vec<String>,
    renamed: Option<VariableRename>,
    collections: Vec<CollectionSpec>,
    mode_renames: Vec<ModeRename>,
    /// The default collection's new mode list.
    default_modes: Option<Vec<String>>,
}

impl Edits {
    fn is_empty(&self) -> bool {
        self.specs.is_empty()
            && self.removed.is_empty()
            && self.renamed.is_none()
            && self.collections.is_empty()
            && self.mode_renames.is_empty()
            && self.default_modes.is_none()
    }
}

/// The window's view state.
#[derive(Default)]
pub struct VariablesState {
    pub is_open: bool,
    /// The collection shown: `None` is the default one.
    collection: Option<String>,
    /// The mode being renamed (a double-click on its header) and the name typed so far.
    renaming_mode: Option<(String, String)>,
    search: String,
    /// The row picked last (accent row, kit G-11's `accent/default`).
    selected: Option<String>,
    /// The hex of the colour being picked, as typed so far.
    hex: String,
    /// The variable being renamed (a double-click on its name) and the name typed so far.
    renaming: Option<(String, String)>,
    /// The easing being typed (variable, mode, text) while it doesn't parse yet.
    easing_edit: Option<(String, String, String)>,
}

/// The open board's palette and the mode of one item, worked out once per board revision: `Palette::of` clones
/// every variable and `mode_of` walks the frames, too much for every frame of the properties panel.
#[derive(Default)]
pub struct PaletteCache {
    key: Option<(BoardId, u64)>,
    palette: Arc<Palette>,
    /// The last item whose mode was asked for, and that mode.
    mode: Option<(Id, String)>,
}

/// The open board's palette (`DesignState::palette`), cheap to call every frame.
pub fn palette(app: &mut FrankApp) -> Arc<Palette> {
    let key = (app.current, app.doc_revision);
    let cache = &mut app.design_ui.palette;
    if cache.key != Some(key) {
        cache.key = Some(key);
        cache.palette = Arc::new(Palette::of(&app.ws, app.current));
        cache.mode = None;
    }
    cache.palette.clone()
}

/// The mode `item` resolves its variables in (`variables::mode_of`), cached with the palette.
pub fn mode_of(app: &mut FrankApp, item: Id) -> String {
    let palette = palette(app);
    if palette.is_empty() {
        return String::new();
    }
    if let Some((cached, mode)) = &app.design_ui.palette.mode
        && *cached == item
    {
        return mode.clone();
    }
    let mode = variables::mode_of(&app.doc, &palette, item);
    app.design_ui.palette.mode = Some((item, mode.clone()));
    mode
}

/// Opens the window.
pub fn open(app: &mut FrankApp) {
    app.design_ui.variables.is_open = true;
}

/// Draws the window while it is open.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    if !app.design_ui.variables.is_open || !super::is_design_board(app) {
        return;
    }
    let palette = palette(app);
    let mut all: Vec<Variable> = palette.variables.values().cloned().collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    let mut collections: Vec<(String, Vec<String>)> =
        palette.collections.iter().map(|(name, modes)| (name.clone(), modes.clone())).collect();
    collections.sort();
    let mut edits = Edits::default();
    let mut is_closed = false;
    let state = &mut app.design_ui.variables;
    if state.collection.as_ref().is_some_and(|name| !palette.collections.contains_key(name)) {
        state.collection = None;
    }
    let modes = match &state.collection {
        Some(name) => palette.collections.get(name).cloned().unwrap_or_default(),
        None => palette.modes.clone(),
    };
    let modal = egui::Modal::new(egui::Id::unique("fc-design-variables"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim())
        .show(ctx, |ui| {
            ui.set_width(WINDOW_WIDTH);
            is_closed = title_bar(ui, state);
            ui.horizontal_top(|ui| {
                collections_column(ui, state, &all, &collections, &mut edits);
                ui.add_space(COLUMN_GAP);
                ui.vertical(|ui| table(ui, state, &all, &modes, &mut edits));
            });
        });
    if is_closed || modal.should_close() {
        app.design_ui.variables.is_open = false;
    }
    if edits.is_empty() {
        return;
    }
    let set = VariablesSet {
        board: app.current,
        variables: edits.specs,
        remove: edits.removed,
        rename: edits.renamed.into_iter().collect(),
        modes: edits.default_modes,
        collections: edits.collections,
        mode_renames: edits.mode_renames,
        ..VariablesSet::default()
    };
    canvas::emit(app, Command::Variables(VariablesCommand::Set(set)));
}

/// "Local variables", the search field and the close button. Returns whether close was clicked.
fn title_bar(ui: &mut Ui, state: &mut VariablesState) -> bool {
    let mut is_closed = false;
    ui.horizontal(|ui| {
        let title = egui::RichText::new("Local variables").font(theme::semibold(theme::UI_LG));
        ui.label(title.color(theme::text_primary()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            is_closed = widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Close").clicked();
            widgets::Input::search(&mut state.search).hint("Search").width(200.0).show(ui);
        });
    });
    ui.add_space(8.0);
    widgets::separator(ui);
    ui.add_space(8.0);
    is_closed
}

/// The collections column: the default collection and the project's own, each with its count, then "New
/// collection".
fn collections_column(
    ui: &mut Ui,
    state: &mut VariablesState,
    all: &[Variable],
    collections: &[(String, Vec<String>)],
    edits: &mut Edits,
) {
    ui.vertical(|ui| {
        ui.set_width(COLLECTIONS_WIDTH);
        caption(ui, "Collections");
        let names = std::iter::once(None).chain(collections.iter().map(|(name, _)| Some(name.clone())));
        for name in names {
            let count = all.iter().filter(|variable| variable.collection == name).count();
            let row = NavRow {
                icon: Some(Icon::FolderSimple),
                label: name.as_deref().unwrap_or(DEFAULT_COLLECTION_LABEL),
                trailing: NavTrailing::Count(count),
                is_selected: state.collection == name,
                is_enabled: true,
            };
            if widgets::nav_row(ui, &row).clicked() {
                state.collection = name;
            }
        }
        let (kind, size) = (widgets::ButtonKind::Ghost, widgets::ButtonSize::Small);
        if widgets::button(ui, kind, size, Some(Icon::Plus), "New collection").clicked() {
            let is_taken = |name: &str| collections.iter().any(|(known, _)| known == name);
            let name = (1..).map(|number| format!("collection-{number}")).find(|name| !is_taken(name));
            let name = name.expect("an unbounded series");
            // ponytail: a new collection starts with one mode, "value", as Figma's "Mode 1".
            edits.collections.push(CollectionSpec { name: name.clone(), modes: Some(vec!["value".into()]) });
            state.collection = Some(name);
        }
    });
}

fn caption(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
}

/// The variables of the picked collection: a header with the modes (and a plus that adds one), a row per variable
/// under its group's caption, "Create variable".
fn table(ui: &mut Ui, state: &mut VariablesState, all: &[Variable], modes: &[String], edits: &mut Edits) {
    ui.horizontal(|ui| {
        cell(ui, NAME_COLUMN_WIDTH, |ui| caption(ui, "Name"));
        for mode in modes {
            cell(ui, VALUE_COLUMN_WIDTH, |ui| mode_header(ui, state, mode, edits));
        }
        if modes.len() < variables::MAX_MODES
            && widgets::icon_button(ui, Icon::Plus, IconButtonSize::Small, false, "Add a mode").clicked()
        {
            let name = (2..).map(|number| format!("mode-{number}")).find(|name| !modes.contains(name));
            let mut new_modes = modes.to_vec();
            new_modes.extend(name);
            match &state.collection {
                Some(collection) => {
                    edits.collections.push(CollectionSpec { name: collection.clone(), modes: Some(new_modes) });
                }
                None => edits.default_modes = Some(new_modes),
            }
        }
    });
    widgets::separator(ui);
    let query = state.search.trim().to_lowercase();
    let shown: Vec<&Variable> = all
        .iter()
        .filter(|variable| variable.collection == state.collection)
        .filter(|variable| query.is_empty() || variable.name.to_lowercase().contains(&query))
        .collect();
    egui::ScrollArea::vertical().max_height(TABLE_HEIGHT).auto_shrink([false, true]).show(ui, |ui| {
        let mut group: Option<&str> = None;
        for variable in shown {
            let own_group = variable.name.rsplit_once('/').map(|(prefix, _)| prefix);
            if own_group.is_some() && own_group != group {
                ui.add_space(4.0);
                caption(ui, own_group.unwrap_or_default());
            }
            group = own_group;
            row(ui, state, variable, all, modes, edits);
        }
        let (kind, size) = (widgets::ButtonKind::Ghost, widgets::ButtonSize::Small);
        let create = widgets::button(ui, kind, size, Some(Icon::Plus), "Create variable");
        egui::Popup::menu(&create).frame(widgets::menu_frame()).show(|ui| {
            widgets::menu_header(ui, "Create variable");
            for (variable_kind, _, label) in NEW_NAMES {
                // Motion's kinds in their own group (pen `EOAAw`).
                if variable_kind == VariableKind::Duration {
                    widgets::menu_separator(ui);
                    widgets::menu_header(ui, "Motion");
                }
                let row_kind = widgets::MenuRowKind::Default;
                if widgets::menu_row(ui, row_kind, Some(kind_icon(variable_kind)), label, "").clicked() {
                    let name = new_name(all, variable_kind);
                    let mut spec = new_variable(&name, variable_kind);
                    spec.collection = state.collection.clone();
                    edits.specs.push(spec);
                    state.selected = Some(name);
                    ui.close();
                }
            }
        });
    });
}

/// A mode's column header, or its rename field after a double-click (Enter or a click away keeps it, Esc drops it).
fn mode_header(ui: &mut Ui, state: &mut VariablesState, mode: &str, edits: &mut Edits) {
    let is_renaming = state.renaming_mode.as_ref().is_some_and(|(from, _)| from == mode);
    if !is_renaming {
        let label = egui::RichText::new(mode_label(mode)).font(theme::regular(theme::UI_SM));
        let response = ui.add(egui::Label::new(label.color(theme::text_secondary())).sense(Sense::click()));
        let response = response.on_hover_text("Double-click to rename the mode");
        if response.double_clicked() {
            state.renaming_mode = Some((mode.to_owned(), mode.to_owned()));
        }
        return;
    }
    let Some((from, buffer)) = state.renaming_mode.as_mut() else { return };
    let field = widgets::Input::new(buffer).width(VALUE_COLUMN_WIDTH - COLUMN_GAP);
    let response = field.id_salt(("mode-rename", mode)).show(ui);
    if !response.has_focus() && !response.lost_focus() {
        response.request_focus();
    }
    let is_cancelled = ui.input(|input| input.key_pressed(egui::Key::Escape));
    if !response.lost_focus() && !is_cancelled {
        return;
    }
    let to = buffer.trim().to_owned();
    if !is_cancelled && !to.is_empty() && to != *from {
        edits.mode_renames.push(ModeRename { collection: state.collection.clone(), from: from.clone(), to });
    }
    state.renaming_mode = None;
}

fn kind_icon(kind: VariableKind) -> Icon {
    match kind {
        VariableKind::Color => Icon::Drop,
        VariableKind::Number => Icon::Hash,
        VariableKind::String => Icon::TextT,
        VariableKind::Boolean => Icon::ToggleLeft,
        VariableKind::Duration => Icon::Timer,
        VariableKind::Easing => Icon::BezierCurve,
    }
}

/// One variable: its icon and name, a value per mode, and the remove button on hover.
fn row(
    ui: &mut Ui,
    state: &mut VariablesState,
    variable: &Variable,
    all: &[Variable],
    modes: &[String],
    edits: &mut Edits,
) {
    let is_selected = state.selected.as_deref() == Some(variable.name.as_str());
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    if is_selected {
        ui.painter().rect_filled(rect, 0.0, theme::accent_subtle());
    } else if ui.rect_contains_pointer(rect) {
        ui.painter().rect_filled(rect, 0.0, theme::bg_hover());
    }
    if response.clicked() {
        state.selected = Some(variable.name.clone());
    }
    if response.double_clicked() {
        state.renaming = Some((variable.name.clone(), variable.name.clone()));
    }
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let mut row_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    cell(&mut row_ui, NAME_COLUMN_WIDTH, |ui| {
        let icon = kind_icon(variable.kind);
        let icon_center = ui.cursor().min + vec2(NAME_ICON_INSET, ROW_HEIGHT / 2.0);
        let icon_rect = egui::Rect::from_center_size(icon_center, egui::Vec2::splat(theme::ICON_SIZE));
        crate::icons::paint(ui.painter(), icon_rect, icon, theme::icon_secondary());
        ui.add_space(NAME_TEXT_INSET);
        name_cell(ui, state, variable, edits);
    });
    for mode in modes {
        let value = variable.value_in(mode, modes).cloned();
        cell(&mut row_ui, VALUE_COLUMN_WIDTH, |ui| {
            if let Some(changed) = value_cell(ui, state, variable, all, mode, value) {
                let values = BTreeMap::from([(mode.clone(), changed)]);
                let name = variable.name.clone();
                let collection = variable.collection.clone();
                let kind = Some(variable.kind);
                edits.specs.push(VariableSpec { name, values, kind, collection, ..VariableSpec::default() });
            }
        });
    }
    if ui.rect_contains_pointer(rect) {
        let remove_rect = egui::Rect::from_center_size(
            pos2(rect.right() - theme::ICON_BUTTON_SIZE, rect.center().y),
            egui::Vec2::splat(theme::ICON_BUTTON_SIZE),
        );
        let mut remove_ui = ui.new_child(egui::UiBuilder::new().max_rect(remove_rect));
        let remove = widgets::icon_button(&mut remove_ui, Icon::Minus, IconButtonSize::Small, false, "Remove variable");
        if remove.clicked() {
            edits.removed.push(variable.name.clone());
        }
    }
}

/// A variable's name, or the rename field after a double-click (Enter or a click away keeps it, Esc drops it).
fn name_cell(ui: &mut Ui, state: &mut VariablesState, variable: &Variable, edits: &mut Edits) {
    let is_renaming = state.renaming.as_ref().is_some_and(|(from, _)| *from == variable.name);
    if !is_renaming {
        // In a group, the name without its group (the caption above shows it).
        let short = variable.name.rsplit_once('/').map_or(variable.name.as_str(), |(_, last)| last);
        let text = egui::RichText::new(short).font(theme::regular(theme::UI_SM));
        ui.label(text.color(theme::text_primary()));
        return;
    }
    let Some((from, buffer)) = state.renaming.as_mut() else { return };
    let field_width = NAME_COLUMN_WIDTH - NAME_TEXT_INSET - COLUMN_GAP;
    let response = widgets::Input::new(buffer).width(field_width).id_salt(("variable-rename", from.as_str())).show(ui);
    if !response.has_focus() && !response.lost_focus() {
        response.request_focus();
    }
    let is_cancelled = ui.input(|input| input.key_pressed(egui::Key::Escape));
    if !response.lost_focus() && !is_cancelled {
        return;
    }
    let to = buffer.trim().to_owned();
    if !is_cancelled && !to.is_empty() && to != *from {
        edits.renamed = Some(VariableRename { from: from.clone(), to: to.clone() });
        state.selected = Some(to);
    }
    state.renaming = None;
}

/// A fixed-width cell of a row, content centred vertically.
fn cell(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    let height = ui.available_height().max(theme::FIELD_HEIGHT);
    ui.allocate_ui_with_layout(vec2(width, height), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(width);
        add(ui);
    });
}

/// The value of `variable` in `mode`, as a field for its kind, or the variable an alias follows. Returns the new
/// value when the user changed it.
fn value_cell(
    ui: &mut Ui,
    state: &mut VariablesState,
    variable: &Variable,
    all: &[Variable],
    mode: &str,
    value: Option<VariableValue>,
) -> Option<VariableValue> {
    let field_width = VALUE_COLUMN_WIDTH - COLUMN_GAP;
    if let Some(target) = value.as_ref().and_then(variables::alias_of) {
        let text = egui::RichText::new(format!("→ {target}")).font(theme::regular(theme::UI_SM));
        ui.label(text.color(theme::accent_text())).on_hover_text("An alias: it takes this variable's value");
        return None;
    }
    match variable.kind {
        VariableKind::Color => {
            let color = value.as_ref().and_then(variables::color_of).unwrap_or(Rgba::rgb(0, 0, 0));
            let aliases: Vec<&str> = all
                .iter()
                .filter(|other| other.kind == VariableKind::Color && other.name != variable.name)
                .map(|other| other.name.as_str())
                .collect();
            color_cell(ui, state, (&variable.name, mode), color, &aliases, field_width)
        }
        VariableKind::Number => {
            let mut number = value.as_ref().and_then(variables::number_of).unwrap_or(0.0);
            let field = egui::DragValue::new(&mut number).speed(0.5).max_decimals(2);
            let changed = widgets::drag_value(ui, field, field_width).changed();
            if changed { Some(VariableValue::Number(number)) } else { None }
        }
        VariableKind::Boolean => {
            let mut is_on = value.as_ref().and_then(variables::bool_of).unwrap_or(false);
            let changed = widgets::switch(ui, &mut is_on, "").changed();
            if changed { Some(VariableValue::Bool(is_on)) } else { None }
        }
        VariableKind::String => {
            let mut text = match value {
                Some(VariableValue::Text(text)) => text,
                Some(VariableValue::Number(number)) => number.to_string(),
                Some(VariableValue::Bool(is_on)) => is_on.to_string(),
                None => String::new(),
            };
            let id = ("variable", &variable.name, mode);
            let response = widgets::Input::new(&mut text).width(field_width).id_salt(id).show(ui);
            if response.changed() { Some(VariableValue::Text(text)) } else { None }
        }
        VariableKind::Duration => {
            let mut duration_ms = value.as_ref().and_then(variables::number_of).unwrap_or(0.0);
            let field = egui::DragValue::new(&mut duration_ms)
                .range(0.0..=DURATION_DRAG_MAX_MS)
                .speed(5.0)
                .max_decimals(0)
                .suffix(" ms");
            let changed = widgets::drag_value(ui, field, field_width).changed();
            if changed { Some(VariableValue::Number(duration_ms)) } else { None }
        }
        VariableKind::Easing => easing_cell(ui, state, (&variable.name, mode), value, field_width),
    }
}

/// An easing value: its text (`ease_out`, `cubic-bezier(0.2, 0, 0, 1)`, `spring(0.3)`), sent only once it parses,
/// so a half-typed curve never reaches the project.
fn easing_cell(
    ui: &mut Ui,
    state: &mut VariablesState,
    key: (&str, &str),
    value: Option<VariableValue>,
    width: f32,
) -> Option<VariableValue> {
    let stored = match value {
        Some(VariableValue::Text(text)) => text,
        Some(VariableValue::Number(_) | VariableValue::Bool(_)) | None => String::new(),
    };
    let is_editing = state.easing_edit.as_ref().is_some_and(|(name, mode, _)| name == key.0 && mode == key.1);
    let mut text = match &state.easing_edit {
        Some((_, _, text)) if is_editing => text.clone(),
        _ => stored.clone(),
    };
    let id = ("variable-easing", key.0, key.1);
    let response = widgets::Input::new(&mut text).width(width).id_salt(id).show(ui);
    let parses = fc_core::motion::timing::parse_easing(&text).is_ok();
    if response.changed() {
        state.easing_edit = Some((key.0.to_owned(), key.1.to_owned(), text.clone()));
    }
    if response.lost_focus() && is_editing {
        state.easing_edit = None;
    }
    let response = response.on_hover_text("A preset (ease_out), cubic-bezier(x1, y1, x2, y2) or spring(0.3)");
    if response.changed() && parses && text != stored { Some(VariableValue::Text(text)) } else { None }
}

/// A colour value: the kit's colour field with its hex; a click opens a picker and a hex field.
fn color_cell(
    ui: &mut Ui,
    state: &mut VariablesState,
    key: (&str, &str),
    color: Rgba,
    aliases: &[&str],
    width: f32,
) -> Option<VariableValue> {
    let [red, green, blue, alpha] = color.0;
    let chip = egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha);
    let hex = hex_of(color);
    let value = widgets::ColorFieldValue { color: chip, label: &hex, is_variable: false, opacity_percent: None };
    let field = widgets::color_field(ui, &value, width);
    if field.clicked() {
        state.hex = hex.clone();
    }
    let shown = egui::Popup::from_toggle_button_response(&field)
        .id(egui::Id::unique(("fc-variable-colour", key.0, key.1)))
        .frame(widgets::menu_frame().inner_margin(Margin::same(8)))
        .width(PICKER_WIDTH)
        .align(RectAlign::BOTTOM_START)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(PICKER_WIDTH);
            let mut edited = egui::ecolor::Hsva::from_srgba_unmultiplied(color.0);
            let alpha = egui::color_picker::Alpha::OnlyBlend;
            let mut picked = egui::color_picker::color_picker_hsva_2d(ui, &mut edited, alpha)
                .then(|| Rgba(edited.to_srgba_unmultiplied()));
            let typed = widgets::Input::new(&mut state.hex).hint("RRGGBB").width(PICKER_WIDTH).show(ui);
            if typed.changed()
                && let Some(parsed) = fc_core::color::Color16::from_hex(state.hex.trim())
            {
                picked = Some(Rgba::from(parsed));
            }
            let mut value = picked.map(|picked| VariableValue::Text(format!("#{}", hex_of(picked))));
            if !aliases.is_empty() {
                widgets::menu_header(ui, "Alias of");
                egui::ScrollArea::vertical().max_height(ALIAS_LIST_HEIGHT).show(ui, |ui| {
                    for name in aliases {
                        if widgets::menu_row(ui, widgets::MenuRowKind::Default, None, name, "").clicked() {
                            value = Some(VariableValue::Text(format!("${name}")));
                            ui.close();
                        }
                    }
                });
            }
            value
        });
    shown.and_then(|inner| inner.inner)
}

/// `RRGGBB`, or `RRGGBBAA` when the colour isn't opaque.
pub(crate) fn hex_of(color: Rgba) -> String {
    let [red, green, blue, alpha] = color.0;
    if alpha == u8::MAX {
        return format!("{red:02X}{green:02X}{blue:02X}");
    }
    format!("{red:02X}{green:02X}{blue:02X}{alpha:02X}")
}

/// A mode's name as a column header: `light` → "Light".
pub(crate) fn mode_label(mode: &str) -> String {
    let mut chars = mode.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The first free name of the "color", "color-2"… series for a new variable of `kind`.
fn new_name(all: &[Variable], kind: VariableKind) -> String {
    let base = NEW_NAMES.iter().find(|(named, _, _)| *named == kind).map_or("variable", |(_, base, _)| *base);
    let is_taken = |name: &str| all.iter().any(|variable| variable.name == name);
    if !is_taken(base) {
        return base.to_owned();
    }
    (2..).map(|number| format!("{base}-{number}")).find(|name| !is_taken(name)).expect("an unbounded series")
}

/// A new variable of `kind` with a starting value in every mode.
fn new_variable(name: &str, kind: VariableKind) -> VariableSpec {
    // ponytail: new variables start black, 0 or empty, as in Figma; there is no kit default.
    let value = match kind {
        VariableKind::Color => VariableValue::Text("#000000".to_owned()),
        VariableKind::Number => VariableValue::Number(0.0),
        VariableKind::String => VariableValue::Text(String::new()),
        VariableKind::Boolean => VariableValue::Bool(true),
        // ponytail: a new duration starts at 300 ms and a new easing at ease_out (Figma's smart animate defaults).
        VariableKind::Duration => VariableValue::Number(300.0),
        VariableKind::Easing => VariableValue::Text("ease_out".to_owned()),
    };
    VariableSpec { name: name.to_owned(), value: Some(value), kind: Some(kind), ..VariableSpec::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variable(name: &str) -> Variable {
        Variable { name: name.to_owned(), kind: VariableKind::Color, values: BTreeMap::new(), collection: None }
    }

    #[test]
    fn a_new_variable_takes_the_first_free_name_of_its_kind() {
        assert_eq!(new_name(&[], VariableKind::Color), "color");
        assert_eq!(new_name(&[variable("color"), variable("color-2")], VariableKind::Color), "color-3");
        assert_eq!(new_name(&[variable("color")], VariableKind::Number), "number");
    }

    #[test]
    fn colours_show_as_hex_with_alpha_only_when_translucent() {
        assert_eq!(hex_of(Rgba::rgb(0, 112, 214)), "0070D6");
        assert_eq!(hex_of(Rgba([255, 0, 0, 128])), "FF000080");
        assert_eq!(mode_label("dark"), "Dark");
    }
}
