//! Headless tests of keys, easing and layer management in Motion (MO8.11, MO9.5, MO10.7, MO11.3, MO12, MO15, MO8.5.2):
//! the quick animation styles, the stagger dialog's draft, deleting, renaming, locking and restacking layers,
//! removing a property's animation, and the graph editor's drags.

use super::edit::keys as key_edit;
use super::edit::styles::{Direction, Place, QuickStyle, StaggerDraft, StyleKind};
use super::edit::{self, KeyRef, LayerEnd};
use super::layer_edit::RowAction;
use super::tests::Harness;
use eframe::egui::{self, Key, Modifiers, Pos2, pos2};
use fc_core::Id;
use fc_core::motion::MotionOp;
use fc_core::motion::apply::{KeyInput, KeysSet, StaggerOrder, ValueInput};
use fc_core::motion::composition::{KeyValue, Property};
use fc_core::motion::easing::{EasingPreset, Interpolation};

fn keys(harness: &Harness, node: Id, property: Property) -> Vec<(f32, f32)> {
    let Some(layer) = harness.composition().layer(node) else { return Vec::new() };
    let Some(track) = layer.track(property) else { return Vec::new() };
    let number = |key: &fc_core::motion::composition::Key| match key.value {
        KeyValue::Number(number) => number,
        KeyValue::Color(_) => f32::NAN,
    };
    track.keys.iter().map(|key| (key.time_ms + layer.offset_ms, number(key))).collect()
}

/// Sets number keys of `property` on `node` straight through the core, like an agent's `keys_set`.
fn set_keys(harness: &mut Harness, node: Id, property: Property, points: &[(f32, f32)]) {
    let keys = points
        .iter()
        .map(|(time_ms, value)| KeyInput {
            time_ms: *time_ms,
            value: ValueInput::Number(*value),
            easing: None,
            length_ms: None,
            path_in: None,
            path_out: None,
        })
        .collect();
    let set = KeysSet {
        composition: edit_active(harness),
        nodes: vec![fc_core::design_tree::NodeRef::Id(node)],
        property,
        keys,
        stagger_ms: None,
    };
    assert!(edit::run(&mut harness.app, vec![MotionOp::KeysSet(set)]));
    harness.app.commit_history();
    harness.frame(vec![]);
}

fn edit_active(harness: &Harness) -> Option<fc_core::design_tree::NodeRef> {
    harness.app.motion_ui.active.map(fc_core::design_tree::NodeRef::Id)
}

fn design_rotation_degrees(harness: &Harness, node: Id) -> f32 {
    harness.app.doc.item(node).unwrap().transform.rotation.to_degrees()
}

// ------------------------------------------------------------------ styles (MO15, MO2.4)

#[test]
fn both_puts_a_fade_in_at_the_in_point_and_a_fade_out_ending_at_the_out_point() {
    let mut harness = Harness::new("style-both");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    edit::trim_layers(&mut harness.app, &[badge], LayerEnd::In, Some(200.0));
    edit::trim_layers(&mut harness.app, &[badge], LayerEnd::Out, Some(1_500.0));
    let style = QuickStyle { direction: Direction::Both, place: Place::Playhead, ..Default::default() };
    assert!(edit::styles::apply(&mut harness.app, &style));
    assert_eq!(keys(&harness, badge, Property::Opacity), [(200.0, 0.0), (600.0, 1.0), (1_100.0, 1.0), (1_500.0, 0.0)]);
}

#[test]
fn rotate_bounce_and_blur_quick_styles_write_their_own_keys() {
    let mut harness = Harness::new("style-kinds");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    let base = QuickStyle { with_fade: false, ..Default::default() };
    edit::styles::apply(&mut harness.app, &QuickStyle { kind: StyleKind::Rotate, angle: -30.0, ..base });
    assert_eq!(keys(&harness, badge, Property::Rotation), [(0.0, 30.0), (400.0, 0.0)]);
    edit::styles::apply(&mut harness.app, &QuickStyle { kind: StyleKind::Blur, blur: 6.0, chain: true, ..base });
    assert_eq!(keys(&harness, badge, Property::Blur), [(400.0, 6.0), (800.0, 0.0)], "chained after the rotation");
    edit::styles::apply(&mut harness.app, &QuickStyle { kind: StyleKind::Bounce, chain: true, ..base });
    let layer = harness.composition().layer(badge).unwrap();
    let scale = layer.track(Property::Scale).unwrap();
    assert_eq!(scale.keys.len(), 2);
    assert!(matches!(scale.keys[0].ease_out, Interpolation::Spring(_)), "a bounce springs");
    assert_eq!(scale.keys[0].time_ms, 800.0);
}

