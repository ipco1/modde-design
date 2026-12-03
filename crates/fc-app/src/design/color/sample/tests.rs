use super::*;
use crate::design::canvas_tests::Harness;
use eframe::egui::{Key, Modifiers};
use fc_core::kinds::Frame;
use fc_core::v2;

fn app_with(harness: &mut Harness, kinds: &[ItemKind]) -> Vec<fc_core::Id> {
    kinds.iter().map(|kind| harness.create(kind.clone(), v2(0.0, 0.0), v2(40.0, 40.0))).collect()
}

#[test]
fn the_i_key_starts_a_pick_only_with_a_selection_that_takes_a_colour() {
    let mut harness = Harness::new("sample-key");
    let ids = app_with(&mut harness, &[ItemKind::Rect { radius: 0.0 }, ItemKind::Note { text: String::new() }]);
    harness.key(Key::I, Modifiers::NONE);
    assert!(!eyedropper::is_picking(&harness.ctx), "nothing selected");
    harness.app.sel.set(ids[1]);
    harness.key(Key::I, Modifiers::NONE);
    assert!(!eyedropper::is_picking(&harness.ctx), "a note has no colour of its own here");
    harness.app.sel.set(ids[0]);
    harness.key(Key::I, Modifiers::NONE);
    harness.frame(vec![]);
    assert!(eyedropper::is_picking(&harness.ctx));
}

#[test]
fn a_sampled_colour_fills_shapes_and_colours_text_in_one_step() {
    let mut harness = Harness::new("sample-apply");
    let kinds = [
        ItemKind::Rect { radius: 0.0 },
        ItemKind::Frame(Frame::default()),
        ItemKind::Text { text: "Hi".into(), font_size: 16.0 },
        ItemKind::Note { text: String::new() },
    ];
    let ids = app_with(&mut harness, &kinds);
    harness.app.sel.items = ids.clone();
    let color = Rgba([12, 34, 56, 255]);
    apply(&mut harness.app, color);
    let item = |index: usize| harness.app.doc.item(ids[index]).unwrap();
    assert_eq!(item(0).style.fill, color);
    assert_eq!(item(1).style.fill, color);
    assert_eq!(item(2).style.text_color, color);
    assert_ne!(item(3).style.fill, color, "a note is left alone");
}

#[test]
fn locked_layers_are_left_out_of_a_pick() {
    let mut harness = Harness::new("sample-locked");
    let ids = app_with(&mut harness, &[ItemKind::Rect { radius: 0.0 }, ItemKind::Ellipse]);
    harness.app.doc.item_mut(ids[0]).unwrap().is_locked = true;
    harness.app.sel.items = ids.clone();
    assert_eq!(targets(&harness.app), vec![(ids[1], ColorField::Fill)]);
}
