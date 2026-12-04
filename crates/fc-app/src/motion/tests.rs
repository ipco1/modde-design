//! Headless Motion tests: the whole Motion screen (`motion::shell` and the shortcuts) run with synthetic input, one
//! test per step of scenario MOP1 (`docs/scenarios/MOP1-first-15-minutes-in-motion.md`), plus the data round trip
//! and the frame-time bench with DA1's load.

use super::edit::{self, EasingChoice, KeyRef};
use super::timeline::rows::{BarPart, TimeDrag};
use crate::app::FrankApp;
use eframe::egui::{self, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::design_tree::{DesignApply, DesignCommand};
use fc_core::motion::composition::{Composition, KeyValue, Property};
use fc_core::motion::easing::Interpolation;
use fc_core::{BoardKind, Command, Id, ItemKind, command};
use serde_json::json;
use std::collections::BTreeMap;

const SCREEN: egui::Vec2 = vec2(1440.0, 900.0);

pub(super) struct Harness {
    pub ctx: egui::Context,
    pub app: FrankApp,
    pub names: BTreeMap<String, Id>,
    pub project: fc_core::BoardId,
    pub space: fc_core::BoardId,
    time_secs: f64,
}

impl Harness {
    /// An app on a design space with a 400 × 300 "Card" frame holding a badge, a title and a button, open in
    /// Motion.
    pub fn new(name: &str) -> Self {
        let children = json!([
            { "type": "rect", "key": "badge", "name": "Badge", "x": 20, "y": 20, "width": 60, "height": 40, "fill": "#2563EB" },
            { "type": "text", "key": "title", "name": "Title", "x": 20, "y": 100, "text": "Lasagna", "font_size": 24 },
            { "type": "rect", "key": "button", "name": "Button", "x": 20, "y": 200, "width": 120, "height": 40, "fill": "#E0533D" }
        ]);
        Self::with_children(name, children)
    }

    pub fn with_children(name: &str, children: serde_json::Value) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-motion-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir));
        let project = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Recipes".into() })).unwrap();
        let project = project.boards[0];
        let space = command::BoardCreate {
            parent: project,
            name: "Screens".into(),
            kind: BoardKind::Design,
            at: None,
            wall: None,
            index: None,
        };
        let space = app.dispatch(Command::BoardCreate(space)).unwrap().boards[0];
        app.open_board(space);
        let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "card", "name": "Card", "width": 400,
            "height": 300, "fill": "#FFFFFF", "children": children } }]);
        let apply: DesignApply = serde_json::from_value(json!({ "board": space, "ops": ops })).unwrap();
        let outcome = app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap();
        app.commit_history();
        let mut harness = Harness { ctx: egui::Context::default(), app, names: outcome.names, project, space, time_secs: 0.0 };
        super::enter(&mut harness.app);
        harness.app.commit_history();
        // The magnet starts as the default says (off), whatever a Settings test has the shared preference at.
        harness.app.motion_ui.timeline.snap.session_choice = Some(false);
        for _ in 0..3 {
            harness.frame(vec![]);
        }
        harness
    }

    pub fn id(&self, key: &str) -> Id {
        self.names[key]
    }

    /// One frame of the Motion screen with `events`.
    pub fn frame(&mut self, events: Vec<egui::Event>) {
        self.frame_texts(events);
    }

    /// One frame like [`Harness::frame`], returning every text the frame painted (menu rows, labels), in paint order.
    pub fn frame_texts(&mut self, events: Vec<egui::Event>) -> Vec<String> {
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            time: Some(self.time_secs),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| {
            crate::shortcuts::handle(app, ui.ctx());
            if super::is_active(app) {
                super::shell(app, ui);
            }
            super::lightbox::show(app, ui.ctx());
        });
        output.textures_delta.clear();
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect_texts(&clipped.shape, &mut texts);
        }
        texts
    }

    pub fn press(&mut self, key: Key, modifiers: Modifiers) {
        let event = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        self.frame(vec![egui::Event::ModifiersChanged(modifiers), event]);
        self.frame(vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
    }

    /// A press at `from`, moves to `to` in steps, and a release: a drag through egui.
    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.frame(vec![egui::Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        for step in 1..=6 {
            let at = from + (to - from) * (step as f32 / 6.0);
            self.frame(vec![egui::Event::PointerMoved(at)]);
        }
        self.frame(vec![button(to, false)]);
        self.frame(vec![egui::Event::PointerMoved(to)]);
        self.app.commit_history();
    }

    pub fn composition(&self) -> &Composition {
        super::composition(&self.app).expect("a composition is open")
    }

    /// Where `node` is on screen in the viewer at the playhead.
    pub fn on_screen(&self, node: Id) -> Pos2 {
        let posed = self.app.motion_ui.posed.doc.item(node).unwrap();
        self.app.motion_ui.viewer.cam.to_screen(self.app.motion_ui.viewer.rect.0, posed.transform.pos)
    }

    fn key_times(&self, node: Id, property: Property) -> Vec<f32> {
        let Some(layer) = self.composition().layer(node) else { return Vec::new() };
        layer.track(property).map_or(Vec::new(), |track| track.keys.iter().map(|key| key.time_ms + layer.offset_ms).collect())
    }
}

fn number(value: KeyValue) -> f32 {
    match value {
        KeyValue::Number(number) => number,
        KeyValue::Color(_) => f32::NAN,
    }
}

// ------------------------------------------------------------------ MOP1 step 1: open a Design frame in Motion

#[test]
fn entering_motion_on_a_design_space_makes_the_frames_composition_and_opens_its_tab() {
    let harness = Harness::new("enter");
    let card = harness.id("card");
    assert!(super::is_active(&harness.app));
    assert_eq!(harness.app.motion_ui.active, Some(card));
    assert_eq!(harness.app.motion_ui.tabs, vec![card]);
    assert_eq!(harness.composition().name, "Card");
    assert!(harness.app.motion_ui.viewer.rect.0.width() > 400.0, "the viewer has the middle of the window");
}

#[test]
fn deleting_a_composition_in_the_browser_puts_it_in_the_trash_and_restore_brings_it_back() {
    use fc_core::trash::{self, TrashCommand, TrashListArgs, TrashRestore};
    let mut harness = Harness::new("trash");
    let card = harness.id("card");
    let before = harness.composition().clone();
    edit::delete_composition(&mut harness.app, card); // the browser's Delete on the composition
    harness.frame(vec![]);
    assert!(harness.app.doc.timeline.compositions.is_empty());
    let rows = trash::list(&harness.app.ws, &TrashListArgs::default());
    assert_eq!(rows[0].label, "Composition “Card” of “Card”", "the trash window shows it");
    let restore = TrashRestore { entries: vec![rows[0].entry] };
    harness.app.dispatch(Command::Trash(TrashCommand::Restore(restore))).unwrap();
    harness.frame(vec![]);
    assert_eq!(harness.app.doc.timeline.compositions, vec![before]);
}

#[test]
fn draft_and_design_keys_do_not_fire_in_motion_and_p_s_r_t_reveal_properties() {
    let mut harness = Harness::new("scoped-keys");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    harness.press(Key::N, Modifiers::NONE);
    assert_eq!(harness.app.tool, crate::tool::Tool::Select, "N is Draft's note tool, not a Motion key");
    harness.press(Key::R, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.timeline.revealed.get(&badge), Some(&vec![Property::Rotation]));
    harness.press(Key::P, Modifiers::SHIFT);
    assert_eq!(harness.app.motion_ui.timeline.revealed[&badge], vec![Property::Rotation, Property::X, Property::Y]);
    let composition = harness.composition().clone();
    let rows = super::timeline::rows::current_rows(&mut harness.app, &composition);
    let property_rows = rows.iter().filter(|row| matches!(row, super::timeline::rows::Row::Property { node, .. } if *node == badge));
    assert_eq!(property_rows.count(), 2, "Rotation and the one Position row (X and Y are unified) are rows under the layer");
}

// ------------------------------------------------------------------ step 2: keys with the diamond and auto-key

#[test]
fn the_diamond_adds_a_key_at_the_playhead_and_a_second_click_removes_it() {
    let mut harness = Harness::new("diamond");
    let badge = harness.id("badge");
    super::seek(&mut harness.app, 500.0);
    edit::toggle_key(&mut harness.app, badge, Property::Opacity);
    assert_eq!(harness.key_times(badge, Property::Opacity), vec![500.0]);
    edit::toggle_key(&mut harness.app, badge, Property::Opacity);
    assert!(harness.key_times(badge, Property::Opacity).is_empty());
}

#[test]
fn alt_shift_p_sets_position_keys_on_the_selection_and_the_add_keys_button_sets_transform_keys() {
    let mut harness = Harness::new("alt-shift-p");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    harness.press(Key::P, Modifiers::ALT | Modifiers::SHIFT);
    assert_eq!(harness.key_times(badge, Property::X), vec![0.0]);
    assert_eq!(harness.key_times(badge, Property::Y), vec![0.0]);
    super::seek(&mut harness.app, 1_000.0);
    super::bars::add_transform_keys(&mut harness.app);
    for property in [Property::X, Property::Y, Property::ScaleX, Property::ScaleY, Property::Rotation, Property::Opacity] {
        assert!(harness.key_times(badge, property).contains(&1_000.0), "{property:?}");
    }
}

#[test]
fn with_recording_on_dragging_a_layer_in_the_viewer_writes_position_keys_at_the_playhead() {
    let mut harness = Harness::new("record-drag");
    let badge = harness.id("badge");
    harness.app.motion_ui.is_recording = true;
    super::seek(&mut harness.app, 500.0);
    harness.frame(vec![]);
    let design_x = harness.app.doc.item(badge).unwrap().transform.pos.x;
    let from = harness.on_screen(badge);
    let zoom = harness.app.motion_ui.viewer.cam.zoom;
    harness.drag(from, from + vec2(60.0, 0.0));
    assert_eq!(harness.key_times(badge, Property::X), vec![500.0], "a key at the playhead");
    let x = number(edit::current_value(&harness.app, harness.composition(), badge, Property::X, 500.0));
    assert!((x - 60.0 / zoom).abs() < 1.0, "the key holds the drag ({x} vs {})", 60.0 / zoom);
    assert_eq!(harness.app.doc.item(badge).unwrap().transform.pos.x, design_x, "the design stays where it was");
}

#[test]
fn without_recording_dragging_an_unanimated_layer_moves_the_design_instead() {
    let mut harness = Harness::new("design-drag");
    let badge = harness.id("badge");
    harness.frame(vec![]);
    let design_x = harness.app.doc.item(badge).unwrap().transform.pos.x;
    let from = harness.on_screen(badge);
    let zoom = harness.app.motion_ui.viewer.cam.zoom;
    harness.drag(from, from + vec2(60.0, 0.0));
    assert!(harness.key_times(badge, Property::X).is_empty(), "no key");
    let moved = harness.app.doc.item(badge).unwrap().transform.pos.x - design_x;
    assert!((moved - 60.0 / zoom).abs() < 1.0, "moved {moved}");
}

#[test]
fn a_click_in_the_viewer_selects_the_layer_under_it_and_empty_space_clears() {
    let mut harness = Harness::new("viewer-click");
    let button = harness.id("button");
    harness.frame(vec![]);
    let at = harness.on_screen(button);
    let click = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    harness.frame(vec![click(at, true)]);
    harness.frame(vec![click(at, false)]);
    assert_eq!(harness.app.sel.items, vec![button]);
}

// ------------------------------------------------------------------ step 3: drag bars and keys in time

fn animated(name: &str) -> Harness {
    let mut harness = Harness::new(name);
    let badge = harness.id("badge");
    let title = harness.id("title");
    harness.app.sel.items = vec![badge, title];
    edit::styles::apply(&mut harness.app, &edit::styles::QuickStyle::default());
    harness.app.commit_history();
    harness.frame(vec![]);
    harness
}

#[test]
fn dragging_a_layer_bar_moves_the_layer_and_its_keys_and_the_bar_with_them() {
    let mut harness = animated("bar-move");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    harness.app.motion_ui.timeline.drag = Some(TimeDrag::Bar { nodes: vec![badge], part: BarPart::Move, delta_ms: 300.0 });
    harness.frame(vec![]);
    assert_eq!(harness.key_times(badge, Property::Opacity), vec![300.0, 700.0]);
    let layer = harness.composition().layer(badge).unwrap();
    assert_eq!((layer.in_ms, layer.out_ms), (Some(300.0), Some(2_300.0)), "the bar moved on screen too");
}

#[test]
fn dragging_a_bars_end_trims_its_out_point_and_leaves_the_keys() {
    let mut harness = animated("bar-trim");
    let badge = harness.id("badge");
    harness.app.motion_ui.timeline.drag = Some(TimeDrag::Bar { nodes: vec![badge], part: BarPart::Out, delta_ms: -500.0 });
    harness.frame(vec![]);
    let layer = harness.composition().layer(badge).unwrap();
    assert_eq!(layer.out_ms, Some(1_500.0));
    assert_eq!(harness.key_times(badge, Property::Opacity), vec![0.0, 400.0]);
}

#[test]
fn dragged_keys_land_on_the_frame_grid() {
    let mut harness = animated("key-drag");
    let badge = harness.id("badge");
    harness.app.motion_ui.timeline.selected_keys = vec![KeyRef { node: badge, property: Property::Opacity, time_ms: 400.0 }];
    // 60 fps: 107 ms is 6.42 frames, which lands on 6 frames (100 ms).
    harness.app.motion_ui.timeline.drag = Some(TimeDrag::Keys { delta_ms: 107.0 });
    harness.frame(vec![]);
    let times = harness.key_times(badge, Property::Opacity);
    assert_eq!(times.len(), 2);
    assert!((times[1] - 500.0).abs() < 0.01, "{times:?}");
    assert!((harness.app.motion_ui.timeline.selected_keys[0].time_ms - 500.0).abs() < 0.01, "the selection follows");
}

#[test]
fn alt_dragging_the_last_selected_key_stretches_the_selection_around_the_first() {
    let mut harness = animated("key-scale");
    let badge = harness.id("badge");
    let title = harness.id("title");
    let key = |node, time_ms| KeyRef { node, property: Property::Opacity, time_ms };
    let selected = vec![key(badge, 0.0), key(badge, 400.0), key(title, 0.0), key(title, 400.0)];
    assert_eq!(super::timeline::rows::scale_anchor(&selected, &key(title, 400.0)), Some(0.0), "the last key");
    assert_eq!(super::timeline::rows::scale_anchor(&selected, &key(badge, 0.0)), Some(400.0), "the first key");
    assert_eq!(super::timeline::rows::scale_anchor(&selected[..1], &key(badge, 0.0)), None, "one key only moves");
    harness.app.motion_ui.timeline.selected_keys = selected;
    // The last key dragged 200 ms later: 400 → 600 ms around 0, so 1.5× as long.
    harness.app.motion_ui.timeline.drag = Some(TimeDrag::ScaleKeys { anchor_ms: 0.0, grab_ms: 400.0, delta_ms: 200.0 });
    harness.frame(vec![]);
    for node in [badge, title] {
        let times = harness.key_times(node, Property::Opacity);
        assert_eq!(times.len(), 2);
        assert!(times[0].abs() < 0.01 && (times[1] - 600.0).abs() < 0.01, "{times:?}");
    }
    let selected_times: Vec<f32> = harness.app.motion_ui.timeline.selected_keys.iter().map(|key| key.time_ms).collect();
    assert_eq!(selected_times, [0.0, 600.0, 0.0, 600.0], "the selection follows");
    harness.app.commit_history();
    harness.app.undo();
    assert_eq!(harness.key_times(badge, Property::Opacity), vec![0.0, 400.0], "one undo step");
}

#[test]
fn brackets_move_the_selected_layer_to_start_or_end_at_the_playhead() {
    let mut harness = animated("brackets");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    super::seek(&mut harness.app, 500.0);
    harness.press(Key::OpenBracket, Modifiers::NONE);
    assert_eq!(harness.key_times(badge, Property::Opacity), vec![500.0, 900.0]);
}

#[test]
fn stagger_puts_the_selected_layers_one_interval_apart() {
    let mut harness = animated("stagger");
    edit::styles::stagger_with(&mut harness.app, &edit::styles::StaggerDraft::default());
    assert_eq!(harness.key_times(harness.id("title"), Property::Opacity), vec![100.0, 500.0]);
}

#[test]
fn delete_removes_the_selected_keys_and_ctrl_c_ctrl_v_pastes_them_on_another_layer_at_the_playhead() {
    let mut harness = animated("copy-paste");
    let badge = harness.id("badge");
    let button = harness.id("button");
    harness.app.motion_ui.timeline.selected_keys = vec![
        KeyRef { node: badge, property: Property::Opacity, time_ms: 0.0 },
        KeyRef { node: badge, property: Property::Opacity, time_ms: 400.0 },
    ];
    harness.press(Key::C, Modifiers::COMMAND);
    harness.app.sel.set(button);
    super::seek(&mut harness.app, 1_000.0);
    harness.press(Key::V, Modifiers::COMMAND);
    assert_eq!(harness.key_times(button, Property::Opacity), vec![1_000.0, 1_400.0]);
    harness.app.motion_ui.timeline.selected_keys = vec![KeyRef { node: button, property: Property::Opacity, time_ms: 1_000.0 }];
    harness.press(Key::Delete, Modifiers::NONE);
    assert_eq!(harness.key_times(button, Property::Opacity), vec![1_400.0]);
}

#[test]
fn ctrl_d_duplicates_a_layer_with_its_keys() {
    let mut harness = animated("duplicate");
    let badge = harness.id("badge");
    harness.app.sel.set(badge);
    harness.press(Key::D, Modifiers::COMMAND);
    let copy = harness.app.sel.single().unwrap();
    assert_ne!(copy, badge);
    assert_eq!(harness.key_times(copy, Property::Opacity), vec![0.0, 400.0]);
}

// ------------------------------------------------------------------ step 4: change an easing

#[test]
fn f9_eases_both_sides_of_the_selected_keys_and_ctrl_alt_h_holds() {
    let mut harness = animated("easing-keys");
    let badge = harness.id("badge");
    let first = KeyRef { node: badge, property: Property::Opacity, time_ms: 0.0 };
    harness.app.motion_ui.timeline.selected_keys = vec![first];
    harness.press(Key::F9, Modifiers::NONE);
    let key = harness.composition().layer(badge).unwrap().track(Property::Opacity).unwrap().keys[0].clone();
    assert!(matches!(key.ease_out, Interpolation::Bezier(_)) && matches!(key.ease_in, Interpolation::Bezier(_)));
    harness.press(Key::H, Modifiers::COMMAND | Modifiers::ALT);
    let key = harness.composition().layer(badge).unwrap().track(Property::Opacity).unwrap().keys[0].clone();
    assert_eq!(key.ease_out, Interpolation::Hold);
    harness.press(Key::H, Modifiers::COMMAND | Modifiers::ALT);
    let key = harness.composition().layer(badge).unwrap().track(Property::Opacity).unwrap().keys[0].clone();
    assert_eq!(key.ease_out, Interpolation::Linear, "Ctrl+Alt+H again goes back");
}

#[test]
fn the_easing_menu_of_a_key_sets_linear_ease_in_and_ease_out_on_the_right_sides() {
    let mut harness = animated("easing-menu");
    let badge = harness.id("badge");
    let last = KeyRef { node: badge, property: Property::Opacity, time_ms: 400.0 };
    edit::set_easing(&mut harness.app, &[last], EasingChoice::EaseIn);
    let keys = harness.composition().layer(badge).unwrap().track(Property::Opacity).unwrap().keys.clone();
    assert!(matches!(keys[1].ease_in, Interpolation::Bezier(_)), "Ease in shapes the arrival at the key");
    edit::set_easing(&mut harness.app, &[last], EasingChoice::Linear);
    let keys = harness.composition().layer(badge).unwrap().track(Property::Opacity).unwrap().keys.clone();
    assert_eq!(keys[1].ease_in, Interpolation::Linear);
    let first = KeyRef { node: badge, property: Property::Opacity, time_ms: 0.0 };
    edit::set_easing(&mut harness.app, &[first], EasingChoice::Custom([0.1, 0.7, 0.3, 1.0]));
    let keys = harness.composition().layer(badge).unwrap().track(Property::Opacity).unwrap().keys.clone();
    assert_eq!(keys[0].ease_out, Interpolation::Bezier([0.1, 0.7]));
}

#[test]
fn a_right_click_on_a_key_opens_the_easing_menu_for_it() {
    let mut harness = animated("easing-right-click");
    let badge = harness.id("badge");
    // The layer search keeps only the badge in the list, so its property rows fit the panel.
    harness.app.motion_ui.timeline.search = "Badge".to_owned();
    harness.app.motion_ui.timeline.expanded.insert(badge);
    harness.frame(vec![]);
    let composition = harness.composition().clone();
    let rows = super::timeline::rows::current_rows(&mut harness.app, &composition);
    let row = rows.iter().position(|row| matches!(row, super::timeline::rows::Row::Property { node, .. } if *node == badge)).unwrap();
    let area = harness.app.motion_ui.timeline.area.0;
    let x = harness.app.motion_ui.timeline.x_of(400.0);
    let y = area.top() + 32.0 + (row as f32 + 0.5) * super::timeline::rows::ROW_HEIGHT;
    let at = Pos2::new(x, y);
    let click = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    harness.frame(vec![click(true)]);
    harness.frame(vec![click(false)]);
    let menu = harness.app.motion_ui.timeline.easing_menu.clone();
    assert_eq!(menu.map(|(keys, _)| keys), Some(vec![KeyRef { node: badge, property: Property::Opacity, time_ms: 400.0 }]));
}

// ------------------------------------------------------------------ step 5: play, step, jump (After Effects keys)

#[test]
fn space_plays_and_pauses_and_page_down_home_end_j_k_i_o_move_the_playhead() {
    let mut harness = animated("transport");
    let badge = harness.id("badge");
    harness.press(Key::Space, Modifiers::NONE);
    assert!(harness.app.motion_ui.playback.is_some(), "playing");
    std::thread::sleep(std::time::Duration::from_millis(30));
    harness.frame(vec![]);
    assert!(harness.app.motion_ui.playhead_ms > 0.0, "the playhead moved");
    harness.press(Key::Space, Modifiers::NONE);
    assert!(harness.app.motion_ui.playback.is_none(), "paused where it was");
    harness.press(Key::Home, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.playhead_ms, 0.0);
    harness.press(Key::PageDown, Modifiers::NONE);
    assert!((harness.app.motion_ui.playhead_ms - 1_000.0 / 60.0).abs() < 0.01, "one frame at 60 fps");
    harness.press(Key::K, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.playhead_ms, 400.0, "K: the next key");
    harness.press(Key::J, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.playhead_ms, 0.0, "J: the previous key");
    harness.press(Key::End, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.playhead_ms, 2_000.0);
    harness.app.sel.set(badge);
    harness.app.motion_ui.timeline.drag = Some(TimeDrag::Bar { nodes: vec![badge], part: BarPart::In, delta_ms: 200.0 });
    harness.frame(vec![]);
    harness.press(Key::I, Modifiers::NONE);
    assert!((harness.app.motion_ui.playhead_ms - 200.0).abs() < 0.01, "I: the layer's in point");
    harness.press(Key::O, Modifiers::NONE);
    assert_eq!(harness.app.motion_ui.playhead_ms, 2_000.0, "O: its out point");
}

#[test]
fn the_whole_screen_draws_with_the_graph_editor_the_queue_tab_and_recording_on() {
    let mut harness = animated("screens");
    harness.app.sel.set(harness.id("badge"));
    harness.app.motion_ui.is_recording = true;
    harness.press(Key::F3, Modifiers::SHIFT);
    assert!(harness.app.motion_ui.timeline.shows_graph);
    harness.frame(vec![]);
    harness.press(Key::Num0, Modifiers::COMMAND | Modifiers::ALT);
    assert_eq!(harness.app.motion_ui.bottom_tab, super::BottomTab::RenderQueue);
    harness.frame(vec![]);
}

// ------------------------------------------------------------------ step 6: export a GIF

fn has_ffmpeg() -> bool {
    fc_core::bundled::command("ffmpeg").arg("-version").output().is_ok()
}

#[test]
fn export_renders_a_gif_of_the_composition_into_the_projects_renders_folder() {
    if !has_ffmpeg() {
        eprintln!("skipped: no ffmpeg");
        return;
    }
    let mut harness = animated("export-gif");
    let update = fc_core::motion::apply::CompositionUpdate {
        format: Some(fc_core::motion::output::ExportFormat::Gif),
        duration_ms: Some(500.0),
        fps: Some(10.0),
        scale: Some(0.5),
        ..Default::default()
    };
    edit::update_composition(&mut harness.app, update);
    super::render::export_now(&mut harness.app);
    assert_eq!(harness.app.doc.timeline.render_queue.len(), 1, "Export adds the composition to the queue");
    let ctx = harness.ctx.clone();
    super::render::wait(&mut harness.app, &ctx);
    let file = harness.app.root.join("renders/Card.gif");
    assert!(file.exists(), "{}", file.display());
    let status = harness.app.motion_ui.queue.statuses.values().next().cloned();
    assert!(matches!(status, Some(super::render::ItemStatus::Done { .. })), "{status:?}");
    let bytes = std::fs::read(&file).unwrap();
    assert!(bytes.starts_with(b"GIF89a"), "a GIF");
}

#[test]
fn the_output_section_lists_what_lottie_cant_carry_and_export_writes_lottie_and_a_transparent_webm() {
    if !has_ffmpeg() {
        eprintln!("skipped: no ffmpeg");
        return;
    }
    use fc_core::motion::output::{ExportFormat, NoteTopic};
    let mut harness = animated("export-web");
    let short = fc_core::motion::apply::CompositionUpdate {
        format: Some(ExportFormat::Lottie),
        duration_ms: Some(500.0),
        fps: Some(10.0),
        scale: Some(0.5),
        ..Default::default()
    };
    edit::update_composition(&mut harness.app, short);
    harness.frame(vec![]);
    let topics: Vec<NoteTopic> = harness.app.motion_ui.output_notes.notes.iter().map(|note| note.topic).collect();
    assert_eq!(topics, vec![NoteTopic::TextAsPicture], "the title is a picture in Lottie");
    super::render::export_now(&mut harness.app);
    let ctx = harness.ctx.clone();
    super::render::wait(&mut harness.app, &ctx);
    let lottie: serde_json::Value =
        serde_json::from_slice(&std::fs::read(harness.app.root.join("renders/Card.json")).unwrap()).unwrap();
    assert_eq!((lottie["w"].as_u64(), lottie["op"].as_f64()), (Some(400), Some(5.0)));
    let done_notes: Vec<NoteTopic> = harness
        .app
        .motion_ui
        .queue
        .statuses
        .values()
        .flat_map(|status| match status {
            super::render::ItemStatus::Done { notes, .. } => notes.iter().map(|note| note.topic).collect(),
            _ => Vec::new(),
        })
        .collect();
    assert_eq!(done_notes, vec![NoteTopic::TextAsPicture], "the queue row keeps what the export said");

    edit::update_composition(&mut harness.app, fc_core::motion::apply::CompositionUpdate {
        format: Some(ExportFormat::WebM),
        ..Default::default()
    });
    super::render::export_now(&mut harness.app);
    super::render::wait(&mut harness.app, &ctx);
    let webm = std::fs::read(harness.app.root.join("renders/Card.webm")).unwrap();
    assert!(webm.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]), "a WebM (Matroska) file");
    let statuses: Vec<_> = harness.app.motion_ui.queue.statuses.values().cloned().collect();
    assert!(statuses.iter().all(|status| matches!(status, super::render::ItemStatus::Done { .. })), "{statuses:?}");
}

