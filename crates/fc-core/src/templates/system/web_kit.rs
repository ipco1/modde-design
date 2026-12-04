//! The web UI kit (H7.1): main components for a web page, with the variables and text styles they use, as a Design
//! space template. Apply it to an empty design space (`template_apply`, the library's "Web UI kit") and the first
//! page starts from components instead of nothing.
//!
//! - **Button**: a component set of variant (primary, secondary) by size (small, medium, large); properties `Label`
//!   and `Has icon`.
//! - **Input**: a set of state (default, focus, error); properties `Label` and `Placeholder`.
//! - **Card**: title, text and a nested primary button; properties `Title` and `Body`.
//! - **Nav bar**: brand, three links and a nested small button; property `Brand`.
//! - **Variables** for light and dark: `color/*`, `space/*` and `radius/*`; **text styles** `heading/*`, `body*`,
//!   `label*` and `caption`.
//!
//! The kit is built the way an agent builds a design: `variables_set` and one `design_apply` on a scratch design
//! space, then captured like any saved template. So it is always valid for the current model, and the tests build
//! it. The content is built once and shared.
//
// ponytail: the colours, sizes and copy are the lead's own choice (Tailwind-like greys, an orange accent darkened to
// #C2410C so white text on it passes 4.5:1; the brand orange #F25B02 gives 3.4:1). The owner can retune the
// variables in the Variables window; the components follow.

use crate::author::{Author, Stamp};
use crate::command::{self, Command};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::math::V2;
use crate::templates::TemplateContent;
use crate::templates::capture::{SampleRule, capture};
use crate::variables::{TextStyleSpec, VariableSpec, VariablesCommand, VariablesSet};
use crate::workspace::{BoardKind, Workspace};
use serde_json::{Value, json};
use std::sync::OnceLock;

/// The kit's content, built on the first ask and shared. Empty when the build fails (a test fails first).
pub fn web_kit() -> TemplateContent {
    static KIT: OnceLock<TemplateContent> = OnceLock::new();
    KIT.get_or_init(|| build().unwrap_or_default()).clone()
}

/// Builds the kit in a scratch project; the error says which step the model refused.
pub(super) fn build() -> Result<TemplateContent, String> {
    let stamp = Stamp::new(Author::User, 0);
    let mut ws = Workspace::default();
    let project = ws.add_project("Web UI kit");
    let board = ws.add_child(project, "Web UI kit", BoardKind::Design, V2::ZERO).ok_or("no scratch board")?;
    let variables: Vec<VariableSpec> = serde_json::from_value(variables()).map_err(|error| format!("variables: {error}"))?;
    let text_styles: Vec<TextStyleSpec> =
        serde_json::from_value(text_styles()).map_err(|error| format!("text styles: {error}"))?;
    let tokens = VariablesSet { board, variables, text_styles, ..VariablesSet::default() };
    command::apply(&mut ws, &Command::Variables(VariablesCommand::Set(tokens)), &stamp)
        .map_err(|error| format!("variables: {}", error.0))?;
    let apply: DesignApply =
        serde_json::from_value(json!({ "board": board, "ops": ops() })).map_err(|error| format!("components: {error}"))?;
    command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp)
        .map_err(|error| format!("components: {}", error.0))?;
    capture(&ws, board, false, SampleRule::Nothing).map_err(|error| error.0)
}

fn variables() -> Value {
    let color = |name: &str, light: &str, dark: &str| json!({ "name": name, "values": { "light": light, "dark": dark } });
    let number = |name: &str, value: u32| json!({ "name": name, "value": value });
    json!([
        color("color/primary", "#C2410C", "#FB923C"),
        color("color/primary-text", "#FFFFFF", "#1C1917"),
        color("color/surface", "#FFFFFF", "#18181B"),
        color("color/surface-alt", "#F4F4F5", "#27272A"),
        color("color/border", "#D4D4D8", "#3F3F46"),
        color("color/text", "#18181B", "#FAFAFA"),
        color("color/text-muted", "#52525B", "#A1A1AA"),
        color("color/focus", "#2563EB", "#60A5FA"),
        color("color/error", "#B91C1C", "#F87171"),
        number("space/xs", 4),
        number("space/sm", 8),
        number("space/md", 16),
        number("space/lg", 24),
        number("space/xl", 32),
        number("radius/sm", 4),
        number("radius/md", 8),
        number("radius/lg", 16),
    ])
}

