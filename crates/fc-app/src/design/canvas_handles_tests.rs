//! Headless checks of the Design canvas handles and the Layers panel menu: a Hug auto layout resizes by its corners
//! and edges, the rotate cursor shows where a press rotates, a turned auto layout takes its children with it, and a
//! right-click on a layer's row opens the canvas's layer menu.

use super::canvas_tests::Harness;
use crate::canvas::show;
use eframe::egui::{self, CursorIcon, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::auto_layout::{FrameSizing, LayoutCommand, LayoutSet};
use fc_core::kinds::Frame;
use fc_core::{Command, Id, ItemKind, V2, v2};

/// A frame that hugs two rects in a row, selected. The rects are 100 × 50 and 60 × 80.
fn hugging_frame(name: &str) -> (Harness, Id, [Id; 2]) {
    let mut harness = Harness::new(name);
    let frame = harness.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 300.0));
    let first = harness.create(ItemKind::Rect { radius: 0.0 }, v2(-100.0, 0.0), v2(100.0, 50.0));
    let second = harness.create(ItemKind::Rect { radius: 0.0 }, v2(100.0, 0.0), v2(60.0, 80.0));
    let set = LayoutSet { board: harness.app.current, item: frame, ..Default::default() };
    harness.app.dispatch(Command::Layout(LayoutCommand::Set(set))).unwrap();
    harness.app.canvas.view.prefs.snaps_to_items = false;
    harness.app.sel.set(frame);
    harness.frame(vec![]);
    harness.frame(vec![]);
    (harness, frame, [first, second])
}

fn sizing(harness: &Harness, frame: Id) -> (FrameSizing, FrameSizing) {
    let ItemKind::Frame(Frame { layout: Some(layout), .. }) = &harness.app.doc.item(frame).unwrap().kind else {
        panic!("a frame with auto layout")
    };
    (layout.width, layout.height)
}

#[test]
fn dragging_the_corner_of_a_hugging_auto_layout_resizes_it_and_fixes_both_sides() {
    let (mut harness, frame, _) = hugging_frame("g2-corner");
    let before = harness.app.doc.item(frame).unwrap().transform;
    assert_eq!(sizing(&harness, frame), (FrameSizing::Hug, FrameSizing::Hug));
    let corner = before.pos + before.size * 0.5;
    harness.drag(corner, corner + v2(60.0, 40.0));
    let after = harness.app.doc.item(frame).unwrap().transform;
    assert!((after.size - (before.size + v2(60.0, 40.0))).length() < 0.5, "{:?} → {:?}", before.size, after.size);
    assert_eq!(sizing(&harness, frame), (FrameSizing::Fixed, FrameSizing::Fixed));
    let top_left = |size: V2, pos: V2| pos - size * 0.5;
    assert!((top_left(after.size, after.pos) - top_left(before.size, before.pos)).length() < 0.5, "the far corner moves");
}

#[test]
fn dragging_an_edge_of_a_hugging_auto_layout_fixes_only_that_side() {
    let (mut harness, frame, _) = hugging_frame("g2-edge");
    let before = harness.app.doc.item(frame).unwrap().transform;
    let right_middle = before.pos + v2(before.size.x * 0.5, 0.0);
    harness.drag(right_middle, right_middle + v2(50.0, 0.0));
    let after = harness.app.doc.item(frame).unwrap().transform;
    assert!((after.size.x - (before.size.x + 50.0)).abs() < 0.5, "{:?} → {:?}", before.size, after.size);
    assert!((after.size.y - before.size.y).abs() < 0.01, "the height keeps hugging");
    assert_eq!(sizing(&harness, frame), (FrameSizing::Fixed, FrameSizing::Hug));
}

/// One frame of the canvas, returning what egui output (the cursor the shell would show).
fn canvas_frame(harness: &mut Harness, events: Vec<egui::Event>) -> egui::FullOutput {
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
        show(app, ui);
    });
    output.textures_delta.clear(); // no renderer in tests
    output
}

#[test]
fn the_system_cursor_is_hidden_just_outside_a_corner_and_not_inside_or_far_away() {
    let (mut harness, frame, _) = hugging_frame("g4-cursor");
    let transform = harness.app.doc.item(frame).unwrap().transform;
    let corner = transform.pos + transform.size * 0.5;
    let cursor_at = |harness: &mut Harness, world: V2| {
        let pos = harness.screen(world);
        canvas_frame(harness, vec![egui::Event::PointerMoved(pos)]);
        canvas_frame(harness, vec![egui::Event::PointerMoved(pos + vec2(0.5, 0.0))]).platform_output.cursor_icon
    };
    assert_eq!(cursor_at(&mut harness, corner + v2(12.0, 12.0)), CursorIcon::None, "a rotate cursor is painted instead");
    assert_ne!(cursor_at(&mut harness, corner), CursorIcon::None, "on the corner it is the resize cursor");
    assert_ne!(cursor_at(&mut harness, corner + v2(80.0, 80.0)), CursorIcon::None, "far from the layer");
    assert_ne!(cursor_at(&mut harness, transform.pos), CursorIcon::None, "inside");
}

