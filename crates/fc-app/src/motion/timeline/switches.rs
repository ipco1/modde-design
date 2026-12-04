//! A layer row's switch cells (MO8.2, MO8.9, MO8.10, MO14.3), after the pen frame `Motion · MOA10 + MOA11`
//! (`Timeline/MatteCell`, `Timeline/ParentCell`, `Timeline/OrientSwitch`, menus `Menu/Matte` and `Menu/Parent`):
//!
//! - **Matte:** the source's dropdown (its menu lists the composition's layers, the mode and "Show the matte
//!   source") and two toggles, alpha or luma, and inverted.
//! - **Parent & Link:** the pick whip (drag it onto a row to link, `rows.rs` finishes the drag) and the parent's
//!   dropdown.
//! - **T:** the checkbox that turns the track matte on (the layer above is its source) or off.
//! - **Orient:** the compass switch, orient along path.
//!
//! Every change is one `layer_update` (`edit::update_layers`). A layer the core would refuse (a loop, a layer that
//! holds the row) is greyed out in the menus with why, in the layers' names (`Refusal`, from the core's
//! `refuse_matte` and `refuse_parent`); the properties panel's Layer section uses the same menus.

use super::super::edit::LayerSwitch;
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{self, Align2, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use fc_core::Id;
use fc_core::design_tree::NodeRef;
use fc_core::motion::apply::{MatteInput, refuse_matte, refuse_parent};
use fc_core::motion::composition::{Composition, Matte, MatteMode};
use fc_core::paint::{BlendMode, takes_effects};

/// The cells' widths, as in the pen (points).
pub const MATTE_WIDTH: f32 = 92.0;
pub const PARENT_WIDTH: f32 = 108.0;
/// The Mode cell's width (points).
pub const MODE_WIDTH: f32 = 76.0;
/// A toggle's or the pick whip's square, and the icon in it (points).
const SLOT: f32 = 16.0;
const WHIP_SLOT: f32 = 20.0;
const ICON: f32 = 12.0;
const DROPDOWN_HEIGHT: f32 = 20.0;
/// Layers one menu lists; a frame with more scrolls in the menu, and past this the rest are left out.
// ponytail: 400 rows of a menu are already more than anyone scrolls; a search field comes when a person asks.
const MAX_MENU_LAYERS: usize = 400;
const MENU_MAX_HEIGHT: f32 = 320.0;
const MENU_WIDTH: f32 = 220.0;

/// What a cell asks for this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum CellEvent {
    Switch { node: Id, switch: LayerSwitch },
    /// A switch that changes this layer only, whatever else is selected (T: each layer's source is the one above it).
    Single { node: Id, switch: LayerSwitch },
    /// The Mode cell picked a blend mode for `node` (Design's `paint_update`, not a layer switch).
    Blend { node: Id, mode: BlendMode },
    /// The pick whip of `node` started a drag at `from` (screen).
    BeginWhip { node: Id, from: Pos2 },
}

