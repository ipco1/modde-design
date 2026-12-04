//! A new text layer in Design (QA 0.1.5b H5): its placeholder and typed text stay on one line at any zoom, and no
//! floating text bar covers the page while it is being created.

use super::canvas_tests::Harness;
use super::text_tool;
use eframe::egui::{self, Pos2, Rect, vec2};
use fc_core::typography::TextResize;
use fc_core::{ItemKind, v2};

/// One frame; returns each text the frame painted with the number of lines it was laid out in.
fn frame_lines(harness: &mut Harness, events: Vec<egui::Event>) -> Vec<(String, usize)> {
    harness.time_secs += 1.0 / 60.0;
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
        time: Some(harness.time_secs),
        events,
        ..Default::default()
    };
    let app = &mut harness.app;
    let mut output = harness.ctx.run_ui(input, |ui| {
        crate::shortcuts::handle(app, ui.ctx());
        crate::canvas::show(app, ui);
    });
    output.textures_delta.clear();
    let mut texts = Vec::new();
    for clipped in &output.shapes {
        collect(&clipped.shape, &mut texts);
    }
    texts
}

fn collect(shape: &egui::Shape, texts: &mut Vec<(String, usize)>) {
    match shape {
        egui::Shape::Text(text) => texts.push((text.galley.text().to_owned(), text.galley.rows.len())),
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, texts)),
        _ => {}
    }
}

/// A just-created text at `zoom`, after a few frames so the editor has the keyboard.
fn creating(name: &str, zoom: f32) -> (Harness, Vec<(String, usize)>) {
    let mut harness = Harness::new(name);
    harness.app.canvas.cam.zoom = zoom;
    harness.frame(vec![]);
    text_tool::place(&mut harness.app, v2(0.0, 0.0));
    let mut texts = Vec::new();
    for _ in 0..4 {
        texts = frame_lines(&mut harness, vec![]);
    }
    (harness, texts)
}

#[test]
fn the_placeholder_of_a_new_text_is_one_line_even_zoomed_out() {
    for zoom in [1.0, 0.25, 0.1] {
        let (_harness, texts) = creating("text-placeholder", zoom);
        let hint: Vec<_> = texts.iter().filter(|(text, _)| text == "Heading").collect();
        assert!(!hint.is_empty(), "the placeholder is painted at zoom {zoom}: {texts:?}");
        assert!(hint.iter().all(|(_, lines)| *lines == 1), "one line at zoom {zoom}: {hint:?}");
    }
}

#[test]
fn typed_text_in_a_new_label_stays_on_one_line() {
    let (mut harness, _) = creating("text-typed", 0.25);
    let mut texts = frame_lines(&mut harness, vec![egui::Event::Text("Heading".into())]);
    texts.extend(frame_lines(&mut harness, vec![]));
    let typed = harness.app.sel.single().and_then(|id| harness.app.doc.item(id)).map(|item| item.kind.clone());
    assert!(matches!(typed, Some(ItemKind::Text { ref text, .. }) if text == "Heading"), "{typed:?}");
    let drawn: Vec<_> = texts.iter().filter(|(text, _)| text == "Heading").collect();
    assert!(!drawn.is_empty() && drawn.iter().all(|(_, lines)| *lines == 1), "{texts:?}");
}

#[test]
fn no_floating_text_bar_shows_while_a_text_is_being_created() {
    let (mut harness, texts) = creating("text-no-bar", 1.0);
    assert!(harness.app.design_ui.new_text.is_some(), "the label is still being created");
    for label in ["Paragraph", "Size", "Weight"] {
        assert!(!texts.iter().any(|(text, _)| text == label), "no {label:?} dropdown while creating: {texts:?}");
    }
    // Typing doesn't bring it back.
    let typed = frame_lines(&mut harness, vec![egui::Event::Text("Hi".into())]);
    assert!(!typed.iter().any(|(text, _)| text == "Paragraph"), "{typed:?}");
}

