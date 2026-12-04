//! `design_export_code` with the `react` format (K3.3) and `design_export_assets` (K1.4) over MCP. The rules are
//! tested in fc-core (`export/code/react/tests.rs`, `export/assets_list.rs`).

mod common;

use common::Session;
use serde_json::{Value, json};

fn design_space(session: &mut Session) -> u64 {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    space["boards"][0].as_u64().unwrap()
}

/// A `Button` set with a text and a boolean property, and a `Home` page with two instances of it.
fn page_with_buttons() -> Value {
    let variant = |kind: &str, fill: &str| {
        json!({ "type": "component", "variant": { "type": kind }, "layout": "horizontal", "gap": 6,
            "padding": [8, 14], "fill": fill, "children": [
                { "type": "icon", "key": "icon", "icon": "plus" },
                { "type": "text", "key": "label", "text": "Button" }
            ]})
    };
    json!([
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
    ])
}

#[test]
fn design_export_code_answers_react_components_and_writes_them_into_the_hand_off_folder() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let applied = session.ok("design_apply", json!({ "board": space, "ops": page_with_buttons() }));
    let home = applied["names"]["root"].clone();

    let default = session.ok("design_export_code", json!({ "board": space, "item": home }));
    assert!(default["html"].is_string() && default["tailwind"].is_string(), "{default}");
    assert!(default.get("react").is_none() && default.get("react_css").is_none(), "react is asked for: {default}");

    let folder = session.root().join("react-hand-off");
    let args = json!({ "board": space, "item": home, "format": "react", "save_to": folder.display().to_string() });
    let exported = session.ok("design_export_code", args);
    assert!(exported.get("html").is_none() && exported.get("tailwind").is_none(), "{exported}");
    let files: Vec<&str> =
        exported["react"].as_array().unwrap().iter().map(|file| file["file_name"].as_str().unwrap()).collect();
    assert_eq!(files, ["Home.tsx", "Button.tsx"]);
    let button = exported["react"][1]["source"].as_str().unwrap();
    assert!(button.contains("export type ButtonType = \"primary\" | \"secondary\";"), "{button}");
    assert!(button.contains("hasIcon?: boolean;") && button.contains("label?: string;"), "{button}");
    let home_source = exported["react"][0]["source"].as_str().unwrap();
    assert!(home_source.contains("<Button className=\"save\" type=\"secondary\" label=\"Save\" hasIcon={false} />"));
    assert!(exported["react_css"].as_str().unwrap().contains(":where(.type-primary) {"), "{exported}");
    for file in ["react/Home.tsx", "react/Button.tsx", "react/styles.css", "index.html"] {
        assert!(folder.join(file).is_file(), "missing {file}");
    }

    let all = session.ok("design_export_code", json!({ "board": space, "item": home, "format": "all" }));
    assert!(all["html"].is_string() && all["react"].is_array(), "{all}");
    let message = session.fail("design_export_code", json!({ "board": space, "item": home, "format": "jsx" }));
    assert!(message.contains("jsx"), "{message}");
}

#[test]
fn design_export_assets_lists_images_and_logos_and_writes_their_files_by_preset() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let node = json!({ "type": "frame", "key": "page", "name": "Page", "width": 400, "height": 300, "layout": "vertical",
        "children": [
        { "type": "text", "name": "Title", "text": "Hello" },
        { "type": "icon", "key": "cart", "name": "Cart", "icon": "house", "color": "#18181B" },
        { "type": "frame", "key": "logo", "name": "Logo", "width": 40, "height": 40, "children": [
            { "type": "rect", "name": "Mark", "width": 20, "height": 20, "fill": "#F25B02" }
        ]}
    ]});
    let applied = session.ok("design_apply", json!({ "board": space, "ops": [{ "op": "insert", "node": node }] }));
    let (page, cart) = (applied["names"]["page"].clone(), applied["names"]["cart"].clone());

    let listed = session.ok("design_export_assets", json!({ "board": space, "item": page }));
    let names: Vec<&str> =
        listed["assets"].as_array().unwrap().iter().map(|asset| asset["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Cart", "Logo"], "text and the logo's insides are not assets: {listed}");
    assert_eq!(listed["assets"][0]["kind"], "icon");
    assert_eq!(listed["assets"][1]["kind"], "logo");
    assert_eq!(listed["assets"][0]["files"], json!(["Cart.png", "Cart@2x.png", "Cart.svg"]));
    assert!(listed.get("files").is_none(), "without a folder it only lists: {listed}");

    let folder = session.root().join("assets-out");
    let args = json!({ "board": space, "item": page, "folder": folder.display().to_string(),
        "presets": [{ "format": "png", "scale": 3 }, { "format": "svg" }], "only": [cart] });
    let written = session.ok("design_export_assets", args);
    let files: Vec<&str> =
        written["files"].as_array().unwrap().iter().map(|file| file["file"].as_str().unwrap()).collect();
    assert_eq!(files, ["Cart@3x.png", "Cart.svg"], "{written}");
    let png = std::fs::read(folder.join("Cart@3x.png")).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert!(std::fs::read_to_string(folder.join("Cart.svg")).unwrap().contains("<svg"));
    assert!(!folder.join("Logo.svg").exists(), "only the named layer is written");

    let message = session.fail("design_export_assets", json!({ "board": space, "item": page, "only": [99_999] }));
    assert!(message.contains("not an image or logo"), "{message}");
    let message = session.fail("design_export_assets", json!({ "board": space, "item": cart }));
    assert!(message.contains("not a frame"), "{message}");
    let twice = json!([{ "format": "png" }, { "format": "png", "scale": 1 }]);
    session.fail("design_export_assets", json!({ "board": space, "item": page, "presets": twice }));
}
