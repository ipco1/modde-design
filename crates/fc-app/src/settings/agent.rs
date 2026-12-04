//! Settings › Agent and MCP (pen `m8tAC`; stopped and no agent `rlRDZ` / `yIWuV`): the server for agents, what
//! agents may do, the agents connected, and the MCP config to copy.
//!
//! MCP parity and who may change what:
//! - Show the agent's cursor is a preference an agent may set too (`prefs_set` `shows_agent_cursor`).
//! - Start / Stop, Let agents edit and Ask before an agent deletes are preferences only the user changes
//!   (`is_agent_server_on`, `agents_can_edit`, `asks_before_agent_deletes`): `remote.rs` refuses a `prefs_set` from
//!   an agent that carries them, and the tool's schema doesn't list them. An agent must not be able to give itself
//!   the rights the user took away.
//! - Disconnect, Forget and Retry are UI-only for the same reason: they decide which agents reach this computer.
//!   Copy config is UI-only (the clipboard).
//!
//! Where they take effect: `remote.rs` (the socket refuses requests while stopped, refuses changes while agents
//! can't edit, holds deletions for the question), `canvas/agent_cursor.rs` (the cursor).

use super::rows::{self, PillStatus};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::remote::{AgentClient, ClientState};
use crate::theme;
use crate::toast::{self, Toast};
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Align, Align2, Layout, Rect, Sense, Ui, pos2, vec2};
use fc_core::remote::PrefsSet;
use crate::i18n::{tr, trf};

/// `Settings/AgentClient`: 10 px above and below, a 32 px badge (radius 8, a 16 px icon), 12 px gaps.
const CLIENT_PADDING_Y: f32 = 10.0;
const BADGE_SIZE: f32 = 32.0;
const BADGE_RADIUS: u8 = 8;
const BADGE_ICON_SIZE: f32 = 16.0;
const CLIENT_GAP: f32 = 12.0;
/// Between a client's name and its detail (pen: 2 px), and the two line boxes (12 px × 1.35, 11 px × 1.3).
const TEXT_GAP: f32 = 2.0;
const NAME_LINE_HEIGHT: f32 = 16.0;
const DETAIL_LINE_HEIGHT: f32 = 14.0;
/// Room the pill and the button get on the right of a client row.
const CLIENT_CONTROLS_WIDTH: f32 = 240.0;
/// The "No agent connected" block: 24 px above and below, a 24 px icon, 4 px between its lines.
const EMPTY_PADDING_Y: f32 = 24.0;
const EMPTY_ICON_SIZE: f32 = 24.0;
const EMPTY_GAP: f32 = 4.0;
/// "Connect another agent": 12 px above and below, 8 px between its head and the code, 12 px inside the code.
const CONFIG_PADDING_Y: f32 = 12.0;
const CONFIG_GAP: f32 = 8.0;
const CODE_PADDING: f32 = 12.0;
const CODE_RADIUS: u8 = 6;
/// The code's text: 11 px mono on a 16 px line (pen `type/ui-sm-lh`).
const CODE_SIZE: f32 = 11.0;
const CODE_LINE_HEIGHT: f32 = 16.0;

/// Why the server can't run where live mode has no socket (Windows today).
const NO_SOCKET: &str = "On this system agents can't reach the open app yet; they edit the project while it is closed.";

/// What the server for agents is doing in this window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ServerState {
    Running,
    Stopped,
    /// Live mode can't run here (another window has the project, or no socket on this system).
    Unavailable,
}

/// A button a client row offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClientAction {
    Disconnect,
    Forget,
    Retry,
}

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let prefs = crate::prefs::get();
    let mut set = PrefsSet::default();
    let state = server_state(app, prefs.is_agent_server_on);
    let is_running = state == ServerState::Running;

    rows::section_title(ui, "MCP server");
    server_row(app, ui, state, prefs.agents_can_edit, &mut set);

    rows::section_title(ui, "Access");
    ui.add_enabled_ui(is_running, |ui| {
        let mut agents_can_edit = prefs.agents_can_edit;
        rows::row(ui, "Let agents edit", "Off: agents can read and suggest, not change.", |ui| {
            if rows::switch(ui, &mut agents_can_edit).changed() {
                set.agents_can_edit = Some(agents_can_edit);
            }
        });
        let mut asks = prefs.asks_before_agent_deletes;
        rows::row(ui, "Ask before an agent deletes", "", |ui| {
            if rows::switch(ui, &mut asks).changed() {
                set.asks_before_agent_deletes = Some(asks);
            }
        });
    });
    // The pen's stopped screen has no cursor row: there is no agent to show.
    if is_running {
        let mut shows_cursor = prefs.shows_agent_cursor;
        rows::row(ui, "Show the agent's cursor", "", |ui| {
            if rows::switch(ui, &mut shows_cursor).changed() {
                set.shows_agent_cursor = Some(shows_cursor);
            }
        });
    }

    rows::section_title(ui, "Connected");
    if is_running {
        connected_list(app, ui, &prefs);
        config_block(app, ui);
    } else {
        empty_block(ui, "Start the server, then add Modde to your agent.");
    }
    super::apply(app, &set);
}

