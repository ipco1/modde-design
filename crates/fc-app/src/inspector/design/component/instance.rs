//! The instance panel (kit `Props/Instance`, C6.2, C8.2, C5.10): the main's name in violet with Go to main, Reset all
//! changes, Detach and a "…" menu; the Instance row that opens the swap picker; a row per variant property and per
//! component property; and the Changes list, each row with its own reset.
//!
//! Several instances of one or more components show the properties they share: a value that differs reads
//! "Mixed", and a change goes to every instance in one `design_apply`. An instance whose main was deleted keeps its
//! look and offers "Restore main component".
//!
//! Text fields send their change on Enter or when the field loses focus, never per key. Every action is one of
//! `design/component_actions.rs`.

use super::super::{hint, wide_button};
use super::{FIELD_WIDTH, InstanceButton, instance_buttons, title};
use crate::app::FrankApp;
use crate::design::component_actions::{self as actions, Change};
use crate::design::component_picker::{self, Kind};
use crate::icons::{self, Icon};
use crate::inspector::design::panel::titled_section;
use crate::theme;
use crate::widgets::{self, CheckState, MenuRowKind};
use eframe::egui::{self, Align2, Pos2, Sense, vec2};
use fc_core::components::{self, ComponentProperty, Group, PropertyKind, PropertyValue};
use fc_core::{Document, Id};
use std::collections::BTreeMap;

/// The panel of a layer inside an instance (kit "Layer in instance"): its way back to the main and to the instance,
/// and what it changed on itself with a reset for each.
pub(in crate::inspector::design) fn part_panel(
    app: &mut FrankApp,
    ui: &mut egui::Ui,
    item: &fc_core::Item,
    source: Id,
) {
    let changes = actions::own_changes(item);
    let buttons = [
        widgets::panel::HeaderAction::new(Icon::ArrowCounterClockwise, "Reset changes on this layer")
            .enabled(!changes.is_empty()),
        widgets::panel::HeaderAction::new(Icon::Diamond, "Select instance"),
        widgets::panel::HeaderAction::new(Icon::Target, "Go to main component"),
    ];
    let mut todos = Vec::new();
    titled_section(
        ui,
        ("Inside an instance", theme::text_primary()),
        &buttons,
        |ui, responses| {
            if responses[0].clicked() {
                todos.push(Todo::Reset {
                    node: item.id,
                    groups: None,
                    properties: None,
                });
            }
            if responses[1].clicked() {
                todos.push(Todo::SelectInstance(item.id));
            }
            if responses[2].clicked() {
                todos.push(Todo::GoToSource(source));
            }
            hint(ui, "Changes here are kept as overrides of the instance.");
            if !changes.is_empty() {
                let total = changes.len();
                changes_list(ui, &changes, total, &mut todos);
            }
        },
    );
    run(app, &[item.id], todos);
}

/// What a "Mixed" value reads as.
const MIXED: &str = "Mixed";
/// Height of a row of the Changes list, and the diameter of its dot (4 px grid).
const CHANGE_ROW_HEIGHT: f32 = 24.0;
const CHANGE_DOT: f32 = 6.0;
/// Padding and gap of the warning card of a missing main.
const CARD_PADDING: f32 = 8.0;
const CARD_GAP: f32 = 8.0;

/// A variant property of the instances' sets: its values and the one the instances have (`None`: they differ).
struct VariantRow {
    name: String,
    options: Vec<String>,
    value: Option<String>,
}

/// A component property the instances share, with its value (`None`: they differ).
struct PropertyRow {
    definition: ComponentProperty,
    value: Option<PropertyValue>,
    /// For an instance swap: the name of the main it shows.
    swap_label: String,
}

/// What the selected instances look like together.
struct Shared {
    instances: Vec<Id>,
    /// The main's name, "Mixed" when the instances have different mains, or the instance's own name for a missing one.
    main_label: String,
    is_main_mixed: bool,
    is_main_missing: bool,
    has_changes: bool,
    can_detach: bool,
    variants: Vec<VariantRow>,
    properties: Vec<PropertyRow>,
}

/// What the panel asks for once it is drawn.
enum Todo {
    GoToSource(Id),
    SelectInstance(Id),
    Reset {
        node: Id,
        groups: Option<Vec<Group>>,
        properties: Option<Vec<String>>,
    },
    ResetAll,
    Push,
    SelectAll,
    Detach,
    GoToMain,
    Restore,
    OpenSwap(Pos2),
    OpenPropertySwap(String, Pos2),
    SetProperty(String, PropertyValue),
    SetVariant(String, String),
}

