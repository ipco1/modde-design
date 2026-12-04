//! The Properties section of a main component's (or set's) panel (kit `Props/ComponentMain`): a row per property
//! (kind icon, name, default) that opens the property popover, a "…" menu to edit or delete it, and a small form
//! behind the header's "+" that adds a boolean or text property to a component that exists already. Instance-swap
//! properties are made with a layer's "Component property" section (`binding.rs`) or over MCP.
//!
//! Every edit is one `component_properties` operation (`design_tree/apply/components/properties.rs`).

use super::super::{hint, wide_button};
use super::{Action, FIELD_WIDTH, op};
use crate::design::component_picker::Kind;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, IconButtonSize, SelectOption};
use eframe::egui::{self, Align2, Rect, Sense, vec2};
use fc_core::ItemKind;
use fc_core::components::{ComponentProperty, ComponentRole, PropertyKind, PropertyValue, Tree};
use fc_core::design_tree::apply::{ComponentPropertiesOp, PropertyUpdate};
use fc_core::design_tree::{DesignOp, NodeRef};
use fc_core::{Document, Id, Item};

/// Label of what a new property is called until the user types one.
const NEW_NAME_HINT: &str = "Property name";

/// The form's state while the user fills it, kept in egui's memory per component.
#[derive(Clone, Default)]
struct NewProperty {
    is_text: bool,
    name: String,
    target: usize,
}

/// Height of a property row (4 px grid), the inset of its icon and the gap between its parts.
const ROW_HEIGHT: f32 = 28.0;
const ROW_INSET: f32 = 8.0;
const ROW_GAP: f32 = 8.0;

/// The section's content for `item`, a main or a set, with its definitions as the instances see them: a row per
/// property (kind icon, name, default) that opens the property popover, and the form behind the header's "+".
pub(super) fn editor(
    ui: &mut egui::Ui,
    doc: &Document,
    item: &Item,
    definitions: &[ComponentProperty],
    is_adding: bool,
    actions: &mut Vec<Action>,
) {
    for definition in definitions {
        property_row(ui, doc, item.id, definition, actions);
    }
    if definitions.is_empty() && !is_adding {
        hint(
            ui,
            "No properties yet. Add one to show or hide a layer, or to change a text, on every instance.",
        );
    }
    if is_adding {
        new_property_form(ui, doc, item, actions);
    }
}

/// The kit's icon for a property of this kind (`prop-boolean`, `prop-text`, `prop-instance-swap`).
fn kind_icon(kind: PropertyKind) -> Icon {
    match kind {
        PropertyKind::Boolean => Icon::ToggleLeft,
        PropertyKind::Text => Icon::Textbox,
        PropertyKind::InstanceSwap => Icon::ArrowsLeftRight,
    }
}

/// What a property's default reads as in its row.
fn default_text(doc: &Document, definition: &ComponentProperty) -> String {
    match &definition.default {
        PropertyValue::Bool(true) => "On".to_owned(),
        PropertyValue::Bool(false) => "Off".to_owned(),
        PropertyValue::Text(text) if text.is_empty() => "Empty".to_owned(),
        PropertyValue::Text(text) => text.clone(),
        PropertyValue::Component(main) => doc
            .item(*main)
            .map_or_else(|| "Empty".to_owned(), |item| item.name.clone()),
    }
}

/// One property row (`Props/ComponentMain` Properties): icon, name, default, and a "…" menu. A click on the row
/// opens the edit popover.
fn property_row(
    ui: &mut egui::Ui,
    doc: &Document,
    component: Id,
    definition: &ComponentProperty,
    actions: &mut Vec<Action>,
) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &definition.name));
    if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS_SM, theme::bg_hover());
    }
    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.left() + ROW_INSET + theme::ICON_SIZE / 2.0, rect.center().y),
        egui::Vec2::splat(theme::ICON_SIZE),
    );
    icons::paint(
        ui.painter(),
        icon_rect,
        kind_icon(definition.kind),
        theme::icon_default(),
    );
    let name_at = egui::pos2(icon_rect.right() + ROW_GAP, rect.center().y);
    ui.painter().text(
        name_at,
        Align2::LEFT_CENTER,
        &definition.name,
        theme::regular(theme::UI_SM),
        theme::text_primary(),
    );
    let more_rect = Rect::from_center_size(
        egui::pos2(rect.right() - theme::ICON_BUTTON_SIZE / 2.0, rect.center().y),
        egui::Vec2::splat(theme::ICON_BUTTON_SIZE),
    );
    let value_at = egui::pos2(more_rect.left() - ROW_GAP / 2.0, rect.center().y);
    let value = default_text(doc, definition);
    ui.painter()
        .with_clip_rect(Rect::from_min_max(egui::pos2(rect.center().x, rect.top()), rect.max))
        .text(
            value_at,
            Align2::RIGHT_CENTER,
            value,
            theme::regular(theme::UI_SM),
            theme::text_secondary(),
        );
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(more_rect));
    let more = widgets::icon_button(&mut child, Icon::DotsThree, IconButtonSize::Small, false, "More");
    let open = Kind::EditProperty {
        component,
        property: definition.name.clone(),
    };
    let anchor = crate::inspector::design::component::instance::popover_anchor(&response);
    if response.clicked() && !more.hovered() {
        actions.push(Action::OpenPicker(open.clone(), anchor));
    }
    egui::Popup::menu(&more)
        .frame(widgets::overlay::menu_frame())
        .width(176.0)
        .show(|ui| {
            if widgets::menu_row(ui, widgets::MenuRowKind::Default, None, "Edit property", "").clicked() {
                actions.push(Action::OpenPicker(open.clone(), anchor));
                ui.close();
            }
            if widgets::menu_row(ui, widgets::MenuRowKind::Danger, None, "Delete property", "").clicked() {
                let delete = vec![definition.name.clone()];
                let node = NodeRef::Id(component);
                actions.push(op(DesignOp::ComponentProperties(properties_op(
                    &node,
                    Vec::new(),
                    Vec::new(),
                    delete,
                ))));
                ui.close();
            }
        });
}