// ------------------------------------------------------------------ step 7: send it to Draft

#[test]
fn send_to_draft_puts_a_linked_card_on_the_project_board_and_its_double_click_opens_the_lightbox() {
    let mut harness = animated("send-to-draft");
    let card = harness.id("card");
    let ctx = harness.ctx.clone();
    edit::send_to_draft(&mut harness.app, &ctx, card);
    let project = harness.project;
    let draft = &harness.app.ws.board(project).unwrap().doc;
    let preview = draft.items.iter().find(|item| matches!(&item.kind, ItemKind::FramePreview(preview) if preview.frame == card));
    let preview = preview.expect("a preview card on the Draft board").id;
    assert_eq!(harness.app.motion_ui.lightbox.sent_to, Some(project), "the toast can open the Draft board");
    super::leave(&mut harness.app);
    harness.app.open_board(project);
    crate::canvas::cards::card_act(&mut harness.app, preview);
    assert!(super::lightbox::is_open(&harness.app));
    harness.frame(vec![]);
    harness.press(Key::Escape, Modifiers::NONE);
    assert!(!super::lightbox::is_open(&harness.app), "Esc closes it");
}

#[test]
fn a_frame_preview_of_a_composition_renders_a_loop_of_frames_on_its_worker() {
    let mut harness = animated("preview-loop");
    let card = harness.id("card");
    let ctx = harness.ctx.clone();
    let mut previews = crate::media::frame_preview::FramePreviews::new(fc_core::project::assets_dir(&harness.app.root));
    let key = crate::media::frame_preview::PreviewKey { board: harness.space, frame: card };
    let started = std::time::Instant::now();
    loop {
        previews.begin_frame(harness.app.doc_revision);
        let request = crate::media::frame_preview::PreviewRequest {
            key,
            source: &harness.app.doc,
            display_px: 200.0,
            wants_play: true,
            is_hovered: true,
        };
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let frame = previews.frame(ui.ctx(), &request);
            if let crate::media::frame_preview::PreviewFrame::Ready { size, .. } = frame {
                assert!(size.x > 0.0);
                harness.time_secs = -1.0;
            }
        });
        output.textures_delta.clear();
        if harness.time_secs < 0.0 {
            break;
        }
        assert!(started.elapsed().as_secs() < 30, "the preview never arrived");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

