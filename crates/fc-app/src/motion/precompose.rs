//! Precompose (MO8.12.2, After Effects' Ctrl+Shift+C): the selected layers become a frame of their own. The layer
//! menu's "Precompose…" and Ctrl+Shift+C open a small dialog for the new frame's name (pen `Motion · MOA8`,
//! section 4); confirming sends `layers_precompose`, the same command as the MCP tool, so it undoes as one step. A
//! refusal (layers in different frames, a grid) stays in the dialog as its hint.

use crate::app::FrankApp;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui;
use fc_core::command::Command;
use fc_core::design_tree::NodeRef;
use fc_core::motion::apply::LayersPrecompose;
use fc_core::motion::{MotionApply, MotionCommand, MotionOp};
use fc_core::Id;

/// Width of the dialog's content (points), the kit's Modal less its padding.
const CONTENT_WIDTH: f32 = 368.0;
/// Name a precomposed frame gets unless the user types another (After Effects says "Pre-comp 1").
const DEFAULT_NAME: &str = "Precomp";
const HINT: &str = "A frame named like this appears in Design and in the browser.";
const EXPLAINER: &str = "The layers move into a new frame with their keys. It gets one composition for each \
                         composition of this frame, with the same names, and an instance takes their place, so the \
                         frame looks the same.";

/// The open dialog: the layers it takes and the new frame's name as typed.
#[derive(Clone, Debug, PartialEq)]
pub struct PrecomposeDialog {
    pub nodes: Vec<Id>,
    pub name: String,
    /// Why the last try was refused, shown as the hint under the field.
    pub refusal: Option<String>,
}

/// Ctrl+Shift+C or the layer menu's "Precompose…": opens the dialog on the selected layers.
pub fn begin(app: &mut FrankApp) {
    let nodes = super::edit::selected_nodes(app);
    if nodes.is_empty() {
        app.status = "Select the layers to precompose first".into();
        return;
    }
    let is_taken = |name: &str| app.doc.items.iter().any(|item| item.name == name);
    let numbered = (2..).map(|number| format!("{DEFAULT_NAME} {number}"));
    let name = std::iter::once(DEFAULT_NAME.to_owned()).chain(numbered).find(|name| !is_taken(name));
    app.motion_ui.precompose = Some(PrecomposeDialog { nodes, name: name.unwrap_or_default(), refusal: None });
}

/// Sends `layers_precompose` for the dialog's layers. The new instance is selected; on a refusal the dialog stays
/// open with the reason.
pub fn confirm(app: &mut FrankApp) {
    let Some(dialog) = app.motion_ui.precompose.clone() else { return };
    let op = LayersPrecompose {
        composition: super::edit::active(app),
        nodes: dialog.nodes.iter().copied().map(NodeRef::Id).collect(),
        name: Some(dialog.name.trim().to_owned()),
    };
    let command = Command::Motion(MotionCommand::Apply(MotionApply {
        board: app.current,
        ops: vec![MotionOp::LayersPrecompose(op)],
    }));
    match app.dispatch(command) {
        Ok(outcome) => {
            app.motion_ui.precompose = None;
            if let Some(instance) = outcome.names.values().next() {
                app.sel.set(*instance);
            }
        }
        Err(error) => {
            if let Some(open) = &mut app.motion_ui.precompose {
                open.refusal = Some(error.0);
            }
        }
    }
}

/// What the user did in the dialog this frame.
enum Choice {
    Confirm,
    Cancel,
}

/// The dialog, while it is open. Enter confirms, Esc and the close button cancel.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(dialog) = app.motion_ui.precompose.as_ref() else { return };
    let count = dialog.nodes.len();
    let title = if count == 1 { "Precompose 1 layer".to_owned() } else { format!("Precompose {count} layers") };
    let mut name = dialog.name.clone();
    let refusal = dialog.refusal.clone();
    let mut choice = None;
    let modal = egui::Modal::new(egui::Id::unique("fc-motion-precompose"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim());
    let shown = modal.show(ctx, |ui| {
        ui.set_width(CONTENT_WIDTH);
        if widgets::modal_title_bar(ui, &title).clicked() {
            choice = Some(Choice::Cancel);
        }
        let label = egui::RichText::new("New frame name").font(theme::medium(theme::UI_XS));
        ui.label(label.color(theme::text_secondary()));
        let field = ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY));
        if !field.has_focus() && !field.lost_focus() {
            field.request_focus();
        }
        let hint_color = if refusal.is_some() { theme::text_primary() } else { theme::text_secondary() };
        let hint = refusal.as_deref().unwrap_or(HINT);
        ui.label(egui::RichText::new(hint).font(theme::regular(theme::UI_XS)).color(hint_color));
        ui.add_space(12.0);
        let explainer = egui::RichText::new(EXPLAINER).font(theme::regular(theme::UI_SM));
        ui.label(explainer.color(theme::text_secondary()));
        let is_named = !name.trim().is_empty();
        widgets::modal_footer(ui, |ui| {
            let confirm = ui.add_enabled_ui(is_named, |ui| {
                widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Precompose")
            });
            if confirm.inner.clicked() {
                choice = Some(Choice::Confirm);
            }
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked() {
                choice = Some(Choice::Cancel);
            }
        });
        if is_named && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            choice = Some(Choice::Confirm);
        }
    });
    if shown.should_close() && choice.is_none() {
        choice = Some(Choice::Cancel);
    }
    if let Some(open) = app.motion_ui.precompose.as_mut() {
        if open.name != name {
            open.refusal = None;
        }
        open.name = name;
    }
    match choice {
        Some(Choice::Confirm) => confirm(app),
        Some(Choice::Cancel) => app.motion_ui.precompose = None,
        None => {}
    }
}
