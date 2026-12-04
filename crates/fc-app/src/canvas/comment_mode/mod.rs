//! Comment mode: pin threads on the canvas (the comments behaviour spec, K1-K18).
//!
//! A comment thread made with the comment tool is a *pin thread* (`Presentation::Pin`): a pin at a place, with a
//! popover for its messages, never a card. Pins show in every mode of a board (unless hidden with Shift+C); comment
//! mode (C in Design, the balloon button in the toolbar) is the tool that places new ones, and swaps the right panel
//! for the list of the board's threads.
//!
//! - `pins.rs`: the pins, clusters, area outline and dragging a pin.
//! - `placing.rs`: click for a point, drag for an area; the draft pin that exists until its first message is sent.
//! - `hover.rs`: the preview that grows from a pin under the pointer.
//! - `popover.rs`, `message.rs`, `reply.rs`, `mention.rs`: the open thread.
//! - `panel.rs`: the comment-mode list that replaces the right panel.
//!
//! UI-only state lives in [`CommentMode`] (in the canvas's `ViewState`); every change to a thread is a
//! `Command::Comment` through `app.dispatch`, so each action here is also an MCP tool (`comment_*`).

mod hover;
mod look;
pub(crate) mod mention;
mod message;
pub mod panel;
mod pins;
mod placing;
mod popover;
mod reply;

use crate::app::FrankApp;
use crate::tool::Tool;
use eframe::egui::{self, Painter, Rect};
use fc_core::Id;
use placing::Placement;

/// What the open popover is about.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    /// A thread that exists.
    Thread(Id),
    /// A pin that has been placed but has no message yet: no command has run, so abandoning it leaves nothing.
    Draft(Placement),
}

/// The open popover (one at a time).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Open {
    target: Target,
    /// The reply box takes the keyboard on the next frame (a new pin).
    wants_focus: bool,
    /// Messages of the thread already marked read, so a message that arrives while it is open is read too.
    seen_messages: usize,
}

/// Comment mode's state in this window (never saved).
#[derive(Default)]
pub struct CommentMode {
    is_active: bool,
    pins: pins::PinList,
    /// Where the pins and clusters were last frame, so a press on one is the pin's and not a new pin's.
    pin_rects: Vec<Rect>,
    gesture: Option<placing::Press>,
    pin_drag: Option<pins::PinDrag>,
    open: Option<Open>,
    hover: hover::Hover,
    popover: popover::State,
    panel: panel::State,
}

impl CommentMode {
    /// The thread whose popover is open, if it is a real one.
    fn opened_thread(&self) -> Option<Id> {
        match self.open?.target {
            Target::Thread(thread) => Some(thread),
            Target::Draft(_) => None,
        }
    }

    /// What the open popover is about.
    fn open_target(&self) -> Option<Target> {
        self.open.map(|open| open.target)
    }

    /// Opens the popover of `thread`, closing the one that was open. The reply box starts empty.
    pub fn open_thread(&mut self, thread: Id) {
        self.close();
        self.open = Some(Open { target: Target::Thread(thread), wants_focus: false, seen_messages: 0 });
    }

    /// Opens the popover of a new pin with the reply box focused.
    fn open_draft(&mut self, placed: Placement) {
        self.close();
        self.open = Some(Open { target: Target::Draft(placed), wants_focus: true, seen_messages: 0 });
    }

    /// Closes the popover and drops what was typed in it. A draft pin goes with it: it never became a thread.
    pub fn close(&mut self) {
        self.open = None;
        self.popover = popover::State::default();
    }

    /// Whether the thread's popover is open (the tests read it).
    #[cfg(test)]
    pub fn is_open(&self, thread: Id) -> bool {
        self.opened_thread() == Some(thread)
    }

    /// Whether a draft pin is open (the tests read it).
    #[cfg(test)]
    pub fn has_draft(&self) -> bool {
        matches!(self.open_target(), Some(Target::Draft(_)))
    }

    /// Leaves comment mode without touching the tool: a tool was picked, which ends the mode.
    pub(crate) fn deactivate(&mut self) {
        self.is_active = false;
        self.gesture = None;
        self.close();
    }
}

/// Whether comment mode is on for the open board.
pub fn is_active(app: &FrankApp) -> bool {
    app.canvas.view.comment_mode.is_active
}

/// Turns comment mode on: the Select tool, nothing selected, the pins shown, the pointer a pin.
pub fn enter(app: &mut FrankApp) {
    // Picking a tool ends the mode, so the tool is set first.
    app.set_tool(Tool::Select);
    app.sel.clear();
    app.canvas.view.are_comments_hidden = false;
    app.canvas.view.comment_mode.is_active = true;
}

/// Turns comment mode off and gives the right panel back.
pub fn leave(app: &mut FrankApp) {
    app.canvas.view.comment_mode.deactivate();
}

/// C and the toolbar's balloon: on when off, off when on.
pub fn toggle(app: &mut FrankApp) {
    if is_active(app) {
        leave(app);
    } else {
        enter(app);
    }
}

/// Esc in comment mode: first what is in progress (a drag), then the popover, then the mode. Returns whether the
/// key was used, so the canvas's own Esc doesn't also clear the selection.
pub fn escape(app: &mut FrankApp) -> bool {
    let mode = &mut app.canvas.view.comment_mode;
    if mode.gesture.take().is_some() {
        return true;
    }
    if mode.open.is_some() {
        mode.close();
        return true;
    }
    if mode.is_active {
        leave(app);
        return true;
    }
    false
}

/// Shift+C: hides or shows every pin (K16). Hiding closes the popover. The same switch as `view_set comments_hidden`.
pub fn toggle_pins_visible(app: &mut FrankApp) {
    let are_hidden = !app.canvas.view.are_comments_hidden;
    app.canvas.view.are_comments_hidden = are_hidden;
    if are_hidden {
        app.canvas.view.comment_mode.close();
    }
}

/// Opens the popover of a pin thread from outside the canvas (a row of a comments panel): the camera moves to the
/// pin, the pins show, and the popover opens. A thread that isn't on the open board is left alone.
pub fn open_pin_thread(app: &mut FrankApp, thread: Id) {
    let Some(item) = app.doc.item(thread) else { return };
    let tip = item.transform.pos;
    let rect = app.canvas.rect;
    app.canvas.cam.center_on(rect, tip);
    // Opening a board for the first time asks for a fit; the thread wins.
    app.canvas.fit_requested = false;
    app.canvas.view.are_comments_hidden = false;
    app.canvas.view.comment_mode.open_thread(thread);
}

/// The pointer on the canvas while comment mode is on. Called by the canvas in place of the Select tool's handler.
pub fn handle(app: &mut FrankApp, ui: &egui::Ui, rect: Rect) {
    placing::handle(app, ui, rect);
}

/// Draws the pins, the area being dragged, the pin that follows the pointer, the hover preview and the popover.
/// Called every frame by the canvas.
pub fn show(app: &mut FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    pins::show(app, ui, painter, rect);
    if is_active(app) {
        pins::paint_gesture(app, ui, painter, rect);
    }
    hover::show(app, ui.ctx(), rect);
    popover::show(app, ui.ctx(), rect);
}

#[cfg(test)]
mod tests;