fn text_styles() -> Value {
    let style = |name: &str, weight: u32, size: u32, line_height: f32| {
        json!({ "name": name, "font_family": "Inter", "font_weight": weight, "font_size": size, "line_height": line_height })
    };
    json!([
        style("heading/lg", 600, 32, 1.25),
        style("heading/md", 600, 24, 1.3),
        style("body", 400, 16, 1.5),
        style("body/sm", 400, 14, 1.5),
        style("label/lg", 500, 16, 1.2),
        style("label", 500, 14, 1.2),
        style("label/sm", 500, 12, 1.2),
        style("caption", 400, 12, 1.4),
    ])
}

/// One frame that holds the four components under captions, so nothing overlaps whatever their sizes.
fn ops() -> Value {
    json!([{ "op": "insert", "node": {
        "type": "frame", "key": "kit", "name": "Web UI kit", "x": 0, "y": 0,
        "layout": "vertical", "gap": 48, "padding": 48, "align": "start", "width": "hug", "height": "hug",
        "fill": "$color/surface-alt", "clip": false,
        "children": [
            caption("Button: variant and size"), button_set(),
            caption("Input: state"), input_set(),
            caption("Nav bar"), nav_bar(),
            caption("Card"), card(),
        ]
    }}])
}

fn caption(text: &str) -> Value {
    json!({ "type": "text", "text": text, "text_style": "caption", "color": "$color/text-muted" })
}

fn text_property(name: &str, target: &str, default: &str) -> Value {
    json!({ "name": name, "kind": "text", "target": target, "default": default })
}

fn button_set() -> Value {
    let mut variants = Vec::new();
    for variant in ["Primary", "Secondary"] {
        for size in ["Small", "Medium", "Large"] {
            variants.push(button(variant, size));
        }
    }
    json!({
        "type": "component_set", "key": "button", "name": "Button",
        "property_definitions": [
            text_property("Label", "label", "Button"),
            { "name": "Has icon", "kind": "boolean", "target": "icon", "default": false },
        ],
        "children": variants,
    })
}

/// The key a button variant is referred to by in the kit (`btn_primary_md`).
fn button_key(variant: &str, size: &str) -> String {
    let short = match size {
        "Small" => "sm",
        "Medium" => "md",
        _ => "lg",
    };
    format!("btn_{}_{short}", variant.to_lowercase())
}

fn button(variant: &str, size: &str) -> Value {
    let (padding, style) = match size {
        "Small" => ([6, 12], "label/sm"),
        "Medium" => ([10, 16], "label"),
        _ => ([14, 24], "label/lg"),
    };
    let is_primary = variant == "Primary";
    let ink = if is_primary { "$color/primary-text" } else { "$color/text" };
    let mut node = json!({
        "type": "component", "key": button_key(variant, size), "variant": { "Variant": variant, "Size": size },
        "layout": "horizontal", "gap": "$space/sm", "padding": padding, "align": "center", "justify": "center",
        "radius": "$radius/md", "fill": if is_primary { "$color/primary" } else { "$color/surface" },
        "children": [
            { "type": "icon", "key": "icon", "icon": "arrow-right", "color": ink, "visible": false },
            { "type": "text", "key": "label", "text": "Button", "text_style": style, "color": ink },
        ],
    });
    if !is_primary {
        node["stroke"] = json!("$color/border");
        node["stroke_width"] = json!(1);
    }
    node
}

fn input_set() -> Value {
    let states: Vec<Value> = ["Default", "Focus", "Error"].into_iter().map(input).collect();
    json!({
        "type": "component_set", "key": "input", "name": "Input",
        "property_definitions": [
            text_property("Label", "label", "Label"),
            text_property("Placeholder", "field/value", "Placeholder"),
        ],
        "children": states,
    })
}