/// The Matte cell of `node`, its left edge at `left` on the row's centre line `center_y`.
pub fn matte_cell(
    app: &FrankApp,
    ui: &mut Ui,
    composition: &Composition,
    node: Id,
    left: f32,
    center_y: f32,
) -> Vec<CellEvent> {
    let mut events = Vec::new();
    let matte = composition.layer(node).and_then(|layer| layer.matte);
    let toggles_width = 2.0 * SLOT + 4.0;
    let dropdown = Rect::from_min_size(
        pos2(left, center_y - DROPDOWN_HEIGHT * 0.5),
        vec2(MATTE_WIDTH - toggles_width - 2.0, DROPDOWN_HEIGHT),
    );
    let label = match matte {
        Some(matte) => layer_name(app, matte.source),
        None => "None".to_owned(),
    };
    let response = ui.interact(dropdown, ui.scope_id().with(("matte", node)), Sense::click());
    let menu_id = ui.make_persistent_id(("matte-menu", node));
    paint_dropdown(ui, dropdown, &response, &label, matte.is_none(), egui::Popup::is_id_open(ui.ctx(), menu_id));
    let response = response.on_hover_text("Track matte: the layer whose picture shows this one");
    popup(&response, menu_id, |ui| {
        if let Some(switch) = matte_menu(app, ui, composition, node) {
            events.push(CellEvent::Switch { node, switch });
            ui.close();
        }
    });
    let mode_at = pos2(dropdown.right() + 2.0 + SLOT * 0.5, center_y);
    let inverted_at = pos2(mode_at.x + SLOT + 2.0, center_y);
    let Some(matte) = matte else {
        let disabled = theme::icon_disabled();
        let mode_rect = Rect::from_center_size(mode_at, Vec2::splat(ICON));
        icons::paint(ui.painter(), mode_rect, Icon::SelectionBackground, disabled);
        let inverted_rect = Rect::from_center_size(inverted_at, Vec2::splat(ICON));
        icons::paint(ui.painter(), inverted_rect, Icon::SelectionInverse, disabled);
        return events;
    };
    let uses_luma = matte.mode.uses_luma();
    let mode_icon = if uses_luma { Icon::CircleHalf } else { Icon::SelectionBackground };
    let mode_tip = if uses_luma {
        "Luma: by brightness (click for alpha)"
    } else {
        "Alpha: by opacity (click for luma)"
    };
    if toggle(ui, mode_at, mode_icon, uses_luma, mode_tip, ("matte-mode", node)) {
        let mode = mode_of(!uses_luma, matte.mode.is_inverted());
        events.push(CellEvent::Switch { node, switch: matte_switch(matte, mode) });
    }
    let is_inverted = matte.mode.is_inverted();
    let invert_tip = "Inverted: show where the matte is clear";
    if toggle(ui, inverted_at, Icon::SelectionInverse, is_inverted, invert_tip, ("matte-invert", node)) {
        let mode = mode_of(uses_luma, !is_inverted);
        events.push(CellEvent::Switch { node, switch: matte_switch(matte, mode) });
    }
    events
}

/// The T cell of `node` (the kit's checkbox, 12 points, centred at `center`): checked while the layer has a track
/// matte; a click clears it, or, with none, makes the layer above this one its matte (After Effects' way before the
/// Matte menu: the matte sits directly above). The Matte cell picks another source.
pub fn track_cell(app: &FrankApp, ui: &mut Ui, composition: &Composition, node: Id, center: Pos2) -> Option<CellEvent> {
    const BOX: f32 = 12.0;
    let has_matte = composition.layer(node).is_some_and(|layer| layer.matte.is_some());
    let above = layer_above(app, node).filter(|above| matte_refusal(app, composition, node, *above).is_none());
    let hit = Rect::from_center_size(center, Vec2::splat(SLOT + 4.0));
    let response = ui.interact(hit, ui.scope_id().with(("track", node)), Sense::click());
    let tooltip = match (has_matte, above) {
        (true, _) => "Track matte on: click to turn it off".to_owned(),
        (false, Some(above)) => format!("Use {} as this layer's track matte", layer_name(app, above)),
        (false, None) => "Track matte: there is no layer above this one to use as a matte".to_owned(),
    };
    let response = response.on_hover_text(tooltip);
    let painter = ui.painter();
    let rect = Rect::from_center_size(center, Vec2::splat(BOX));
    let radius = CornerRadius::same(theme::RADIUS_XS);
    if has_matte {
        painter.rect_filled(rect, radius, theme::accent());
        icons::paint(painter, rect.shrink(1.0), Icon::Check, theme::icon_on_accent());
    } else {
        let stroke = if response.hovered() && above.is_some() { theme::accent() } else { theme::border_strong() };
        painter.rect_stroke(rect, radius, Stroke::new(1.0, stroke), StrokeKind::Inside);
    }
    if !response.clicked() {
        return None;
    }
    let switch = match (has_matte, above) {
        (true, _) => LayerSwitch::Matte(None),
        (false, Some(source)) => matte_switch(Matte { source, mode: MatteMode::Alpha, is_source_shown: false }, MatteMode::Alpha),
        (false, None) => return None,
    };
    Some(CellEvent::Single { node, switch })
}

