//! Variables made from a colour, copied as CSS, and carried into another project by a paste.

use super::*;
use crate::author::Author;
use crate::command::{self, Command};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::items::ItemsCommand;
use crate::items::clip::Clip;
use crate::items::clip::design::{DesignPaste, Placement};
use crate::math::{V2, v2};
use crate::workspace::BoardKind;
use serde_json::json;

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

fn run(ws: &mut Workspace, cmd: VariablesCommand) -> Result<Outcome, CommandError> {
    command::apply(ws, &Command::Variables(cmd), &stamp())
}

fn set(ws: &mut Workspace, board: BoardId, variables: Vec<VariableSpec>) {
    run(ws, VariablesCommand::Set(VariablesSet { board, variables, ..VariablesSet::default() })).unwrap();
}

fn color_spec(name: &str, light: &str, dark: &str) -> VariableSpec {
    let values = BTreeMap::from([
        ("light".to_owned(), VariableValue::Text(light.into())),
        ("dark".to_owned(), VariableValue::Text(dark.into())),
    ]);
    VariableSpec { name: name.into(), values, ..VariableSpec::default() }
}

/// A project with one design board; returns the design board.
fn new_design_board(ws: &mut Workspace, project_name: &str) -> BoardId {
    let project = ws.add_project(project_name);
    ws.add_child(project, "Screens", BoardKind::Design, V2::ZERO).unwrap()
}

/// A design board with one frame (`key` "card") filled `fill`, and a text (`key` "label") coloured `color`.
fn board_with_card(ws: &mut Workspace, project_name: &str, fill: &str) -> (BoardId, BTreeMap<String, Id>) {
    let board = new_design_board(ws, project_name);
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "card", "width": 200, "height": 100,
        "fill": fill, "children": [{ "type": "text", "key": "label", "text": "Hello", "color": "#112233" }] } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    (board, outcome.names)
}

fn item(ws: &Workspace, board: BoardId, id: Id) -> &crate::Item {
    ws.board(board).unwrap().doc.item(id).unwrap()
}

fn from_color(board: BoardId, node: Id, field: ColorField, name: Option<&str>) -> VariablesCommand {
    let name = name.map(str::to_owned);
    VariablesCommand::FromColor(VariableFromColor { board, node, field, name, collection: None })
}

#[test]
fn a_variable_made_from_a_fill_holds_the_colour_in_every_mode_and_binds_the_layer() {
    let mut ws = Workspace::default();
    let (board, names) = board_with_card(&mut ws, "A", "#F08C2E");
    let card = names["card"];
    let outcome = run(&mut ws, from_color(board, card, ColorField::Fill, None)).unwrap();
    assert!(outcome.notes[0].contains("color-f08c2e"), "{:?}", outcome.notes);
    let palette = Palette::of(&ws, board);
    let variable = &palette.variables["color-f08c2e"];
    assert_eq!(variable.kind, VariableKind::Color);
    assert_eq!(variable.values.len(), 2);
    assert!(variable.values.values().all(|value| *value == VariableValue::Text("#F08C2E".into())));
    assert_eq!(item(&ws, board, card).tokens.as_ref().unwrap().fill.as_deref(), Some("color-f08c2e"));
    // The binding is live: changing the variable moves the fill.
    set(&mut ws, board, vec![color_spec("color-f08c2e", "#000000", "#FFFFFF")]);
    assert_eq!(item(&ws, board, card).style.fill, Rgba::rgb(0, 0, 0));
}

#[test]
fn a_text_colour_and_a_stroke_can_become_variables_with_a_chosen_name() {
    let mut ws = Workspace::default();
    let (board, names) = board_with_card(&mut ws, "A", "#FFFFFF");
    run(&mut ws, from_color(board, names["label"], ColorField::Color, Some("fg/muted"))).unwrap();
    let label = item(&ws, board, names["label"]);
    assert_eq!(label.tokens.as_ref().unwrap().color.as_deref(), Some("fg/muted"));
    assert_eq!(Palette::of(&ws, board).color("fg/muted", "light"), Some(Rgba::rgb(0x11, 0x22, 0x33)));
    run(&mut ws, from_color(board, names["card"], ColorField::Stroke, None)).unwrap();
    assert!(item(&ws, board, names["card"]).tokens.as_ref().unwrap().stroke.is_some());
}

#[test]
fn a_taken_name_a_bound_field_and_a_missing_layer_are_refused_without_changes() {
    let mut ws = Workspace::default();
    let (board, names) = board_with_card(&mut ws, "A", "#F08C2E");
    let card = names["card"];
    set(&mut ws, board, vec![color_spec("brand", "#FF0000", "#00FF00")]);
    let taken = run(&mut ws, from_color(board, card, ColorField::Fill, Some("brand"))).unwrap_err();
    assert!(taken.0.contains("exists already"), "{taken}");
    run(&mut ws, from_color(board, card, ColorField::Fill, None)).unwrap();
    let again = run(&mut ws, from_color(board, card, ColorField::Fill, Some("other"))).unwrap_err();
    assert!(again.0.contains("already follows"), "{again}");
    assert!(run(&mut ws, from_color(board, 9_999, ColorField::Fill, None)).is_err());
    let bad_name = run(&mut ws, from_color(board, names["label"], ColorField::Color, Some("two words"))).unwrap_err();
    assert!(bad_name.0.contains("name"), "{bad_name}");
    assert_eq!(Palette::of(&ws, board).variables.len(), 2, "only brand and the first colour variable");
}

