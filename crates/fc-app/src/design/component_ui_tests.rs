//! The components UI end to end in the app: the instance panel with its Changes list, Mixed and a missing main, the
//! swap and slot pickers with their keys, the context menu entries, the add-variant button, Delete on a layer of an
//! instance and the layers panel's dot. Each test draws the real panel or menu with egui and clicks what a person
//! would click, then reads the document.

use super::canvas_tests::Harness;
use crate::app::FrankApp;
use crate::design::component_actions::{self as actions, SelectionKind};
use crate::design::component_picker::{self, Kind};
use crate::theme;
use crate::widgets;
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect};
use fc_core::components::{self, ComponentRole, Group, PropertyValue, Tree};
use fc_core::design_tree::{DesignApply, DesignCommand};
use fc_core::{Command, Id};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A window the size the harness uses; the inspector docks at its right edge.
const WINDOW_WIDTH: f32 = 1200.0;
/// Tall enough that the whole instance panel is on screen, so a click reaches any row of it.
const WINDOW_HEIGHT: f32 = 2000.0;

/// An app on a design space, with helpers to apply operations, draw a panel and click its text.
struct Scene {
    harness: Harness,
    names: BTreeMap<String, Id>,
    /// The text the last frame put on the OS clipboard.
    copied: Option<String>,
}

impl Scene {
    fn new(name: &str, ops: Value) -> Scene {
        let mut scene = Scene {
            harness: Harness::new(name),
            names: BTreeMap::new(),
            copied: None,
        };
        scene.harness.app.show_inspector = true;
        scene.apply(ops);
        scene
    }

    fn app(&mut self) -> &mut FrankApp {
        &mut self.harness.app
    }

    fn apply(&mut self, ops: Value) {
        let board = self.harness.app.current;
        let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
        let outcome = self
            .harness
            .app
            .dispatch(Command::Design(DesignCommand::Apply(apply)))
            .unwrap();
        self.names.extend(outcome.names);
    }

    /// The node `key` of `instance`'s own tree (a part).
    fn part(&self, instance: Id, key: &str) -> Id {
        let doc = &self.harness.app.doc;
        Tree::of(doc)
            .find(doc, instance, key)
            .unwrap_or_else(|| panic!("`{key}` is in the instance"))
    }

    fn groups(&self, node: Id) -> Vec<Group> {
        let item = self.harness.app.doc.item(node).unwrap();
        components::summary(&self.harness.app.doc, item).unwrap().overridden
    }

    /// Runs one frame of `show` with `events` and returns every painted text with its rect.
    fn frame(
        &mut self,
        events: Vec<egui::Event>,
        show: &mut dyn FnMut(&mut FrankApp, &mut egui::Ui),
    ) -> Vec<(String, Rect)> {
        self.harness.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(WINDOW_WIDTH, WINDOW_HEIGHT))),
            time: Some(self.harness.time_secs),
            events,
            ..Default::default()
        };
        let app = &mut self.harness.app;
        let mut output = self.harness.ctx.run_ui(input, |ui| show(app, ui));
        output.textures_delta.clear(); // no renderer in tests
        for command in output.platform_output.commands.drain(..) {
            if let egui::OutputCommand::CopyText(text) = command {
                self.copied = Some(text);
            }
        }
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect_texts(&clipped.shape, &mut texts);
        }
        texts
    }

    /// A few frames so layout settles; returns the last frame's texts.
    fn settle(&mut self, show: &mut dyn FnMut(&mut FrankApp, &mut egui::Ui)) -> Vec<(String, Rect)> {
        let mut texts = Vec::new();
        for _ in 0..3 {
            texts = self.frame(vec![], show);
        }
        texts
    }

    /// Clicks the centre of `target` (a screen point), with the key `modifiers` down.
    fn click_at(&mut self, target: Pos2, show: &mut dyn FnMut(&mut FrankApp, &mut egui::Ui)) {
        let button = |pressed| egui::Event::PointerButton {
            pos: target,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![egui::Event::PointerMoved(target)], show);
        self.frame(vec![button(true)], show);
        self.frame(vec![button(false)], show);
        self.settle(show);
    }

    /// Clicks the text `label` as drawn by `show`.
    fn click_text(&mut self, label: &str, show: &mut dyn FnMut(&mut FrankApp, &mut egui::Ui)) {
        let texts = self.settle(show);
        let rect = texts
            .iter()
            .find(|(text, _)| text == label)
            .unwrap_or_else(|| panic!("`{label}` is drawn; the texts are {:?}", names_of(&texts)))
            .1;
        self.click_at(rect.center(), show);
    }

    /// Presses and releases `key`.
    fn press(&mut self, key: egui::Key, show: &mut dyn FnMut(&mut FrankApp, &mut egui::Ui)) {
        let event = |pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![event(true)], show);
        self.frame(vec![event(false)], show);
    }
}

fn names_of(texts: &[(String, Rect)]) -> Vec<&str> {
    texts.iter().map(|(text, _)| text.as_str()).collect()
}

fn collect_texts(shape: &egui::Shape, texts: &mut Vec<(String, Rect)>) {
    match shape {
        egui::Shape::Text(text) => {
            texts.push((
                text.galley.text().to_owned(),
                Rect::from_min_size(text.pos, text.galley.size()),
            ));
        }
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|inner| collect_texts(inner, texts)),
        _ => {}
    }
}

