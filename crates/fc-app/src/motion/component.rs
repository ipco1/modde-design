//! Animated components in the Motion screen (spec MO16.1; the model is `fc_core::motion::instances`): a main
//! component's composition is edited like any other once its tab is open (the browser lists the board's mains under
//! *Components*), and an instance that plays its main's animation shows it read-only: a component mark by its name
//! in the layer list, a hollow strip with the main's keys in its row's time area, and a section in the properties
//! panel where the instance gets its own start and length. Changing the keys means opening the main.
//!
//! Every check here reads one item and the board's compositions, never the whole board, so it is cheap per visible
//! row and per frame.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Align2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use fc_core::design_tree::NodeRef;
use fc_core::motion::MotionOp;
use fc_core::motion::apply::LayerTimingUpdate;
use fc_core::motion::composition::{Composition, MAX_DURATION_MS};
use fc_core::{Document, Id};

const ROW_HEIGHT: f32 = 28.0;
/// Width of the start and length fields, as the properties panel's other fields.
const FIELD_WIDTH: f32 = 136.0;
const MARK_SIZE: f32 = 12.0;
/// The inherited strip's height inside a layer bar, and its keys' half side (points).
const STRIP_HEIGHT: f32 = 10.0;
const STRIP_KEY_HALF: f32 = 3.5;

/// What an instance in a composition plays: its main, the main's composition, and when and how long it plays.
pub struct Inherited<'a> {
    pub main: Id,
    pub animation: &'a Composition,
    pub start_ms: f32,
    pub duration_ms: f32,
}

/// The animation `node` inherits in `composition`, when it is an instance of an animated main.
pub fn inherited<'a>(doc: &'a Document, composition: &Composition, node: Id) -> Option<Inherited<'a>> {
    let instance = fc_core::components::instance(doc.item(node)?)?;
    if instance.main == composition.frame {
        return None;
    }
    let own = composition.layer(node);
    let animation = doc.timeline.played_by(instance.main, own.and_then(|layer| layer.main_composition))?;
    Some(Inherited {
        main: instance.main,
        animation,
        start_ms: own.map_or(0.0, |layer| layer.offset_ms),
        duration_ms: own.and_then(|layer| layer.component_duration_ms).unwrap_or(animation.duration_ms),
    })
}

/// The board's main components, in layer order: what the browser's *Components* section lists.
pub fn mains(doc: &Document) -> Vec<Id> {
    doc.items.iter().filter(|item| fc_core::components::is_main(item)).map(|item| item.id).collect()
}

/// The component mark left of a layer's name (`center`): the instance plays its main's animation.
pub fn paint_mark(ui: &Ui, center: egui::Pos2, animation_name: &str, node: Id) {
    let rect = Rect::from_center_size(center, Vec2::splat(MARK_SIZE));
    let response = ui.interact(rect, ui.scope_id().with(("component-mark", node)), Sense::hover());
    icons::paint(ui.painter(), rect, Icon::DiamondsFour, theme::accent());
    response.on_hover_text(format!("Plays its main component's \"{animation_name}\" (edit it on the main)"));
}

/// The inherited animation inside a layer's bar: a hollow strip from its start to its end with the main's keys,
/// drawn over the bar and not interactive.
pub fn paint_strip(app: &FrankApp, ui: &Ui, time: Rect, inherited: &Inherited) {
    let timeline = &app.motion_ui.timeline;
    let factor = inherited.duration_ms / inherited.animation.duration_ms.max(f32::EPSILON);
    let start_x = timeline.x_of(inherited.start_ms);
    let end_x = timeline.x_of(inherited.start_ms + inherited.duration_ms);
    let strip = Rect::from_center_size(pos2((start_x + end_x) * 0.5, time.center().y), vec2(end_x - start_x, STRIP_HEIGHT));
    let painter = ui.painter().with_clip_rect(time);
    painter.rect_filled(strip, 2.0, theme::bg_panel());
    painter.rect_stroke(strip, 2.0, Stroke::new(1.0, theme::accent()), egui::StrokeKind::Inside);
    for layer in &inherited.animation.layers {
        for key in layer.tracks.iter().flat_map(|track| &track.keys) {
            let time_ms = inherited.start_ms + (key.time_ms + layer.offset_ms) * factor;
            let center = pos2(timeline.x_of(time_ms), time.center().y);
            let diamond = [
                center + vec2(0.0, -STRIP_KEY_HALF),
                center + vec2(STRIP_KEY_HALF, 0.0),
                center + vec2(0.0, STRIP_KEY_HALF),
                center + vec2(-STRIP_KEY_HALF, 0.0),
            ];
            painter.add(egui::Shape::convex_polygon(diamond.to_vec(), theme::bg_panel(), Stroke::new(1.0, theme::accent())));
        }
    }
}

