//! Settings › Agent and MCP in a whole app frame: every control clicked, the agents listed as they talk over the
//! real socket, a deletion asked for, the agent's cursor and the "agent finished" notice.

use super::full_app::AppHarness;
use crate::settings::Section;
#[cfg(unix)]
use fc_core::remote::{ClientHello, Request};
use fc_core::remote::PrefsSet;

fn lock() -> std::sync::MutexGuard<'static, ()> {
    crate::settings::tests::shared_preferences_turn()
}

/// Puts the agent preferences back to their defaults, whatever a test left.
fn reset_agent_prefs() {
    let set = PrefsSet {
        is_agent_server_on: Some(true),
        agents_can_edit: Some(true),
        asks_before_agent_deletes: Some(true),
        shows_agent_cursor: Some(true),
        ..Default::default()
    };
    crate::prefs::apply_set(&set).expect("valid");
    crate::prefs::update(|prefs| prefs.known_agents.clear());
}

#[cfg(unix)]
fn hello(name: &str, session: u64, version: &str) -> ClientHello {
    ClientHello { client: name.into(), session, fc_mcp_version: version.into() }
}

#[cfg(unix)]
fn kiro() -> ClientHello {
    hello("Kiro", 1, crate::remote::APP_VERSION)
}

// Needs the live socket (Unix only): without it the page is the "Unavailable" one and has none of these controls.
#[cfg(unix)]
#[test]
fn the_page_shows_the_pens_rows_in_order() {
    let _turn = lock();
    reset_agent_prefs();
    let mut harness = AppHarness::open_at("agent-rows", Section::Agent);
    let texts: Vec<String> = harness.settle().into_iter().map(|text| text.text).collect();
    let wanted = [
        "MCP server",
        "Server for agents",
        "Agents on this computer can read and edit the open project.",
        "Running",
        "Access",
        "Let agents edit",
        "Off: agents can read and suggest, not change.",
        "Ask before an agent deletes",
        "Show the agent's cursor",
        "Connected",
        "Connect another agent",
        "Paste this into the MCP settings of your agent or harness.",
        "Copy config",
    ];
    let mut last = 0;
    for label in wanted {
        let at = texts.iter().position(|text| text == label).unwrap_or_else(|| panic!("{label} in {texts:?}"));
        assert!(at >= last, "{label} comes in the pen's order");
        last = at;
    }
    let (asks, cursor) = (harness.find("Ask before an agent deletes"), harness.find("Show the agent's cursor"));
    assert_eq!(cursor.rect.center().y - asks.rect.center().y, 41.0, "a switch row is 41 px, as the pen draws it");
    let (running, stop) = (harness.find("Running"), harness.find("Stop"));
    assert!(running.rect.right() < stop.rect.left(), "the pill, then its button");
}

// Needs the live socket (Unix only): without it the page is the "Unavailable" one and has none of these controls.
#[cfg(unix)]
#[test]
fn the_access_switches_write_their_preferences_and_never_reach_the_board() {
    let _turn = lock();
    reset_agent_prefs();
    let mut harness = AppHarness::open_at("agent-switches", Section::Agent);
    harness.click_row_control("Let agents edit");
    assert!(!crate::prefs::get().agents_can_edit);
    assert!(harness.shows("Agents on this computer can read the open project."), "the server row says so");
    harness.click_row_control("Ask before an agent deletes");
    assert!(!crate::prefs::get().asks_before_agent_deletes);
    harness.click_row_control("Show the agent's cursor");
    assert!(!crate::prefs::get().shows_agent_cursor);
    harness.click_row_control("Let agents edit");
    assert!(crate::prefs::get().agents_can_edit);
    assert!(!harness.board_was_clicked(), "no click reached the rectangle under the window");
    reset_agent_prefs();
}

// Needs the live socket (Unix only): without it the page is the "Unavailable" one and has none of these controls.
#[cfg(unix)]
#[test]
fn stop_shows_the_stopped_state_and_start_brings_the_server_back() {
    let _turn = lock();
    reset_agent_prefs();
    let mut harness = AppHarness::open_at("agent-stop", Section::Agent);
    harness.click_text("Stop");
    assert!(!crate::prefs::get().is_agent_server_on);
    for label in ["Stopped", "Start", "Agents can't reach the project until you start it.", "No agent connected"] {
        assert!(harness.shows(label), "{label}");
    }
    assert!(harness.shows("Start the server, then add Modde to your agent."));
    assert!(!harness.shows("Show the agent's cursor"), "the stopped screen has no cursor row");
    assert!(!harness.shows("Copy config"));
    // The access rows wait for the server: a click on them changes nothing.
    harness.click_row_control("Let agents edit");
    assert!(crate::prefs::get().agents_can_edit, "disabled while stopped");
    harness.click_text("Start");
    assert!(crate::prefs::get().is_agent_server_on);
    assert!(harness.shows("Running"));
    assert!(!harness.board_was_clicked());
    reset_agent_prefs();
}