#[test]
fn a_slide_comes_from_the_side_the_menu_picked_and_a_custom_easing_applies() {
    let mut harness = Harness::new("style-side");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    let style = QuickStyle {
        kind: StyleKind::Slide,
        side: fc_core::motion::styles::Side::Left,
        easing: Some(EasingPreset::Linear),
        with_fade: false,
        duration_ms: 200.0,
        ..Default::default()
    };
    edit::styles::apply(&mut harness.app, &style);
    assert_eq!(keys(&harness, badge, Property::X), [(0.0, -24.0), (200.0, 0.0)]);
    let track = harness.composition().layer(badge).unwrap().track(Property::X).unwrap();
    assert_eq!(track.keys[0].ease_out, Interpolation::Linear);
}

#[test]
fn the_options_window_and_the_stagger_dialog_draw_and_their_drafts_apply() {
    let mut harness = Harness::new("style-dialogs");
    let (badge, title) = (harness.id("badge"), harness.id("title"));
    harness.app.sel.items = vec![badge, title];
    harness.app.motion_ui.style_ui.options = Some(QuickStyle { kind: StyleKind::Rotate, ..Default::default() });
    harness.frame(vec![]);
    harness.app.motion_ui.style_ui.options = None;
    super::style_menu::open_stagger(&mut harness.app);
    harness.frame(vec![]);
    let draft = StaggerDraft { interval_ms: 80.0, order: StaggerOrder::TopDown, easing: Some(EasingPreset::EaseIn) };
    assert!(harness.app.motion_ui.style_ui.stagger.is_some());
    edit::styles::apply(&mut harness.app, &QuickStyle::default());
    edit::styles::stagger_with(&mut harness.app, &draft);
    // The title is in front of the badge, so with the top layer first it starts first.
    let starts: Vec<f32> = [badge, title].iter().map(|node| keys(&harness, *node, Property::Opacity)[0].0).collect();
    assert_eq!(starts, [80.0, 0.0]);
}

// ------------------------------------------------------------------ layers (MO8.11)

#[test]
fn delete_on_a_layer_with_no_keys_selected_trashes_it_and_the_trash_gives_its_keys_back() {
    let mut harness = Harness::new("layer-delete");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    edit::styles::apply(&mut harness.app, &QuickStyle::default());
    harness.app.commit_history();
    harness.press(Key::Delete, Modifiers::NONE);
    assert!(harness.app.doc.item(badge).is_none(), "the layer is gone");
    assert!(harness.composition().layer(badge).is_none());
    let entry = harness.app.ws.trash.last().expect("it went to the trash").id;
    let restore = fc_core::Command::Trash(fc_core::trash::TrashCommand::Restore(fc_core::trash::TrashRestore { entries: vec![entry] }));
    harness.app.dispatch(restore).unwrap();
    assert!(harness.app.doc.item(badge).is_some());
    assert_eq!(keys(&harness, badge, Property::Opacity), [(0.0, 0.0), (400.0, 1.0)]);
}