fn input(state: &str) -> Value {
    let (stroke, width) = match state {
        "Focus" => ("$color/focus", 2),
        "Error" => ("$color/error", 2),
        _ => ("$color/border", 1),
    };
    json!({
        "type": "component", "key": format!("input_{}", state.to_lowercase()), "variant": { "State": state },
        "layout": "vertical", "gap": "$space/xs", "width": 280, "fill": "none",
        "children": [
            { "type": "text", "key": "label", "text": "Label", "text_style": "label", "color": "$color/text" },
            { "type": "frame", "key": "field", "name": "Field", "layout": "horizontal", "width": "fill",
              "padding": [10, 12], "align": "center", "fill": "$color/surface", "stroke": stroke,
              "stroke_width": width, "radius": "$radius/md",
              "children": [
                  { "type": "text", "key": "value", "text": "Placeholder", "text_style": "body",
                    "color": "$color/text-muted" },
              ] },
        ],
    })
}

fn card() -> Value {
    json!({
        "type": "component", "key": "card", "name": "Card", "layout": "vertical", "gap": "$space/md",
        "padding": "$space/lg", "width": 320, "fill": "$color/surface", "stroke": "$color/border", "stroke_width": 1,
        "radius": "$radius/lg",
        "property_definitions": [
            text_property("Title", "title", "Card title"),
            text_property("Body", "body", "A short line that says what this card is for."),
        ],
        "children": [
            { "type": "text", "key": "title", "text": "Card title", "text_style": "heading/md", "color": "$color/text" },
            { "type": "text", "key": "body", "text": "A short line that says what this card is for.", "width": "fill",
              "text_style": "body", "color": "$color/text-muted" },
            { "type": "instance", "key": "action", "component": format!("@{}", button_key("Primary", "Medium")),
              "properties": { "Label": "Action" } },
        ],
    })
}