// Needs the live socket (Unix only): without it the page is the "Unavailable" one and has none of these controls.
#[cfg(unix)]
#[test]
fn copy_config_copies_a_config_that_runs_this_app_in_mcp_mode_on_this_project() {
    let mut harness = AppHarness::open_at("agent-copy", Section::Agent);
    harness.click_text("Copy config");
    // The click's frame put the text on the clipboard; the toast says so in the frames after.
    assert!(harness.shows("Copied the MCP config"));
    let config = super::mcp_config(&harness.app.root, super::ConfigLayout::OneLine);
    let parsed: serde_json::Value = serde_json::from_str(&config).expect("the config is JSON");
    let server = &parsed["mcpServers"]["frankencanvas"];
    let executable = std::env::current_exe().unwrap();
    assert_eq!(server["command"], executable.display().to_string());
    let project = std::path::absolute(&harness.app.root).unwrap();
    assert_eq!(server["args"], serde_json::json!(["mcp", "--project", project.display().to_string()]));
    assert!(harness.shows(&config), "the page shows the same config");
}

#[cfg(unix)]
#[test]
fn an_agent_that_says_hello_is_connected_and_disconnect_refuses_it() {
    let _turn = lock();
    reset_agent_prefs();
    let mut harness = AppHarness::open_at("agent-connected", Section::Agent);
    assert!(harness.shows("No agent connected"));
    let reply = harness.ask(Request::Hello, Some(kiro()));
    assert!(reply.ok, "{:?}", reply.error);
    assert!(harness.shows("Kiro"));
    assert!(harness.shows("Connected"));
    assert!(harness.shows("Live on this project"));
    harness.click_text("Disconnect");
    assert!(!harness.shows("Kiro"), "off the list");
    let refused = harness.ask(Request::Tree, Some(kiro()));
    assert_eq!(refused.error.as_deref(), Some(crate::remote::DISCONNECTED));
    let new_session = harness.ask(Request::Tree, Some(hello("Kiro", 2, crate::remote::APP_VERSION)));
    assert!(new_session.ok, "a new session of the agent connects again");
    assert!(!harness.board_was_clicked());
}

#[cfg(unix)]
#[test]
fn an_older_fc_mcp_shows_an_error_and_retry_takes_it_off_until_it_calls_again() {
    let _turn = lock();
    reset_agent_prefs();
    let mut harness = AppHarness::open_at("agent-error", Section::Agent);
    harness.ask(Request::Hello, Some(hello("Claude Desktop", 3, "0.0.1+old")));
    assert!(harness.shows("Claude Desktop"));
    assert!(harness.shows("Error"));
    let detail = harness.find("fc-mcp is older than the app; update it");
    assert_eq!(detail.color, crate::theme::palette().text_color_red, "the readable red");
    harness.click_text("Retry");
    assert!(!harness.shows("Claude Desktop"));
    harness.ask(Request::Hello, Some(hello("Claude Desktop", 3, "0.0.1+old")));
    assert!(harness.shows("Claude Desktop"), "listed again when it calls");
}

// Needs the live socket (Unix only): without it the page is the "Unavailable" one and has none of these controls.
#[cfg(unix)]
#[test]
fn an_agent_seen_on_an_earlier_run_is_idle_and_forget_takes_it_off() {
    let _turn = lock();
    reset_agent_prefs();
    let yesterday = fc_core::author::unix_ms_now() - 30 * 3_600_000;
    let t3 = crate::remote::KnownAgent { name: "T3 Code".into(), last_seen_ms: yesterday };
    crate::prefs::update(|prefs| prefs.known_agents = vec![t3]);
    let mut harness = AppHarness::open_at("agent-idle", Section::Agent);
    assert!(harness.shows("T3 Code"));
    assert!(harness.shows("Idle"));
    assert!(harness.shows("Last seen yesterday"));
    harness.click_text("Forget");
    assert!(!harness.shows("T3 Code"));
    assert!(crate::prefs::get().known_agents.is_empty(), "forgotten for the next run too");
    reset_agent_prefs();
}

#[cfg(unix)]
#[test]
fn an_agents_deletion_waits_for_the_user_and_happens_only_when_allowed() {
    // Asking first and the cursor are shared preferences another test switches off meanwhile.
    let _turn = lock();
    reset_agent_prefs();
    use fc_core::{Command, ItemKind, command, v2};
    let mut harness = AppHarness::new("agent-ask");
    let board = harness.app.current;
    let note = |text: &str| {
        Command::ItemCreate(command::ItemCreate {
            board,
            kind: ItemKind::Note { text: text.into() },
            pos: Some(v2(5_000.0, 0.0)),
            size: None,
            name: None,
            wall: None,
            index: None,
        })
    };
    let first = harness.app.dispatch(note("Keep me")).unwrap().items[0];
    let delete = |item| {
        let command = Command::ItemsDelete(command::ItemsDelete { board, items: vec![item] });
        let agent = Some(fc_core::remote::AgentTurn { client: "Kiro".into(), turn: 1 });
        Request::Apply { command, agent }
    };

    let refused = harness.send(delete(first), Some(kiro()));
    assert!(harness.shows_soon("Let Kiro delete an item?"));
    harness.click_text("Cancel");
    let answer = harness.wait_for(refused);
    assert_eq!(answer.error.as_deref(), Some(crate::remote::NOT_ALLOWED));
    assert!(harness.app.doc.item(first).is_some(), "not deleted");

    let allowed = harness.send(delete(first), Some(kiro()));
    assert!(harness.shows_soon("From “Test”. They go to the trash, and you can undo it."));
    harness.click_text("Delete");
    let answer = harness.wait_for(allowed);
    assert!(answer.ok, "{:?}", answer.error);
    assert!(harness.app.doc.item(first).is_none(), "deleted once the user allowed it");
    assert!(!harness.shows("Let Kiro delete an item?"));
}

