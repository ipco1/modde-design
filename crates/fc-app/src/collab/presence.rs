//! Presence (collab-server.md §9): where each member is, drawn on the canvas, and where this person is, sent.
//!
//! - **Sent** at most every [`PRESENCE_INTERVAL`] and only when something changed (plus a heartbeat so a still
//!   pointer isn't taken for gone): the board, the pointer in world units, the selection, what the canvas shows, and
//!   what is going on (typing in a card, or an agent working: then the cursor is the agent's, as one device sends
//!   one presence). The server relays it and never stores it.
//! - **Drawn** over the cards like the agent cursor: an arrow in the person's colour with their name; an agent as
//!   the kit's `Cursor/agent`, "<name>'s agent (<client>)". Costs nothing when nobody else is in the room.
// ponytail: selections and viewports of others (follow mode, selection outlines) arrive and are kept but not drawn.

use super::shared::lock;
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align2, Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use fc_core::math::V2;
use fc_sync::protocol::{Activity, MAX_PRESENCE_SELECTION, Presence, Viewport};
use std::time::{Duration, Instant};

/// The most often a presence message goes out: 20 a second looks smooth, and ten people send at most 200 small
/// messages a second.
pub const PRESENCE_INTERVAL: Duration = Duration::from_millis(50);
/// A presence that hasn't changed is sent again this often, so others know the person is still there.
const HEARTBEAT: Duration = Duration::from_secs(5);
/// How long someone's cursor stays after their last message.
const SHOWN_FOR: Duration = Duration::from_secs(15);
/// An agent's cursor counts as working while it moved this recently (seconds of egui time).
const AGENT_RECENT_SECS: f64 = 8.0;
const ARROW: [(f32, f32); 7] =
    [(0.0, 0.0), (0.0, 16.0), (4.5, 12.0), (7.5, 19.0), (10.0, 18.0), (7.0, 11.0), (13.0, 11.0)];
const ARROW_TRIANGLES: [[u32; 3]; 5] = [[0, 1, 2], [0, 2, 5], [0, 5, 6], [2, 3, 4], [2, 4, 5]];
const LABEL_OFFSET: egui::Vec2 = vec2(14.0, 18.0);
const LABEL_HEIGHT: f32 = 22.0;
const LABEL_PADDING_X: f32 = 8.0;
const ICON_SIZE: f32 = 12.0;
const GAP: f32 = 4.0;
const CULL_MARGIN: f32 = 200.0;

/// Decides when a presence goes out.
#[derive(Default)]
pub struct Outgoing {
    last: Option<Presence>,
    sent_at: Option<Instant>,
}

impl Outgoing {
    /// `current` if it should be sent now.
    pub fn next(&mut self, now: Instant, current: Presence) -> Option<Presence> {
        let elapsed = self.sent_at.map(|at| now.saturating_duration_since(at));
        let is_due = elapsed.is_none_or(|elapsed| elapsed >= PRESENCE_INTERVAL);
        let is_changed = self.last.as_ref() != Some(&current);
        let is_heartbeat = elapsed.is_some_and(|elapsed| elapsed >= HEARTBEAT);
        if !is_due || !(is_changed || is_heartbeat) {
            return None;
        }
        self.sent_at = Some(now);
        self.last = Some(current.clone());
        Some(current)
    }
}

/// This person's presence on the canvas `rect` (screen units) of the open board.
fn local_presence(app: &FrankApp, ctx: &egui::Context, rect: Rect) -> Presence {
    let pointer = ctx.input(|input| input.pointer.hover_pos()).filter(|pos| rect.contains(*pos));
    let mut cursor = pointer.map(|pos| app.canvas.cam.to_world(rect, pos));
    let mut activity = match app.canvas.editing {
        Some((item, _)) => Activity::Editing { item },
        None => Activity::Idle,
    };
    let now_secs = ctx.input(|input| input.time);
    if let Some(agent) = app.remote.as_ref().and_then(|server| {
        server.cursors().iter().filter(|c| c.board == app.current && now_secs - c.moved_at_secs < AGENT_RECENT_SECS).last()
    }) {
        cursor = Some(agent.to);
        activity = Activity::Agent { client: agent.agent.clone(), doing: "working on this board".to_owned() };
    }
    let visible = crate::canvas::camera::visible_world(&app.canvas.cam, rect);
    Presence {
        board: Some(app.current),
        cursor,
        selection: app.sel.items.iter().copied().take(MAX_PRESENCE_SELECTION).collect(),
        viewport: Some(Viewport { min: visible.min, max: visible.max }),
        activity,
    }
}