/// The inspector docked on the right, as the shell draws it.
fn inspector(app: &mut FrankApp, ui: &mut egui::Ui) {
    egui::Panel::right("inspector")
        .resizable(false)
        .exact_size(theme::PANEL_RIGHT_WIDTH)
        .frame(widgets::docked_frame())
        .show(ui, |ui| crate::inspector::show(app, ui));
}

/// The pickers and the popover over an empty page.
fn pickers(app: &mut FrankApp, ui: &mut egui::Ui) {
    crate::design::component_picker::show(app, ui.ctx());
}

/// A Button main (a label, a dot and a slot) with two instances.
fn button_ops() -> Value {
    json!([
        { "op": "insert", "node": { "type": "component", "key": "button", "name": "Button", "layout": "horizontal",
          "gap": 8, "padding": 12, "radius": 6, "fill": "#2563EB", "children": [
            { "type": "text", "key": "label", "name": "label", "text": "Save", "font_size": 14, "color": "#FFFFFF" },
            { "type": "ellipse", "key": "dot", "name": "dot", "width": 8, "height": 8, "fill": "#FFFFFF" },
            { "type": "frame", "key": "body", "name": "Trailing", "layout": "vertical", "width": 40, "height": 20 }
        ]}},
        { "op": "slot", "node": "@button/body", "slot": true },
        { "op": "component_properties", "node": "@button", "add": [
            { "name": "Label", "kind": "text", "target": "label", "default": "Save" },
            { "name": "Has dot", "kind": "boolean", "target": "dot", "default": true } ] },
        { "op": "insert", "node": { "type": "instance", "key": "a", "component": "@button", "y": 200 } },
        { "op": "insert", "node": { "type": "instance", "key": "b", "component": "@button", "x": 300, "y": 200 } }
    ])
}

fn button_scene(name: &str) -> Scene {
    Scene::new(name, button_ops())
}

fn update(scene: &mut Scene, node: Id, props: Value) {
    let mut op = props;
    op["op"] = json!("update");
    op["node"] = json!(node);
    scene.apply(json!([op]));
}

// ------------------------------------------------------------------ the instance panel

#[test]
fn the_changes_list_names_each_changed_layer_and_group_and_its_reset_clears_only_that_group() {
    let mut scene = button_scene("ui-changes");
    let a = scene.names["a"];
    let (label, dot) = (scene.part(a, "label"), scene.part(a, "dot"));
    update(&mut scene, label, json!({ "text": "Hi" }));
    update(&mut scene, dot, json!({ "fill": "#FF0000" }));
    scene.app().sel.set(a);
    let texts = scene.settle(&mut inspector);
    let shown = names_of(&texts);
    // The label's text is the Label property's value, so it is listed under the property's name.
    for expected in ["Changes", "Label", "Text", "dot", "Fill", "Reset all"] {
        assert!(shown.contains(&expected), "`{expected}` in the Changes list: {shown:?}");
    }
    // The row's own reset is the icon button at the right end of the row, level with its text.
    let row = texts.iter().find(|(text, _)| text == "dot").unwrap().1;
    scene.click_at(Pos2::new(WINDOW_WIDTH - 24.0, row.center().y), &mut inspector);
    assert_eq!(
        scene.groups(dot),
        Vec::<Group>::new(),
        "the dot is back to the main's fill"
    );
    let instance = components::instance(scene.harness.app.doc.item(a).unwrap()).unwrap();
    assert_eq!(
        instance.properties.get("Label"),
        Some(&PropertyValue::Text("Hi".into())),
        "the label keeps its text"
    );
    let _ = label;
}

#[test]
fn reset_all_clears_every_change_of_the_instance() {
    let mut scene = button_scene("ui-reset-all");
    let a = scene.names["a"];
    let (label, dot) = (scene.part(a, "label"), scene.part(a, "dot"));
    update(&mut scene, label, json!({ "text": "Hi" }));
    update(&mut scene, dot, json!({ "fill": "#FF0000", "opacity": 0.5 }));
    scene.app().sel.set(a);
    scene.click_text("Reset all", &mut inspector);
    assert!(
        !components::has_changes(&scene.harness.app.doc, a),
        "nothing differs from the main any more"
    );
}

#[test]
fn the_changes_list_counts_a_property_value_and_resets_it_by_name() {
    let mut scene = button_scene("ui-property-change");
    let a = scene.names["a"];
    actions::set_property(scene.app(), &[a], "Label", PropertyValue::Text("Go".into()));
    scene.app().sel.set(a);
    let texts = scene.settle(&mut inspector);
    assert!(names_of(&texts).contains(&"Changes"), "{:?}", names_of(&texts));
    let row = texts.iter().rfind(|(text, _)| text == "Label").unwrap().1;
    scene.click_at(Pos2::new(WINDOW_WIDTH - 24.0, row.center().y), &mut inspector);
    let instance = components::instance(scene.harness.app.doc.item(a).unwrap()).unwrap();
    assert!(
        !instance.properties.contains_key("Label"),
        "the property is back to its default"
    );
}

#[test]
fn several_instances_read_mixed_where_they_differ_and_a_change_reaches_every_one() {
    let mut scene = button_scene("ui-mixed");
    let (a, b) = (scene.names["a"], scene.names["b"]);
    actions::set_property(scene.app(), &[a], "Label", PropertyValue::Text("Go".into()));
    scene.app().sel.items = vec![a, b];
    let texts = scene.settle(&mut inspector);
    let shown = names_of(&texts);
    assert!(shown.contains(&"2 instances"), "the title counts them: {shown:?}");
    assert!(
        shown.contains(&"Label") && shown.contains(&"Has dot"),
        "their shared properties: {shown:?}"
    );
    // The text field is empty with a hint when the values differ; the boolean they share keeps its value.
    actions::set_property(scene.app(), &[a, b], "Label", PropertyValue::Text("Same".into()));
    for id in [a, b] {
        let instance = components::instance(scene.harness.app.doc.item(id).unwrap()).unwrap();
        assert_eq!(
            instance.properties.get("Label"),
            Some(&PropertyValue::Text("Same".into()))
        );
    }
}

