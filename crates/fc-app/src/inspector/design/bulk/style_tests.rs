//! Fills, effects and border sides of a multi-selection of four rectangles (B5.1): shared values and "Mixed", the
//! "+" that adds to every layer, and one undo step for every edit, through the same `design_apply` batch the panel
//! emits.

use super::style::{
    all_sides_updates, append_effect, append_fill, props_for, replace_effects, replace_fills, shared_effects,
    shared_fills, side_updates, sides_of,
};
use super::Action;
use crate::app::FrankApp;
use crate::canvas;
use fc_core::design_tree::{DesignApply, DesignCommand};
use fc_core::paint::{Effect, EffectKind, Fill, FillKind, GradientStop, Shadow, SideWidths};
use fc_core::{Command, Id, Item, Rgba};
use serde_json::json;

fn gradient() -> Fill {
    let stops = vec![GradientStop::new(0.0, Rgba::rgb(255, 0, 0)), GradientStop::new(1.0, Rgba::rgb(0, 0, 255))];
    Fill { kind: FillKind::Linear { angle_degrees: 90.0, stops }, opacity: 1.0, is_visible: true }
}

fn shadow() -> Effect {
    Effect { kind: EffectKind::DropShadow(Shadow::new_drop()), is_visible: true }
}

fn blur() -> Effect {
    Effect { kind: EffectKind::LayerBlur { radius: 4.0 }, is_visible: true }
}

/// A design space with four rectangles. `a` and `b` have the same gradient and shadow, `c` has neither, `d` has a
/// border with a width of its own per side (top 3, the rest 0).
fn board_with_four_rectangles(name: &str) -> (FrankApp, [Id; 4]) {
    let dir = std::env::temp_dir().join(format!("fc-bulk-style-test-{}-{name}", std::process::id()));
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
    let fills = serde_json::to_value(vec![gradient()]).unwrap();
    let effects = serde_json::to_value(vec![shadow()]).unwrap();
    let ops = json!([
        { "op": "insert", "node": { "type": "rect", "key": "a", "width": 40, "height": 40,
          "fills": fills, "effects": effects } },
        { "op": "insert", "node": { "type": "rect", "key": "b", "x": 60, "width": 40, "height": 40,
          "fills": fills, "effects": effects } },
        { "op": "insert", "node": { "type": "rect", "key": "c", "x": 120, "width": 40, "height": 40 } },
        { "op": "insert", "node": { "type": "rect", "key": "d", "x": 180, "width": 40, "height": 40,
          "stroke": "#000000", "stroke_widths": { "top": 3, "right": 0, "bottom": 0, "left": 0 } } }
    ]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": space, "ops": ops })).unwrap();
    let names = app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap().names;
    let ids = ["a", "b", "c", "d"].map(|key| names[key]);
    app.commit_history();
    (app, ids)
}

fn items<'a>(app: &'a FrankApp, ids: &[Id]) -> Vec<&'a Item> {
    ids.iter().map(|id| app.doc.item(*id).unwrap()).collect()
}

/// What the panel does with an action: one `design_apply` batch, one undo step.
fn commit(app: &mut FrankApp, action: Action) {
    let ops = action.unwrap();
    let apply = DesignApply { board: app.current, ops };
    canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
    app.commit_history();
}

#[test]
fn fills_and_effects_are_shared_only_when_every_layer_has_the_same_list() {
    let (app, ids) = board_with_four_rectangles("shared");
    let layers = items(&app, &ids);
    assert_eq!(shared_fills(&layers[..2]), Some(vec![gradient()]));
    assert_eq!(shared_effects(&layers[..2]), Some(vec![shadow()]));
    assert_eq!(shared_fills(&layers[..3]), None, "the third has no fills");
    assert_eq!(shared_effects(&layers[..3]), None);
    assert_eq!(shared_fills(&layers[2..3]), Some(Vec::new()), "no fills at all is shared too");
}

#[test]
fn replacing_the_fills_gives_every_layer_the_list_in_one_undo_step() {
    let (mut app, ids) = board_with_four_rectangles("replace-fills");
    let layers = items(&app, &ids);
    let ops = replace_fills(&layers, &[gradient()]);
    assert_eq!(ops.len(), 4);
    assert!(ops.iter().all(|op| matches!(op, fc_core::design_tree::DesignOp::Update(_))));
    commit(&mut app, Ok(ops));
    let layers = items(&app, &ids);
    assert_eq!(shared_fills(&layers), Some(vec![gradient()]));
    app.undo();
    let layers = items(&app, &ids);
    assert_eq!(shared_fills(&layers[..2]), Some(vec![gradient()]));
    assert_eq!(shared_fills(&layers[2..]), Some(Vec::new()), "one undo step puts all four back");
}