#[test]
fn ctrl_l_locks_the_selected_layers_and_ctrl_shift_l_unlocks_every_layer() {
    let mut harness = Harness::new("layer-lock");
    let (badge, title) = (harness.id("badge"), harness.id("title"));
    harness.app.sel.items = vec![badge, title];
    harness.press(Key::L, Modifiers::COMMAND);
    assert!(harness.app.doc.item(badge).unwrap().is_locked && harness.app.doc.item(title).unwrap().is_locked);
    harness.press(Key::L, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(!harness.app.doc.item(badge).unwrap().is_locked && !harness.app.doc.item(title).unwrap().is_locked);
}

#[test]
fn enter_renames_the_selected_layer_in_its_row() {
    let mut harness = Harness::new("layer-rename");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    harness.press(Key::Enter, Modifiers::NONE);
    assert!(super::layer_edit::is_renaming(&harness.app, badge), "the row turned into a field");
    harness.frame(vec![]);
    harness.app.motion_ui.layer_ui.renaming = Some((badge, "Pumpkin".into()));
    harness.press(Key::Enter, Modifiers::NONE);
    assert_eq!(harness.app.doc.item(badge).unwrap().name, "Pumpkin");
    assert!(!super::layer_edit::is_renaming(&harness.app, badge));
}

#[test]
fn escape_cancels_a_rename_and_an_empty_name_is_not_taken() {
    let mut harness = Harness::new("layer-rename-cancel");
    let badge = harness.id("badge");
    super::layer_edit::run(&mut harness.app, RowAction::BeginRename(badge));
    super::layer_edit::run(&mut harness.app, RowAction::Typed("Gone".into()));
    super::layer_edit::run(&mut harness.app, RowAction::CancelRename);
    assert_eq!(harness.app.doc.item(badge).unwrap().name, "Badge");
    super::layer_edit::run(&mut harness.app, RowAction::BeginRename(badge));
    super::layer_edit::run(&mut harness.app, RowAction::Typed("  ".into()));
    super::layer_edit::run(&mut harness.app, RowAction::CommitRename);
    assert_eq!(harness.app.doc.item(badge).unwrap().name, "Badge");
}

#[test]
fn ctrl_alt_up_and_down_move_the_layer_in_the_stack_and_shift_goes_all_the_way() {
    let mut harness = Harness::new("layer-stack");
    let (badge, title, button) = (harness.id("badge"), harness.id("title"), harness.id("button"));
    let order = |harness: &Harness| -> Vec<Id> {
        harness.app.doc.items.iter().map(|item| item.id).filter(|id| [badge, title, button].contains(id)).collect()
    };
    assert_eq!(order(&harness), [badge, title, button]);
    harness.app.sel.set(badge);
    harness.press(Key::ArrowUp, Modifiers::COMMAND | Modifiers::ALT);
    assert_eq!(order(&harness), [title, badge, button]);
    harness.press(Key::ArrowUp, Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT);
    assert_eq!(order(&harness), [title, button, badge]);
    harness.press(Key::ArrowDown, Modifiers::COMMAND | Modifiers::ALT);
    assert_eq!(order(&harness), [title, badge, button]);
    harness.press(Key::ArrowDown, Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT);
    assert_eq!(order(&harness), [badge, title, button]);
}

#[test]
fn ctrl_c_on_a_layer_and_ctrl_alt_v_paste_a_copy_that_starts_at_the_playhead() {
    let mut harness = Harness::new("layer-paste");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    edit::styles::apply(&mut harness.app, &QuickStyle::default());
    harness.app.commit_history();
    harness.press(Key::C, Modifiers::COMMAND);
    super::seek(&mut harness.app, 1_000.0);
    harness.press(Key::V, Modifiers::COMMAND | Modifiers::ALT);
    let copy = harness.app.sel.single().expect("the copy is selected");
    assert_ne!(copy, badge);
    assert_eq!(keys(&harness, copy, Property::Opacity), [(1_000.0, 0.0), (1_400.0, 1.0)]);
    assert_eq!(keys(&harness, badge, Property::Opacity), [(0.0, 0.0), (400.0, 1.0)], "the original stays");
}

#[test]
fn ctrl_d_copies_the_layer_with_what_is_inside_it_and_its_keys_in_one_step() {
    let mut harness = Harness::new("layer-duplicate");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    edit::styles::apply(&mut harness.app, &QuickStyle::default());
    harness.app.commit_history();
    let before = harness.composition().layers.len();
    harness.press(Key::D, Modifiers::COMMAND);
    assert_eq!(harness.composition().layers.len(), before + 1);
    harness.app.undo();
    assert_eq!(harness.composition().layers.len(), before, "one undo takes the copy and its layer away together");
}

// ------------------------------------------------------------------ keys (MO9.5, MO10.7)

#[test]
fn remove_animation_on_a_property_keeps_the_value_it_has_at_the_playhead() {
    let mut harness = Harness::new("remove-property");
    let badge = harness.id("badge");
    set_keys(&mut harness, badge, Property::Rotation, &[(0.0, 0.0), (1_000.0, 40.0)]);
    set_keys(&mut harness, badge, Property::Opacity, &[(0.0, 1.0), (1_000.0, 0.5)]);
    super::seek(&mut harness.app, 500.0);
    super::layer_edit::run(&mut harness.app, RowAction::RemoveAnimation { node: badge, property: Some(Property::Rotation) });
    assert!((design_rotation_degrees(&harness, badge) - 20.0).abs() < 0.05, "half of 40° stays");
    assert!(keys(&harness, badge, Property::Rotation).is_empty());
    assert_eq!(keys(&harness, badge, Property::Opacity).len(), 2, "the other property is still animated");
}

#[test]
fn deleting_every_key_of_a_property_keeps_the_last_keys_value() {
    let mut harness = Harness::new("delete-all-keys");
    let badge = harness.id("badge");
    set_keys(&mut harness, badge, Property::Rotation, &[(0.0, 10.0), (500.0, 30.0)]);
    let both = vec![
        KeyRef { node: badge, property: Property::Rotation, time_ms: 500.0 },
        KeyRef { node: badge, property: Property::Rotation, time_ms: 0.0 },
    ];
    harness.app.motion_ui.timeline.selected_keys = both;
    harness.press(Key::Delete, Modifiers::NONE);
    assert!((design_rotation_degrees(&harness, badge) - 30.0).abs() < 0.05, "30°, the last key's value");
}

#[test]
fn reversing_selected_keys_plays_them_backwards() {
    let mut harness = Harness::new("reverse");
    let badge = harness.id("badge");
    set_keys(&mut harness, badge, Property::X, &[(0.0, 0.0), (200.0, 10.0), (600.0, 90.0)]);
    let selected: Vec<KeyRef> =
        [0.0, 200.0, 600.0].map(|time_ms| KeyRef { node: badge, property: Property::X, time_ms }).to_vec();
    let after = key_edit::reverse_keys(&mut harness.app, &selected);
    assert_eq!(keys(&harness, badge, Property::X), [(0.0, 90.0), (400.0, 10.0), (600.0, 0.0)]);
    assert_eq!(after.iter().map(|key| key.time_ms).collect::<Vec<_>>(), [600.0, 400.0, 0.0]);
}

// ------------------------------------------------------------------ the graph editor (MO12)

/// The graph editor open on the badge's x keys (0 → 0 at 0 ms, 100 at 1 000 ms), its keys selected.
fn graph_with_x_keys(name: &str) -> (Harness, Id) {
    let mut harness = Harness::new(name);
    let badge = harness.id("badge");
    set_keys(&mut harness, badge, Property::X, &[(0.0, 0.0), (1_000.0, 100.0)]);
    harness.app.sel.set(badge);
    harness.app.motion_ui.timeline.shows_graph = true;
    harness.app.motion_ui.timeline.selected_keys = vec![KeyRef { node: badge, property: Property::X, time_ms: 1_000.0 }];
    for _ in 0..3 {
        harness.frame(vec![]);
    }
    (harness, badge)
}

/// Where the curve of `property` is at `time_ms` on screen, as the graph drew it last frame.
fn on_graph(harness: &Harness, time_ms: f32, value: f32) -> Pos2 {
    let timeline = &harness.app.motion_ui.timeline;
    let (area, low, high) = timeline.graph.last_plot.expect("the graph was drawn");
    let y = area.bottom() - (value - low) / (high - low) * area.height();
    pos2(timeline.x_of(time_ms), y)
}

#[test]
fn dragging_a_key_up_in_the_graph_changes_its_value_and_leaves_its_time() {
    let (mut harness, badge) = graph_with_x_keys("graph-value");
    let from = on_graph(&harness, 1_000.0, 100.0);
    let (_, low, high) = harness.app.motion_ui.timeline.graph.last_plot.unwrap();
    harness.drag(from, from + egui::vec2(0.0, -40.0));
    let moved = keys(&harness, badge, Property::X);
    assert_eq!(moved[1].0, 1_000.0, "time stays");
    let (area, _, _) = harness.app.motion_ui.timeline.graph.last_plot.unwrap();
    let expected = 100.0 + 40.0 / area.height() * (high - low);
    assert!((moved[1].1 - expected).abs() < 2.0, "{:?} should be near {expected}", moved[1]);
    assert_eq!(moved[0], (0.0, 0.0), "the other key is untouched");
    assert_eq!(harness.app.motion_ui.timeline.selected_keys.len(), 1);
}

#[test]
fn dragging_a_key_sideways_in_the_graph_moves_it_in_time_on_the_frame_grid() {
    let (mut harness, badge) = graph_with_x_keys("graph-time");
    let from = on_graph(&harness, 1_000.0, 100.0);
    let px_per_ms = harness.app.motion_ui.timeline.px_per_ms;
    harness.drag(from, from + egui::vec2(-200.0 * px_per_ms, 0.0));
    let moved = keys(&harness, badge, Property::X);
    assert!((moved[1].0 - 800.0).abs() < 17.0, "{moved:?}");
    assert_eq!(moved[1].1, 100.0);
}

#[test]
fn dragging_a_bezier_handle_in_the_graph_sets_the_keys_easing_side() {
    let (mut harness, badge) = graph_with_x_keys("graph-handle");
    // The selected key's in handle sits a third of the way from the end (linear: (2/3, 2/3) of the segment).
    let handle = on_graph(&harness, 1_000.0 * 2.0 / 3.0, 100.0 * 2.0 / 3.0);
    let target = on_graph(&harness, 500.0, 100.0);
    harness.drag(handle, target);
    let track = harness.composition().layer(badge).unwrap().track(Property::X).unwrap();
    let Interpolation::Bezier([x, y]) = track.keys[1].ease_in else { panic!("{:?}", track.keys[1].ease_in) };
    assert!((x - 0.5).abs() < 0.05 && (y - 1.0).abs() < 0.08, "[{x}, {y}]");
    assert_eq!(track.keys[0].ease_out, Interpolation::Linear, "the other side is untouched");
}

#[test]
fn the_legend_hides_a_curve_and_fit_selection_frames_the_selected_key() {
    let (mut harness, badge) = graph_with_x_keys("graph-frame");
    set_keys(&mut harness, badge, Property::Y, &[(0.0, 0.0), (1_000.0, 500.0)]);
    harness.app.motion_ui.timeline.graph.scope = super::timeline::graph_curves::Scope::Animated;
    harness.frame(vec![]);
    let curves = super::timeline::graph_curves::candidates(
        &harness.app,
        harness.composition(),
        super::timeline::graph_curves::Scope::Animated,
    );
    assert_eq!(curves.len(), 2, "position X and position Y are separate curves");
    harness.app.motion_ui.timeline.graph.hidden.insert(curves[1]);
    harness.frame(vec![]);
    let (_, _, high) = harness.app.motion_ui.timeline.graph.last_plot.unwrap();
    assert!(high < 200.0, "with the 500 px curve hidden the height fits the 100 px one: {high}");
}

#[test]
fn the_custom_easing_curve_editor_moves_a_handle_with_the_pointer() {
    let ctx = egui::Context::default();
    let mut curve = [0.42, 0.0, 0.58, 1.0];
    let origin = std::cell::Cell::new(Pos2::ZERO);
    let run = |ctx: &egui::Context, events: Vec<egui::Event>, curve: &mut [f32; 4]| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 400.0))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            origin.set(ui.cursor().min);
            super::curve_editor::show(ui, curve);
        });
        output.textures_delta.clear();
    };
    run(&ctx, vec![], &mut curve);
    // The out handle: x1 = 0.42 across the unit square, y1 = 0 at its bottom (a quarter of the view up).
    let plot_min = origin.get() + egui::vec2(24.0, 24.0);
    let side = 160.0;
    let y_view = (-0.25_f32, 1.25_f32);
    let at = |x: f32, y: f32| pos2(plot_min.x + x * side, plot_min.y + side - (y - y_view.0) / (y_view.1 - y_view.0) * side);
    let from = at(0.42, 0.0);
    let to = at(0.2, 0.8);
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    run(&ctx, vec![egui::Event::PointerMoved(from)], &mut curve);
    run(&ctx, vec![button(from, true)], &mut curve);
    run(&ctx, vec![egui::Event::PointerMoved(to)], &mut curve);
    run(&ctx, vec![button(to, false)], &mut curve);
    assert!((curve[0] - 0.2).abs() < 0.03 && (curve[1] - 0.8).abs() < 0.05, "{curve:?}");
    assert_eq!((curve[2], curve[3]), (0.58, 1.0), "the other handle stays");
}
