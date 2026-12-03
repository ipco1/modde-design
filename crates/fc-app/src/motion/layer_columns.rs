//! What the layer list's columns do besides draw (MO8.2): rename a layer from its Name column, pick or cycle its blend
//! Mode (Shift+`-` and Shift+`=`), solo it alone (Alt+click), switch the eye of the selected layers
//! (Ctrl+Alt+Shift+V), and the composition's motion blur switch (MO18.1).
//!
//! Each one sends the command the same action has elsewhere, so an agent does the same with a tool: renaming is
//! `item_update` (`name`), the Mode is Design's `paint_update` (`blend`), the eye is `layers_hide`, the blur switch
//! `composition_update`. Solo is the viewer's own view state (MO8.2: "shows only that layer in the preview"), so it
//! has no tool.

use super::edit;
use crate::app::FrankApp;
use fc_core::Id;
use fc_core::Command;
use fc_core::command::ItemUpdate;
use fc_core::layers::{LayerCommand, LayerHide};
use fc_core::motion::apply::CompositionUpdate;
use fc_core::paint::{self, BlendMode, PaintCommand, PaintUpdate};

/// Starts renaming `node` in its row's Name column (Enter on a selected layer, or the row menu's Rename).
pub fn begin_rename(app: &mut FrankApp, node: Id) {
    let Some(item) = app.doc.item(node) else { return };
    app.motion_ui.timeline.renaming = Some((node, item.name.clone()));
}

/// Enter: renames the first selected layer.
pub fn begin_rename_selected(app: &mut FrankApp) {
    if let Some(node) = edit::selected_nodes(app).first().copied() {
        begin_rename(app, node);
    }
}

/// Ends the rename and, when the name changed, renames the layer in Design (the same node).
pub fn finish_rename(app: &mut FrankApp, node: Id, name: &str) {
    app.motion_ui.timeline.renaming = None;
    let name = name.trim();
    let is_changed = app.doc.item(node).is_some_and(|item| item.name != name);
    if name.is_empty() || !is_changed {
        return;
    }
    let update = ItemUpdate { board: app.current, item: node, name: Some(name.to_owned()), ..Default::default() };
    crate::canvas::emit(app, Command::ItemUpdate(update));
}

/// Sets the blend mode of `nodes` (those whose kind takes one).
pub fn set_blend(app: &mut FrankApp, nodes: &[Id], mode: BlendMode) {
    let board = app.current;
    for &node in nodes {
        let Some(item) = app.doc.item(node) else { continue };
        let current = item.paint.as_ref().map_or(BlendMode::Normal, |paint| paint.blend);
        if !paint::takes_effects(&item.kind) || current == mode {
            continue;
        }
        let update = PaintUpdate { board, item: node, blend: Some(mode), ..Default::default() };
        crate::canvas::emit(app, Command::Paint(PaintCommand::Update(update)));
    }
}

/// The mode `steps` after `mode` in the Mode menu's order, going round (Shift+`=` is one, Shift+`-` minus one).
pub fn blend_after(mode: BlendMode, steps: i32) -> BlendMode {
    let count = BlendMode::ALL.len() as i32;
    let position = BlendMode::ALL.iter().position(|other| *other == mode).unwrap_or(0) as i32;
    BlendMode::ALL[(position + steps).rem_euclid(count) as usize]
}

/// Shift+`=` and Shift+`-`: each selected layer moves to the next or the previous blend mode.
pub fn cycle_blend(app: &mut FrankApp, steps: i32) {
    for node in edit::selected_nodes(app) {
        let Some(item) = app.doc.item(node) else { continue };
        let current = item.paint.as_ref().map_or(BlendMode::Normal, |paint| paint.blend);
        set_blend(app, &[node], blend_after(current, steps));
    }
}

/// Ctrl+Alt+Shift+V: hides the selected layers, or shows them all again when they are all hidden.
pub fn toggle_eye_of_selected(app: &mut FrankApp) {
    let nodes = edit::selected_nodes(app);
    if nodes.is_empty() {
        return;
    }
    let is_any_shown = nodes.iter().any(|node| app.doc.item(*node).is_some_and(|item| !item.is_hidden));
    let hide = LayerHide { board: app.current, items: nodes, is_hidden: is_any_shown };
    crate::canvas::emit(app, Command::Layer(LayerCommand::Hide(hide)));
}

/// Alt+click on a solo switch: `node` is the only soloed layer, or nothing is soloed when it already was.
pub fn solo_alone(app: &mut FrankApp, node: Id) {
    let solo = &mut app.motion_ui.timeline.solo;
    let is_alone = solo.len() == 1 && solo.contains(&node);
    solo.clear();
    if !is_alone {
        solo.insert(node);
    }
}

/// The composition's motion blur switch (the list header's, MO18.1).
pub fn toggle_composition_blur(app: &mut FrankApp) {
    let Some(is_on) = super::composition(app).map(|composition| composition.motion_blur.is_on) else { return };
    let update = CompositionUpdate { has_motion_blur: Some(!is_on), ..Default::default() };
    edit::update_composition(app, update);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blend_mode_cycle_goes_round_both_ways() {
        assert_eq!(blend_after(BlendMode::Normal, 1), BlendMode::Multiply);
        assert_eq!(blend_after(BlendMode::Normal, -1), BlendMode::Luminosity, "back from the first is the last");
        assert_eq!(blend_after(BlendMode::Luminosity, 1), BlendMode::Normal);
    }
}