#[test]
fn a_locked_layer_leaves_no_variable_behind() {
    let mut ws = Workspace::default();
    let (board, names) = board_with_card(&mut ws, "A", "#F08C2E");
    ws.board_mut(board).unwrap().doc.item_mut(names["card"]).unwrap().is_locked = true;
    assert!(run(&mut ws, from_color(board, names["card"], ColorField::Fill, None)).is_err());
    assert!(Palette::of(&ws, board).variables.is_empty());
}

#[test]
fn suggested_names_are_numbered_while_taken() {
    let mut ws = Workspace::default();
    let board = ws.add_project("A");
    set(&mut ws, board, vec![color_spec("color-ff0000", "#FF0000", "#FF0000")]);
    let palette = Palette::of(&ws, board);
    assert_eq!(suggest_color_name(&palette, Rgba::rgb(255, 0, 0)), "color-ff0000-2");
    assert_eq!(suggest_color_name(&palette, Rgba([255, 0, 0, 128])), "color-ff000080");
}

fn css_palette() -> Palette {
    let mut ws = Workspace::default();
    let board = ws.add_project("A");
    let gap = VariableSpec { name: "space/md".into(), value: Some(VariableValue::Number(16.0)), ..Default::default() };
    let same = VariableSpec { name: "line".into(), value: Some(VariableValue::Text("#CCCCCC".into())), ..Default::default() };
    let alias = VariableSpec {
        name: "link".into(),
        value: Some(VariableValue::Text("$surface".into())),
        kind: Some(VariableKind::Color),
        ..Default::default()
    };
    let flag = VariableSpec { name: "dense".into(), value: Some(VariableValue::Bool(true)), ..Default::default() };
    set(&mut ws, board, vec![color_spec("surface", "#FFFFFF", "#18181B"), gap, same, alias, flag]);
    Palette::of(&ws, board)
}

#[test]
fn copy_as_css_writes_custom_properties_with_a_block_per_other_mode() {
    let css = css::to_css(&css_palette(), &["surface".into(), "space/md".into(), "line".into()]).unwrap();
    let expected = ":root {\n  --line: #CCCCCC;\n  --space-md: 16px;\n  --surface: #FFFFFF;\n}\n\n\
                    [data-mode=\"dark\"] {\n  --surface: #18181B;\n}\n";
    assert_eq!(css, expected);
}

#[test]
fn copy_as_css_with_no_names_takes_every_variable_and_aliases_become_var() {
    let css = css::to_css(&css_palette(), &[]).unwrap();
    assert!(css.contains("--link: var(--surface);"), "{css}");
    assert!(!css.contains("--dense"), "booleans have no CSS form: {css}");
    assert!(css.contains("--space-md: 16px;"));
}

#[test]
fn copy_as_css_of_an_unknown_name_says_which() {
    let error = css::to_css(&css_palette(), &["surfce".into()]).unwrap_err();
    assert!(error.0.contains("no variable `$surfce`"), "{error}");
}

#[test]
fn property_names_keep_letters_digits_dash_and_underscore() {
    assert_eq!(css::property_name("space/md.x y"), "space-md-x-y");
    assert_eq!(css::property_name("fg_2"), "fg_2");
}

fn paste(ws: &mut Workspace, from: BoardId, to: BoardId, ids: &[Id]) -> Outcome {
    let clip = Clip::copy(&ws.board(from).unwrap().doc, ids);
    let placement = Placement::Here { at: v2(500.0, 500.0) };
    let paste = DesignPaste { board: to, source_board: from, clip, placement };
    command::apply(ws, &Command::Items(ItemsCommand::DesignPaste(paste)), &stamp()).unwrap()
}