#[test]
fn a_boolean_that_differs_between_instances_is_the_mixed_checkbox_and_a_click_checks_all() {
    let mut scene = button_scene("ui-mixed-bool");
    let (a, b) = (scene.names["a"], scene.names["b"]);
    actions::set_property(scene.app(), &[a], "Has dot", PropertyValue::Bool(false));
    scene.app().sel.items = vec![a, b];
    let texts = scene.settle(&mut inspector);
    let label = texts
        .iter()
        .find(|(text, _)| text == "Has dot")
        .expect("the row is drawn")
        .1;
    // The checkbox box sits where the field starts: a third of the 216 px column (72) and the 8 px gap after the label.
    let box_at = Pos2::new(label.left() + 72.0 + 8.0 + 8.0, label.center().y);
    scene.click_at(box_at, &mut inspector);
    for id in [a, b] {
        let instance = components::instance(scene.harness.app.doc.item(id).unwrap()).unwrap();
        let value = instance.properties.get("Has dot");
        assert!(
            matches!(value, None | Some(PropertyValue::Bool(true))),
            "{value:?}: shown for both"
        );
    }
}

#[test]
fn a_missing_main_keeps_the_look_offers_restore_and_the_button_rebuilds_the_main() {
    let mut scene = button_scene("ui-missing");
    let (a, b) = (scene.names["a"], scene.names["b"]);
    let main = scene.names["button"];
    scene.apply(json!([{ "op": "delete", "node": main }]));
    scene.app().sel.set(a);
    let texts = scene.settle(&mut inspector);
    let shown = names_of(&texts);
    assert!(
        shown.iter().any(|text| text.starts_with("Main component deleted")),
        "{shown:?}"
    );
    assert!(shown.contains(&"Restore main component"));
    scene.click_text("Restore main component", &mut inspector);
    let instance = components::instance(scene.harness.app.doc.item(a).unwrap()).unwrap();
    assert!(
        scene
            .harness
            .app
            .doc
            .item(instance.main)
            .is_some_and(components::is_main),
        "a main exists again"
    );
    let other = components::instance(scene.harness.app.doc.item(b).unwrap()).unwrap();
    assert_eq!(
        other.main, instance.main,
        "the other instance follows the restored main"
    );
}

#[test]
fn a_main_component_panel_counts_its_instances_and_lists_its_properties_as_rows() {
    let mut scene = button_scene("ui-main-panel");
    let main = scene.names["button"];
    scene.app().sel.set(main);
    let texts = scene.settle(&mut inspector);
    let shown = names_of(&texts);
    assert!(shown.contains(&"2 instances on 1 page"), "{shown:?}");
    for expected in ["Properties", "Label", "Has dot", "Save", "On"] {
        assert!(
            shown.contains(&expected),
            "`{expected}` in the Properties rows: {shown:?}"
        );
    }
}

#[test]
fn a_layer_inside_a_main_offers_to_bind_its_text_and_its_visibility_to_a_property() {
    let mut scene = button_scene("ui-binding");
    let main = scene.names["button"];
    let doc = &scene.harness.app.doc;
    let label = Tree::of(doc).find(doc, main, "label").unwrap();
    scene.app().sel.set(label);
    let texts = scene.settle(&mut inspector);
    let shown = names_of(&texts);
    assert!(
        shown.contains(&"Component property") && shown.contains(&"Visible"),
        "{shown:?}"
    );
    assert!(
        shown.contains(&"Label"),
        "the label's text is bound to the Label property: {shown:?}"
    );
    let slot = Tree::of(&scene.harness.app.doc)
        .find(&scene.harness.app.doc, main, "body")
        .unwrap();
    scene.app().sel.set(slot);
    let texts = scene.settle(&mut inspector);
    assert!(
        names_of(&texts).iter().any(|text| text.starts_with("Slot ·")),
        "{:?}",
        names_of(&texts)
    );
}

// ------------------------------------------------------------------ the pickers

/// A Button, a Badge and a Card main, and an instance of the Button.
fn three_mains() -> Scene {
    let main = |key: &str, name: &str, x: i32| json!({ "op": "insert", "node": { "type": "component", "key": key, "name": name, "x": x, "width": 40, "height": 20 } });
    Scene::new(
        "ui-swap",
        json!([
            main("button", "Button", 0), main("badge", "Badge", 100), main("card", "Card", 200),
            { "op": "insert", "node": { "type": "instance", "key": "i", "component": "@button", "y": 200 } }
        ]),
    )
}

fn main_of(scene: &Scene, instance: Id) -> Id {
    components::instance(scene.harness.app.doc.item(instance).unwrap())
        .unwrap()
        .main
}

