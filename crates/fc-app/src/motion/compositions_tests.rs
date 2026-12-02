//! Headless tests of MOA8's app side: several compositions on one frame (Ctrl+N, tabs named Frame · Composition,
//! keys going to the open one, Set as default keeping the tabs on their compositions, rename, duplicate) and
//! Precompose (Ctrl+Shift+C opens the dialog, confirming sends `layers_precompose`, one undo takes it back).

use super::tests::Harness;
use eframe::egui::{Key, Modifiers};
use fc_core::motion::composition::Property;

const COMMAND_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

fn names(harness: &Harness) -> Vec<String> {
    let card = harness.id("card");
    harness.app.doc.timeline.compositions_of(card).map(|composition| composition.name.clone()).collect()
}

#[test]
fn ctrl_n_on_an_animated_frame_adds_a_composition_and_keys_go_to_the_open_one() {
    let mut harness = Harness::new("several-new");
    let card = harness.id("card");
    let badge = harness.id("badge");
    harness.app.sel.set(card);
    harness.press(Key::N, Modifiers::COMMAND);
    assert_eq!(names(&harness), ["Card", "Card 2"]);
    let second = harness.composition().id();
    assert_ne!(second, card, "the new one has an id of its own and is the open tab");
    assert_eq!(harness.app.motion_ui.tabs, vec![card, second]);
    super::edit::toggle_key(&mut harness.app, badge, Property::Opacity);
    let doc = &harness.app.doc;
    assert!(doc.timeline.composition_by_id(second).unwrap().layer(badge).is_some(), "the key went to Card 2");
    assert!(doc.timeline.composition(card).unwrap().layer(badge).is_none(), "not to the default");
}

#[test]
fn setting_another_default_keeps_each_tab_on_its_composition() {
    let mut harness = Harness::new("several-default");
    let card = harness.id("card");
    let second = super::edit::add_composition(&mut harness.app, card).unwrap();
    super::open_tab(&mut harness.app, card);
    super::edit::make_default(&mut harness.app, second);
    assert_eq!(names(&harness), ["Card 2", "Card"]);
    let shown: Vec<String> = harness
        .app
        .motion_ui
        .tabs
        .iter()
        .map(|tab| harness.app.doc.timeline.composition_by_id(*tab).unwrap().name.clone())
        .collect();
    assert_eq!(shown, ["Card", "Card 2"], "the first tab still shows the old default, under its new id");
    assert_eq!(harness.composition().name, "Card");
}

#[test]
fn rename_and_duplicate_from_a_composition_row() {
    let mut harness = Harness::new("several-rename");
    let card = harness.id("card");
    let second = super::edit::add_composition(&mut harness.app, card).unwrap();
    assert!(super::edit::rename_composition(&mut harness.app, second, "Hover"));
    assert!(!super::edit::rename_composition(&mut harness.app, second, "Card"), "a name the frame has is refused");
    super::edit::duplicate_composition(&mut harness.app, second);
    assert_eq!(names(&harness), ["Card", "Hover", "Hover copy"]);
    assert_eq!(harness.composition().name, "Hover copy", "the copy opens");
    harness.frame(vec![]);
    super::edit::delete_composition(&mut harness.app, second);
    harness.frame(vec![]);
    assert_eq!(names(&harness), ["Card", "Hover copy"]);
}

#[test]
fn ctrl_shift_c_precomposes_the_selected_layers_in_one_undo_step() {
    let mut harness = Harness::new("precompose");
    let badge = harness.id("badge");
    let title = harness.id("title");
    harness.app.sel.items = vec![badge, title];
    harness.press(Key::C, COMMAND_SHIFT);
    let dialog = harness.app.motion_ui.precompose.clone().expect("the dialog opens");
    assert_eq!((dialog.nodes.clone(), dialog.name.as_str()), (vec![badge, title], "Precomp"));
    harness.frame(vec![]);
    super::precompose::confirm(&mut harness.app);
    harness.app.commit_history();
    assert!(harness.app.motion_ui.precompose.is_none(), "the dialog closes");
    let card = harness.id("card");
    let instance = harness.app.sel.items[0];
    let item = harness.app.doc.item(instance).unwrap();
    assert_eq!((item.name.as_str(), fc_core::design_tree::tree_parent(item)), ("Precomp", Some(card)));
    let badge_parent = harness.app.doc.item(badge).and_then(fc_core::design_tree::tree_parent);
    assert_ne!(badge_parent, Some(card), "the badge moved into the new frame");
    harness.frame(vec![]);
    harness.app.undo();
    harness.frame(vec![]);
    let badge_parent = harness.app.doc.item(badge).and_then(fc_core::design_tree::tree_parent);
    assert_eq!(badge_parent, Some(card), "one undo puts it back");
}

#[test]
fn a_refused_precompose_keeps_the_dialog_open_with_the_reason() {
    let mut harness = Harness::new("precompose-refused");
    let card = harness.id("card");
    harness.app.sel.items = vec![harness.id("badge")];
    super::precompose::begin(&mut harness.app);
    if let Some(dialog) = harness.app.motion_ui.precompose.as_mut() {
        dialog.name = "Card".into();
    }
    super::precompose::confirm(&mut harness.app);
    let dialog = harness.app.motion_ui.precompose.clone().expect("still open");
    assert!(dialog.refusal.is_some_and(|reason| reason.contains("already has a frame named `Card`")));
    assert!(harness.app.doc.items.iter().filter(|item| item.name == "Card").count() == 1);
    assert_eq!(harness.app.doc.item(harness.id("badge")).and_then(fc_core::design_tree::tree_parent), Some(card));
}

#[test]
fn the_precompose_dialog_names_the_layers_and_compositions_it_will_carry() {
    let mut harness = Harness::new("precompose-explainer");
    let card = harness.id("card");
    super::edit::add_composition(&mut harness.app, card).unwrap();
    harness.app.sel.items = vec![harness.id("badge"), harness.id("title")];
    super::precompose::begin(&mut harness.app);
    let dialog = harness.app.motion_ui.precompose.clone().expect("the dialog opens");
    assert!(dialog.blocked.is_none());
    assert!(dialog.explainer.starts_with("Badge and Title move into a new frame"), "{}", dialog.explainer);
    assert!(dialog.explainer.contains("of Card (Card, Card 2)"), "{}", dialog.explainer);
}

#[test]
fn layers_in_different_frames_open_the_dialog_already_refused() {
    let children = serde_json::json!([
        { "type": "rect", "key": "badge", "name": "Badge", "width": 60, "height": 40, "fill": "#2563EB" },
        { "type": "frame", "key": "row", "name": "Row", "width": 200, "height": 60, "children": [
            { "type": "rect", "key": "dot", "name": "Dot", "width": 20, "height": 20, "fill": "#E0533D" }] }
    ]);
    let mut harness = Harness::with_children("precompose-blocked", children);
    harness.app.sel.items = vec![harness.id("badge"), harness.id("dot")];
    super::precompose::begin(&mut harness.app);
    let dialog = harness.app.motion_ui.precompose.clone().expect("the dialog opens");
    let blocked = dialog.blocked.expect("refused before confirming");
    assert!(blocked.contains("sit in different places"), "{blocked}");
}