/// The instance panel for one or several placed instances.
pub(in crate::inspector::design) fn panel(app: &mut FrankApp, ui: &mut egui::Ui, instances: &[Id]) {
    crate::design::assets::refresh_library_pages(app);
    let Some(shared) = Shared::gather(&app.doc, instances) else {
        return;
    };
    let changes = if instances.len() == 1 {
        cached_changes(app, ui.ctx(), instances[0])
    } else {
        (Vec::new(), 0)
    };
    let mut todos = Vec::new();
    let buttons = instance_buttons(
        shared.can_detach,
        shared.has_changes,
        (!shared.is_main_mixed && instances.len() == 1).then_some(!shared.is_main_missing),
    );
    let header: Vec<widgets::panel::HeaderAction<'static>> = buttons
        .iter()
        .filter(|(button, _)| !shared.is_main_missing || *button == InstanceButton::More)
        .map(|(_, action)| *action)
        .collect();
    let shown: Vec<InstanceButton> = buttons
        .iter()
        .map(|(button, _)| *button)
        .filter(|button| !shared.is_main_missing || *button == InstanceButton::More)
        .collect();
    let name = if instances.len() > 1 {
        format!("{} instances", instances.len())
    } else {
        shared.main_label.clone()
    };
    let title = if shared.is_main_missing {
        (name.as_str(), theme::text_primary())
    } else {
        title(&name)
    };
    titled_section(ui, title, &header, |ui, responses| {
        for (button, response) in shown.iter().zip(responses) {
            handle_header_button(ui, *button, response, &shared, &mut todos);
        }
        if shared.is_main_missing {
            missing_card(ui, &mut todos);
        }
        rows(ui, &shared, &mut todos);
        if !changes.0.is_empty() {
            changes_list(ui, &changes.0, changes.1, &mut todos);
        }
    });
    run(app, &shared.instances, todos);
}

impl Shared {
    fn gather(doc: &Document, instances: &[Id]) -> Option<Shared> {
        let mut mains = Vec::new();
        for id in instances {
            mains.push(doc.item(*id).and_then(components::instance)?.main);
        }
        let first_main = *mains.first()?;
        let is_main_mixed = mains.iter().any(|main| *main != first_main);
        let is_main_missing = instances.len() == 1 && doc.item(first_main).is_none();
        let main_label = if is_main_mixed {
            MIXED.to_owned()
        } else if let Some(main) = doc.item(first_main) {
            actions::main_label(doc, main)
        } else {
            doc.item(instances[0])
                .map_or_else(String::new, |item| item.name.clone())
        };
        Some(Shared {
            instances: instances.to_vec(),
            main_label,
            is_main_mixed,
            is_main_missing,
            has_changes: instances.iter().any(|id| components::has_changes(doc, *id)),
            can_detach: instances.iter().all(|id| {
                doc.item(*id)
                    .and_then(components::instance)
                    .is_some_and(|i| i.source.is_none())
            }),
            variants: if is_main_missing {
                Vec::new()
            } else {
                variant_rows(doc, instances)
            },
            properties: if is_main_missing {
                Vec::new()
            } else {
                property_rows(doc, instances)
            },
        })
    }
}

/// The variant properties every instance's set has, with their values.
fn variant_rows(doc: &Document, instances: &[Id]) -> Vec<VariantRow> {
    let per_instance: Vec<BTreeMap<String, (Vec<String>, String)>> =
        instances.iter().map(|id| variants_of(doc, *id)).collect();
    let Some(first) = per_instance.first() else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for name in first.keys() {
        if !per_instance.iter().all(|other| other.contains_key(name)) {
            continue;
        }
        let mut options: Vec<String> = Vec::new();
        for other in &per_instance {
            for option in &other[name].0 {
                if !options.contains(option) {
                    options.push(option.clone());
                }
            }
        }
        let value = &first[name].1;
        let is_same = per_instance.iter().all(|other| other[name].1 == *value);
        rows.push(VariantRow {
            name: name.clone(),
            options,
            value: is_same.then(|| value.clone()),
        });
    }
    rows
}

/// One instance's variant properties: each with the values its set's variants have, and the instance's own.
fn variants_of(doc: &Document, instance: Id) -> BTreeMap<String, (Vec<String>, String)> {
    let mut found: BTreeMap<String, (Vec<String>, String)> = BTreeMap::new();
    let Some(main) = doc
        .item(instance)
        .and_then(components::instance)
        .map(|inner| inner.main)
    else {
        return found;
    };
    let Some(components::ComponentRole::Main(current)) = doc.item(main).and_then(components::role) else {
        return found;
    };
    let Some(set) = doc.item(main).and_then(|item| item.frame) else {
        return found;
    };
    for variant in doc.items.iter().filter(|other| other.frame == Some(set)) {
        let Some(components::ComponentRole::Main(other)) = &variant.component else {
            continue;
        };
        for (name, value) in &other.variant {
            let Some(chosen) = current.variant.get(name) else {
                continue;
            };
            let entry = found
                .entry(name.clone())
                .or_insert_with(|| (Vec::new(), chosen.clone()));
            if !entry.0.contains(value) {
                entry.0.push(value.clone());
            }
        }
    }
    found
}

