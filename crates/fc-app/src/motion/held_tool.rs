//! The tool-key rule (MO2.1, After Effects): holding a tool's letter makes the tool active only while the key is
//! down, and on release the tool before comes back; pressing and letting go quickly leaves it active.
//!
//! Which key picked a tool isn't read from the key bindings (the shortcut already took the press, and a user may
//! have given the tool other keys). The viewer watches the tool each frame instead: when it changes while exactly
//! one key is down and no modifier is, that key is the tool's. So the rule follows any rebinding, and a click on
//! the toolbar, which has no key, never hands a tool back.

use super::MotionTool;
use super::viewer::CreateTool;
use crate::app::FrankApp;
use eframe::egui::{self, Key};

// ponytail: After Effects' hold time isn't documented; a third of a second separates a tap from a hold. Tune it
// after a person has tried it.

/// How long a key must be down before letting go hands the previous tool back (seconds).
const HOLD_SECS: f64 = 0.35;

/// The tool and the create tool that are active together (the toolbar shows one of them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolChoice {
    pub tool: MotionTool,
    pub create: CreateTool,
}

#[derive(Clone, Copy, Debug)]
struct Hold {
    key: Key,
    since_secs: f64,
    /// What was active before the key.
    previous: ToolChoice,
    /// What the key made active.
    held: ToolChoice,
}

/// What the viewer remembers between frames.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeldTool {
    settled: Option<ToolChoice>,
    hold: Option<Hold>,
}

/// One frame of the rule: `choice` is what is active now, `down` the only key held (no modifier), `now_secs` the
/// clock. Returns the tool to go back to when a held key was let go.
pub fn step(state: &mut HeldTool, choice: ToolChoice, down: Option<Key>, now_secs: f64) -> Option<ToolChoice> {
    let Some(settled) = state.settled else {
        state.settled = Some(choice);
        return None;
    };
    let mut can_start_hold = true;
    if let Some(hold) = state.hold {
        if choice != hold.held {
            // Something else picked a tool while the key was down: the key no longer owns it.
            state.hold = None;
            can_start_hold = false;
        } else if down != Some(hold.key) {
            state.hold = None;
            if now_secs - hold.since_secs >= HOLD_SECS {
                state.settled = Some(hold.previous);
                return Some(hold.previous);
            }
        }
    }
    if choice != settled {
        if let (Some(key), None, true) = (down, state.hold, can_start_hold) {
            state.hold = Some(Hold { key, since_secs: now_secs, previous: settled, held: choice });
        }
        state.settled = Some(choice);
    }
    None
}

/// The only key held down with no modifier, if there is one.
fn sole_key(input: &egui::InputState) -> Option<Key> {
    if input.modifiers.any() {
        return None;
    }
    let mut keys = input.keys_down.iter();
    match (keys.next(), keys.next()) {
        (Some(key), None) => Some(*key),
        _ => None,
    }
}

/// Runs the rule for the viewer's tool this frame.
pub fn update(app: &mut FrankApp, ctx: &egui::Context) {
    let (down, now_secs) = ctx.input(|input| (sole_key(input), input.time));
    let choice = ToolChoice { tool: app.motion_ui.tool, create: app.motion_ui.viewer.create_tool };
    let Some(back) = step(&mut app.motion_ui.viewer.held_tool, choice, down, now_secs) else { return };
    app.motion_ui.tool = back.tool;
    app.motion_ui.viewer.create_tool = back.create;
}

#[cfg(test)]
mod tests {
    use super::*;

    const SELECT: ToolChoice = ToolChoice { tool: MotionTool::Select, create: CreateTool::None };
    const HAND: ToolChoice = ToolChoice { tool: MotionTool::Hand, create: CreateTool::None };
    const ANCHOR: ToolChoice = ToolChoice { tool: MotionTool::Anchor, create: CreateTool::None };

    #[test]
    fn a_held_key_hands_the_previous_tool_back_on_release() {
        let mut state = HeldTool::default();
        assert_eq!(step(&mut state, SELECT, None, 0.0), None);
        // H goes down and picks the Hand.
        assert_eq!(step(&mut state, HAND, Some(Key::H), 1.0), None);
        assert_eq!(step(&mut state, HAND, Some(Key::H), 1.2), None);
        // Held for longer than a tap: letting go returns to the Selection.
        assert_eq!(step(&mut state, HAND, None, 1.5), Some(SELECT));
        assert_eq!(step(&mut state, SELECT, None, 1.6), None);
    }

    #[test]
    fn a_quick_press_leaves_the_tool_active() {
        let mut state = HeldTool::default();
        step(&mut state, SELECT, None, 0.0);
        step(&mut state, ANCHOR, Some(Key::Y), 1.0);
        assert_eq!(step(&mut state, ANCHOR, None, 1.1), None, "released within a tap");
        assert_eq!(step(&mut state, ANCHOR, None, 3.0), None);
    }

    #[test]
    fn a_tool_picked_without_a_key_or_by_the_toolbar_while_a_key_is_down_is_never_handed_back() {
        let mut state = HeldTool::default();
        step(&mut state, SELECT, None, 0.0);
        assert_eq!(step(&mut state, HAND, None, 1.0), None, "a toolbar click has no key");
        assert_eq!(step(&mut state, HAND, None, 3.0), None);
        // A key picks the Anchor, then the toolbar picks the Selection while it is still down.
        step(&mut state, ANCHOR, Some(Key::Y), 4.0);
        step(&mut state, SELECT, Some(Key::Y), 4.5);
        assert_eq!(step(&mut state, SELECT, None, 6.0), None);
    }

    #[test]
    fn the_previous_tool_is_the_one_before_the_key_even_after_several_picks() {
        let mut state = HeldTool::default();
        step(&mut state, SELECT, None, 0.0);
        step(&mut state, HAND, Some(Key::H), 1.0);
        step(&mut state, HAND, None, 1.1);
        // Anchor, held: back to the Hand, not the Selection.
        step(&mut state, ANCHOR, Some(Key::Y), 2.0);
        assert_eq!(step(&mut state, ANCHOR, None, 2.6), Some(HAND));
    }
}