fn server_state(app: &FrankApp, is_on: bool) -> ServerState {
    let is_live = app.remote.as_ref().is_some_and(crate::remote::RemoteServer::is_live);
    match (is_live, is_on) {
        (false, _) => ServerState::Unavailable,
        (true, true) => ServerState::Running,
        (true, false) => ServerState::Stopped,
    }
}

/// "Server for agents": what it does, its status pill and Stop or Start.
fn server_row(app: &FrankApp, ui: &mut Ui, state: ServerState, agents_can_edit: bool, set: &mut PrefsSet) {
    // ponytail: the pen has no text for a window that can't run the server; without the app's own reason (another
    // window has the project, the socket failed) this says what happens on a system without the socket.
    let note = app.remote.as_ref().and_then(|server| server.note()).unwrap_or(NO_SOCKET);
    let description = match state {
        ServerState::Running if agents_can_edit => "Agents on this computer can read and edit the open project.",
        // ponytail: the pen has one running text; with edits off it would promise what agents can't do.
        ServerState::Running => "Agents on this computer can read the open project.",
        ServerState::Stopped => "Agents can't reach the project until you start it.",
        ServerState::Unavailable => note,
    };
    rows::row(ui, "Server for agents", description, |ui| match state {
        ServerState::Running => {
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Stop").clicked() {
                set.is_agent_server_on = Some(false);
            }
            rows::status_pill(ui, PillStatus::Ok, "Running");
        }
        ServerState::Stopped => {
            if widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, None, "Start").clicked() {
                set.is_agent_server_on = Some(true);
            }
            rows::status_pill(ui, PillStatus::Off, "Stopped");
        }
        // ponytail: the pen has no screen for a window that can't run the server; the error pill says so.
        ServerState::Unavailable => {
            rows::status_pill(ui, PillStatus::Error, "Unavailable");
        }
    });
}

/// The agents heard from this run, then the ones remembered from earlier runs; the empty block when none.
fn connected_list(app: &mut FrankApp, ui: &mut Ui, prefs: &crate::prefs::Prefs) {
    let now_ms = fc_core::author::unix_ms_now();
    let mut clients = app.remote.as_ref().map(|server| server.clients(now_ms)).unwrap_or_default();
    // Agents seen on earlier runs are idle rows too, in the same order.
    let remembered = crate::remote::remembered_agents(app, prefs).into_iter().map(|agent| AgentClient {
        key: crate::remote::ClientKey { name: agent.name, session: None },
        state: ClientState::Idle,
        last_seen_ms: agent.last_seen_ms,
        last_edit_ms: None,
    });
    clients.extend(remembered);
    crate::remote::order_clients(&mut clients);
    if clients.is_empty() {
        // ponytail: the pen's empty text is for a stopped server; this one fits a running server with no agent.
        empty_block(ui, "Add Modde to your agent with the config below.");
        return;
    }
    let agents_can_edit = prefs.agents_can_edit;
    for client in &clients {
        let detail = client_detail(client, now_ms, agents_can_edit);
        let id = (client.key.name.as_str(), client.key.session);
        match client_row(ui, id, &client.key.name, &detail, client.state) {
            Some(ClientAction::Disconnect) => {
                if let Some(server) = app.remote.as_ref() {
                    server.disconnect(&client.key);
                }
                toast::push(ui.ctx(), Toast::info(trf("Disconnected {}.", &[&client.key.name])));
            }
            Some(ClientAction::Forget) => {
                if let Some(server) = app.remote.as_ref() {
                    server.forget(&client.key);
                }
                crate::remote::forget_remembered(&client.key.name);
            }
            Some(ClientAction::Retry) => {
                if let Some(server) = app.remote.as_ref() {
                    server.forget(&client.key);
                }
                // ponytail: the pen's Retry has no feedback; the agent shows again when it next calls.
                let message = format!("{} shows again here when it next calls.", client.key.name);
                toast::push(ui.ctx(), Toast::info(message));
            }
            None => {}
        }
    }
}

/// The line under a client's name.
fn client_detail(client: &AgentClient, now_ms: u64, agents_can_edit: bool) -> String {
    match client.state {
        ClientState::Error => "fc-mcp is older than the app; update it".to_owned(),
        ClientState::Idle => format!("Last seen {}", crate::remote::ago_label(client.last_seen_ms, now_ms)),
        ClientState::Connected => match client.last_edit_ms {
            Some(edit_ms) if agents_can_edit => {
                format!("Live on this project · edits {}", crate::remote::ago_label(edit_ms, now_ms))
            }
            // ponytail: the pen only shows an agent that edits; these say what a reading agent does.
            _ if !agents_can_edit => "Live on this project · reads only".to_owned(),
            _ => "Live on this project".to_owned(),
        },
    }
}