/// The component properties every instance's main defines (same name and kind), with their values.
fn property_rows(doc: &Document, instances: &[Id]) -> Vec<PropertyRow> {
    let inner = |id: &Id| doc.item(*id).and_then(components::instance);
    let Some(first) = instances.first().and_then(inner) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for definition in components::definitions(doc, first.main) {
        let mut values = Vec::new();
        let mut is_shared = true;
        for id in instances {
            let Some(instance) = inner(id) else { return rows };
            let own = components::definitions(doc, instance.main)
                .into_iter()
                .find(|d| d.name == definition.name);
            let Some(own) = own.filter(|own| own.kind == definition.kind) else {
                is_shared = false;
                break;
            };
            values.push(
                instance
                    .properties
                    .get(&definition.name)
                    .cloned()
                    .unwrap_or(own.default),
            );
        }
        if !is_shared {
            continue;
        }
        let same = values.windows(2).all(|pair| pair[0] == pair[1]);
        let value = same.then(|| values.remove(0));
        let swap_label = match &value {
            Some(PropertyValue::Component(main)) => doc
                .item(*main)
                .map_or_else(String::new, |item| actions::main_label(doc, item)),
            _ => String::new(),
        };
        rows.push(PropertyRow {
            definition,
            value,
            swap_label,
        });
    }
    rows
}

/// The Changes list of an instance, rebuilt only when the board changed (it walks the instance's subtree).
fn cached_changes(app: &FrankApp, ctx: &egui::Context, instance: Id) -> (Vec<Change>, usize) {
    let key = egui::Id::unique("fc-instance-changes").with(instance);
    let cached: Option<(u64, (Vec<Change>, usize))> = ctx.data(|data| data.get_temp(key));
    if let Some((revision, found)) = cached
        && revision == app.doc_revision
    {
        return found;
    }
    let found = actions::changes_of(&app.doc, instance);
    ctx.data_mut(|data| data.insert_temp(key, (app.doc_revision, found.clone())));
    found
}

fn handle_header_button(
    ui: &mut egui::Ui,
    button: InstanceButton,
    response: &egui::Response,
    shared: &Shared,
    todos: &mut Vec<Todo>,
) {
    match button {
        InstanceButton::Detach if response.clicked() => todos.push(Todo::Detach),
        InstanceButton::ResetChanges if response.clicked() => todos.push(Todo::ResetAll),
        InstanceButton::GoToMain if response.clicked() => todos.push(Todo::GoToMain),
        InstanceButton::More => {
            let _ = ui;
            egui::Popup::menu(response)
                .frame(widgets::overlay::menu_frame())
                .width(200.0)
                .show(|ui| {
                    let can_push = shared.has_changes && !shared.is_main_missing;
                    if ui
                        .add_enabled_ui(can_push, |ui| {
                            widgets::menu_row(ui, MenuRowKind::Default, None, "Push changes to main", "")
                        })
                        .inner
                        .clicked()
                    {
                        todos.push(Todo::Push);
                        ui.close();
                    }
                    if widgets::menu_row(ui, MenuRowKind::Default, None, "Select all instances", "").clicked() {
                        todos.push(Todo::SelectAll);
                        ui.close();
                    }
                });
        }
        _ => {}
    }
}

/// The warning of a missing main and the button that rebuilds it.
fn missing_card(ui: &mut egui::Ui, todos: &mut Vec<Todo>) {
    let text = "Main component deleted. This instance keeps its look until you restore it or detach it.";
    let width = ui.available_width();
    let galley = ui.painter().layout(
        text.to_owned(),
        theme::regular(theme::UI_SM),
        theme::text_primary(),
        width - CARD_PADDING * 2.0 - theme::ICON_SIZE - CARD_GAP,
    );
    let card = vec2(width, galley.size().y + CARD_PADDING * 2.0);
    let (rect, _) = ui.allocate_exact_size(card, Sense::hover());
    ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::bg_input());
    let icon_rect = egui::Rect::from_min_size(
        rect.min + vec2(CARD_PADDING, CARD_PADDING),
        egui::Vec2::splat(theme::ICON_SIZE),
    );
    icons::paint(ui.painter(), icon_rect, Icon::Warning, theme::warning());
    let at = egui::pos2(icon_rect.right() + CARD_GAP, rect.top() + CARD_PADDING);
    ui.painter().galley(at, galley, theme::text_primary());
    ui.add_space(CARD_GAP);
    if wide_button(ui, "Restore main component", true) {
        todos.push(Todo::Restore);
    }
    ui.add_space(CARD_GAP);
}

