//! The app's side of the second-launch link handover on Linux and macOS (`fc_net::link_socket`): a link another
//! launch of the app hands over is opened here, in the window that has the project, and that window is raised.
//!
//! It is the user's own click, not an agent request, so Settings › Agent and MCP (server stopped, agents can't edit)
//! doesn't apply: the link is only opened (a view change), never applied as a Command.

use crate::app::FrankApp;
use eframe::egui;
use fc_net::link_socket::{self, Listener};
use std::path::Path;

/// The listener, or why this window has none (the status line says it).
pub(super) struct Handover {
    listener: Option<Listener>,
}

impl Handover {
    pub(super) fn start(root: &Path, ctx: &egui::Context) -> (Handover, Option<String>) {
        let ctx = ctx.clone();
        match link_socket::listen(root, move || ctx.request_repaint()) {
            Ok(listener) => (Handover { listener: Some(listener) }, None),
            Err(note) => (Handover { listener: None }, Some(note)),
        }
    }

    pub(super) fn none() -> Handover {
        Handover { listener: None }
    }
}

/// Opens the links that arrived since the last frame. Links that waited past their deadline are dropped: the
/// second launch already told its person that the window did not answer.
pub(super) fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(server) = app.remote.as_ref() else { return };
    let Some(listener) = server.link_handover.listener.as_ref() else { return };
    for incoming in listener.take() {
        if incoming.is_expired() {
            continue;
        }
        let result = crate::boards::open_link(app, &incoming.link);
        if result.is_ok() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if let Err(error) = &result {
            app.status = error.clone();
        }
        incoming.answer(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::RemoteServer;
    use fc_core::board_info::LinkOpen;
    use fc_net::link_socket::{Handover as Delivery, send};
    use std::time::{Duration, Instant};

    fn temp_project(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
        let dir = std::env::temp_dir().join(format!("fc-handover-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Sends `url` from a "second launch" thread while the app polls frames, like the real window does.
    fn hand_over(app: &mut FrankApp, ctx: &egui::Context, url: &str) -> Delivery {
        let root = app.root.clone();
        let link = LinkOpen { url: url.to_owned() };
        let client = std::thread::spawn(move || send(&root, &link).unwrap());
        let start = Instant::now();
        while !client.is_finished() {
            assert!(start.elapsed() < Duration::from_secs(5), "no answer");
            crate::remote::poll(app, ctx);
            std::thread::sleep(Duration::from_millis(2));
        }
        client.join().unwrap()
    }

    #[test]
    fn a_second_launch_opens_its_board_in_the_running_app_even_when_the_agent_server_is_stopped() {
        let dir = temp_project("open");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        let home = app.current;
        let create = fc_core::command::BoardCreate {
            parent: home,
            name: "Crypt".to_owned(),
            kind: fc_core::BoardKind::Board,
            at: None,
            wall: None,
            index: None,
        };
        let board = app.dispatch(fc_core::Command::BoardCreate(create)).unwrap().boards[0];
        assert_ne!(board, home);
        let access = crate::remote::Access { is_server_on: false, ..crate::remote::Access::default() };
        let root = dir.clone();
        let link = LinkOpen { url: format!("fc://board/{board}") };
        let client = std::thread::spawn(move || send(&root, &link).unwrap());
        let start = Instant::now();
        while !client.is_finished() {
            assert!(start.elapsed() < Duration::from_secs(5), "no answer");
            crate::remote::poll_with(&mut app, &ctx, access);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(client.join().unwrap(), Delivery::Delivered);
        assert_eq!(app.current, board);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_link_to_a_board_that_does_not_exist_is_refused_to_the_second_launch_and_shown_in_the_app() {
        let dir = temp_project("missing");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        let home = app.current;
        let reply = hand_over(&mut app, &ctx, "fc://board/987654");
        let Delivery::Refused(reason) = reply else { panic!("{reply:?}") };
        assert!(reason.contains("987654"), "{reason}");
        assert_eq!(app.current, home, "a refused link leaves the view alone");
        assert!(app.status.contains("987654"), "{}", app.status);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_search_link_opens_the_search_with_its_words() {
        let dir = temp_project("search");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        assert_eq!(hand_over(&mut app, &ctx, "fc://search?q=fog"), Delivery::Delivered);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