fn nav_bar() -> Value {
    let link = |key: &str, text: &str| {
        json!({ "type": "text", "key": key, "text": text, "text_style": "label", "color": "$color/text-muted" })
    };
    json!({
        "type": "component", "key": "nav", "name": "Nav bar", "layout": "horizontal", "width": 960,
        "padding": [12, 24], "align": "center", "justify": "space_between", "fill": "$color/surface",
        "stroke": "$color/border", "stroke_widths": { "bottom": 1 },
        "property_definitions": [text_property("Brand", "logo/name", "Brand")],
        "children": [
            { "type": "frame", "key": "logo", "name": "Logo", "layout": "horizontal", "gap": "$space/sm",
              "align": "center", "fill": "none", "children": [
                  { "type": "icon", "key": "mark", "icon": "squares-four", "color": "$color/primary" },
                  { "type": "text", "key": "name", "text": "Brand", "text_style": "label/lg", "color": "$color/text" },
              ] },
            { "type": "frame", "key": "links", "name": "Links", "layout": "horizontal", "gap": "$space/lg",
              "fill": "none", "children": [link("link_1", "Products"), link("link_2", "Pricing"), link("link_3", "Docs")] },
            { "type": "instance", "key": "cta", "component": format!("@{}", button_key("Primary", "Small")),
              "properties": { "Label": "Sign up" } },
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{self, ComponentRole};
    use crate::model::ItemKind;
    use crate::templates::{SystemTemplate, TemplateApply, TemplateCommand, TemplateRef};
    use crate::variables::Palette;
    use crate::workspace::BoardId;

    fn stamp() -> Stamp {
        Stamp::new(Author::User, 0)
    }

    fn kit() -> TemplateContent {
        build().unwrap_or_else(|error| panic!("the kit does not build: {error}"))
    }

    fn new_space(ws: &mut Workspace, project_name: &str) -> BoardId {
        let project = ws.add_project(project_name);
        ws.add_child(project, "Page", BoardKind::Design, V2::ZERO).unwrap()
    }

    fn apply_kit(ws: &mut Workspace, board: BoardId) {
        let template = TemplateRef::System(SystemTemplate::WebKit);
        let apply = TemplateApply { template, board, at: None, keeps_sample: true };
        command::apply(ws, &Command::Template(TemplateCommand::Apply(apply)), &stamp()).unwrap();
    }

    #[test]
    fn the_kit_builds_with_a_button_input_card_and_nav_bar() {
        let content = kit();
        let root = content.root().expect("the kit has a board");
        assert_eq!(root.kind, BoardKind::Design);
        let roles: Vec<&ComponentRole> = root.doc.items.iter().filter_map(components::role).collect();
        let count = |wanted: fn(&&ComponentRole) -> bool| roles.iter().filter(|role| wanted(role)).count();
        assert_eq!(count(|role| matches!(role, ComponentRole::Set(_))), 2, "the button set and the input set");
        assert_eq!(count(|role| matches!(role, ComponentRole::Main(_))), 6 + 3 + 2, "buttons, inputs, card, nav bar");
        assert_eq!(count(|role| matches!(role, ComponentRole::Instance(_))), 2, "a button in the card and in the nav bar");
        let names: Vec<&str> = root.doc.items.iter().map(|item| item.name.as_str()).collect();
        for expected in ["Button", "Input", "Card", "Nav bar"] {
            assert!(names.contains(&expected), "{expected} is missing from {names:?}");
        }
    }

    #[test]
    fn the_kit_carries_light_and_dark_variables_and_text_styles() {
        let content = kit();
        assert_eq!(content.variable_modes, ["light", "dark"]);
        let primary = content.variables.iter().find(|variable| variable.name == "color/primary").unwrap();
        assert_ne!(primary.values["light"], primary.values["dark"]);
        assert!(content.variables.iter().any(|variable| variable.name == "space/md"));
        assert!(content.text_styles.iter().any(|style| style.name == "heading/lg"));
        let is_bound = |item: &crate::model::Item| item.tokens.as_ref().is_some_and(|tokens| tokens.fill.is_some());
        assert!(content.root().unwrap().doc.items.iter().any(is_bound), "the components follow the variables");
    }

    #[test]
    fn applying_the_kit_adds_its_tokens_once_and_keeps_every_instance_on_a_main() {
        let mut ws = Workspace::default();
        let board = new_space(&mut ws, "Site");
        apply_kit(&mut ws, board);
        let palette = Palette::of(&ws, board);
        assert!(palette.variables.contains_key("color/surface") && palette.text_styles.contains_key("label"));
        let count = palette.variables.len();
        let doc = &ws.board(board).unwrap().doc;
        for item in &doc.items {
            if let Some(instance) = components::instance(item) {
                let main = doc.item(instance.main).expect("an instance points at an item of the board");
                assert!(components::is_main(main), "instance {} follows a main", item.id);
            }
        }
        let other = ws.add_child(ws.project_of(board), "Second page", BoardKind::Design, V2::ZERO).unwrap();
        apply_kit(&mut ws, other);
        assert_eq!(Palette::of(&ws, other).variables.len(), count, "the project's tokens are not added twice");
        assert!(ws.board(other).unwrap().doc.items.iter().any(|item| matches!(item.kind, ItemKind::Frame(_))));
    }

    #[test]
    fn a_project_with_other_modes_gets_the_kits_values_in_each_of_its_modes() {
        let mut ws = Workspace::default();
        let board = new_space(&mut ws, "Site");
        let modes = Some(vec!["day".to_owned(), "night".to_owned()]);
        let set = VariablesSet { board, modes, ..VariablesSet::default() };
        command::apply(&mut ws, &Command::Variables(VariablesCommand::Set(set)), &stamp()).unwrap();
        apply_kit(&mut ws, board);
        let palette = Palette::of(&ws, board);
        let primary = &palette.variables["color/primary"];
        assert_eq!(primary.values.keys().collect::<Vec<_>>(), ["day", "night"]);
        assert_eq!(palette.color("color/primary", "day"), crate::variables::color_of(&primary.values["day"]));
    }

    #[test]
    fn the_library_lists_the_kit_under_design() {
        let ws = Workspace::default();
        let args = crate::templates::query::TemplateListArgs { search: "web ui kit".into(), ..Default::default() };
        let found = crate::templates::query::list(&ws, &args);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].template, TemplateRef::System(SystemTemplate::WebKit));
        assert_eq!(found[0].category, crate::templates::TemplateCategory::Design);
    }
}