// ------------------------------------------------------------------ data safety

#[test]
fn every_motion_field_round_trips_through_autosave_and_load() {
    let mut harness = animated("round-trip");
    let badge = harness.id("badge");
    let ops = json!([
        { "op": "composition_update", "repeat": "ping_pong", "background": "#FAFAF9", "format": "gif", "scale": 2 },
        { "op": "keys_set", "nodes": ["@badge"], "property": "fill", "keys": [
            { "time_ms": 0, "value": "#FF0000", "easing": "hold" }, { "time_ms": 900, "value": "#00FF00" }] },
        { "op": "keys_set", "nodes": ["@title"], "property": "x", "keys": [
            { "time_ms": 100, "value": -24, "easing": [0.2, 0.8, 0.4, 1.0] }, { "time_ms": 600, "value": 0 }] },
        { "op": "layer_timing_update", "nodes": ["@badge"], "shift_ms": 50, "in_ms": 25, "out_ms": 1900 },
        { "op": "render_queue_add", "format": "png_sequence" }
    ]);
    let apply: fc_core::motion::MotionApply = serde_json::from_value(json!({ "board": harness.space, "ops": ops })).unwrap();
    harness.app.dispatch(Command::Motion(fc_core::motion::MotionCommand::Apply(apply))).unwrap();
    harness.app.save();
    let saved = harness.app.doc.timeline.clone();
    let reopened = FrankApp::new(Some(harness.app.root.clone()));
    let loaded = reopened.ws.board(harness.space).unwrap().doc.timeline.clone();
    assert_eq!(loaded.compositions, saved.compositions, "compositions, layers, keys and easing");
    assert_eq!(loaded.render_queue, saved.render_queue);
    let mut reopened = reopened;
    reopened.open_board(harness.space);
    let more = json!([{ "op": "keys_set", "nodes": ["@button"], "property": "scale", "keys": [{ "time_ms": 0, "value": 0.5 }] }]);
    let apply: fc_core::motion::MotionApply = serde_json::from_value(json!({ "board": harness.space, "ops": more })).unwrap();
    reopened.dispatch(Command::Motion(fc_core::motion::MotionCommand::Apply(apply))).unwrap();
    reopened.save();
    let again = fc_core::project::load(&reopened.root).unwrap().unwrap();
    let timeline = &again.board(harness.space).unwrap().doc.timeline;
    assert_eq!(timeline.render_queue, saved.render_queue, "an edit keeps what was there");
    assert_eq!(timeline.compositions[0].layer(badge), saved.compositions[0].layer(badge));
    assert_eq!(timeline.compositions[0].layers.len(), saved.compositions[0].layers.len() + 1);
}

