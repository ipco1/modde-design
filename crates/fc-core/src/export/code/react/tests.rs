use super::super::tests::{exported, stamp};
use super::super::*;
use crate::command::{self, Command};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

fn apply(workspace: &mut Workspace, board: BoardId, ops: serde_json::Value) -> crate::command::Outcome {
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    command::apply(workspace, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap()
}

fn code_of(workspace: &Workspace, board: BoardId, root: Id) -> CodeExport {
    let palette = Palette::of(workspace, board);
    export(&workspace.board(board).unwrap().doc, &palette, &[], root).unwrap()
}

fn file<'a>(code: &'a CodeExport, name: &str) -> &'a str {
    &code.react.iter().find(|file| file.file_name == name).unwrap_or_else(|| panic!("no {name}")).source
}

/// A `Button` set (primary and secondary, with a text and a boolean property) and a `Home` page with two instances.
fn page_with_buttons() -> (Workspace, BoardId, Id) {
    let mut workspace = Workspace::default();
    let board = workspace.add_project("Design");
    let variant = |kind: &str, fill: &str| {
        json!({ "type": "component", "variant": { "type": kind }, "layout": "horizontal", "gap": 6,
            "padding": [8, 14], "fill": fill, "children": [
                { "type": "icon", "key": "icon", "icon": "plus" },
                { "type": "text", "key": "label", "text": "Button" }
            ]})
    };
    let ops = json!([
        { "op": "insert", "node": { "type": "component_set", "key": "button", "name": "Button",
          "property_definitions": [
            { "name": "label", "kind": "text", "target": "label", "default": "Button" },
            { "name": "has_icon", "kind": "boolean", "target": "icon", "default": true }
          ],
          "children": [variant("primary", "#0C0A09"), variant("secondary", "#FFFFFF")] }},
        { "op": "insert", "node": { "type": "frame", "key": "root", "name": "Home", "y": 300, "width": 400,
          "layout": "vertical", "children": [
            { "type": "instance", "key": "save", "name": "Save", "component": "@button",
              "variant": { "type": "secondary" }, "properties": { "label": "Save", "has_icon": false } },
            { "type": "instance", "key": "ok", "name": "Ok", "component": "@button" }
        ]}}
    ]);
    let root = apply(&mut workspace, board, ops).names["root"];
    (workspace, board, root)
}

#[test]
fn a_component_set_is_one_tsx_with_a_union_per_axis_props_from_its_properties_and_a_default_variant() {
    let (workspace, board, root) = page_with_buttons();
    let code = code_of(&workspace, board, root);
    let names: Vec<&str> = code.react.iter().map(|file| file.file_name.as_str()).collect();
    assert_eq!(names, ["Home.tsx", "Button.tsx"]);
    let button = file(&code, "Button.tsx");
    assert!(button.contains("export type ButtonType = \"primary\" | \"secondary\";"), "{button}");
    assert!(button.contains("export interface ButtonProps {\n  type?: ButtonType;\n  label?: string;\n  hasIcon?: boolean;"), "{button}");
    assert!(button.contains("  className?: string;\n}"), "{button}");
    assert!(button.contains("  type = \"primary\",\n  label = \"Button\",\n  hasIcon = true,\n  className,\n}: ButtonProps"), "{button}");
    assert!(button.contains("const variant = [type].join(\"/\");") && button.contains("case \"secondary\":"), "{button}");
    assert!(button.contains("default:"), "the first variant answers everything else: {button}");
    assert!(button.contains("{hasIcon && ("), "the boolean shows or hides the icon: {button}");
    assert!(button.contains(">{label}</p>"), "the text property sets the words: {button}");
    assert!(button.contains("className={`") && button.contains("${className ?? \"\"}`}"), "{button}");
    assert!(button.contains("import \"./styles.css\";"), "{button}");
    assert!(!button.contains("children"), "no slot, no children: {button}");
}

#[test]
fn an_instance_is_a_call_with_only_the_props_that_differ_from_the_defaults() {
    let (workspace, board, root) = page_with_buttons();
    let code = code_of(&workspace, board, root);
    let home = file(&code, "Home.tsx");
    assert!(home.contains("import { Button } from \"./Button\";"), "{home}");
    assert!(
        home.contains("<Button className=\"save\" type=\"secondary\" label=\"Save\" hasIcon={false} />"),
        "{home}"
    );
    assert!(home.contains("<Button className=\"ok\" />"), "{home}");
    assert!(home.contains("export function Home() {") && home.contains("export default Home;"), "{home}");
    assert!(home.contains("<div className=\"home\">"), "{home}");
}

#[test]
fn the_stylesheet_gives_a_component_root_no_weight_so_the_pages_class_wins() {
    let (workspace, board, root) = page_with_buttons();
    let code = code_of(&workspace, board, root);
    assert!(code.react_css.contains(":where(.type-primary) {"), "{}", code.react_css);
    assert!(code.react_css.contains(":where(.type-secondary) {"), "{}", code.react_css);
    // The page's place for the instance: flow settings, and `auto` where the component root fixes a size.
    let save = code.react_css.find(".save {").expect("a rule for the instance");
    let rule = &code.react_css[save..save + code.react_css[save..].find("}\n").unwrap()];
    assert!(rule.contains("flex-shrink: 0;"), "{rule}");
    assert!(!code.css.contains(":where("), "the HTML stylesheet is untouched: {}", code.css);
}