/// The layer listed just above `node` among its siblings (the one in front of it in Design), if any.
fn layer_above(app: &FrankApp, node: Id) -> Option<Id> {
    let parent = fc_core::design_tree::tree_parent(app.doc.item(node)?)?;
    let mut above = None;
    // Front first, as the rows list them.
    for item in app.doc.items.iter().rev().filter(|item| fc_core::design_tree::tree_parent(item) == Some(parent)) {
        if item.id == node {
            return above;
        }
        above = Some(item.id);
    }
    None
}

/// The Parent & Link cell of `node`: the pick whip and the parent's dropdown.
pub fn parent_cell(
    app: &FrankApp,
    ui: &mut Ui,
    composition: &Composition,
    node: Id,
    left: f32,
    center_y: f32,
) -> Vec<CellEvent> {
    let mut events = Vec::new();
    let parent = composition.layer(node).and_then(|layer| layer.parent);
    let whip = Rect::from_center_size(pos2(left + WHIP_SLOT * 0.5, center_y), Vec2::splat(WHIP_SLOT));
    let whip_response = ui
        .interact(whip, ui.scope_id().with(("whip", node)), Sense::drag())
        .on_hover_text("Pick whip: drag onto a layer to follow it");
    let is_whipping = whip_response.dragged();
    if whip_response.hovered() || is_whipping {
        let fill = if is_whipping { theme::accent_subtle() } else { theme::bg_hover() };
        ui.painter().rect_filled(whip, CornerRadius::same(theme::RADIUS_SM), fill);
    }
    let whip_color = if is_whipping { theme::accent() } else { theme::icon_default() };
    let whip_icon = Rect::from_center_size(whip.center(), Vec2::splat(ICON + 2.0));
    icons::paint(ui.painter(), whip_icon, Icon::Spiral, whip_color);
    if whip_response.drag_started() {
        events.push(CellEvent::BeginWhip { node, from: whip.center() });
    }
    let dropdown = Rect::from_min_max(
        pos2(whip.right() + 4.0, center_y - DROPDOWN_HEIGHT * 0.5),
        pos2(left + PARENT_WIDTH, center_y + DROPDOWN_HEIGHT * 0.5),
    );
    let label = parent.map_or_else(|| "None".to_owned(), |parent| layer_name(app, parent));
    let response = ui.interact(dropdown, ui.scope_id().with(("parent", node)), Sense::click());
    let menu_id = ui.make_persistent_id(("parent-menu", node));
    paint_dropdown(ui, dropdown, &response, &label, parent.is_none(), egui::Popup::is_id_open(ui.ctx(), menu_id));
    let response = response.on_hover_text("Parent & Link: the layer whose move, turn and scale this one follows");
    popup(&response, menu_id, |ui| {
        if let Some(switch) = parent_menu(app, ui, composition, node) {
            events.push(CellEvent::Switch { node, switch });
            ui.close();
        }
    });
    events
}

/// The Orient switch of `node` (a compass), centred at `center`.
pub fn orient_switch(ui: &mut Ui, composition: &Composition, node: Id, center: Pos2) -> Option<CellEvent> {
    let is_on = composition.layer(node).is_some_and(|layer| layer.orient_along_path);
    let tip = "Orient along path: the layer turns to face where its motion path heads";
    let is_clicked = toggle(ui, center, Icon::Compass, is_on, tip, ("orient", node));
    is_clicked.then_some(CellEvent::Switch { node, switch: LayerSwitch::Orient(!is_on) })
}

/// The motion blur switch of `node` (a wind icon), centred at `center`: on, the layer is blurred when the
/// composition's switch (the header's) is on too.
pub fn blur_switch(ui: &mut Ui, composition: &Composition, node: Id, center: Pos2) -> Option<CellEvent> {
    let is_on = composition.layer(node).is_some_and(|layer| layer.has_motion_blur);
    let tip = if composition.motion_blur.is_on {
        "Motion blur: draw this layer smeared along its motion"
    } else {
        "Motion blur: draw this layer smeared along its motion (the composition's switch is off)"
    };
    let is_clicked = toggle(ui, center, Icon::Wind, is_on, tip, ("blur", node));
    is_clicked.then_some(CellEvent::Switch { node, switch: LayerSwitch::MotionBlur(!is_on) })
}

