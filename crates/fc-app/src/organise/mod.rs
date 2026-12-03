//! Organising a project (DR7): project labels (picker, manager, filter), reactions, the Unsorted tray panel and
//! favourites. Every change is a `Command` (`Command::Label`, `Tray`, `Reaction`, `Favourite`), the same ones the
//! MCP tools send.
//!
//! - `labels.rs`: the label picker in the item menu, the label manager window, the label filter.
//! - `badges.rs`: label pills and reaction chips on cards, and the filter's highlight on the canvas.
//! - `tray.rs`: the Unsorted tray island at the canvas's bottom-left, dragging entries onto the canvas.
//! - `favourites.rs`: the sidebar's Favourites section and the "Add to favourites" entries.
//!
//! Widgets that can't reach the app (the project tree's context menu) queue their command with [`queue`];
//! [`show`] dispatches the queue once per frame.

pub mod badges;
pub mod favourites;
pub mod labels;
pub mod tray;

use crate::app::FrankApp;
use crate::richtext::emoji::PickerState;
use eframe::egui;
use fc_core::command::Command;
use fc_core::ids::LabelId;
use std::ops::ControlFlow;

/// Key of the queued commands in egui's temporary data.
const QUEUE_KEY: &str = "fc-organise-queue";

#[derive(Default)]
pub struct OrganiseState {
    /// The label the canvas highlights (DR7.4.6). `None` = no filter.
    pub filter: Option<LabelId>,
    /// Is the label manager window open.
    pub is_manager_open: bool,
    /// Is the tray island showing its list.
    pub is_tray_open: bool,
    /// What is typed in the label picker (find or create).
    pub label_query: String,
    /// What is typed in the reaction picker's search.
    pub emoji_query: String,
    pub emoji_picker: PickerState,
    /// The label manager's name fields while they are edited.
    pub(crate) manager: labels::ManagerState,
    /// Label usage and filter matches, worked out once per change.
    pub(crate) cache: labels::LabelCache,
    pub(crate) favourites: favourites::FavouritesState,
}

/// Queues a command for [`show`] to dispatch (for widgets drawn without the app).
pub fn queue(ctx: &egui::Context, command: Command) {
    let key = egui::Id::unique(QUEUE_KEY);
    ctx.data_mut(|data| data.get_temp_mut_or_default::<Vec<Command>>(key).push(command));
}

/// Dispatches the queued commands and draws the label manager.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let key = egui::Id::unique(QUEUE_KEY);
    let queued = ctx.data_mut(|data| data.remove_temp::<Vec<Command>>(key)).unwrap_or_default();
    for command in queued {
        // A refusal shows in the status line (`FrankApp::dispatch`), so the result needs no handling here.
        let _ = app.dispatch(command);
    }
    labels::manager_window(app, ctx);
}

/// The item menu's organisation entries for the selection: Labels ▸, React ▸, Send to Unsorted tray, and Add to
/// / Remove from favourites.
pub fn menu_section(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    crate::canvas::menu::divider(ui);
    labels::menu(app, ui);
    badges::react_menu(app, ui);
    tray::send_entry(app, ui);
    favourites::menu_entry(app, ui);
    ControlFlow::Continue(())
}

#[cfg(test)]
mod tests;
