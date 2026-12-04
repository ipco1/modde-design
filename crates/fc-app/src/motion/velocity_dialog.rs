//! Keyframe Velocity (MO12.3, After Effects' Ctrl+Shift+K): a window to type the speed and influence arriving at and
//! leaving the selected keys. The speeds are in units per second (pixels for a position, a turn's degrees, an
//! opacity's percent), the influences in percent of the segment. OK is one `keys_interpolation_set` with
//! `velocity_in` / `velocity_out` (`edit::keys::set_velocity`).
//!
//! The dialog starts from the first selected key's numbers. A side that has no speed (the first key's in side, a
//! hold, a spring, steps) is greyed out. *Joined* keeps the key's two speeds equal, as After Effects' continuous
//! keys do: typing one speed gives the other.
//!
// ponytail: not checked against the pen kit (no Pencil session in this run): built after the custom easing window
// (`edit::show_custom_easing`): a modal frame, a grid of drag fields, Primary OK and Secondary Cancel.

use super::edit::keys::{self, KeyVelocity};
use super::edit::KeyRef;
use crate::app::FrankApp;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, DragValue, Ui};
use fc_core::motion::velocity::{HandleMode, MIN_INFLUENCE, Velocity};

/// A side's influence when the key has none yet (After Effects' 33.33 %).
const DEFAULT_INFLUENCE: f32 = 100.0 / 3.0;

/// The dialog while it is open.
#[derive(Clone, Debug, PartialEq)]
pub struct VelocityDialog {
    /// The keys it was opened on; OK sets them all to the same numbers.
    pub keys: Vec<KeyRef>,
    pub velocity_in: Velocity,
    pub velocity_out: Velocity,
    /// Whether each side has a speed to edit.
    pub has_in: bool,
    pub has_out: bool,
    /// Keep the two speeds equal.
    pub is_joined: bool,
}

/// Opens the dialog on `keys` (Ctrl+Shift+K, the graph toolbar's Velocity…, the key menu); nothing opens without
/// a number key that has a side with a speed.
pub fn open(app: &mut FrankApp, keys: &[KeyRef]) {
    let Some(composition) = super::composition(app) else { return };
    let Some(first) = keys.iter().find_map(|key| keys::velocity_of(composition, key)) else { return };
    let KeyVelocity { velocity_in, velocity_out, is_broken } = first;
    if velocity_in.is_none() && velocity_out.is_none() {
        return;
    }
    let fallback = Velocity {
        speed: velocity_in.or(velocity_out).map_or(0.0, |velocity| velocity.speed),
        influence: DEFAULT_INFLUENCE,
    };
    app.motion_ui.timeline.graph.velocity_dialog = Some(VelocityDialog {
        keys: keys.to_vec(),
        velocity_in: velocity_in.unwrap_or(fallback),
        velocity_out: velocity_out.unwrap_or(fallback),
        has_in: velocity_in.is_some(),
        has_out: velocity_out.is_some(),
        is_joined: !is_broken,
    });
}

/// Draws the window while one is open; OK applies and closes it.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut dialog) = app.motion_ui.timeline.graph.velocity_dialog.take() else { return };
    let mut is_open = true;
    let mut is_applied = false;
    let mut is_cancelled = false;
    egui::Window::new("Keyframe velocity")
        .collapsible(false)
        .resizable(false)
        .open(&mut is_open)
        .frame(widgets::modal_frame())
        .show(ctx, |ui| {
            fields(ui, &mut dialog);
            ui.horizontal(|ui| {
                if widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "OK").clicked() {
                    is_applied = true;
                }
                if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked() {
                    is_cancelled = true;
                }
            });
        });
    if is_applied {
        let mode = if dialog.is_joined { HandleMode::Joined } else { HandleMode::Broken };
        let (velocity_in, velocity_out) =
            (dialog.has_in.then_some(dialog.velocity_in), dialog.has_out.then_some(dialog.velocity_out));
        keys::set_velocity(app, &dialog.keys, velocity_in, velocity_out, Some(mode));
        return;
    }
    if is_open && !is_cancelled {
        app.motion_ui.timeline.graph.velocity_dialog = Some(dialog);
    }
}

fn fields(ui: &mut Ui, dialog: &mut VelocityDialog) {
    let mut in_changed = false;
    let mut out_changed = false;
    egui::Grid::new("key-velocity").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label("");
        ui.label("Speed (units/s)");
        ui.label("Influence (%)");
        ui.end_row();
        in_changed = side_row(ui, "Incoming", dialog.has_in, &mut dialog.velocity_in);
        ui.end_row();
        out_changed = side_row(ui, "Outgoing", dialog.has_out, &mut dialog.velocity_out);
        ui.end_row();
    });
    // Joined keys keep one speed through the key.
    if dialog.is_joined && dialog.has_in && dialog.has_out {
        if in_changed {
            dialog.velocity_out.speed = dialog.velocity_in.speed;
        } else if out_changed {
            dialog.velocity_in.speed = dialog.velocity_out.speed;
        }
    }
    ui.checkbox(&mut dialog.is_joined, "Joined: both sides keep the same speed");
}

/// One side's two numbers; returns whether the speed changed.
fn side_row(ui: &mut Ui, label: &str, is_available: bool, velocity: &mut Velocity) -> bool {
    ui.label(label);
    let mut is_changed = false;
    ui.add_enabled_ui(is_available, |ui| {
        let speed = ui.add(DragValue::new(&mut velocity.speed).speed(1.0).max_decimals(2));
        is_changed = speed.changed();
        ui.add(DragValue::new(&mut velocity.influence).speed(0.5).range(MIN_INFLUENCE..=100.0).max_decimals(2));
    });
    if !is_available {
        ui.label("n/a");
    }
    is_changed
}