/// The Preserve transparency switch of `node` (MO8.8), centred at `center`: on, the layer is drawn only where the
/// layers below it are.
pub fn preserve_switch(ui: &mut Ui, composition: &Composition, node: Id, center: Pos2) -> Option<CellEvent> {
    let is_on = composition.layer(node).is_some_and(|layer| layer.preserve_transparency);
    let tip = "Preserve transparency: draw this layer only where the layers below it are";
    let is_clicked = toggle(ui, center, Icon::Intersect, is_on, tip, ("preserve", node));
    is_clicked.then_some(CellEvent::Switch { node, switch: LayerSwitch::PreserveTransparency(!is_on) })
}

/// The Mode cell of `node`: its blend mode as a dropdown over Design's modes (a layer that takes none shows a dash).
pub fn mode_cell(app: &FrankApp, ui: &mut Ui, node: Id, left: f32, center_y: f32) -> Option<CellEvent> {
    let item = app.doc.item(node)?;
    let current = item.paint.as_ref().map_or(BlendMode::Normal, |paint| paint.blend);
    let is_enabled = takes_effects(&item.kind);
    let dropdown = Rect::from_min_size(pos2(left, center_y - DROPDOWN_HEIGHT * 0.5), vec2(MODE_WIDTH - 4.0, DROPDOWN_HEIGHT));
    let label = if is_enabled { blend_label(current) } else { "–".to_owned() };
    let response = ui.interact(dropdown, ui.scope_id().with(("mode", node)), Sense::click());
    let menu_id = ui.make_persistent_id(("mode-menu", node));
    let is_open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    paint_dropdown(ui, dropdown, &response, &label, !is_enabled || current.is_normal(), is_open);
    let mode_tooltip = format!(
        "Mode: how the layer mixes with what is under it ({} next, {} previous)",
        crate::shortcuts::hint("motion.next_blend_mode"),
        crate::shortcuts::hint("motion.previous_blend_mode")
    );
    let response = response.on_hover_text(mode_tooltip);
    let mut picked = None;
    if is_enabled {
        popup(&response, menu_id, |ui| {
            widgets::menu_header(ui, "Mode");
            egui::ScrollArea::vertical().id_salt(("modes", node)).max_height(MENU_MAX_HEIGHT).show(ui, |ui| {
                for mode in BlendMode::ALL {
                    let kind = if mode == current { MenuRowKind::Checked } else { MenuRowKind::Default };
                    if widgets::menu_row(ui, kind, None, &blend_label(mode), "").clicked() {
                        picked = Some(mode);
                        ui.close();
                    }
                }
            });
        });
    }
    picked.map(|mode| CellEvent::Blend { node, mode })
}

/// A blend mode as the list names it: the CSS name with spaces and a capital ("Color dodge").
fn blend_label(mode: BlendMode) -> String {
    let words = mode.css_name().replace('-', " ");
    let mut characters = words.chars();
    characters.next().map(|first| first.to_uppercase().chain(characters).collect()).unwrap_or_default()
}

/// The matte menu (`Menu/Matte`): the source (None or a layer of the composition), then the mode and whether the
/// source is drawn too. Returns what was picked.
pub fn matte_menu(app: &FrankApp, ui: &mut Ui, composition: &Composition, node: Id) -> Option<LayerSwitch> {
    let current = composition.layer(node).and_then(|layer| layer.matte);
    let mut picked = None;
    widgets::menu_header(ui, "Matte source");
    let kind = if current.is_none() { MenuRowKind::Checked } else { MenuRowKind::Default };
    if widgets::menu_row(ui, kind, None, "None", "").clicked() {
        picked = Some(LayerSwitch::Matte(None));
    }
    egui::ScrollArea::vertical().id_salt(("matte-sources", node)).max_height(MENU_MAX_HEIGHT).show(ui, |ui| {
        for candidate in candidates(app, composition, node) {
            let refusal = matte_refusal(app, composition, node, candidate);
            let is_current = current.is_some_and(|matte| matte.source == candidate);
            let mode = current.map_or(MatteMode::Alpha, |matte| matte.mode);
            let is_source_shown = current.is_some_and(|matte| matte.is_source_shown);
            let matte = Matte { source: candidate, mode, is_source_shown };
            if layer_row(app, ui, candidate, is_current, refusal.as_ref()) {
                picked = Some(matte_switch(matte, mode));
            }
        }
    });
    let Some(current) = current else { return picked };
    widgets::menu_separator(ui);
    widgets::menu_header(ui, "Mode");
    for mode in MatteMode::ALL {
        let kind = if current.mode == mode { MenuRowKind::Checked } else { MenuRowKind::Default };
        if widgets::menu_row(ui, kind, None, mode.label(), "").clicked() {
            picked = Some(matte_switch(current, mode));
        }
    }
    widgets::menu_separator(ui);
    let kind = if current.is_source_shown { MenuRowKind::Checked } else { MenuRowKind::Default };
    if widgets::menu_row(ui, kind, None, "Show the matte source", "").clicked() {
        let shown = Matte { is_source_shown: !current.is_source_shown, ..current };
        picked = Some(matte_switch(shown, current.mode));
    }
    picked
}