#[test]
fn the_swap_picker_moves_with_the_arrow_keys_and_swaps_on_enter() {
    let mut scene = three_mains();
    let i = scene.names["i"];
    component_picker::open(scene.app(), Kind::Swap { instances: vec![i] }, Pos2::new(400.0, 200.0));
    let texts = scene.settle(&mut pickers);
    let shown = names_of(&texts);
    assert!(
        shown.contains(&"Swap instance") && shown.contains(&"This page"),
        "{shown:?}"
    );
    assert!(shown.contains(&"↑ ↓ to move · Enter to pick · Esc to close"));
    scene.press(egui::Key::ArrowDown, &mut pickers);
    scene.press(egui::Key::Enter, &mut pickers);
    assert_eq!(
        main_of(&scene, i),
        scene.names["badge"],
        "Down moved to the second row, Enter swapped"
    );
    assert!(!scene.harness.app.design_ui.picker.is_open(), "picking closes it");
}

#[test]
fn the_swap_picker_filters_by_what_is_typed_and_escape_closes_it_without_swapping() {
    let mut scene = three_mains();
    let i = scene.names["i"];
    component_picker::open(scene.app(), Kind::Swap { instances: vec![i] }, Pos2::new(400.0, 200.0));
    scene.settle(&mut pickers);
    scene.frame(vec![egui::Event::Text("car".into())], &mut pickers);
    let texts = scene.settle(&mut pickers);
    let shown = names_of(&texts);
    assert!(shown.contains(&"Card"), "{shown:?}");
    assert!(
        !shown.contains(&"Badge"),
        "the search hides what doesn't match: {shown:?}"
    );
    scene.press(egui::Key::Enter, &mut pickers);
    assert_eq!(main_of(&scene, i), scene.names["card"]);
    component_picker::open(scene.app(), Kind::Swap { instances: vec![i] }, Pos2::new(400.0, 200.0));
    scene.settle(&mut pickers);
    scene.press(egui::Key::Escape, &mut pickers);
    assert!(!scene.harness.app.design_ui.picker.is_open());
    assert_eq!(main_of(&scene, i), scene.names["card"], "Escape changes nothing");
}

#[test]
fn the_swap_picker_lists_preferred_values_first_for_an_instance_swap_property() {
    let mut scene = Scene::new(
        "ui-preferred",
        json!([
            { "op": "insert", "node": { "type": "component", "key": "star", "name": "Star", "width": 8, "height": 8 } },
            { "op": "insert", "node": { "type": "component", "key": "heart", "name": "Heart", "x": 50, "width": 8, "height": 8 } },
            { "op": "insert", "node": { "type": "component", "key": "button", "name": "Button", "x": 100, "children": [
                { "type": "instance", "key": "icon", "component": "@star" } ] } },
            { "op": "component_properties", "node": "@button", "add": [
                { "name": "Icon", "kind": "instance_swap", "target": "icon", "default": "@star" } ] },
            { "op": "insert", "node": { "type": "instance", "key": "i", "component": "@button", "y": 200 } }
        ]),
    );
    let (i, heart, button) = (scene.names["i"], scene.names["heart"], scene.names["button"]);
    scene.apply(json!([{ "op": "component_properties", "node": button,
        "update": [{ "name": "Icon", "preferred": [heart] }] }]));
    let kind = Kind::SwapProperty {
        instances: vec![i],
        property: "Icon".into(),
    };
    component_picker::open(scene.app(), kind, Pos2::new(400.0, 200.0));
    let texts = scene.settle(&mut pickers);
    let shown = names_of(&texts);
    let preferred = shown
        .iter()
        .position(|text| *text == "Preferred")
        .expect("a Preferred section");
    let heart_row = shown.iter().position(|text| *text == "Heart").expect("Heart is listed");
    let this_page = shown
        .iter()
        .position(|text| *text == "This page")
        .expect("a This page section");
    assert!(
        preferred < heart_row && heart_row < this_page,
        "Heart is under Preferred: {shown:?}"
    );
    scene.press(egui::Key::Enter, &mut pickers);
    let instance = components::instance(scene.harness.app.doc.item(i).unwrap()).unwrap();
    assert_eq!(instance.properties.get("Icon"), Some(&PropertyValue::Component(heart)));
}

#[test]
fn the_slot_picker_fills_a_slot_from_all_components_and_reset_slot_empties_it() {
    let mut scene = button_scene("ui-slot");
    let a = scene.names["a"];
    let slot = scene.part(a, "body");
    let main = scene.names["button"];
    component_picker::open(scene.app(), Kind::SlotFill { slot }, Pos2::new(400.0, 200.0));
    let texts = scene.settle(&mut pickers);
    let shown = names_of(&texts);
    for expected in ["Fill slot · Trailing", "All components", "Select slot", "Reset slot"] {
        assert!(shown.contains(&expected), "`{expected}`: {shown:?}");
    }
    scene.press(egui::Key::Enter, &mut pickers); // All components unfolds
    scene.press(egui::Key::ArrowDown, &mut pickers);
    scene.press(egui::Key::Enter, &mut pickers); // the first main
    let content = |scene: &Scene| {
        scene
            .harness
            .app
            .doc
            .items
            .iter()
            .filter(|item| item.frame == Some(slot))
            .count()
    };
    assert_eq!(content(&scene), 1, "an instance of {main} is in the slot");
    assert!(scene.groups(slot).contains(&Group::Slot));
    component_picker::open(scene.app(), Kind::SlotFill { slot }, Pos2::new(400.0, 200.0));
    scene.click_text("Reset slot", &mut pickers);
    assert_eq!(content(&scene), 0, "Reset slot empties it");
}

