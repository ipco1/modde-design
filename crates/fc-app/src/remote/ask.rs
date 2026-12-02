//! "Ask before an agent deletes" (Settings › Agent and MCP): an agent's command that deletes items, a board, a link
//! or trash entries waits for the user's answer in a `Settings/Confirm` dialog before it is applied. "Delete" applies
//! it as the agent's; "Cancel", Esc or a click outside refuse it, and the agent is told so. The agent's connection
//! waits meanwhile (up to `fc_core::remote::ASK_TIMEOUT` for an fc-mcp that sends `from`); when it stops waiting,
//! the question goes away and nothing is deleted.
//!
//! One question at a time, the oldest first. Requests from other agents keep flowing meanwhile.

use super::Pending;
use crate::app::FrankApp;
use crate::settings::rows::{self, Confirm, ConfirmAnswer};
use crate::toast::{self, Toast};
use eframe::egui;
use fc_core::remote::{Deletion, Response};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Questions waiting at once; a busy agent's further deletions are refused until the user answers.
// ponytail: an agent deletes one thing per call and waits for the answer, so more than a few never queue.
const MAX_WAITING: usize = 8;
/// How often the frame looks again while a question waits, to notice an agent that stopped waiting.
const CHECK_EVERY: Duration = Duration::from_secs(1);

/// Why a deletion was refused, for the agent.
pub const NOT_ALLOWED: &str = "the user didn't allow this deletion (Settings › Agent and MCP › Ask before an agent \
     deletes); nothing was deleted";
const TOO_MANY: &str = "the user hasn't answered your earlier deletions yet; nothing was deleted";

/// One deletion waiting for the user.
pub(super) struct Waiting {
    pub(super) pending: Pending,
    pub(super) agent: String,
    pub(super) deletion: Deletion,
}

#[derive(Default)]
pub(super) struct Asks {
    waiting: VecDeque<Waiting>,
}

impl Asks {
    /// Queues a deletion, or refuses it at once when too many wait.
    pub(super) fn push(&mut self, waiting: Waiting) {
        if self.waiting.len() >= MAX_WAITING {
            // A connection that hung up only means nobody reads the refusal.
            let _ = waiting.pending.reply.send(Response::err(TOO_MANY));
            return;
        }
        self.waiting.push_back(waiting);
    }
}

/// Shows the oldest question and acts on the answer. Call once per frame.
pub(super) fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(server) = app.remote.as_mut() else { return };
    let Some(front) = server.asks.waiting.front() else { return };
    if Instant::now() >= front.pending.deadline {
        if let Some(gone) = server.asks.waiting.pop_front() {
            let message = format!("{} stopped waiting, so nothing was deleted.", gone.agent);
            toast::push(ctx, Toast::info(message));
        }
        return;
    }
    let (agent, deletion) = (front.agent.clone(), front.deletion);
    ctx.request_repaint_after(CHECK_EVERY);
    let (title, body) = question(app, &agent, deletion);
    let confirm = Confirm { title: &title, body: &body, confirm_label: "Delete", is_danger: true };
    let Some(answer) = rows::confirm(ctx, "fc-agent-delete", &confirm) else { return };
    let Some(waiting) = app.remote.as_mut().and_then(|server| server.asks.waiting.pop_front()) else { return };
    let response = match answer {
        ConfirmAnswer::Confirmed => super::handle(app, ctx, waiting.pending.req, waiting.pending.from.as_ref()),
        ConfirmAnswer::Cancelled => Response::err(NOT_ALLOWED),
    };
    // The agent may have hung up meanwhile; the change (if allowed) is applied and undoable all the same.
    let _ = waiting.pending.reply.send(response);
}

/// The question's title and body, in the user's words: what goes and where.
// ponytail: the pen has no screen for this question; it uses `Settings/Confirm` (danger) with these strings.
fn question(app: &FrankApp, agent: &str, deletion: Deletion) -> (String, String) {
    let board_name = |board| {
        let named = app.ws.board(board).map(|board| format!("“{}”", board.name));
        named.unwrap_or_else(|| "a board".to_owned())
    };
    match deletion {
        Deletion::Items { board, count } => {
            let things = if count == 1 { "an item".to_owned() } else { format!("{count} items") };
            let title = format!("Let {agent} delete {things}?");
            (title, format!("From {}. They go to the trash, and you can undo it.", board_name(board)))
        }
        Deletion::Board { board } => {
            let title = format!("Let {agent} delete the board {}?", board_name(board));
            (title, "The board and everything in it go to the trash, and you can undo it.".to_owned())
        }
        Deletion::Link { board } => {
            let title = format!("Let {agent} delete a link?");
            (title, format!("On {}. You can undo it.", board_name(board)))
        }
        Deletion::FromTrash { count: None } => {
            let title = format!("Let {agent} empty the trash?");
            (title, "Everything in it is deleted for good. This can’t be undone.".to_owned())
        }
        Deletion::FromTrash { count: Some(count) } => {
            let things = if count == 1 { "1 thing".to_owned() } else { format!("{count} things") };
            let title = format!("Let {agent} delete {things} from the trash?");
            (title, "They are deleted for good. This can’t be undone.".to_owned())
        }
    }
}
