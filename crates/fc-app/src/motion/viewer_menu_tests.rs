//! Right-clicking in the viewer (QA 0.1.5b, H4): a layer opens its menu with "Comment here" among the rows, empty
//! space keeps "Comment here" alone.

use super::tests::Harness;
use eframe::egui::{self, Modifiers, PointerButton, Pos2};

/// Right-clicks at `at` and returns every text the frames after the click painted.
fn right_click(harness: &mut Harness, at: Pos2) -> Vec<String> {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    harness.frame(vec![button(true)]);
    harness.frame(vec![button(false)]);
    let mut texts = harness.frame_texts(vec![]);
    texts.extend(harness.frame_texts(vec![]));
    texts
}

#[test]
fn right_clicking_a_layer_opens_its_menu_and_selects_it_and_keeps_comment_here() {
    let mut harness = Harness::new("viewer-menu-layer");
    let badge = harness.id("badge");
    harness.app.sel.clear();
    let at = harness.on_screen(badge);
    let texts = right_click(&mut harness, at);
    assert_eq!(harness.app.sel.items, vec![badge], "the layer under the pointer became the selection");
    for row in ["Cut", "Copy", "Send to Draft", "Add motion", "Bring to front", "Send to back", "Group selection", "Hide", "Lock", "Delete", "Comment here"] {
        assert!(texts.iter().any(|text| text == row), "the layer menu has {row:?}: {texts:?}");
    }
    let comment = texts.iter().position(|text| text == "Comment here").unwrap();
    let delete = texts.iter().position(|text| text == "Delete").unwrap();
    assert!(comment > delete, "Comment here is the last row");
}

#[test]
fn right_clicking_empty_viewer_space_shows_only_comment_here() {
    let mut harness = Harness::new("viewer-menu-empty");
    harness.app.sel.clear();
    let viewer = harness.app.motion_ui.viewer.rect.0;
    let at = Pos2::new(viewer.left() + 8.0, viewer.center().y);
    let texts = right_click(&mut harness, at);
    assert!(texts.iter().any(|text| text == "Comment here"), "{texts:?}");
    for row in ["Copy", "Send to Draft", "Bring to front", "Group selection", "Delete"] {
        assert!(!texts.iter().any(|text| text == row), "empty space has no {row:?}: {texts:?}");
    }
    assert!(harness.app.sel.items.is_empty());
}

#[test]
fn a_right_click_on_a_layer_that_is_already_selected_keeps_the_whole_selection() {
    let mut harness = Harness::new("viewer-menu-keeps");
    let (badge, title) = (harness.id("badge"), harness.id("title"));
    harness.app.sel.items = vec![badge, title];
    let at = harness.on_screen(badge);
    right_click(&mut harness, at);
    assert_eq!(harness.app.sel.items, vec![badge, title]);
}