#[cfg(test)]
fn default_update(name: &str, default: PropertyValue) -> PropertyUpdate {
    PropertyUpdate {
        name: name.to_owned(),
        rename: None,
        default: Some(default),
        target: None,
        preferred: None,
    }
}

fn properties_op(
    node: &NodeRef,
    add: Vec<ComponentProperty>,
    update: Vec<PropertyUpdate>,
    delete: Vec<String>,
) -> ComponentPropertiesOp {
    ComponentPropertiesOp {
        node: node.clone(),
        add,
        update,
        delete,
        description: None,
    }
}

/// The layers a property can drive: every node below the main (the first variant, for a set), by key path.
fn targets(doc: &Document, item: &Item, wants_text: bool) -> Vec<(String, Option<String>)> {
    let main = match &item.component {
        Some(ComponentRole::Set(_)) => doc
            .items
            .iter()
            .find(|other| other.frame == Some(item.id))
            .map(|first| first.id),
        _ => Some(item.id),
    };
    let Some(main) = main else { return Vec::new() };
    let tree = Tree::of(doc);
    let mut found = Vec::new();
    for id in tree.descendants(main) {
        let Some(node) = doc.item(id) else { continue };
        let text = match &node.kind {
            ItemKind::Text { text, .. } => Some(fc_core::richtext::plain_text(text)),
            _ => None,
        };
        if wants_text && text.is_none() {
            continue;
        }
        if let Some(path) = tree.path(doc, main, id) {
            found.push((path, text));
        }
    }
    found
}

/// The property the form describes: a boolean shown by default, or a text that starts as the layer's words.
fn new_definition(form: &NewProperty, candidates: &[(String, Option<String>)]) -> Option<ComponentProperty> {
    let (path, text) = candidates.get(form.target)?;
    let name = form.name.trim();
    if name.is_empty() {
        return None;
    }
    let (kind, default) = match (form.is_text, text) {
        (true, Some(text)) => (PropertyKind::Text, PropertyValue::Text(text.clone())),
        (true, None) => return None,
        (false, _) => (PropertyKind::Boolean, PropertyValue::Bool(true)),
    };
    Some(ComponentProperty::new(name.to_owned(), kind, path.clone(), default))
}