/// The parent menu (`Menu/Parent`): None or a layer of the composition. Returns what was picked.
pub fn parent_menu(app: &FrankApp, ui: &mut Ui, composition: &Composition, node: Id) -> Option<LayerSwitch> {
    let current = composition.layer(node).and_then(|layer| layer.parent);
    let mut picked = None;
    widgets::menu_header(ui, "Parent & Link");
    let kind = if current.is_none() { MenuRowKind::Checked } else { MenuRowKind::Default };
    if widgets::menu_row(ui, kind, None, "None", "").clicked() {
        picked = Some(LayerSwitch::Parent(None));
    }
    egui::ScrollArea::vertical().id_salt(("parents", node)).max_height(MENU_MAX_HEIGHT).show(ui, |ui| {
        for candidate in candidates(app, composition, node) {
            let refusal = parent_refusal(app, composition, node, candidate);
            if layer_row(app, ui, candidate, current == Some(candidate), refusal.as_ref()) {
                picked = Some(LayerSwitch::Parent(Some(candidate)));
            }
        }
    });
    picked
}

/// Why a layer can't be picked, in the layers' names: a short note for its menu row (pen: "Ghost (follows this
/// layer)") and a sentence for its tooltip and the pick whip's refused drop. The core decides (`refuse_matte`,
/// `refuse_parent`, whose messages name ids); this only words it.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub note: &'static str,
    pub sentence: String,
}

/// Why `node` can't follow `parent`, if it can't.
pub fn parent_refusal(app: &FrankApp, composition: &Composition, node: Id, parent: Id) -> Option<Refusal> {
    refuse_parent(&app.doc, composition, node, parent).err()?;
    let (child_name, parent_name) = (layer_name(app, node), layer_name(app, parent));
    if fc_core::design_tree::subtree(&app.doc, node).contains(&parent) {
        let sentence = format!("{parent_name} is inside {child_name}; a layer can't follow what it holds.");
        return Some(Refusal { note: "inside this layer", sentence });
    }
    let sentence = format!("{parent_name} already follows {child_name}; parents can't make a loop.");
    Some(Refusal { note: "follows this layer", sentence })
}

/// Why `source` can't be the matte of `node`, if it can't.
pub fn matte_refusal(app: &FrankApp, composition: &Composition, node: Id, source: Id) -> Option<Refusal> {
    refuse_matte(&app.doc, composition, node, source).err()?;
    let (node_name, source_name) = (layer_name(app, node), layer_name(app, source));
    if fc_core::design_tree::subtree(&app.doc, node).contains(&source) {
        let sentence = format!("{source_name} is inside {node_name}; a matte can't be part of what it mattes.");
        return Some(Refusal { note: "inside this layer", sentence });
    }
    if fc_core::design_tree::subtree(&app.doc, source).contains(&node) {
        let sentence = format!("{source_name} holds {node_name}; a matte can't matte what it holds.");
        return Some(Refusal { note: "holds this layer", sentence });
    }
    let sentence = format!("{source_name} is already matted by {node_name}; mattes can't make a loop.");
    Some(Refusal { note: "matted by this layer", sentence })
}

/// The composition's layers a menu offers for `node`: every node inside the frame, the frame first, but `node`.
fn candidates(app: &FrankApp, composition: &Composition, node: Id) -> Vec<Id> {
    fc_core::design_tree::subtree(&app.doc, composition.frame)
        .into_iter()
        .filter(|candidate| *candidate != node)
        .take(MAX_MENU_LAYERS)
        .collect()
}