#[cfg(unix)]
#[test]
fn an_agents_change_shows_its_cursor_and_its_finished_turn_a_notice() {
    // Asking first and the cursor are shared preferences another test switches off meanwhile.
    let _turn = lock();
    reset_agent_prefs();
    use fc_core::{Command, ItemKind, command, v2};
    let mut harness = AppHarness::new("agent-cursor");
    let board = harness.app.current;
    let create = Command::ItemCreate(command::ItemCreate {
        board,
        kind: ItemKind::Note { text: "From the agent".into() },
        pos: Some(v2(0.0, 0.0)),
        size: None,
        name: None,
        wall: None,
        index: None,
    });
    let agent = Some(fc_core::remote::AgentTurn { client: "Kiro".into(), turn: 7 });
    let created = harness.ask(Request::Apply { command: create, agent }, Some(kiro()));
    assert!(created.ok, "{:?}", created.error);
    let cursors = harness.app.remote.as_ref().map(|server| server.cursors().to_vec()).unwrap_or_default();
    assert_eq!(cursors.len(), 1);
    assert_eq!((cursors[0].agent.as_str(), cursors[0].board), ("Kiro", board));
    assert!(harness.shows("Kiro"), "the cursor's label");

    let done = harness.ask(Request::Checkpoint, Some(kiro()));
    assert!(done.ok);
    assert!(harness.shows("Kiro finished"));
    assert!(harness.shows("1 change on Test"));
}

/// Where live mode has no socket (Windows today) the server can't run: the page says why, offers no Start or Stop,
/// and the access rows wait for a server, as they do while it is stopped.
#[cfg(not(unix))]
#[test]
fn without_a_socket_the_page_says_why_and_the_access_rows_wait() {
    let _turn = lock();
    reset_agent_prefs();
    let mut harness = AppHarness::open_at("agent-no-socket", Section::Agent);
    let rows = ["Let agents edit", "Ask before an agent deletes", "No agent connected"];
    for label in ["Unavailable", super::NO_SOCKET].into_iter().chain(rows) {
        assert!(harness.shows(label), "{label}");
    }
    for label in ["Stop", "Start", "Show the agent's cursor", "Copy config"] {
        assert!(!harness.shows(label), "{label}");
    }
    harness.click_row_control("Let agents edit");
    assert!(crate::prefs::get().agents_can_edit, "disabled without a server");
    assert!(!harness.board_was_clicked());
    reset_agent_prefs();
}

#[test]
fn the_agent_preferences_patch_and_are_never_out_of_range() {
    let mut prefs = crate::prefs::Prefs::default();
    assert!(prefs.is_agent_server_on && prefs.agents_can_edit && prefs.asks_before_agent_deletes);
    assert!(prefs.shows_agent_cursor);
    let set = PrefsSet {
        is_agent_server_on: Some(false),
        agents_can_edit: Some(false),
        asks_before_agent_deletes: Some(false),
        shows_agent_cursor: Some(false),
        ..Default::default()
    };
    assert_eq!(crate::prefs::check(&set), Ok(()));
    crate::prefs::patch(&mut prefs, &set);
    assert!(!prefs.is_agent_server_on && !prefs.agents_can_edit && !prefs.asks_before_agent_deletes);
    assert!(!prefs.shows_agent_cursor);
    let old: crate::prefs::Prefs = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
    assert!(old.agents_can_edit && old.known_agents.is_empty(), "a file from before keeps the defaults");
}

#[cfg(unix)]
#[test]
fn the_connected_list_reads_connected_then_idle_then_errors_as_the_pen_does() {
    let _turn = lock();
    reset_agent_prefs();
    let yesterday = fc_core::author::unix_ms_now() - 30 * 3_600_000;
    let t3 = crate::remote::KnownAgent { name: "T3 Code".into(), last_seen_ms: yesterday };
    crate::prefs::update(|prefs| prefs.known_agents = vec![t3]);
    let mut harness = AppHarness::open_at("agent-order", Section::Agent);
    harness.ask(Request::Hello, Some(hello("Claude Desktop", 3, "0.0.1+old")));
    harness.ask(Request::Hello, Some(kiro()));
    let rows: Vec<f32> = ["Kiro", "T3 Code", "Claude Desktop"].map(|name| harness.find(name).rect.top()).to_vec();
    assert!(rows.windows(2).all(|pair| pair[0] < pair[1]), "{rows:?}");
    reset_agent_prefs();
}