#[test]
fn the_property_popover_lists_preferred_values_and_a_check_changes_them() {
    let mut scene = Scene::new(
        "ui-popover",
        json!([
            { "op": "insert", "node": { "type": "component", "key": "star", "name": "Star", "width": 8, "height": 8 } },
            { "op": "insert", "node": { "type": "component", "key": "heart", "name": "Heart", "x": 50, "width": 8, "height": 8 } },
            { "op": "insert", "node": { "type": "component", "key": "button", "name": "Button", "x": 100, "children": [
                { "type": "instance", "key": "icon", "component": "@star" } ] } },
            { "op": "component_properties", "node": "@button", "add": [
                { "name": "Icon", "kind": "instance_swap", "target": "icon", "default": "@star" } ] },
        ]),
    );
    let button = scene.names["button"];
    let kind = Kind::EditProperty {
        component: button,
        property: "Icon".into(),
    };
    component_picker::open(scene.app(), kind, Pos2::new(400.0, 200.0));
    let texts = scene.settle(&mut pickers);
    let shown = names_of(&texts);
    for expected in [
        "Edit property",
        "Name",
        "Kind",
        "Instance swap",
        "Default",
        "Preferred values",
        "Star",
        "Heart",
    ] {
        assert!(shown.contains(&expected), "`{expected}`: {shown:?}");
    }
    scene.click_text("Heart", &mut pickers);
    let Some(ComponentRole::Main(main)) = scene.harness.app.doc.item(button).unwrap().component.clone() else {
        panic!("a main")
    };
    assert_eq!(
        main.properties[0].preferred,
        [scene.names["heart"]],
        "the checked main is preferred"
    );
}

// ------------------------------------------------------------------ the context menu

/// Draws the component part of the layer menu for the selection, the way the canvas menu does.
fn menu(app: &mut FrankApp, ui: &mut egui::Ui) {
    egui::Area::new(egui::Id::unique("fc-test-menu"))
        .fixed_pos(Pos2::new(100.0, 100.0))
        .show(ui.ctx(), |ui| {
            crate::canvas::menu::setup(ui);
            crate::canvas::component_menu::section(app, ui);
        });
}

fn menu_labels(scene: &mut Scene) -> Vec<String> {
    let texts = scene.settle(&mut menu);
    texts.into_iter().map(|(text, _)| text).collect()
}

#[test]
fn the_menu_for_plain_layers_offers_create_component_and_with_several_create_multiple_and_combine() {
    let mut scene = Scene::new(
        "ui-menu-layers",
        json!([
            { "op": "insert", "node": { "type": "frame", "key": "f1", "width": 40, "height": 40 } },
            { "op": "insert", "node": { "type": "frame", "key": "f2", "x": 100, "width": 40, "height": 40 } }
        ]),
    );
    let (f1, f2) = (scene.names["f1"], scene.names["f2"]);
    scene.app().sel.set(f1);
    assert_eq!(menu_labels(&mut scene), ["Create component", "Ctrl+Alt+K"]);
    scene.app().sel.items = vec![f1, f2];
    let labels = menu_labels(&mut scene);
    assert!(labels.contains(&"Create multiple components".to_owned()), "{labels:?}");
    assert!(labels.contains(&"Combine as variants".to_owned()), "{labels:?}");
    scene.click_text("Create multiple components", &mut menu);
    let doc = &scene.harness.app.doc;
    assert!(
        components::is_main(doc.item(f1).unwrap()) && components::is_main(doc.item(f2).unwrap()),
        "both are mains"
    );
}

#[test]
fn combine_as_variants_in_the_menu_makes_a_set() {
    let mut scene = Scene::new(
        "ui-menu-combine",
        json!([
            { "op": "insert", "node": { "type": "frame", "key": "f1", "width": 40, "height": 40 } },
            { "op": "insert", "node": { "type": "frame", "key": "f2", "x": 100, "width": 40, "height": 40 } }
        ]),
    );
    let (f1, f2) = (scene.names["f1"], scene.names["f2"]);
    scene.app().sel.items = vec![f1, f2];
    scene.click_text("Combine as variants", &mut menu);
    let sets = scene
        .harness
        .app
        .doc
        .items
        .iter()
        .filter(|item| matches!(item.component, Some(ComponentRole::Set(_))))
        .count();
    assert_eq!(sets, 1);
}

#[test]
fn add_variant_on_a_lone_main_makes_a_set_with_the_copy_beside_it() {
    let mut scene = button_scene("ui-lone-variant");
    let main = scene.names["button"];
    scene.app().sel.set(main);
    scene.click_text("Add variant", &mut menu);
    let doc = &scene.harness.app.doc;
    let set = doc.item(main).unwrap().frame.expect("the main went into a set");
    assert!(matches!(doc.item(set).unwrap().component, Some(ComponentRole::Set(_))));
    let copy = doc
        .items
        .iter()
        .find(|item| item.id != main && item.frame == Some(set) && components::is_main(item))
        .expect("a second variant in the set");
    let (left, right) = (doc.item(main).unwrap().transform.aabb(), copy.transform.aabb());
    assert!(right.min.x >= left.max.x, "the new variant is beside the main: {left:?} {right:?}");
}