fn new_property_form(ui: &mut egui::Ui, doc: &Document, item: &Item, actions: &mut Vec<Action>) {
    let id = ui.make_persistent_id(("fc-new-property", item.id));
    let mut form: NewProperty = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    let candidates = targets(doc, item, form.is_text);
    form.target = form.target.min(candidates.len().saturating_sub(1));
    let kinds = [
        SelectOption {
            value: false,
            label: "Boolean",
        },
        SelectOption {
            value: true,
            label: "Text",
        },
    ];
    widgets::property_row(ui, "Type", |ui| {
        widgets::select(
            ui,
            ("fc-new-property-kind", item.id),
            &mut form.is_text,
            &kinds,
            FIELD_WIDTH,
        );
    });
    widgets::property_row(ui, "Name", |ui| {
        ui.add(
            egui::TextEdit::singleline(&mut form.name)
                .hint_text(NEW_NAME_HINT)
                .desired_width(FIELD_WIDTH),
        );
    });
    let options: Vec<SelectOption<'_, usize>> = candidates
        .iter()
        .enumerate()
        .map(|(index, (path, _))| SelectOption {
            value: index,
            label: path,
        })
        .collect();
    widgets::property_row(ui, "Layer", |ui| {
        widgets::select(
            ui,
            ("fc-new-property-target", item.id),
            &mut form.target,
            &options,
            FIELD_WIDTH,
        );
    });
    let can_add = !form.name.trim().is_empty() && !candidates.is_empty();
    if wide_button(ui, "Add property", can_add)
        && let Some(definition) = new_definition(&form, &candidates)
    {
        let add = properties_op(&NodeRef::Id(item.id), vec![definition], Vec::new(), Vec::new());
        actions.push(op(DesignOp::ComponentProperties(add)));
        form = NewProperty::default();
    }
    ui.data_mut(|data| data.insert_temp(id, form));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::FrankApp;
    use fc_core::design_tree::{DesignApply, DesignCommand};
    use fc_core::{BoardKind, Command, command};

    /// An app on a design space holding a main component with an icon and a label.
    fn app_with_button() -> (FrankApp, Id) {
        let dir = std::env::temp_dir().join(format!("fc-component-props-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let project = app
            .dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() }))
            .unwrap();
        let create = command::BoardCreate {
            parent: project.boards[0],
            name: "Space".into(),
            kind: BoardKind::Design,
            at: None,
            wall: None,
            index: None,
        };
        let space = app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
        app.open_board(space);
        let ops = serde_json::json!([
            { "op": "insert", "node": { "type": "frame", "key": "button", "layout": "horizontal", "children": [
                { "type": "ellipse", "name": "icon", "width": 12, "height": 12 },
                { "type": "text", "name": "label", "text": "Button" } ] } },
            { "op": "component_create", "node": "@button" },
        ]);
        let apply: DesignApply = serde_json::from_value(serde_json::json!({ "board": space, "ops": ops })).unwrap();
        let outcome = app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap();
        let button = outcome.names["button"];
        (app, button)
    }

    #[test]
    fn the_form_adds_a_boolean_and_a_text_property_to_an_existing_main() {
        let (mut app, button) = app_with_button();
        let item = app.doc.item(button).unwrap().clone();
        for (is_text, name, target) in [(false, "Has icon", "icon"), (true, "Label", "label")] {
            let candidates = targets(&app.doc, &item, is_text);
            let index = candidates
                .iter()
                .position(|(path, _)| path == target)
                .expect("the layer is offered");
            let form = NewProperty {
                is_text,
                name: format!(" {name} "),
                target: index,
            };
            let definition = new_definition(&form, &candidates).expect("a valid form");
            let add = properties_op(&NodeRef::Id(button), vec![definition], Vec::new(), Vec::new());
            crate::design::components::apply_ops(&mut app, vec![DesignOp::ComponentProperties(add)], None);
        }
        let Some(ComponentRole::Main(main)) = &app.doc.item(button).unwrap().component else {
            panic!("not a main")
        };
        let names: Vec<&str> = main
            .properties
            .iter()
            .map(|definition| definition.name.as_str())
            .collect();
        assert_eq!(names, ["Has icon", "Label"]);
        assert_eq!(main.properties[0].default, PropertyValue::Bool(true));
        assert_eq!(main.properties[1].default, PropertyValue::Text("Button".into()));
        // Only text layers are offered for a text property, and an empty name or a missing layer adds nothing.
        let item = app.doc.item(button).unwrap().clone();
        assert_eq!(targets(&app.doc, &item, true).len(), 1);
        let form = NewProperty {
            is_text: false,
            name: "  ".into(),
            target: 0,
        };
        assert!(new_definition(&form, &targets(&app.doc, &item, false)).is_none());
        let form = NewProperty {
            is_text: true,
            name: "x".into(),
            target: 7,
        };
        assert!(new_definition(&form, &targets(&app.doc, &item, true)).is_none());
    }

    #[test]
    fn rename_default_and_delete_send_one_operation_each() {
        let (mut app, button) = app_with_button();
        let item = app.doc.item(button).unwrap().clone();
        let candidates = targets(&app.doc, &item, true);
        let form = NewProperty {
            is_text: true,
            name: "Label".into(),
            target: 0,
        };
        let add = properties_op(
            &NodeRef::Id(button),
            new_definition(&form, &candidates).into_iter().collect(),
            vec![],
            vec![],
        );
        crate::design::components::apply_ops(&mut app, vec![DesignOp::ComponentProperties(add)], None);
        let node = NodeRef::Id(button);
        let rename = PropertyUpdate {
            name: "Label".into(),
            rename: Some("Text".into()),
            default: None,
            target: None,
            preferred: None,
        };
        let update = default_update("Text", PropertyValue::Text("Go".into()));
        let ops = vec![
            DesignOp::ComponentProperties(properties_op(&node, vec![], vec![rename], vec![])),
            DesignOp::ComponentProperties(properties_op(&node, vec![], vec![update], vec![])),
        ];
        crate::design::components::apply_ops(&mut app, ops, None);
        let Some(ComponentRole::Main(main)) = &app.doc.item(button).unwrap().component else {
            panic!("not a main")
        };
        assert_eq!(
            (main.properties[0].name.as_str(), &main.properties[0].default),
            ("Text", &PropertyValue::Text("Go".into()))
        );
        let delete = properties_op(&node, vec![], vec![], vec!["Text".into()]);
        crate::design::components::apply_ops(&mut app, vec![DesignOp::ComponentProperties(delete)], None);
        let Some(ComponentRole::Main(main)) = &app.doc.item(button).unwrap().component else {
            panic!("not a main")
        };
        assert!(main.properties.is_empty());
    }
}