/// Sends this person's presence if due and draws everyone else's. Called by the canvas after the cards.
pub fn show(app: &FrankApp, ctx: &egui::Context, painter: &Painter, rect: Rect) {
    let Some(session) = app.collab.session() else { return };
    let now = Instant::now();
    let current = local_presence(app, ctx, rect);
    let due = lock(&session.outgoing).next(now, current);
    if let Some(presence) = due {
        session.send(super::engine::ToWorker::Presence(presence));
    }
    // Keep sending while the pointer moves, and keep the others' cursors fresh.
    ctx.request_repaint_after(PRESENCE_INTERVAL * 2);
    let info = lock(&session.shared.info);
    let me = info.person;
    for seen in info.presence.values() {
        if Some(seen.person) == me || now.saturating_duration_since(seen.at) > SHOWN_FOR || seen.presence.board != Some(app.current) {
            continue;
        }
        let Some(world) = seen.presence.cursor else { continue };
        let tip = app.canvas.cam.to_screen(rect, world);
        if !rect.expand(CULL_MARGIN).contains(tip) {
            continue;
        }
        let name = info.members.iter().find(|member| member.person == seen.person).map_or("Someone", |member| member.name.as_str());
        match &seen.presence.activity {
            Activity::Agent { client, .. } => paint_cursor(painter, tip, &format!("{name}'s agent ({client})"), theme::card_purple(), true),
            _ => {
                let color = crate::widgets::person_avatar(&app.ws.people, seen.person, name).color;
                paint_cursor(painter, tip, name, color, false);
            }
        }
    }
}

/// Nobody else is shown when the room has only this person (so nothing is drawn or repainted for them).
fn paint_cursor(painter: &Painter, tip: Pos2, name: &str, fill: Color32, is_agent: bool) {
    let points: Vec<Pos2> = ARROW.iter().map(|(x, y)| tip + vec2(*x, *y)).collect();
    let mut mesh = egui::Mesh::default();
    for point in &points {
        mesh.colored_vertex(*point, fill);
    }
    for [a, b, c] in ARROW_TRIANGLES {
        mesh.add_triangle(a, b, c);
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::closed_line(points, Stroke::new(1.0, Color32::WHITE)));
    let text_color = theme::text_on_accent();
    let galley = painter.layout_no_wrap(name.to_owned(), theme::semibold(theme::UI_XS), text_color);
    let icon_width = if is_agent { ICON_SIZE + GAP } else { 0.0 };
    let label = Rect::from_min_size(tip + LABEL_OFFSET, vec2(LABEL_PADDING_X * 2.0 + icon_width + galley.size().x, LABEL_HEIGHT));
    painter.rect_filled(label, LABEL_HEIGHT / 2.0, fill);
    let mut text_x = label.left() + LABEL_PADDING_X;
    if is_agent {
        let icon = Rect::from_min_size(pos2(text_x, label.center().y - ICON_SIZE / 2.0), egui::Vec2::splat(ICON_SIZE));
        icons::paint(painter, icon, Icon::Plug, text_color);
        text_x += ICON_SIZE + GAP;
    }
    painter.text(pos2(text_x, label.center().y), Align2::LEFT_CENTER, name, theme::semibold(theme::UI_XS), text_color);
}

/// The world position a presence says, for the MCP list.
pub fn describe(presence: &Presence) -> serde_json::Value {
    let cursor = presence.cursor.map(|V2 { x, y }| serde_json::json!({ "x": x, "y": y }));
    serde_json::json!({
        "board": presence.board,
        "cursor": cursor,
        "selection": presence.selection,
        "activity": presence.activity,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32) -> Presence {
        Presence { board: Some(1), cursor: Some(V2 { x, y: 0.0 }), ..Presence::default() }
    }

    #[test]
    fn presence_goes_out_when_it_changes_and_not_more_often_than_the_interval() {
        let start = Instant::now();
        let mut out = Outgoing::default();
        assert_eq!(out.next(start, at(1.0)), Some(at(1.0)), "the first one goes at once");
        assert_eq!(out.next(start + Duration::from_millis(10), at(2.0)), None, "too soon");
        assert_eq!(out.next(start + PRESENCE_INTERVAL, at(2.0)), Some(at(2.0)));
        assert_eq!(out.next(start + PRESENCE_INTERVAL * 3, at(2.0)), None, "nothing changed");
        assert_eq!(out.next(start + PRESENCE_INTERVAL + HEARTBEAT, at(2.0)), Some(at(2.0)), "the heartbeat");
    }
}