#[test]
fn a_project_from_a_newer_build_is_refused_and_never_written_over() {
    let dir = std::env::temp_dir().join(format!("fc-motion-test-{}-newer", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let newer = format!("{{\"version\": {}, \"boards\": {{}}, \"projects\": [], \"next_id\": 1}}", fc_core::FILE_VERSION + 1);
    std::fs::write(fc_core::project::workspace_path(&dir), &newer).unwrap();
    let mut app = FrankApp::new(Some(dir.clone()));
    assert!(app.status.contains("newer version of Modde"), "{}", app.status);
    let note = command::ItemCreate {
        board: app.current,
        kind: ItemKind::Note { text: "edit".into() },
        pos: None,
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    app.dispatch(Command::ItemCreate(note)).unwrap();
    app.save();
    assert_eq!(std::fs::read_to_string(fc_core::project::workspace_path(&dir)).unwrap(), newer);
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------ performance: DA1's load

/// DA1's *Customers* screen has 467 nodes. This builds a frame of 467 (9 rows of 51 cards with a label each, so
/// 51 + 459 … close enough: 1 + 52 groups + text), animates every card in, and times frames of the Motion screen
/// while it plays. Run with `cargo test -p fc-app motion_frame_bench -- --ignored --nocapture`.
#[test]
#[ignore]
fn motion_frame_bench() {
    let cards: Vec<serde_json::Value> = (0..233)
        .map(|index| {
            json!({ "type": "frame", "name": format!("Card {index}"), "x": (index % 20) * 70, "y": (index / 20) * 80,
                "width": 64, "height": 72, "fill": "#F4F4F5", "children": [
                { "type": "text", "text": format!("Item {index}"), "font_size": 11, "x": 4, "y": 4 }] })
        })
        .collect();
    let mut harness = Harness::with_children("bench", json!(cards));
    let frame = harness.id("card");
    let ops = json!([{ "op": "composition_update", "duration_ms": 2000 },
        { "op": "animate", "nodes": ["Card/*"], "style": ["fade_in", "slide_in"], "stagger_ms": 5, "duration_ms": 400 }]);
    let apply: fc_core::motion::MotionApply = serde_json::from_value(json!({ "board": harness.space, "ops": ops })).unwrap();
    harness.app.dispatch(Command::Motion(fc_core::motion::MotionCommand::Apply(apply))).unwrap();
    harness.app.commit_history();
    let nodes = super::viewer::inside_frame(&harness.app.doc, frame).len();
    let layers = harness.composition().layers.len();
    harness.app.motion_ui.viewer.fit_requested = true;
    for _ in 0..5 {
        harness.frame(vec![]);
    }
    super::toggle_playback(&mut harness.app);
    let frames = 60;
    let started = std::time::Instant::now();
    let mut pose_ms = 0.0;
    for _ in 0..frames {
        harness.frame(vec![]);
        pose_ms += harness.app.motion_ui.frame_render_ms;
    }
    let total_ms = started.elapsed().as_secs_f32() * 1_000.0 / frames as f32;
    println!("motion bench: {nodes} nodes in the frame, {layers} animated layers");
    println!("  pose per frame {:.2} ms, whole Motion screen per frame {total_ms:.2} ms (dev build, headless)", pose_ms / frames as f32);
}

fn collect_texts(shape: &egui::Shape, texts: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(text) => texts.push(text.galley.text().to_owned()),
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect_texts(shape, texts)),
        _ => {}
    }
}