#[test]
fn editing_an_existing_text_still_shows_the_full_bar() {
    let mut harness = Harness::new("text-existing-bar");
    harness.app.canvas.cam.zoom = 1.0;
    let id = harness.create(ItemKind::Text { text: "Hello".into(), font_size: 16.0 }, v2(0.0, 0.0), v2(60.0, 20.0));
    harness.app.sel.set(id);
    harness.app.canvas.start_editing(id, crate::canvas::Field::Main);
    let mut texts = Vec::new();
    for _ in 0..4 {
        texts = frame_lines(&mut harness, vec![]);
    }
    assert!(texts.iter().any(|(text, _)| text == "Paragraph"), "{texts:?}");
}

// ------------------------------------------------------------------ H6: resizing a text layer


fn resize_mode(harness: &Harness, id: fc_core::Id) -> Option<TextResize> {
    harness.app.doc.item(id).and_then(|item| item.typeface.as_ref()).map(|typeface| typeface.typography.resize)
}

fn font_of(harness: &Harness, id: fc_core::Id) -> f32 {
    match harness.app.doc.item(id).map(|item| item.kind.clone()) {
        Some(ItemKind::Text { font_size, .. }) => font_size,
        other => panic!("not a text: {other:?}"),
    }
}

/// A selected auto-width label with its box settled, in the Select tool.
fn selected_label(name: &str) -> (Harness, fc_core::Id) {
    let mut harness = Harness::new(name);
    let kind = ItemKind::Text { text: "Hello there".into(), font_size: 16.0 };
    let label = harness.create(kind, v2(0.0, 0.0), v2(80.0, 20.0));
    harness.frame(vec![]);
    harness.app.sel.set(label);
    harness.frame(vec![]);
    (harness, label)
}

#[test]
fn dragging_a_text_corner_resizes_its_box_and_keeps_the_font() {
    let (mut harness, label) = selected_label("text-corner");
    let before = harness.app.doc.item(label).unwrap().transform.aabb();
    harness.drag(before.max, before.max + v2(120.0, 40.0));
    let after = harness.app.doc.item(label).unwrap().transform.aabb();
    assert_eq!(font_of(&harness, label), 16.0, "the font stays whatever the box does");
    assert_eq!(resize_mode(&harness, label), Some(TextResize::Fixed), "a corner fixes both sides, as Figma");
    assert!(after.max.x - after.min.x > 150.0 && after.max.y - after.min.y > 40.0, "the box grew: {before:?} {after:?}");
}

#[test]
fn dragging_a_text_corner_with_shift_still_keeps_the_font() {
    let (mut harness, label) = selected_label("text-corner-modifiers");
    let before = harness.app.doc.item(label).unwrap().transform.aabb();
    harness.drag_with(before.max, before.max + v2(60.0, 60.0), egui::Modifiers::SHIFT);
    assert_eq!(font_of(&harness, label), 16.0);
}

#[test]
fn dragging_a_text_edge_fixes_the_width_only() {
    let (mut harness, label) = selected_label("text-edge");
    let right = harness.app.doc.item(label).unwrap().transform.aabb().max.x;
    harness.drag(v2(right, 0.0), v2(right + 60.0, 0.0));
    assert_eq!(resize_mode(&harness, label), Some(TextResize::AutoHeight));
    assert_eq!(font_of(&harness, label), 16.0);
}

#[test]
fn the_scale_tool_scales_a_text_proportionally_with_its_font() {
    let (mut harness, label) = selected_label("text-scale-tool");
    harness.key(egui::Key::K, egui::Modifiers::NONE);
    assert_eq!(harness.app.tool, crate::tool::Tool::Scale);
    let before = harness.app.doc.item(label).unwrap().transform.aabb();
    let corner = before.max;
    let pull = corner - (before.min + before.max) * 0.5;
    harness.drag(corner, corner + pull);
    let font = font_of(&harness, label);
    assert!((font - 32.0).abs() < 0.5, "doubling the distance from the centre doubles the font: {font}");
    let after = harness.app.doc.item(label).unwrap().transform.aabb();
    let ratio = (after.max.x - after.min.x) / (before.max.x - before.min.x);
    // The box re-fits its text as the font grows, so it lands near double, not exactly.
    assert!(ratio > 1.7, "the box scales with it: {ratio}");
}
