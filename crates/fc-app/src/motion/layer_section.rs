//! The properties panel's Layer section (MO8.9, MO8.10, MO14.3; pen `Props/Layer` in `Motion · MOA10 + MOA11`, its
//! states empty, set and refused): Orient along path, the track matte (source, mode, show the source) and the
//! parent (the pick whip and the parent's dropdown), under Transform, Appearance and Fill.
//!
//! The menus are the layer row's (`timeline/switches.rs`), so a layer the core would refuse is greyed out with its
//! reason. The pick whip here drags onto a row of the timeline (`timeline/rows.rs` finishes the drag); a drop on a
//! row the core refuses sends nothing, and this section shows why under the parent until the next switch change.
//! Every change is one `layer_update` on the selected layers, the parent on this layer only, as the row's whip does.

use super::edit::{self, LayerSwitch};
use super::timeline::rows::TimeDrag;
use super::timeline::switches;
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, SelectOption};
use eframe::egui::{self, CornerRadius, Rect, Sense, Ui, Vec2, vec2};
use fc_core::Id;
use fc_core::design_tree::NodeRef;
use fc_core::motion::apply::MatteInput;
use fc_core::motion::composition::{Composition, Matte, MatteMode};

/// A row's label column, as the panel's other sections (points).
const LABEL_WIDTH: f32 = 64.0;
/// The parent row's value: the source and mode selects together, the whip and the parent's dropdown together.
const ROW_WIDTH: f32 = 152.0;
const GAP: f32 = 4.0;
/// The pick whip's square and its icon (points, pen `Pick whip`).
const WHIP_SIZE: f32 = 24.0;
const WHIP_ICON_SIZE: f32 = 14.0;

/// What a control of the section picked this frame.
struct Picked {
    switch: LayerSwitch,
    /// The parent changes on this layer only; the other switches on every selected layer.
    is_parent: bool,
}

pub fn show(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, node: Id) {
    let layer = composition.layer(node);
    let matte = layer.and_then(|layer| layer.matte);
    let mut picked: Option<Picked> = None;
    let mut is_orienting = layer.is_some_and(|layer| layer.orient_along_path);
    labelled_row(ui, "Orient", |ui| {
        if widgets::switch(ui, &mut is_orienting, "Along path").changed() {
            picked = Some(Picked { switch: LayerSwitch::Orient(is_orienting), is_parent: false });
        }
    });
    let mut has_blur = layer.is_some_and(|layer| layer.has_motion_blur);
    labelled_row(ui, "Blur", |ui| {
        if widgets::switch(ui, &mut has_blur, "Motion blur").changed() {
            picked = Some(Picked { switch: LayerSwitch::MotionBlur(has_blur), is_parent: false });
        }
    });
    labelled_row(ui, "Matte", |ui| {
        if let Some(switch) = matte_selects(app, ui, composition, node, matte) {
            picked = Some(Picked { switch, is_parent: false });
        }
    });
    ui.horizontal(|ui| {
        ui.add_space(LABEL_WIDTH + GAP);
        // The pen's empty state: the checkbox is there, disabled, until the layer has a matte.
        let mut is_shown = matte.is_some_and(|matte| matte.is_source_shown);
        let response = ui.add_enabled_ui(matte.is_some(), |ui| widgets::checkbox(ui, &mut is_shown, "Show the source"));
        if let (true, Some(matte)) = (response.inner.changed(), matte) {
            let switch = matte_switch(Matte { is_source_shown: is_shown, ..matte });
            picked = Some(Picked { switch, is_parent: false });
        }
    });
    labelled_row(ui, "Parent", |ui| {
        pick_whip(app, ui, node);
        let parent = layer.and_then(|layer| layer.parent);
        let label = parent.map_or_else(|| "None".to_owned(), |parent| layer_name(app, parent));
        let width = ROW_WIDTH - WHIP_SIZE - GAP;
        widgets::select_menu(ui, ("props-parent", node), &label, width, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if let Some(switch) = switches::parent_menu(app, ui, composition, node) {
                picked = Some(Picked { switch, is_parent: true });
                ui.close();
            }
        });
    });
    refusal_hint(app, ui, node);
    let Some(picked) = picked else { return };
    let selected = edit::selected_nodes(app);
    let nodes = if picked.is_parent || !selected.contains(&node) { vec![node] } else { selected };
    edit::update_layers(app, &nodes, picked.switch);
}