#[test]
fn the_menu_for_a_main_component_adds_a_variant_selects_instances_and_copies_as_an_instance() {
    let mut scene = Scene::new("ui-menu-main", variants_ops());
    let v1 = scene.names["v1"];
    scene.app().sel.set(v1);
    let labels = menu_labels(&mut scene);
    for expected in [
        "Add variant",
        "Select all instances",
        "Combine as variants",
        "Copy as instance",
    ] {
        assert!(labels.contains(&expected.to_owned()), "`{expected}`: {labels:?}");
    }
    scene.click_text("Select all instances", &mut menu);
    assert_eq!(
        scene.harness.app.sel.items,
        vec![scene.names["i"]],
        "the instance of the variant"
    );
    scene.app().sel.set(v1);
    let before = scene
        .harness
        .app
        .doc
        .items
        .iter()
        .filter(|item| components::is_main(item))
        .count();
    scene.click_text("Add variant", &mut menu);
    let after = scene
        .harness
        .app
        .doc
        .items
        .iter()
        .filter(|item| components::is_main(item))
        .count();
    assert_eq!(after, before + 1, "a variant joined the set");
    scene.app().sel.set(v1);
    scene.click_text("Copy as instance", &mut menu);
    // A copy of a variant is an instance, not one more variant.
    assert_eq!(
        scene
            .harness
            .app
            .doc
            .items
            .iter()
            .filter(|item| components::is_main(item))
            .count(),
        after
    );
    let copy = scene.harness.app.sel.single().expect("the copy is selected");
    assert!(components::instance(scene.harness.app.doc.item(copy).unwrap()).is_some_and(|inner| inner.main == v1));
}

#[test]
fn the_menu_for_an_instance_resets_pushes_selects_all_and_detaches() {
    let mut scene = button_scene("ui-menu-instance");
    let (a, b) = (scene.names["a"], scene.names["b"]);
    scene.app().sel.set(a);
    let labels = menu_labels(&mut scene);
    for expected in [
        "Go to main component",
        "Swap instance",
        "Reset all changes",
        "Push changes to main",
        "Select all instances",
        "Detach instance",
    ] {
        assert!(labels.contains(&expected.to_owned()), "`{expected}`: {labels:?}");
    }
    let dot = scene.part(a, "dot");
    let main_dot = Tree::of(&scene.harness.app.doc)
        .find(&scene.harness.app.doc, scene.names["button"], "dot")
        .unwrap();
    let red = fc_core::Rgba::rgb(255, 0, 0);
    let fill = |scene: &Scene, id: Id| scene.harness.app.doc.item(id).unwrap().style.fill;
    update(&mut scene, dot, json!({ "fill": "#FF0000" }));
    scene.click_text("Push changes to main", &mut menu);
    assert_eq!(fill(&scene, main_dot), red, "the main took the instance's fill");
    assert!(
        !components::has_changes(&scene.harness.app.doc, a),
        "and the instance has nothing of its own left"
    );
    update(&mut scene, dot, json!({ "fill": "#00FF00" }));
    scene.click_text("Reset all changes", &mut menu);
    assert_eq!(fill(&scene, dot), red, "reset brings back the main's fill");
    scene.click_text("Select all instances", &mut menu);
    assert_eq!(scene.harness.app.sel.items.len(), 2, "both instances");
    scene.app().sel.set(b);
    scene.click_text("Swap instance", &mut menu);
    assert!(
        matches!(scene.harness.app.design_ui.picker.kind(), Some(Kind::Swap { .. })),
        "the swap picker opened"
    );
    scene.app().sel.set(a);
    scene.click_text("Detach instance", &mut menu);
    assert!(
        components::instance(scene.harness.app.doc.item(a).unwrap()).is_none(),
        "now a plain frame"
    );
}

#[test]
fn the_menu_for_a_layer_inside_an_instance_resets_the_layer_and_goes_to_the_instance_or_the_main() {
    let mut scene = button_scene("ui-menu-part");
    let a = scene.names["a"];
    let dot = scene.part(a, "dot");
    update(&mut scene, dot, json!({ "fill": "#FF0000" }));
    scene.app().sel.set(dot);
    let labels = menu_labels(&mut scene);
    for expected in [
        "Select instance",
        "Go to main component",
        "Reset changes on this layer",
        "Detach instance",
    ] {
        assert!(labels.contains(&expected.to_owned()), "`{expected}`: {labels:?}");
    }
    scene.click_text("Reset changes on this layer", &mut menu);
    assert_eq!(scene.groups(dot), Vec::<Group>::new());
    scene.click_text("Go to main component", &mut menu);
    let main_dot = Tree::of(&scene.harness.app.doc)
        .find(&scene.harness.app.doc, scene.names["button"], "dot")
        .unwrap();
    assert_eq!(scene.harness.app.sel.single(), Some(main_dot), "the layer in the main");
    scene.app().sel.set(dot);
    scene.click_text("Select instance", &mut menu);
    assert_eq!(scene.harness.app.sel.single(), Some(a));
}

#[test]
fn what_the_selection_is_decides_the_menu() {
    let mut scene = button_scene("ui-kinds");
    let (a, main) = (scene.names["a"], scene.names["button"]);
    let dot = scene.part(a, "dot");
    let kind_of = |scene: &mut Scene, items: Vec<Id>| {
        scene.app().sel.items = items;
        actions::selection_kind(&scene.harness.app)
    };
    assert!(matches!(
        kind_of(&mut scene, vec![main]),
        Some(SelectionKind::Main { is_in_set: false, .. })
    ));
    assert!(matches!(
        kind_of(&mut scene, vec![a]),
        Some(SelectionKind::Instances { .. })
    ));
    assert!(matches!(
        kind_of(&mut scene, vec![dot]),
        Some(SelectionKind::Part {
            is_overridden: false,
            ..
        })
    ));
    assert_eq!(kind_of(&mut scene, vec![]), None);
}

// ------------------------------------------------------------------ the canvas, Delete and the layers panel