#[test]
fn turning_an_auto_layout_frame_turns_its_children_with_it_as_one_piece() {
    let (mut harness, frame, children) = hugging_frame("g4-rotate");
    let before = harness.app.doc.item(frame).unwrap().transform;
    let local_before: Vec<V2> = children
        .iter()
        .map(|child| before.world_to_local(harness.app.doc.item(*child).unwrap().transform.pos))
        .collect();
    let corner = before.pos + before.size * 0.5;
    let from = corner + v2(12.0, 12.0);
    let angle = 0.6_f32;
    let to = before.pos + (from - before.pos).rotate(angle);
    harness.drag(from, to);
    let after = harness.app.doc.item(frame).unwrap().transform;
    assert!((after.rotation - angle).abs() < 0.02, "{}", after.rotation);
    assert!((after.size - before.size).length() < 0.01, "turning doesn't resize");
    for (child, expected) in children.iter().zip(local_before) {
        let item = harness.app.doc.item(*child).unwrap();
        assert!((item.transform.rotation - angle).abs() < 0.02, "the child turns with the frame");
        let local = after.world_to_local(item.transform.pos);
        assert!((local - expected).length() < 0.5, "{local:?} vs {expected:?}");
    }
}

/// Entries of the Design layer menu (`canvas::menu::design_layer_menu`) that both menus must offer.
const LAYER_MENU_ENTRIES: [&str; 3] = ["Group selection", "Add auto layout", "Create component"];

/// One frame of the Layers panel docked on the left, returning what it painted.
fn layers_frame(harness: &mut Harness, events: Vec<egui::Event>) -> Vec<String> {
    fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_owned()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|inner| collect(inner, out)),
            _ => {}
        }
    }
    harness.time_secs += 1.0 / 60.0;
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
        time: Some(harness.time_secs),
        events,
        ..Default::default()
    };
    let app = &mut harness.app;
    let mut output = harness.ctx.run_ui(input, |ui| {
        egui::Panel::left("layers")
            .resizable(false)
            .exact_size(crate::theme::PANEL_LEFT_WIDTH)
            .show(ui, |ui| super::layers::show(app, ui));
    });
    output.textures_delta.clear(); // no renderer in tests
    let mut texts = Vec::new();
    output.shapes.iter().for_each(|clipped| collect(&clipped.shape, &mut texts));
    texts
}

fn secondary_click(harness: &mut Harness, pos: Pos2) -> Vec<String> {
    let button = |is_pressed| egui::Event::PointerButton {
        pos,
        button: PointerButton::Secondary,
        pressed: is_pressed,
        modifiers: Modifiers::NONE,
    };
    layers_frame(harness, vec![egui::Event::PointerMoved(pos)]);
    layers_frame(harness, vec![button(true)]);
    layers_frame(harness, vec![button(false)]);
    layers_frame(harness, vec![]);
    layers_frame(harness, vec![])
}

#[test]
fn a_right_click_on_a_layer_row_picks_the_layer_and_opens_the_canvas_layer_menu() {
    let mut harness = Harness::new("g3-menu");
    let rect = harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(80.0, 40.0));
    let other = harness.create(ItemKind::Ellipse, v2(200.0, 0.0), v2(40.0, 40.0));
    harness.app.sel.set(other);
    for _ in 0..4 {
        layers_frame(&mut harness, vec![]);
    }

    // What the canvas menu offers for the same layer.
    let on_canvas = {
        let pos = harness.screen(v2(0.0, 0.0));
        let button = |is_pressed| egui::Event::PointerButton {
            pos,
            button: PointerButton::Secondary,
            pressed: is_pressed,
            modifiers: Modifiers::NONE,
        };
        canvas_frame(&mut harness, vec![egui::Event::PointerMoved(pos)]);
        canvas_frame(&mut harness, vec![button(true)]);
        canvas_frame(&mut harness, vec![button(false)]);
        canvas_frame(&mut harness, vec![]);
        let output = canvas_frame(&mut harness, vec![]);
        let mut texts = Vec::new();
        fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(text) => out.push(text.galley.text().to_owned()),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|inner| collect(inner, out)),
                _ => {}
            }
        }
        output.shapes.iter().for_each(|clipped| collect(&clipped.shape, &mut texts));
        texts
    };
    for label in LAYER_MENU_ENTRIES {
        assert!(on_canvas.iter().any(|text| text == label), "{label} in the canvas menu: {on_canvas:?}");
    }
    // Close that menu and start from the row.
    canvas_frame(&mut harness, vec![egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    harness.app.sel.set(other);

    // Find the rect's row: the rows are listed front to back under the pages and the caption.
    let mut menu = Vec::new();
    for y in (60..400).step_by(6) {
        menu = secondary_click(&mut harness, Pos2::new(120.0, y as f32));
        if harness.app.sel.items == [rect] {
            break;
        }
    }
    assert_eq!(harness.app.sel.items, [rect], "the right-click picked the row's layer");
    for label in LAYER_MENU_ENTRIES {
        assert!(menu.iter().any(|text| text == label), "{label} in the layer menu: {menu:?}");
    }
}
