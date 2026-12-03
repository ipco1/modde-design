//! The `I` key (Figma's and Pen's eyedropper): pick a pixel of the window and give its colour to the selected
//! layers, a fill for shapes and frames and the text colour for texts and icons. One `design_apply` update per layer,
//! all in one undo step.
//!
//! The pick itself is `swatch_font::eyedropper`, the same layer the picker's eyedropper button uses.

use crate::app::FrankApp;
use crate::canvas;
use crate::swatch_font::eyedropper;
use eframe::egui::{self, Id};
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::spec::ColorValue;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use fc_core::variables::ColorField;
use fc_core::{Command, Item, ItemKind, Rgba};

/// View state of a pick started by the `I` key (`DesignState::sample`).
#[derive(Default)]
pub struct SampleState {
    /// The key was pressed; the next frame starts the pick, because a key binding has no egui context.
    is_requested: bool,
    /// A pick is running or its colour is about to be taken.
    is_picking: bool,
}

fn owner() -> Id {
    Id::unique("fc-design-sample-key")
}

/// The `I` key: asks for a pick when something that takes a colour is selected.
pub fn request(app: &mut FrankApp) {
    if !super::super::is_design_board(app) || targets(app).is_empty() {
        return;
    }
    app.design_ui.sample.is_requested = true;
}

/// Starts a requested pick, and applies the colour once it arrives. Called every frame from the Design layer.
pub fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    let state = &mut app.design_ui.sample;
    if state.is_requested {
        state.is_requested = false;
        state.is_picking = true;
        eyedropper::start_for(ctx, owner());
        return;
    }
    if !state.is_picking {
        return;
    }
    if let Some(color) = eyedropper::take(ctx, owner()) {
        state.is_picking = false;
        apply(app, color);
    } else if !eyedropper::is_picking(ctx) {
        // Escape or a right-click ended the pick without a colour.
        state.is_picking = false;
    }
}

/// The selected layers that take a colour and aren't locked, each with the field the colour goes to.
fn targets(app: &FrankApp) -> Vec<(fc_core::Id, ColorField)> {
    app.sel
        .items
        .iter()
        .filter_map(|id| app.doc.item(*id))
        .filter(|item| !item.is_locked)
        .filter_map(|item| field_of(item).map(|field| (item.id, field)))
        .collect()
}

/// Which colour of `item` an eyedropper pick sets, `None` for a layer with no colour of its own.
fn field_of(item: &Item) -> Option<ColorField> {
    match &item.kind {
        ItemKind::Text { .. } | ItemKind::Icon(_) => Some(ColorField::Color),
        ItemKind::Frame(_) | ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Polygon(_) => Some(ColorField::Fill),
        ItemKind::Path { closed: true, .. } => Some(ColorField::Fill),
        _ => None,
    }
}

fn apply(app: &mut FrankApp, color: Rgba) {
    let ops: Vec<DesignOp> = targets(app)
        .into_iter()
        .map(|(id, field)| {
            let value = Some(ColorValue::Rgba(color.0));
            let mut props = NodeProps::default();
            match field {
                ColorField::Fill => props.fill = value,
                ColorField::Stroke => props.stroke = value,
                ColorField::Color => props.color = value,
            }
            DesignOp::Update(UpdateOp { node: NodeRef::Id(id), props })
        })
        .collect();
    if ops.is_empty() {
        return;
    }
    let apply = DesignApply { board: app.current, ops };
    canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
}

#[cfg(test)]
mod tests;
