//! A multi-selection of three rectangles and two texts (B5.1, B5.2, E1.3): shared values and "Mixed", and one undo
//! step for every edit, through the same `design_apply` batch the panel emits.

use super::appearance::{
    corner_updates, opacity_updates, radius_items, radius_updates, shared_corner, shared_radius,
};
use super::text::{color_updates, family_updates, text_items, weight_updates};
use super::{Action, uniform};
use crate::app::FrankApp;
use crate::canvas;
use fc_core::corners::CornerRadii;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps};
use fc_core::{Command, Id, Item, ItemKind};
use serde_json::json;

/// A design space with three rectangles (radius 4, 4 and 8, the last one half see-through) and two texts.
fn board_with_five_layers(name: &str) -> (FrankApp, [Id; 5]) {
    let dir = std::env::temp_dir().join(format!("fc-bulk-test-{}-{name}", std::process::id()));
    let mut app = FrankApp::new(Some(dir));
    let create = fc_core::command::ProjectCreate { name: "Test".into() };
    let project = app.dispatch(Command::ProjectCreate(create)).unwrap();
    let space = fc_core::command::BoardCreate {
        parent: project.boards[0],
        name: "Space".into(),
        kind: fc_core::BoardKind::Design,
        at: None,
        wall: None,
        index: None,
    };
    let space = app.dispatch(Command::BoardCreate(space)).unwrap().boards[0];
    app.open_board(space);
    let ops = json!([
        { "op": "insert", "node": { "type": "rect", "key": "a", "width": 40, "height": 40, "radius": 4 } },
        { "op": "insert", "node": { "type": "rect", "key": "b", "x": 60, "width": 40, "height": 40, "radius": 4 } },
        { "op": "insert", "node": { "type": "rect", "key": "c", "x": 120, "width": 40, "height": 40, "radius": 8,
          "opacity": 0.5 } },
        { "op": "insert", "node": { "type": "text", "key": "d", "y": 80, "text": "One", "font_size": 16 } },
        { "op": "insert", "node": { "type": "text", "key": "e", "x": 80, "y": 80, "text": "Two", "font_size": 20,
          "font_weight": 700, "font_family": "Geist" } }
    ]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": space, "ops": ops })).unwrap();
    let names = app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap().names;
    let ids = ["a", "b", "c", "d", "e"].map(|key| names[key]);
    settle(&mut app);
    (app, ids)
}

fn items<'a>(app: &'a FrankApp, ids: &[Id]) -> Vec<&'a Item> {
    ids.iter().map(|id| app.doc.item(*id).unwrap()).collect()
}

/// The user at rest, as the app's frame loop leaves them: what came before is one undo step.
fn settle(app: &mut FrankApp) {
    app.commit_history();
}

/// What the panel does with an action: one `design_apply` batch, one undo step.
fn commit(app: &mut FrankApp, action: Action) {
    let ops = action.unwrap();
    let apply = DesignApply { board: app.current, ops };
    canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
    settle(app);
}

fn ops(action: Action) -> Vec<DesignOp> {
    action.unwrap()
}

fn props(op: &DesignOp) -> &NodeProps {
    let DesignOp::Update(update) = op else { panic!("an update") };
    &update.props
}

#[test]
fn opacity_is_mixed_across_the_five_layers_and_one_edit_sets_all_of_them() {
    let (mut app, ids) = board_with_five_layers("opacity");
    let layers = items(&app, &ids);
    assert_eq!(uniform(&layers, super::appearance::percent), None, "one rectangle is half see-through");
    let edit = opacity_updates(&layers, "40");
    assert_eq!(ops(edit.clone()).len(), 5);
    commit(&mut app, edit);
    assert!(items(&app, &ids).iter().all(|item| (item.transform.opacity - 0.4).abs() < 1e-6));
    app.undo();
    assert_eq!(app.doc.item(ids[2]).unwrap().transform.opacity, 0.5, "one undo step puts all five back");
    assert_eq!(app.doc.item(ids[0]).unwrap().transform.opacity, 1.0);
}