/// The properties panel's *Component animation* section for a selected instance that plays its main's animation:
/// what it plays, then its own start and length here (MO16.1.1), each one `layer_timing_update` on change. The
/// keys stay on the main.
pub fn instance_section(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, node: Id) {
    let Some(inherited) = inherited(&app.doc, composition, node) else { return };
    let main_name = app.doc.item(inherited.main).map(|item| item.name.clone()).unwrap_or_default();
    let main_duration_ms = inherited.animation.duration_ms;
    let has_own_length = composition.layer(node).is_some_and(|layer| layer.component_duration_ms.is_some());
    let text = format!("Plays \"{}\" of {main_name}. Edit its keys on the main component.", inherited.animation.name);
    let mut start_ms = inherited.start_ms;
    let mut duration_ms = inherited.duration_ms;
    widgets::section_header(ui, "Component animation", None);
    ui.label(egui::RichText::new(text).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
    let is_start_changed = widgets::property_row(ui, "Starts at", |ui| {
        // One frame per point dragged, so the start lands on the frame grid like a dragged bar.
        let frame_ms = 1_000.0 / f64::from(composition.fps);
        let drag = egui::DragValue::new(&mut start_ms).speed(frame_ms).suffix(" ms").max_decimals(0);
        widgets::drag_value(ui, drag, FIELD_WIDTH).changed()
    });
    let is_length_changed = widgets::property_row(ui, "Length", |ui| {
        let drag = egui::DragValue::new(&mut duration_ms).range(1.0..=MAX_DURATION_MS).speed(10.0).suffix(" ms");
        widgets::drag_value(ui, drag, FIELD_WIDTH).changed()
    });
    let reset_label = format!("Use the main's {main_duration_ms:.0} ms");
    let wants_main_length = has_own_length
        && widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, &reset_label)
            .on_hover_text("Play the main component's animation at its own length again")
            .clicked();
    let plays = plays_row(ui, &app.doc, &inherited, node);
    let mut update = LayerTimingUpdate {
        composition: Some(NodeRef::Id(composition.id())),
        nodes: vec![NodeRef::Id(node)],
        ..Default::default()
    };
    if let Some(plays) = plays {
        update.main_composition = Some(plays);
    } else if is_start_changed {
        let shift_ms = composition.grid_snap(start_ms) - inherited.start_ms;
        if shift_ms == 0.0 {
            return;
        }
        update.shift_ms = Some(shift_ms);
    } else if is_length_changed {
        update.component_duration_ms = Some(Some(duration_ms));
    } else if wants_main_length {
        update.component_duration_ms = Some(None);
    } else {
        return;
    }
    super::edit::run(app, vec![MotionOp::LayerTimingUpdate(update)]);
}

/// The *Plays* select of a main with several compositions (MO1.3; a precomposed frame's instance plays its host's
/// namesake): the composition picked, by name, or `None` for the main's default. `None` when nothing changed or
/// the main has one composition.
fn plays_row(ui: &mut Ui, doc: &Document, inherited: &Inherited, node: Id) -> Option<Option<String>> {
    let names: Vec<&str> = doc.timeline.compositions_of(inherited.main).map(|composition| composition.name.as_str()).collect();
    if names.len() < 2 {
        return None;
    }
    let mut current = names.iter().position(|name| *name == inherited.animation.name).unwrap_or(0);
    let options: Vec<widgets::SelectOption<usize>> =
        names.iter().enumerate().map(|(index, name)| widgets::SelectOption { value: index, label: name }).collect();
    let is_changed = widgets::property_row(ui, "Plays", |ui| {
        widgets::select(ui, ("component-plays", node), &mut current, &options, FIELD_WIDTH).changed()
    });
    if !is_changed {
        return None;
    }
    // The main's default is `null`, so the pick follows whichever composition is the default later.
    Some(if current == 0 { None } else { names.get(current).map(|name| (*name).to_owned()) })
}