fn variants_ops() -> Value {
    let variant = |key: &str, state: &str| {
        json!({ "op": "insert", "node": { "type": "component", "key": key, "variant": { "state": state },
          "layout": "horizontal", "gap": 4, "padding": 8, "fill": "#2563EB", "width": 80, "height": 32, "children": [
            { "type": "text", "key": "label", "name": "label", "text": "Save", "color": "#FFFFFF" } ] } })
    };
    json!([
        variant("v1", "default"), variant("v2", "hover"),
        { "op": "component_combine", "nodes": ["@v1", "@v2"], "key": "set" },
        { "op": "insert", "node": { "type": "instance", "key": "i", "component": "@v1", "y": 300 } }
    ])
}

#[test]
fn the_plus_under_a_selected_variant_adds_a_variant_selects_it_and_asks_for_its_value() {
    let mut scene = Scene::new("ui-add-variant", variants_ops());
    let v1 = scene.names["v1"];
    scene.app().sel.set(v1);
    for _ in 0..3 {
        scene.harness.frame(vec![]);
    }
    let item = scene.harness.app.doc.item(v1).unwrap();
    let transform = scene.harness.app.doc.transform_at(item, scene.harness.app.time);
    let rect = scene.harness.app.canvas.rect;
    let screen = crate::canvas::paint::Geo::new(&scene.harness.app.canvas.cam, rect, &transform).full();
    let plus = Pos2::new(screen.center().x, screen.bottom() + 8.0 + 12.0);
    let variants_before = scene
        .harness
        .app
        .doc
        .items
        .iter()
        .filter(|item| item.frame == Some(scene.names["set"]))
        .count();
    scene.harness.click_screen_with(plus, Modifiers::NONE);
    let variants_after = scene
        .harness
        .app
        .doc
        .items
        .iter()
        .filter(|item| item.frame == Some(scene.names["set"]))
        .count();
    assert_eq!(variants_after, variants_before + 1, "one variant was added");
    let added = scene.harness.app.sel.single().expect("the new variant is selected");
    assert_ne!(added, v1);
    assert_eq!(
        scene.harness.app.design_ui.component_sets.focus_value_of,
        Some(added),
        "its value field takes the focus"
    );
    let labels = scene.harness.app.design_ui.component_sets.labels_for_test();
    assert_eq!(labels[0].1.len(), 3, "the canvas labels every variant: {labels:?}");
    let panel = scene.settle(&mut inspector);
    assert!(
        names_of(&panel)
            .iter()
            .any(|text| text.contains("state") || *text == "default 2"),
        "{:?}",
        names_of(&panel)
    );
}

#[test]
fn delete_on_a_layer_of_an_instance_hides_it_and_the_layers_panel_marks_the_instances_layer_with_a_dot() {
    let mut scene = button_scene("ui-delete-hides");
    let a = scene.names["a"];
    // The label: the dot's visibility is the `Has dot` property's, which the instance records as a property value.
    let dot = scene.part(a, "label");
    assert!(
        !actions::is_overridden(scene.harness.app.doc.item(dot).unwrap()),
        "no dot before a change"
    );
    scene.app().sel.set(dot);
    scene.harness.key(egui::Key::Delete, Modifiers::NONE);
    let item = scene.harness.app.doc.item(dot).expect("the layer is still there");
    assert!(item.is_hidden, "Delete hid it");
    assert!(
        actions::is_overridden(item),
        "and the layers panel's dot says the instance changed it"
    );
    assert_eq!(scene.groups(dot), [Group::Visible]);
    assert!(
        scene.harness.app.doc.item(a).is_some(),
        "the instance itself is untouched"
    );
    let main_label = Tree::of(&scene.harness.app.doc)
        .find(&scene.harness.app.doc, scene.names["button"], "label")
        .unwrap();
    update(&mut scene, main_label, json!({ "color": "#00FF00" }));
    assert!(
        scene.harness.app.doc.item(dot).unwrap().is_hidden,
        "a later edit of the main keeps it hidden"
    );
}

#[test]
fn layers_of_components_show_the_kits_icons() {
    use crate::icons::Icon;
    let scene = Scene::new("ui-icons", variants_ops());
    let doc = &scene.harness.app.doc;
    assert_eq!(
        super::components::layer_icon(doc.item(scene.names["set"]).unwrap()),
        Some(Icon::Stack),
        "a set"
    );
    assert_eq!(
        super::components::layer_icon(doc.item(scene.names["v1"]).unwrap()),
        Some(Icon::DiamondsFour),
        "a main"
    );
    assert_eq!(
        super::components::layer_icon(doc.item(scene.names["i"]).unwrap()),
        Some(Icon::Diamond),
        "an instance"
    );
    let mut scene = button_scene("ui-icons-slot");
    let a = scene.names["a"];
    let slot_part = scene.part(a, "body");
    let main_slot = Tree::of(&scene.harness.app.doc)
        .find(&scene.harness.app.doc, scene.names["button"], "body")
        .unwrap();
    for slot in [slot_part, main_slot] {
        let found = super::components::layer_icon(scene.harness.app.doc.item(slot).unwrap());
        assert_eq!(found, Some(Icon::SelectionAll), "a slot, in a main or in an instance");
    }
    let _ = scene.app();
}

// ------------------------------------------------------------------ Assets