#[test]
fn adding_a_fill_puts_it_on_top_of_what_each_layer_already_has() {
    let (mut app, ids) = board_with_four_rectangles("append-fill");
    let layers = items(&app, &ids);
    let solid = Fill::solid(Rgba([0, 0, 0, 51]));
    let action = Ok(append_fill(&layers, &solid));
    commit(&mut app, action);
    let layers = items(&app, &ids);
    assert_eq!(shared_fills(&layers[..2]), Some(vec![gradient(), solid.clone()]));
    assert_eq!(shared_fills(&layers[2..]), Some(vec![solid]), "the layers without fills get only the new one");
}

#[test]
fn effects_are_replaced_and_added_like_fills_and_removing_all_clears_them() {
    let (mut app, ids) = board_with_four_rectangles("effects");
    let layers = items(&app, &ids);
    let action = Ok(append_effect(&layers, &blur()));
    commit(&mut app, action);
    let layers = items(&app, &ids);
    assert_eq!(shared_effects(&layers[..2]), Some(vec![shadow(), blur()]));
    assert_eq!(shared_effects(&layers[2..]), Some(vec![blur()]));
    let action = Ok(replace_effects(&items(&app, &ids), &[shadow()]));
    commit(&mut app, action);
    assert_eq!(shared_effects(&items(&app, &ids)), Some(vec![shadow()]));
    let action = Ok(replace_effects(&items(&app, &ids), &[]));
    commit(&mut app, action);
    assert_eq!(shared_effects(&items(&app, &ids)), Some(Vec::new()));
}

#[test]
fn a_border_side_is_mixed_until_the_layers_agree_and_setting_one_keeps_the_others() {
    let (mut app, ids) = board_with_four_rectangles("sides");
    let layers = items(&app, &ids);
    let top = |item: &Item| sides_of(item).to_array()[0];
    assert_eq!(super::uniform(&layers, top), None, "d has a 3 px top border");
    assert_eq!(super::uniform(&layers[..3], top), Some(0.0));
    // The bottom side of all four: the top side of `d` stays 3, the plain rectangles stay 0 on the other sides.
    let action = side_updates(&layers, 2, "Bottom", "2");
    commit(&mut app, action);
    let layers = items(&app, &ids);
    let sides = |index: usize| sides_of(layers[index]);
    assert_eq!(sides(0), SideWidths { top: 0.0, right: 0.0, bottom: 2.0, left: 0.0 });
    assert_eq!(sides(3), SideWidths { top: 3.0, right: 0.0, bottom: 2.0, left: 0.0 });
    assert_eq!(super::uniform(&layers, |item| sides_of(item).to_array()[2]), Some(2.0));
    app.undo();
    assert_eq!(sides_of(app.doc.item(ids[0]).unwrap()), SideWidths::uniform(0.0), "one undo step puts all back");
    assert_eq!(sides_of(app.doc.item(ids[3]).unwrap()).bottom, 0.0);
}

#[test]
fn one_width_for_all_sides_replaces_the_width_per_side_and_a_bad_value_refuses_the_batch() {
    let (mut app, ids) = board_with_four_rectangles("all-sides");
    let layers = items(&app, &ids);
    let ops = all_sides_updates(&layers, "4").unwrap();
    assert!(props_for(&ops, ids[3]).unwrap().stroke_width.is_some());
    let action = all_sides_updates(&layers, "4");
    commit(&mut app, action);
    for layer in items(&app, &ids) {
        assert_eq!(sides_of(layer), SideWidths::uniform(4.0));
    }
    let has_sides = |layer: &&Item| layer.paint.as_ref().is_some_and(|paint| paint.stroke.sides.is_some());
    assert!(!items(&app, &ids).iter().any(has_sides));
    assert!(all_sides_updates(&items(&app, &ids), "-1").is_err());
    assert!(side_updates(&items(&app, &ids), 0, "Top", "wide").is_err());
}