/// The properties panel's line on a main component's own composition: every instance plays it.
pub fn main_line(ui: &mut Ui, doc: &Document, composition: &Composition) {
    if !doc.item(composition.frame).is_some_and(fc_core::components::is_main) {
        return;
    }
    let count = fc_core::motion::instances::instance_count(doc, composition.frame);
    let text = format!("A component's animation: every instance plays it ({count} on this board), once.");
    ui.label(egui::RichText::new(text).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
}

/// What a click in the browser's *Components* section asks for.
pub enum ComponentAction {
    Open(Id),
    /// "Transition to variant ›" picked one variant: a one-step transition from `main` to `target`.
    Transition { main: Id, target: Id },
}

/// The *Components* section of the browser: each main with its animation's length, or "Animate".
pub fn browser_section(app: &FrankApp, ui: &mut Ui) -> Option<ComponentAction> {
    let mains = mains(&app.doc);
    if mains.is_empty() {
        return None;
    }
    let (label, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    ui.painter().text(pos2(label.left() + 4.0, label.center().y), Align2::LEFT_CENTER, "COMPONENTS", theme::medium(theme::UI_XS), theme::text_secondary());
    let mut action = None;
    for main in mains {
        let Some(item) = app.doc.item(main) else { continue };
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
        let is_open = super::active_frame(app) == Some(main);
        let painter = ui.painter();
        if is_open {
            painter.rect_filled(rect, theme::RADIUS_MD, theme::accent_subtle());
        } else if response.hovered() {
            painter.rect_filled(rect, theme::RADIUS_MD, theme::palette().bg_hover);
        }
        let icon = Rect::from_center_size(pos2(rect.left() + 12.0, rect.center().y), Vec2::splat(theme::ICON_SIZE));
        icons::paint(painter, icon, Icon::DiamondsFour, theme::icon_default());
        let name_rect = Rect::from_min_max(pos2(rect.left() + 26.0, rect.top()), pos2(rect.right() - 64.0, rect.bottom()));
        painter.with_clip_rect(name_rect).text(pos2(name_rect.left(), rect.center().y), Align2::LEFT_CENTER, &item.name, theme::regular(theme::UI_SM), theme::text_primary());
        let badge = match app.doc.timeline.composition(main) {
            Some(composition) => format!("{:.0} ms", composition.duration_ms),
            None => "Animate".to_owned(),
        };
        painter.text(pos2(rect.right() - 4.0, rect.center().y), Align2::RIGHT_CENTER, badge, theme::regular(theme::UI_XS), theme::text_secondary());
        let response = response.on_hover_text("Open this component's animation (every instance plays it)");
        if response.clicked() {
            action = Some(ComponentAction::Open(main));
        }
        response.context_menu(|ui| {
            if let Some(picked) = main_menu(&app.doc, ui, main) {
                action = Some(picked);
                ui.close();
            }
        });
    }
    action
}

/// A main's right-click menu in the browser (pen `EOAAw`, MO16.2): Open, and on a variant "Transition to
/// variant ›", whose rows are the set's other variants by the values that differ ("state = hover").
fn main_menu(doc: &Document, ui: &mut Ui, main: Id) -> Option<ComponentAction> {
    crate::canvas::menu::setup(ui);
    if widgets::menu_row(ui, widgets::MenuRowKind::Default, None, "Open", "Enter").clicked() {
        return Some(ComponentAction::Open(main));
    }
    let targets = super::transition::targets(doc, main);
    if targets.is_empty() {
        return None;
    }
    widgets::menu_separator(ui);
    let from = doc.item(main).map(|item| item.name.clone()).unwrap_or_default();
    let picked = crate::canvas::menu::submenu(ui, "Transition to variant", true, |ui| {
        widgets::menu_header(ui, &format!("From {from}"));
        let length = format!("{:.0} ms", super::transition::NEW_STEP_MS);
        let mut picked = None;
        for (target, label) in &targets {
            if widgets::menu_row(ui, widgets::MenuRowKind::Default, None, label, &length).clicked() {
                picked = Some(ComponentAction::Transition { main, target: *target });
            }
        }
        widgets::menu_separator(ui);
        // The section in the properties panel takes several steps, lengths and easings.
        if widgets::menu_row(ui, widgets::MenuRowKind::Default, None, "Several steps…", "").clicked() {
            picked = Some(ComponentAction::Open(main));
        }
        picked
    });
    picked.flatten()
}