#[test]
fn a_component_dropped_on_an_auto_layout_frame_lands_in_its_flow_and_on_a_plain_frame_inside_it() {
    let mut scene = Scene::new(
        "ui-drop",
        json!([
            { "op": "insert", "node": { "type": "component", "key": "pill", "name": "Pill", "x": -400, "width": 40, "height": 20 } },
            { "op": "insert", "node": { "type": "frame", "key": "row", "name": "Row", "x": 0, "y": 0, "layout": "horizontal",
              "width": 200, "height": 60, "children": [
                { "type": "rect", "key": "r1", "width": 30, "height": 30 }, { "type": "rect", "key": "r2", "width": 30, "height": 30 } ] } },
            { "op": "insert", "node": { "type": "frame", "key": "plain", "name": "Plain", "x": 0, "y": 300, "width": 200, "height": 200 } }
        ]),
    );
    let (row, plain, pill) = (scene.names["row"], scene.names["plain"], scene.names["pill"]);
    let at = |scene: &Scene, id: Id| scene.harness.app.doc.item(id).unwrap().transform.pos;
    let doc = &scene.harness.app.doc;
    assert!(matches!(
        super::components::drop_home(doc, at(&scene, row)),
        super::components::DropHome::Flow(_)
    ));
    assert_eq!(
        super::components::drop_home(doc, at(&scene, plain)),
        super::components::DropHome::Frame(plain)
    );
    assert_eq!(
        super::components::drop_home(doc, fc_core::v2(-900.0, -900.0)),
        super::components::DropHome::Board
    );
    let home = super::components::drop_home(&scene.harness.app.doc, at(&scene, row));
    let row_at = at(&scene, row);
    super::components::place_instance_in(scene.app(), pill, row_at, &home);
    let placed = scene.harness.app.sel.single().expect("the instance is selected");
    assert_eq!(
        scene.harness.app.doc.item(placed).unwrap().frame,
        Some(row),
        "it is in the row"
    );
    let home = super::components::drop_home(&scene.harness.app.doc, at(&scene, plain));
    let plain_at = at(&scene, plain);
    super::components::place_instance_in(scene.app(), pill, plain_at, &home);
    let placed = scene.harness.app.sel.single().unwrap();
    assert_eq!(
        scene.harness.app.doc.item(placed).unwrap().frame,
        Some(plain),
        "it is in the plain frame"
    );
}

#[test]
fn an_alt_drop_over_an_instance_swaps_it_and_a_hit_on_a_layer_inside_it_counts() {
    let mut scene = three_mains();
    let i = scene.names["i"];
    let doc = &scene.harness.app.doc;
    let position = doc.item(i).unwrap().transform.pos;
    let card = scene.names["card"];
    assert!(super::components::swap_under(
        scene.app(),
        position,
        actions::SwapTarget::Local(card)
    ));
    assert_eq!(main_of(&scene, i), scene.names["card"]);
    assert!(!super::components::swap_under(
        scene.app(),
        fc_core::v2(-900.0, -900.0),
        actions::SwapTarget::Local(1)
    ));
}

// ------------------------------------------------------------------ copying a main

#[test]
fn copying_a_main_with_the_keyboard_and_pasting_makes_an_instance_not_another_main() {
    let mut scene = button_scene("ui-copy-main");
    let main = scene.names["button"];
    let mains = |scene: &Scene| {
        scene
            .harness
            .app
            .doc
            .items
            .iter()
            .filter(|item| components::is_main(item))
            .count()
    };
    let before = mains(&scene);
    scene.app().sel.set(main);
    let mut clipboard = |app: &mut FrankApp, ui: &mut egui::Ui| {
        crate::clipboard::handle(app, ui.ctx());
        crate::import::handle_os_drops(app, ui.ctx());
    };
    scene.frame(vec![egui::Event::Copy], &mut clipboard);
    let copied = scene.copied.clone().expect("copy wrote the clipboard");
    scene.frame(vec![egui::Event::Paste(copied)], &mut clipboard);
    let pasted = scene.harness.app.sel.single().expect("the paste is selected");
    assert_ne!(pasted, main);
    assert_eq!(mains(&scene), before, "no new main");
    let item = scene.harness.app.doc.item(pasted).unwrap();
    assert!(
        components::instance(item).is_some_and(|inner| inner.main == main),
        "an instance of the main: {:?}",
        item.component
    );
}

#[test]
fn duplicating_a_main_with_ctrl_d_makes_an_instance_and_duplicating_a_variant_adds_a_variant() {
    let mut scene = button_scene("ui-duplicate-main");
    let main = scene.names["button"];
    let mains = |scene: &Scene| {
        scene
            .harness
            .app
            .doc
            .items
            .iter()
            .filter(|item| components::is_main(item))
            .count()
    };
    let before = mains(&scene);
    scene.app().sel.set(main);
    scene.harness.key(egui::Key::D, Modifiers::COMMAND);
    let copy = scene.harness.app.sel.single().expect("the duplicate is selected");
    assert_ne!(copy, main);
    let item = scene.harness.app.doc.item(copy).unwrap();
    assert_eq!(
        mains(&scene),
        before,
        "no new main: {:?}",
        item.component
            .as_ref()
            .map(|role| format!("{role:?}").chars().take(30).collect::<String>())
    );
    assert!(components::instance(item).is_some_and(|inner| inner.main == main));

    let mut scene = Scene::new("ui-duplicate-variant", variants_ops());
    let v1 = scene.names["v1"];
    let before = mains(&scene);
    scene.app().sel.set(v1);
    scene.harness.key(egui::Key::D, Modifiers::COMMAND);
    assert_eq!(
        mains(&scene),
        before + 1,
        "a duplicate of a variant is one more variant"
    );
}