/// The Instance row, the variant rows and the property rows.
fn rows(ui: &mut egui::Ui, shared: &Shared, todos: &mut Vec<Todo>) {
    let disabled = shared.is_main_missing;
    ui.add_enabled_ui(!disabled, |ui| {
        widgets::property_row(ui, "Instance", |ui| {
            let can_swap = shared.can_detach;
            let response = ui.add_enabled_ui(can_swap, |ui| {
                widgets::select_field(ui, &shared.main_label, FIELD_WIDTH, false)
            });
            if response.inner.clicked() {
                todos.push(Todo::OpenSwap(popover_anchor(&response.inner)));
            }
        });
        for row in &shared.variants {
            variant_row(ui, shared, row, todos);
        }
        for row in &shared.properties {
            property_row(ui, shared, row, todos);
        }
    });
}

/// Where a picker opens for a field: to the left of the panel, level with the field.
// ponytail: invented (the kit draws the pickers beside the panel, not where they open); the picker keeps itself inside
// the window, so a panel that is not docked right still shows it.
pub(super) fn popover_anchor(field: &egui::Response) -> Pos2 {
    egui::pos2(
        field.rect.right() - theme::PANEL_RIGHT_WIDTH - POPOVER_WIDTH_GUESS,
        field.rect.top(),
    )
}

/// The picker's width plus its frame, to open it clear of the panel.
const POPOVER_WIDTH_GUESS: f32 = 224.0 + 24.0 + 8.0;

fn variant_row(ui: &mut egui::Ui, shared: &Shared, row: &VariantRow, todos: &mut Vec<Todo>) {
    let label = row.value.clone().unwrap_or_else(|| MIXED.to_owned());
    let mut picked = None;
    widgets::property_row(ui, &row.name, |ui| {
        widgets::select_menu(
            ui,
            ("fc-variant", shared.instances[0], row.name.as_str()),
            &label,
            FIELD_WIDTH,
            |ui| {
                for option in &row.options {
                    let kind = if row.value.as_ref() == Some(option) {
                        MenuRowKind::Checked
                    } else {
                        MenuRowKind::Default
                    };
                    if widgets::menu_row_verbatim(ui, kind, None, option, "").clicked() {
                        picked = Some(option.clone());
                        ui.close();
                    }
                }
            },
        );
    });
    if let Some(value) = picked {
        todos.push(Todo::SetVariant(row.name.clone(), value));
    }
}

fn property_row(ui: &mut egui::Ui, shared: &Shared, row: &PropertyRow, todos: &mut Vec<Todo>) {
    let name = row.definition.name.as_str();
    widgets::property_row(ui, name, |ui| match (row.definition.kind, &row.value) {
        (PropertyKind::Boolean, Some(PropertyValue::Bool(is_on))) => {
            let mut is_on = *is_on;
            if widgets::switch(ui, &mut is_on, "").changed() {
                todos.push(Todo::SetProperty(name.to_owned(), PropertyValue::Bool(is_on)));
            }
        }
        // ponytail: a click on the mixed box checks it for every instance (the kit shows the state, not the click).
        (PropertyKind::Boolean, None) => {
            if widgets::checkbox_state(ui, CheckState::Mixed, "").clicked() {
                todos.push(Todo::SetProperty(name.to_owned(), PropertyValue::Bool(true)));
            }
        }
        (PropertyKind::Text, value) => {
            let current = match value {
                Some(PropertyValue::Text(text)) => text.as_str(),
                _ => "",
            };
            let salt = ("fc-instance-text", shared.instances[0], name);
            if let Some(text) = commit_input(ui, salt, current, if value.is_none() { MIXED } else { "" }) {
                todos.push(Todo::SetProperty(name.to_owned(), PropertyValue::Text(text)));
            }
        }
        (PropertyKind::InstanceSwap, value) => {
            let label = if value.is_none() {
                MIXED
            } else {
                row.swap_label.as_str()
            };
            let response = widgets::select_field(ui, label, FIELD_WIDTH, false);
            if response.clicked() {
                todos.push(Todo::OpenPropertySwap(name.to_owned(), popover_anchor(&response)));
            }
        }
        _ => hint(ui, "—"),
    });
}