/// One layer's menu row, greyed out with the refusal's note after its name and its sentence as the tooltip;
/// whether it was clicked.
fn layer_row(app: &FrankApp, ui: &mut Ui, layer: Id, is_current: bool, refusal: Option<&Refusal>) -> bool {
    let name = match refusal {
        Some(refusal) => format!("{} ({})", layer_name(app, layer), refusal.note),
        None => layer_name(app, layer),
    };
    let kind = if is_current { MenuRowKind::Checked } else { MenuRowKind::Default };
    let row = ui.add_enabled_ui(refusal.is_none(), |ui| widgets::menu_row(ui, kind, None, &name, "")).inner;
    match refusal {
        Some(refusal) => {
            row.on_disabled_hover_text(&refusal.sentence);
            false
        }
        None => row.clicked(),
    }
}

fn layer_name(app: &FrankApp, layer: Id) -> String {
    app.doc.item(layer).map_or_else(|| format!("Layer {layer}"), |item| item.name.clone())
}

fn matte_switch(matte: Matte, mode: MatteMode) -> LayerSwitch {
    LayerSwitch::Matte(Some(MatteInput {
        source: NodeRef::Id(matte.source),
        mode,
        is_source_shown: matte.is_source_shown,
    }))
}

fn mode_of(uses_luma: bool, is_inverted: bool) -> MatteMode {
    match (uses_luma, is_inverted) {
        (false, false) => MatteMode::Alpha,
        (false, true) => MatteMode::AlphaInverted,
        (true, false) => MatteMode::Luma,
        (true, true) => MatteMode::LumaInverted,
    }
}

/// A switch square with its icon, accent while on; whether it was clicked.
fn toggle(ui: &mut Ui, center: Pos2, icon: Icon, is_on: bool, tooltip: &str, salt: (&str, Id)) -> bool {
    let rect = Rect::from_center_size(center, Vec2::splat(SLOT));
    let response = ui.interact(rect, ui.scope_id().with(salt), Sense::click()).on_hover_text(tooltip);
    let radius = CornerRadius::same(theme::RADIUS_SM);
    if is_on {
        ui.painter().rect_filled(rect, radius, theme::accent_subtle());
    } else if response.hovered() {
        ui.painter().rect_filled(rect, radius, theme::bg_hover());
    }
    let color = if is_on { theme::accent() } else { theme::icon_secondary() };
    icons::paint(ui.painter(), Rect::from_center_size(center, Vec2::splat(ICON)), icon, color);
    response.clicked()
}

/// A cell's dropdown: its value and a caret, a hover fill, an accent border while its menu is open.
fn paint_dropdown(ui: &Ui, rect: Rect, response: &egui::Response, label: &str, is_empty: bool, is_open: bool) {
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_SM);
    if response.hovered() || is_open {
        painter.rect_filled(rect, radius, theme::bg_hover());
    }
    if is_open {
        painter.rect_stroke(rect, radius, Stroke::new(1.0, theme::accent()), StrokeKind::Inside);
    }
    let color = if is_empty { theme::text_secondary() } else { theme::text_primary() };
    let text_rect = Rect::from_min_max(rect.min + vec2(4.0, 0.0), pos2(rect.right() - 14.0, rect.bottom()));
    painter
        .with_clip_rect(text_rect)
        .text(pos2(text_rect.left(), rect.center().y), Align2::LEFT_CENTER, label, theme::regular(theme::UI_XS), color);
    let caret = Rect::from_center_size(pos2(rect.right() - 7.0, rect.center().y), Vec2::splat(10.0));
    icons::paint(painter, caret, Icon::CaretDown, theme::icon_secondary());
}

/// The menu a cell's dropdown opens on click (always dark, `widgets::menu_frame`).
fn popup(response: &egui::Response, id: egui::Id, add_contents: impl FnOnce(&mut Ui)) {
    egui::Popup::menu(response)
        .id(id)
        .frame(widgets::menu_frame())
        .width(MENU_WIDTH)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(MENU_WIDTH - 8.0);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            add_contents(ui);
        });
}