/// A row with its label on the left, as the panel's other rows.
fn labelled_row(ui: &mut Ui, label: &str, add_contents: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        let text = egui::RichText::new(label).color(theme::text_secondary());
        ui.add_sized(vec2(LABEL_WIDTH, theme::FIELD_HEIGHT), egui::Label::new(text));
        add_contents(ui);
    });
}

/// The matte's source dropdown and its mode select (disabled while there is no matte, as the pen's empty state).
fn matte_selects(
    app: &FrankApp,
    ui: &mut Ui,
    composition: &Composition,
    node: Id,
    matte: Option<Matte>,
) -> Option<LayerSwitch> {
    let mut picked = None;
    let half = (ROW_WIDTH - GAP) * 0.5;
    let source = matte.map_or_else(|| "None".to_owned(), |matte| layer_name(app, matte.source));
    widgets::select_menu(ui, ("props-matte", node), &source, half, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        if let Some(switch) = switches::matte_menu(app, ui, composition, node) {
            picked = Some(switch);
            ui.close();
        }
    });
    let mut mode = matte.map_or(MatteMode::Alpha, |matte| matte.mode);
    let options: Vec<SelectOption<'_, MatteMode>> =
        MatteMode::ALL.iter().map(|mode| SelectOption { value: *mode, label: mode.label() }).collect();
    let response = ui.add_enabled_ui(matte.is_some(), |ui| {
        widgets::select(ui, ("props-matte-mode", node), &mut mode, &options, half)
    });
    if let (true, Some(matte)) = (response.inner.changed(), matte) {
        picked = Some(matte_switch(Matte { mode, ..matte }));
    }
    picked
}

/// The pick whip: dragging it onto a layer's row in the timeline links this layer to it. It shows the accent while
/// dragged and while a refused drop's reason is shown (the pen's refused state).
fn pick_whip(app: &mut FrankApp, ui: &mut Ui, node: Id) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(WHIP_SIZE), Sense::drag());
    let response = response.on_hover_text("Pick whip: drag onto a layer in the timeline to follow it");
    let is_whipping = matches!(&app.motion_ui.timeline.drag, Some(TimeDrag::PickWhip { child, .. }) if *child == node);
    let is_refused = app.motion_ui.timeline.whip_refusal.as_ref().is_some_and(|(child, _)| *child == node);
    let is_accented = is_whipping || is_refused;
    let radius = CornerRadius::same(theme::RADIUS_SM);
    if is_accented {
        ui.painter().rect_filled(rect, radius, theme::accent_subtle());
    } else if response.hovered() {
        ui.painter().rect_filled(rect, radius, theme::bg_hover());
    }
    let color = if is_accented { theme::accent() } else { theme::icon_default() };
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(WHIP_ICON_SIZE));
    icons::paint(ui.painter(), icon_rect, Icon::Spiral, color);
    if response.drag_started() {
        // The rows finish the drag, so they must be on screen.
        app.motion_ui.bottom_tab = super::BottomTab::Timeline;
        app.motion_ui.timeline.whip_refusal = None;
        app.motion_ui.timeline.drag = Some(TimeDrag::PickWhip { child: node, from: rect.center() });
    }
}

/// Why the last pick whip drop of this layer was refused, under the parent row.
fn refusal_hint(app: &FrankApp, ui: &mut Ui, node: Id) {
    let Some((child, reason)) = &app.motion_ui.timeline.whip_refusal else { return };
    if *child != node {
        return;
    }
    ui.horizontal(|ui| {
        ui.add_space(LABEL_WIDTH + GAP);
        let text = egui::RichText::new(reason).font(theme::regular(theme::UI_XS)).color(theme::text_secondary());
        ui.add(egui::Label::new(text).wrap());
    });
}

fn matte_switch(matte: Matte) -> LayerSwitch {
    LayerSwitch::Matte(Some(MatteInput {
        source: NodeRef::Id(matte.source),
        mode: matte.mode,
        is_source_shown: matte.is_source_shown,
    }))
}

fn layer_name(app: &FrankApp, layer: Id) -> String {
    app.doc.item(layer).map_or_else(|| format!("Layer {layer}"), |item| item.name.clone())
}