#[test]
fn pasting_into_another_project_brings_the_variables_it_uses_and_keeps_the_binding() {
    let mut ws = Workspace::default();
    let (source, names) = board_with_card(&mut ws, "A", "#F08C2E");
    let target = new_design_board(&mut ws, "B");
    set(&mut ws, source, vec![color_spec("surface", "#FFFFFF", "#18181B"), color_spec("brand", "#F08C2E", "#FFA300")]);
    let alias = VariableSpec { name: "accent".into(), value: Some(VariableValue::Text("$brand".into())), ..Default::default() };
    set(&mut ws, source, vec![alias]);
    let card = names["card"];
    let doc = &mut ws.board_mut(source).unwrap().doc;
    doc.item_mut(card).unwrap().tokens = Some(TokenBindings { fill: Some("accent".into()), ..Default::default() });
    // Saving a variable resolves the bound layers again.
    set(&mut ws, source, vec![color_spec("brand", "#F08C2E", "#FFA300")]);
    let outcome = paste(&mut ws, source, target, &[card]);
    let pasted = outcome.items[0];
    let destination = Palette::of(&ws, target);
    assert!(destination.variables.contains_key("accent") && destination.variables.contains_key("brand"));
    assert!(!destination.variables.contains_key("surface"), "only what the layers use comes along");
    assert_eq!(item(&ws, target, pasted).tokens.as_ref().unwrap().fill.as_deref(), Some("accent"));
    assert_eq!(item(&ws, target, pasted).style.fill, Rgba::rgb(0xF0, 0x8C, 0x2E));
    // Pasting again adds nothing, and a name the destination has keeps the destination's value.
    let count = destination.variables.len();
    set(&mut ws, target, vec![color_spec("brand", "#0000FF", "#0000EE")]);
    paste(&mut ws, source, target, &[card]);
    let destination = Palette::of(&ws, target);
    assert_eq!(destination.variables.len(), count);
    assert_eq!(destination.color("brand", "light"), Some(Rgba::rgb(0, 0, 255)));
}

#[test]
fn a_paste_inside_one_project_adds_no_variables() {
    let mut ws = Workspace::default();
    let (board, names) = board_with_card(&mut ws, "A", "#F08C2E");
    set(&mut ws, board, vec![color_spec("brand", "#F08C2E", "#F08C2E")]);
    let doc = &mut ws.board_mut(board).unwrap().doc;
    doc.item_mut(names["card"]).unwrap().tokens = Some(TokenBindings { fill: Some("brand".into()), ..Default::default() });
    let before = Palette::of(&ws, board).variables.len();
    paste(&mut ws, board, board, &[names["card"]]);
    assert_eq!(Palette::of(&ws, board).variables.len(), before);
}

#[test]
fn a_collection_and_its_modes_travel_with_its_variable() {
    let mut ws = Workspace::default();
    let (source, names) = board_with_card(&mut ws, "A", "#F08C2E");
    let target = new_design_board(&mut ws, "B");
    let collections = vec![CollectionSpec { name: "Theme".into(), modes: Some(vec!["day".into(), "night".into()]) }];
    let values = BTreeMap::from([
        ("day".to_owned(), VariableValue::Text("#FFFFFF".into())),
        ("night".to_owned(), VariableValue::Text("#000000".into())),
    ]);
    let spec = VariableSpec { name: "paper".into(), values, collection: Some("Theme".into()), ..Default::default() };
    run(&mut ws, VariablesCommand::Set(VariablesSet { board: source, collections, variables: vec![spec], ..Default::default() }))
        .unwrap();
    let doc = &mut ws.board_mut(source).unwrap().doc;
    doc.item_mut(names["card"]).unwrap().tokens = Some(TokenBindings { fill: Some("paper".into()), ..Default::default() });
    paste(&mut ws, source, target, &[names["card"]]);
    let destination = Palette::of(&ws, target);
    assert_eq!(destination.collections["Theme"], vec!["day".to_owned(), "night".to_owned()]);
    assert_eq!(destination.variables["paper"].values.len(), 2);
}

#[test]
fn text_styles_the_pasted_text_uses_come_along() {
    let mut ws = Workspace::default();
    let (source, names) = board_with_card(&mut ws, "A", "#F08C2E");
    let target = new_design_board(&mut ws, "B");
    let style = TextStyleSpec { name: "body".into(), font_size: Some(18.0), ..Default::default() };
    run(&mut ws, VariablesCommand::Set(VariablesSet { board: source, text_styles: vec![style], ..Default::default() })).unwrap();
    let doc = &mut ws.board_mut(source).unwrap().doc;
    doc.item_mut(names["label"]).unwrap().tokens = Some(TokenBindings { text_style: Some("body".into()), ..Default::default() });
    paste(&mut ws, source, target, &[names["card"]]);
    assert!(Palette::of(&ws, target).text_styles.contains_key("body"));
}

#[test]
fn numbers_named_for_an_opacity_weight_or_ratio_are_plain_numbers_and_the_rest_are_pixels() {
    let mut ws = Workspace::default();
    let board = ws.add_project("A");
    let number = |name: &str, value: f32| VariableSpec {
        name: name.into(),
        value: Some(VariableValue::Number(value)),
        ..Default::default()
    };
    let specs = vec![number("opacity/muted", 0.6), number("font/weight-bold", 700.0), number("text/line-height", 1.5)];
    set(&mut ws, board, [specs, vec![number("space/md", 8.0)]].concat());
    let css = css::to_css(&Palette::of(&ws, board), &[]).unwrap();
    assert!(css.contains("--opacity-muted: 0.6;"), "{css}");
    assert!(css.contains("--font-weight-bold: 700;"), "{css}");
    assert!(css.contains("--text-line-height: 1.5;"), "{css}");
    assert!(css.contains("--space-md: 8px;"), "{css}");
    assert!(css::is_unitless("Line height") && css::is_unitless("Opacity") && !css::is_unitless("space/md"));
    assert!(!css::is_unitless("border-radius") && !css::is_unitless("duration") && css::is_unitless("font_weight"));
}