#[test]
fn a_hand_off_folder_carries_the_react_files_and_one_stylesheet_and_a_bundle_shows_them_together() {
    let (workspace, board, root) = page_with_buttons();
    let code = code_of(&workspace, board, root);
    let paths: Vec<String> = code.files().into_iter().map(|file| file.path).collect();
    for wanted in ["react/Home.tsx", "react/Button.tsx", "react/styles.css", "index.html"] {
        assert!(paths.iter().any(|path| path == wanted), "{wanted} in {paths:?}");
    }
    let bundle = code.react_bundle();
    assert!(bundle.contains("// ---- react/Home.tsx ----") && bundle.contains("/* ---- react/styles.css ---- */"), "{bundle}");
}

#[test]
fn a_page_with_no_components_is_one_component_with_its_design_as_jsx() {
    let code = exported(json!({ "type": "frame", "key": "root", "name": "Card", "layout": "vertical", "children": [
        { "type": "text", "name": "Title", "text": "Customers" },
        { "type": "text", "name": "Note", "text": "a < b & {c}" },
        { "type": "icon", "name": "Mark", "icon": "house", "color": "#18181B" }
    ]}));
    assert_eq!(code.react.len(), 1);
    let card = file(&code, "Card.tsx");
    assert!(card.contains("<p className=\"title\">Customers</p>"), "{card}");
    assert!(card.contains("<p className=\"note\">{\"a < b & {c}\"}</p>"), "text JSX would misread is a string: {card}");
    assert!(card.contains("dangerouslySetInnerHTML={{ __html: \"<svg class=\\\"mark\\\""), "{card}");
}

#[test]
fn the_react_files_load_pictures_and_fonts_from_the_root_and_the_html_ones_from_next_to_them() {
    let code = exported(json!({ "type": "frame", "key": "root", "name": "Page", "layout": "vertical", "children": [
        { "type": "image", "name": "Hero photo", "asset": "0123456789abcdef.png", "width": 200, "height": 100 },
        { "type": "text", "text": "Hi", "font_family": "Geist", "font_weight": 600 }
    ]}));
    let page = file(&code, "Page.tsx");
    assert!(page.contains("src=\"/assets/0123456789abcdef.png\""), "{page}");
    assert!(code.html.contains("src=\"assets/0123456789abcdef.png\""), "{}", code.html);
    assert!(code.react_css.contains("src: url(\"/fonts/Geist-600.ttf\")"), "{}", code.react_css);
    assert!(code.css.contains("src: url(\"fonts/Geist-600.ttf\")"), "{}", code.css);
}

#[test]
fn an_instance_swap_is_a_component_prop_with_the_properties_default_and_the_page_passes_another() {
    let mut workspace = Workspace::default();
    let board = workspace.add_project("Design");
    let mains = apply(
        &mut workspace,
        board,
        json!([
            { "op": "insert", "node": { "type": "component", "key": "star", "name": "Star", "width": 16, "height": 16 }},
            { "op": "insert", "node": { "type": "component", "key": "heart", "name": "Heart", "x": 100, "width": 16, "height": 16 }}
        ]),
    );
    let (star, heart) = (mains.names["star"], mains.names["heart"]);
    let outcome = apply(
        &mut workspace,
        board,
        json!([
            { "op": "insert", "node": { "type": "component", "key": "badge", "name": "Badge", "y": 100,
              "layout": "horizontal",
              "property_definitions": [
                { "name": "glyph", "kind": "instance_swap", "target": "mark", "default": star }
              ],
              "children": [{ "type": "instance", "key": "mark", "component": star }] }},
            { "op": "insert", "node": { "type": "frame", "key": "root", "name": "Shelf", "y": 300, "layout": "horizontal",
              "children": [
                { "type": "instance", "name": "Plain", "component": "@badge" },
                { "type": "instance", "name": "Loved", "component": "@badge", "properties": { "glyph": heart } }
            ]}}
        ]),
    );
    let code = code_of(&workspace, board, outcome.names["root"]);
    let badge = file(&code, "Badge.tsx");
    assert!(badge.contains("import type { ComponentType } from \"react\";"), "{badge}");
    assert!(badge.contains("import { Star } from \"./Star\";"), "{badge}");
    assert!(badge.contains("glyph?: ComponentType<{ className?: string }>;"), "{badge}");
    assert!(badge.contains("glyph: GlyphComponent = Star,"), "{badge}");
    assert!(badge.contains("<GlyphComponent className="), "{badge}");
    let shelf = file(&code, "Shelf.tsx");
    assert!(shelf.contains("<Badge className=\"plain\" />") && shelf.contains("glyph={Heart}"), "{shelf}");
    assert!(shelf.contains("import { Badge } from \"./Badge\";") && shelf.contains("import { Heart } from \"./Heart\";"), "{shelf}");
    assert!(code.react.iter().any(|file| file.file_name == "Heart.tsx"), "the component a prop names is exported too");
}

#[test]
fn what_an_instance_changes_outside_the_props_is_a_note() {
    let mut workspace = Workspace::default();
    let board = workspace.add_project("Design");
    let outcome = apply(
        &mut workspace,
        board,
        json!([
            { "op": "insert", "node": { "type": "component", "key": "chip", "name": "Chip", "layout": "horizontal",
              "property_definitions": [{ "name": "label", "kind": "text", "target": "label", "default": "Chip" }],
              "children": [{ "type": "text", "key": "label", "text": "Chip" }] }},
            { "op": "insert", "node": { "type": "frame", "key": "root", "name": "Tags", "y": 200, "layout": "horizontal",
              "children": [{ "type": "instance", "name": "Hot", "component": "@chip",
                "overrides": { "label": { "opacity": 0.5 } } }]}}
        ]),
    );
    let code = code_of(&workspace, board, outcome.names["root"]);
    let messages: Vec<&str> = code.notes.iter().map(|note| note.message.as_str()).collect();
    assert!(messages.iter().any(|message| message.contains("override(s)") && message.contains("Chip")), "{messages:?}");
}