/// `Settings/AgentClient`: the badge, the name and its detail, the status pill and the row's button. Returns the
/// button clicked.
fn client_row(
    ui: &mut Ui,
    id: (&str, Option<u64>),
    name: &str,
    detail: &str,
    state: ClientState,
) -> Option<ClientAction> {
    let width = ui.available_width();
    let height = CLIENT_PADDING_Y * 2.0 + BADGE_SIZE;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let badge = Rect::from_min_size(pos2(rect.left(), rect.top() + CLIENT_PADDING_Y), egui::Vec2::splat(BADGE_SIZE));
    let painter = ui.painter();
    painter.rect_filled(badge, BADGE_RADIUS, theme::bg_input());
    let icon_rect = Rect::from_center_size(badge.center(), egui::Vec2::splat(BADGE_ICON_SIZE));
    icons::paint(painter, icon_rect, Icon::Robot, theme::palette().icon_default);
    let text_left = badge.right() + CLIENT_GAP;
    let text_top = rect.center().y - (NAME_LINE_HEIGHT + TEXT_GAP + DETAIL_LINE_HEIGHT) / 2.0;
    let name_pos = pos2(text_left, text_top + NAME_LINE_HEIGHT / 2.0);
    painter.text(name_pos, Align2::LEFT_CENTER, name, theme::medium(theme::UI_SM), theme::text_primary());
    // ponytail: the pen writes the error in `status/danger` (3.6:1 on white); the readable red keeps 4.5:1.
    let detail_color =
        if state == ClientState::Error { theme::palette().text_color_red } else { theme::text_secondary() };
    let detail_pos = pos2(text_left, text_top + NAME_LINE_HEIGHT + TEXT_GAP + DETAIL_LINE_HEIGHT / 2.0);
    painter.text(detail_pos, Align2::LEFT_CENTER, detail, theme::regular(theme::UI_XS), detail_color);
    let controls = Rect::from_min_max(pos2(rect.right() - CLIENT_CONTROLS_WIDTH, rect.top()), rect.max);
    let builder = egui::UiBuilder::new().id_salt(("fc-settings-agent-client", id)).max_rect(controls);
    let mut controls_ui = ui.new_child(builder.layout(Layout::right_to_left(Align::Center)));
    controls_ui.spacing_mut().item_spacing.x = CLIENT_GAP;
    let (pill_status, pill_label, action, button_label) = match state {
        ClientState::Connected => (PillStatus::Ok, "Connected", ClientAction::Disconnect, "Disconnect"),
        ClientState::Idle => (PillStatus::Off, "Idle", ClientAction::Forget, "Forget"),
        ClientState::Error => (PillStatus::Error, "Error", ClientAction::Retry, "Retry"),
    };
    let button = widgets::button(&mut controls_ui, ButtonKind::Secondary, ButtonSize::Small, None, button_label);
    let clicked = button.clicked();
    rows::status_pill(&mut controls_ui, pill_status, pill_label);
    clicked.then_some(action)
}

/// "No agent connected" with `text` under it, centred (pen `YcnXV`).
fn empty_block(ui: &mut Ui, text: &str) {
    let width = ui.available_width();
    let title_font = theme::medium(theme::UI_SM);
    let text_font = theme::regular(theme::UI_XS);
    let height = EMPTY_PADDING_Y * 2.0 + EMPTY_ICON_SIZE + EMPTY_GAP * 2.0 + NAME_LINE_HEIGHT * 2.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter();
    let center_x = rect.center().x;
    let icon_top = rect.top() + EMPTY_PADDING_Y;
    let icon_min = pos2(center_x - EMPTY_ICON_SIZE / 2.0, icon_top);
    let icon_rect = Rect::from_min_size(icon_min, egui::Vec2::splat(EMPTY_ICON_SIZE));
    icons::paint(painter, icon_rect, Icon::Robot, theme::icon_secondary());
    let title_y = icon_rect.bottom() + EMPTY_GAP + NAME_LINE_HEIGHT / 2.0;
    let title_pos = pos2(center_x, title_y);
    painter.text(title_pos, Align2::CENTER_CENTER, tr("No agent connected"), title_font, theme::text_primary());
    let text_y = title_y + NAME_LINE_HEIGHT / 2.0 + EMPTY_GAP + NAME_LINE_HEIGHT / 2.0;
    painter.text(pos2(center_x, text_y), Align2::CENTER_CENTER, text, text_font, theme::text_secondary());
}

