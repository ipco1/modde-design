use super::*;
use crate::author::{Author, Stamp};
use crate::command::{self, Command};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::variables::{VariablesCommand, VariablesSet};
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

pub(super) fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

pub(super) fn screen(node: serde_json::Value) -> (Workspace, BoardId, Id) {
    let mut workspace = Workspace::default();
    let board = workspace.add_project("Design");
    let variables: VariablesSet = serde_json::from_value(json!({ "board": board, "variables": [
        { "name": "surface", "values": { "light": "#FFFFFF", "dark": "#141414" } },
        { "name": "gap", "value": 12 }
    ]}))
    .unwrap();
    command::apply(&mut workspace, &Command::Variables(VariablesCommand::Set(variables)), &stamp()).unwrap();
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": [{ "op": "insert", "node": node }] }))
        .unwrap();
    let outcome = command::apply(&mut workspace, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    let root = outcome.names["root"];
    (workspace, board, root)
}

pub(super) fn exported(node: serde_json::Value) -> CodeExport {
    let (workspace, board, root) = screen(node);
    let palette = Palette::of(&workspace, board);
    export(&workspace.board(board).unwrap().doc, &palette, &workspace.project_info(board).fonts, root).unwrap()
}

#[test]
fn auto_layout_becomes_flexbox_with_fill_as_flex_and_tokens_as_custom_properties() {
    let code = exported(json!({ "type": "frame", "key": "root", "name": "Card", "width": 400, "layout": "horizontal",
        "gap": "$gap", "padding": [8, 16], "fill": "$surface", "children": [
            { "type": "text", "name": "Title", "text": "Customers", "font_family": "Geist", "font_weight": 600 },
            { "type": "rect", "name": "Bar", "width": "fill", "height": 4, "fill": "#0070D6" }
        ]}));
    assert!(code.css.contains(".card {\n  position: relative;\n  width: 400px;"), "{}", code.css);
    assert!(code.css.contains("display: flex;\n  flex-direction: row;\n  gap: var(--gap);"), "{}", code.css);
    assert!(code.css.contains("padding: 8px 16px 8px 16px;"));
    assert!(code.css.contains("background: var(--surface);"));
    assert!(code.css.contains(".bar {\n  flex: 1 1 0px;"));
    assert!(code.css.contains(":root, [data-mode=\"light\"] {\n  --gap: 12px;\n  --surface: #FFFFFF;\n}"), "{}", code.css);
    assert!(code.css.contains("[data-mode=\"dark\"] {\n  --surface: #141414;\n}"));
    assert!(code.css.contains("font-family: \"Geist\", sans-serif;") && code.css.contains("white-space: pre;"));
    assert!(code.html.contains("<p class=\"title\">Customers</p>"), "{}", code.html);
    assert_eq!(code.fonts.iter().map(|font| font.file_name.as_str()).collect::<Vec<_>>(), ["Geist-600.ttf"]);
    assert!(code.tailwind.contains("class=\"relative w-[400px]"), "{}", code.tailwind);
    assert!(code.tailwind.contains("flex flex-row gap-[var(--gap)]"));
}

#[test]
fn a_font_the_project_carries_ships_its_copied_face_once() {
    use crate::project_info::{FontFace, FontSource, ProjectFont};
    let (workspace, board, root) = screen(json!({ "type": "frame", "key": "root", "name": "Card", "layout": "vertical",
        "children": [
            { "type": "text", "name": "Title", "text": "Night", "font_family": "Playfair Display", "font_weight": 700 },
            { "type": "text", "name": "Kicker", "text": "Tours", "font_family": "Playfair Display", "font_weight": 600 },
            { "type": "text", "name": "Body", "text": "Walks", "font_family": "Nobody Has This" }
        ]}));
    let asset = "0123456789abcdef0123456789abcdef.ttf".to_owned();
    let playfair = ProjectFont {
        id: crate::ids::FontId(1),
        family: "Playfair Display".into(),
        source: FontSource::google_fonts(),
        weights: vec![700],
        faces: vec![FontFace { weight: 700, is_italic: false, asset: asset.clone() }],
    };
    let palette = Palette::of(&workspace, board);
    let code = export(&workspace.board(board).unwrap().doc, &palette, &[playfair], root).unwrap();
    assert_eq!(code.fonts.len(), 1, "700 and 600 share the one copied face; the unknown family has none");
    assert_eq!(code.fonts[0].body, FontBody::Asset(asset.clone()));
    assert!(code.css.contains(&format!("font-family: \"Playfair Display\"; font-weight: 700; src: url(\"fonts/{asset}\")")));
    let paths: Vec<String> = code.files().into_iter().map(|file| file.path).collect();
    assert!(paths.contains(&format!("fonts/{asset}")), "{paths:?}");
}

#[test]
fn a_grid_frame_becomes_a_css_grid_with_spans_and_a_free_frame_places_children_absolutely() {
    let code = exported(json!({ "type": "frame", "key": "root", "name": "Dashboard", "width": 1000, "columns": 12,
        "gap": 20, "children": [
            { "type": "frame", "name": "Chart", "width": "fill", "height": 100, "column_span": 8 },
            { "type": "frame", "name": "Free", "width": "fill", "height": 100, "column_span": 4, "children": [
                { "type": "ellipse", "name": "Dot", "x": 10, "y": 20, "width": 8, "height": 8 }
            ]}
        ]}));
    assert!(code.css.contains("grid-template-columns: minmax(0, 1fr) minmax(0, 1fr)"), "{}", code.css);
    assert!(code.css.contains(".chart {\n  grid-column: span 8;\n  justify-self: stretch;\n  height: 100px;"));
    assert!(code.css.contains(".dot {\n  position: absolute;\n  left: 10px;\n  top: 20px;"), "{}", code.css);
}

#[test]
fn icons_are_inline_svg_in_their_colour_and_names_are_escaped_into_safe_classes() {
    let code = exported(json!({ "type": "frame", "key": "root", "name": "<script>Bär & co", "layout": "vertical",
        "children": [
            { "type": "icon", "name": "Icon", "icon": "house", "color": "#18181B" },
            { "type": "text", "name": "Note", "text": "a < b & \"c\"" }
        ]}));
    assert!(code.html.contains("<title>&lt;script&gt;Bär &amp; co</title>"), "{}", code.html);
    assert!(code.html.contains("class=\"script-b-r-co\""), "{}", code.html);
    assert!(code.html.contains("viewBox=\"0 0 256 256\" fill=\"currentColor\""));
    assert!(code.css.contains("color: #18181B;"));
    assert!(code.html.contains(">a &lt; b &amp; \"c\"</p>"));
}

#[test]
fn a_hand_off_folder_holds_the_pages_the_stylesheet_and_the_fonts() {
    let code = exported(json!({ "type": "frame", "key": "root", "layout": "vertical", "children": [
        { "type": "text", "text": "Hi" }]}));
    let paths: Vec<String> = code.files().into_iter().map(|file| file.path).collect();
    let page = &code.react[0].file_name;
    assert_eq!(
        paths,
        ["index.html", "styles.css", "tailwind.html", &format!("react/{page}"), "react/styles.css", "fonts/Inter-400.ttf"]
    );
}