/// A text field that sends its text when the user presses Enter or leaves it, with a hint while it is empty (the
/// "Mixed" of several instances). `None` while typing or when nothing changed.
fn commit_input(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    current: &str,
    empty_hint: &str,
) -> Option<String> {
    let id = ui.make_persistent_id(id_salt);
    let mut buffer: String = ui.data(|data| data.get_temp(id)).unwrap_or_else(|| current.to_owned());
    let response = widgets::Input::new(&mut buffer)
        .hint(empty_hint)
        .width(FIELD_WIDTH)
        .id_salt(id)
        .show(ui);
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(id, buffer));
        return None;
    }
    ui.data_mut(|data| data.remove_temp::<String>(id));
    let is_new = buffer != current && !(buffer.is_empty() && current.is_empty());
    (response.lost_focus() && is_new).then_some(buffer)
}

/// "Changes (4)  Reset all" and a row per change, each with its own reset.
fn changes_list(ui: &mut egui::Ui, changes: &[Change], total: usize, todos: &mut Vec<Todo>) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Changes")
                .font(theme::semibold(theme::UI_SM))
                .color(theme::text_primary()),
        );
        widgets::badge(ui, widgets::BadgeKind::Count, &total.to_string());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let reset_all = ui.add(
                egui::Button::new(
                    egui::RichText::new("Reset all")
                        .font(theme::regular(theme::UI_SM))
                        .color(theme::text_primary()),
                )
                .frame(false),
            );
            if reset_all.clicked() {
                todos.push(Todo::ResetAll);
            }
        });
    });
    for change in changes {
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), CHANGE_ROW_HEIGHT), Sense::hover());
        let dot = rect.left_center() + vec2(CHANGE_DOT / 2.0, 0.0);
        ui.painter()
            .circle_filled(dot, CHANGE_DOT / 2.0, theme::selection_component());
        let name_at = egui::pos2(rect.left() + CHANGE_DOT + 8.0, rect.center().y);
        let name_rect = ui.painter().text(
            name_at,
            Align2::LEFT_CENTER,
            &change.name,
            theme::regular(theme::UI_SM),
            theme::text_primary(),
        );
        let label_at = egui::pos2(name_rect.right() + 8.0, rect.center().y);
        ui.painter().text(
            label_at,
            Align2::LEFT_CENTER,
            change.label(),
            theme::regular(theme::UI_SM),
            theme::text_secondary(),
        );
        let button_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - theme::ICON_BUTTON_SIZE / 2.0, rect.center().y),
            egui::Vec2::splat(theme::ICON_BUTTON_SIZE),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(button_rect));
        let tooltip = format!("Reset {}", change.label().to_lowercase());
        if widgets::icon_button(
            &mut child,
            Icon::ArrowCounterClockwise,
            widgets::IconButtonSize::Small,
            false,
            &tooltip,
        )
        .clicked()
        {
            let (groups, properties) = change.reset_arguments();
            todos.push(Todo::Reset {
                node: change.node,
                groups,
                properties,
            });
        }
        let _ = response;
    }
    if total > changes.len() {
        hint(ui, &format!("and {} more", total - changes.len()));
    }
}

fn run(app: &mut FrankApp, instances: &[Id], todos: Vec<Todo>) {
    for todo in todos {
        match todo {
            Todo::GoToSource(source) => app.sel.set(source),
            Todo::SelectInstance(node) => actions::select_instance(app, node),
            Todo::Reset {
                node,
                groups,
                properties,
            } => actions::reset(app, node, groups, properties),
            Todo::ResetAll => actions::reset_all(app, instances),
            Todo::Push => instances.iter().for_each(|id| actions::push_to_main(app, *id)),
            Todo::SelectAll => actions::select_all_instances(app, instances[0]),
            Todo::Detach => actions::detach(app, instances),
            Todo::GoToMain => actions::go_to_main(app, instances[0]),
            Todo::Restore => actions::restore_main(app, instances[0]),
            Todo::OpenSwap(at) => component_picker::open(
                app,
                Kind::Swap {
                    instances: instances.to_vec(),
                },
                at,
            ),
            Todo::OpenPropertySwap(property, at) => {
                component_picker::open(
                    app,
                    Kind::SwapProperty {
                        instances: instances.to_vec(),
                        property,
                    },
                    at,
                );
            }
            Todo::SetProperty(name, value) => actions::set_property(app, instances, &name, value),
            Todo::SetVariant(property, value) => actions::set_variant(app, instances, &property, &value),
        }
    }
}