#[test]
fn the_radius_is_mixed_over_the_rectangles_only_and_an_edit_never_touches_the_texts() {
    let (mut app, ids) = board_with_five_layers("radius");
    let layers = items(&app, &ids);
    let rounded = radius_items(&layers);
    assert_eq!(rounded.len(), 3, "the texts have no corners");
    assert_eq!(shared_radius(&rounded), None, "4, 4 and 8");
    let first_two = [rounded[0], rounded[1]];
    assert_eq!(shared_radius(&first_two), Some(4.0));
    let edit = radius_updates(&rounded, "12");
    assert!(ops(edit.clone()).iter().all(|op| props(op).radius.is_some()));
    commit(&mut app, edit);
    for id in &ids[..3] {
        assert_eq!(app.doc.item(*id).unwrap().kind, ItemKind::Rect { radius: 12.0 });
    }
    app.undo();
    assert_eq!(app.doc.item(ids[2]).unwrap().kind, ItemKind::Rect { radius: 8.0 });
    assert_eq!(app.doc.item(ids[0]).unwrap().kind, ItemKind::Rect { radius: 4.0 });
}

#[test]
fn one_corner_can_be_set_across_the_rectangles_and_the_others_keep_their_radius() {
    let (mut app, ids) = board_with_five_layers("corner");
    let layers = items(&app, &ids);
    let rounded = radius_items(&layers);
    assert_eq!(shared_corner(&rounded, 0), None);
    assert_eq!(shared_corner(&rounded[..2], 2), Some(4.0));
    let edit = corner_updates(&rounded, 0, "Top left", "0");
    commit(&mut app, edit);
    let first = app.doc.item(ids[0]).unwrap();
    let flat_top_left = CornerRadii { top_left: 0.0, top_right: 4.0, bottom_right: 4.0, bottom_left: 4.0 };
    assert_eq!(first.corners, Some(flat_top_left));
    let rounded = radius_items(&items(&app, &ids));
    assert_eq!(shared_radius(&rounded), None, "a rectangle with its own corners is never a shared radius");
    assert_eq!(shared_corner(&rounded, 0), Some(0.0));
}

#[test]
fn a_bad_expression_or_value_refuses_the_whole_batch() {
    let (app, ids) = board_with_five_layers("bad");
    let layers = items(&app, &ids);
    assert!(opacity_updates(&layers, "150").is_err());
    assert!(radius_updates(&radius_items(&layers), "-3").is_err());
    assert!(radius_updates(&radius_items(&layers), "wide").is_err());
}

#[test]
fn the_text_fields_change_only_the_texts_of_a_mixed_selection_in_one_step_each() {
    let (mut app, ids) = board_with_five_layers("text");
    let layers = items(&app, &ids);
    let texts = text_items(&layers);
    assert_eq!(texts.iter().map(|item| item.id).collect::<Vec<_>>(), [ids[3], ids[4]]);
    let colour_before = texts[0].style.text_color;
    let edits = [
        Ok(family_updates(&texts, " Geist ")),
        Ok(weight_updates(&texts, 500)),
        Ok(color_updates(&texts, "#0070D6")),
    ];
    for edit in edits {
        commit(&mut app, edit);
    }
    for id in &ids[3..] {
        let item = app.doc.item(*id).unwrap();
        let typeface = item.typeface.clone().unwrap();
        assert_eq!((typeface.family.as_deref(), typeface.weight), (Some("Geist"), 500));
        assert_eq!(item.style.text_color, fc_core::Rgba::rgb(0x00, 0x70, 0xD6));
    }
    let rect = app.doc.item(ids[0]).unwrap();
    assert!(rect.typeface.is_none(), "a rectangle has no font");
    app.undo();
    assert_eq!(app.doc.item(ids[3]).unwrap().style.text_color, colour_before, "the colour is undone");
    assert_eq!(app.doc.item(ids[4]).unwrap().typeface.as_ref().unwrap().weight, 500, "the weight step is not");
}

#[test]
fn texts_with_different_fonts_show_mixed_and_texts_that_match_show_the_value() {
    let (app, ids) = board_with_five_layers("mixed-font");
    let layers = items(&app, &ids);
    let texts = text_items(&layers);
    let family = |item: &Item| item.typeface.as_ref().and_then(|typeface| typeface.family.clone());
    assert_eq!(uniform(&texts, family), None, "Inter by default and Geist");
    assert_eq!(uniform(&texts[1..], family), Some(Some("Geist".to_owned())));
}