/// "Connect another agent": what to do, Copy config, and the config itself.
fn config_block(app: &FrankApp, ui: &mut Ui) {
    let config = mcp_config(&app.root, ConfigLayout::OneLine);
    ui.add_space(CONFIG_PADDING_Y);
    let head_height = NAME_LINE_HEIGHT + TEXT_GAP + DETAIL_LINE_HEIGHT;
    let width = ui.available_width();
    let (head, _) = ui.allocate_exact_size(vec2(width, head_height), Sense::hover());
    let painter = ui.painter();
    let label_pos = pos2(head.left(), head.top() + NAME_LINE_HEIGHT / 2.0);
    let label_font = theme::medium(theme::UI_SM);
    painter.text(label_pos, Align2::LEFT_CENTER, tr("Connect another agent"), label_font, theme::text_primary());
    let detail_pos = pos2(head.left(), head.bottom() - DETAIL_LINE_HEIGHT / 2.0);
    let detail = "Paste this into the MCP settings of your agent or harness.";
    painter.text(detail_pos, Align2::LEFT_CENTER, detail, theme::regular(theme::UI_XS), theme::text_secondary());
    let builder = egui::UiBuilder::new().id_salt("fc-settings-copy-config").max_rect(head);
    let mut button_ui = ui.new_child(builder.layout(Layout::right_to_left(Align::Center)));
    if widgets::button(&mut button_ui, ButtonKind::Secondary, ButtonSize::Small, None, "Copy config").clicked() {
        ui.ctx().copy_text(config.clone());
        toast::push(ui.ctx(), Toast::success("Copied the MCP config"));
    }
    ui.add_space(CONFIG_GAP);
    code_block(ui, &config);
    ui.add_space(CONFIG_PADDING_Y);
}

/// The config on `bg/input`, wrapped to the page, in mono.
fn code_block(ui: &mut Ui, code: &str) {
    let width = ui.available_width();
    let mut job = egui::text::LayoutJob::simple(
        code.to_owned(),
        theme::mono(CODE_SIZE),
        theme::text_primary(),
        width - CODE_PADDING * 2.0,
    );
    job.break_on_newline = true;
    if let Some(section) = job.sections.first_mut() {
        section.format.line_height = Some(CODE_LINE_HEIGHT);
    }
    let galley = ui.painter().layout_job(job);
    let height = galley.size().y + CODE_PADDING * 2.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.painter().rect_filled(rect, CODE_RADIUS, theme::bg_input());
    ui.painter().galley(rect.min + vec2(CODE_PADDING, CODE_PADDING), galley, theme::text_primary());
}

/// How [`mcp_config`] lays out its JSON.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConfigLayout {
    /// One key per line, two spaces deep: the Share modal's code block.
    Indented,
    /// On one line, as Settings › Agent and MCP shows it.
    OneLine,
}

/// The MCP host config that runs this executable's MCP server (`modde mcp`) on this project. Either layout is valid
/// JSON, so it pastes as it is into `.kiro/settings/mcp.json` and the like.
pub(crate) fn mcp_config(root: &std::path::Path, layout: ConfigLayout) -> String {
    // The app's own path, so the host needs nothing on its PATH and always runs the app's version of the server.
    let executable = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from(EXECUTABLE_NAME));
    mcp_config_for(&executable, root, layout)
}

/// The executable's name, for the rare system that can't tell a process its own path.
const EXECUTABLE_NAME: &str = "modde";

/// [`mcp_config`] with the executable given, so tests can pick paths that need escaping.
pub(crate) fn mcp_config_for(executable: &std::path::Path, root: &std::path::Path, layout: ConfigLayout) -> String {
    // An absolute path, so the config works whatever folder the host starts in.
    let project = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
    // Written by hand so "command" comes before "args", as in every host's docs; the paths are escaped by serde.
    let command_json = json_string(&executable.display().to_string());
    let project_json = json_string(&project.display().to_string());
    let indented = format!(
        "{{\n  \"mcpServers\": {{\n    \"frankencanvas\": {{\n      \"command\": {command_json},\n      \
         \"args\": [\"mcp\", \"--project\", {project_json}]\n    }}\n  }}\n}}"
    );
    match layout {
        ConfigLayout::Indented => indented,
        // serde escapes line breaks inside the paths, so every line break here is the layout's.
        ConfigLayout::OneLine => indented.lines().map(str::trim_start).collect::<Vec<_>>().join(" "),
    }
}

fn json_string(text: &str) -> String {
    serde_json::to_string(text).expect("a string always serializes")
}

#[cfg(test)]
#[path = "full_app.rs"]
pub(super) mod full_app;

#[cfg(test)]
#[path = "agent_tests.rs"]
mod tests;

#[cfg(all(test, unix))]
#[path = "track_d_captures.rs"]
mod captures;
