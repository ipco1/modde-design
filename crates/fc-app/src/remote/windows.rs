//! A bounded Windows live bridge, only for the process that owns the workspace writer lease.

use super::{Pending, Shared, wire};
use eframe::egui;
use fc_core::project::WriterLease;
use fc_core::board_info::LinkOpen;
use fc_core::remote::{ASK_TIMEOUT, Request, Response, ViewCommand, request_line, windows_pipe_key};
use fc_net::local_pipe::{ACCEPT_POLL, Address, INSTANCES, Listener};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

const CONNECTION_TIMEOUT: Duration = ASK_TIMEOUT.saturating_add(Duration::from_secs(15));

pub fn send_startup_link(root: &std::path::Path, link: LinkOpen) -> Result<(), String> {
    fn send(root: &std::path::Path, link: LinkOpen) -> io::Result<Response> {
        let address = Address::new(&windows_pipe_key(root)?)?;
        let mut connection = address.connect(Duration::from_secs(5))?;
        let request = Request::View { view: ViewCommand::LinkOpen(link) };
        connection.write_all(request_line(&request, None).map_err(io::Error::other)?.as_bytes())?;
        let mut reply = String::new();
        BufReader::new(connection).take(16 * 1024).read_line(&mut reply)?;
        serde_json::from_str(&reply).map_err(io::Error::other)
    }
    let reply = send(root, link).map_err(|error| format!("Could not deliver the link to the open workspace: {error}"))?;
    if reply.ok {
        Ok(())
    } else {
        Err(reply.error.unwrap_or_else(|| "The open workspace did not accept the link".into()))
    }
}

pub(super) struct Bound {
    stop: Arc<AtomicBool>,
    _writer: WriterLease,
}

impl Drop for Bound {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// Keep the writer lease even if live mode is unavailable, so MCP cannot fall back to writing behind the app.
pub(super) fn bind(
    writer: WriterLease,
    ctx: egui::Context,
    shared: Arc<Shared>,
) -> (Bound, io::Result<Receiver<Pending>>) {
    let stop = Arc::new(AtomicBool::new(false));
    let result = start(writer.root(), ctx, shared, &stop);
    if result.is_err() {
        stop.store(true, Ordering::Release);
    }
    (Bound { stop, _writer: writer }, result)
}

fn start(
    root: &std::path::Path,
    ctx: egui::Context,
    shared: Arc<Shared>,
    stop: &Arc<AtomicBool>,
) -> io::Result<Receiver<Pending>> {
    let address = Address::new(&windows_pipe_key(root)?)?;
    let listeners = (0..INSTANCES).map(|index| address.listen(index == 0)).collect::<io::Result<Vec<_>>>()?;
    let (tx, rx) = mpsc::channel();
    for mut listener in listeners {
        let (tx, ctx, shared, stop) = (tx.clone(), ctx.clone(), shared.clone(), stop.clone());
        std::thread::Builder::new().name("fc-remote-pipe".into()).spawn(move || {
            if let Err(error) = accept(&mut listener, &tx, &ctx, &shared, &stop) {
                eprintln!("Windows live pipe stopped: {error}");
            }
        })?;
    }
    Ok(rx)
}

fn accept(
    listener: &mut Listener,
    tx: &Sender<Pending>,
    ctx: &egui::Context,
    shared: &Shared,
    stop: &AtomicBool,
) -> io::Result<()> {
    while !stop.load(Ordering::Acquire) {
        if let Some(mut connection) = listener.try_accept(CONNECTION_TIMEOUT, stop)? {
            wire::serve(&mut connection, tx, ctx, shared);
            connection.finish()?;
        } else {
            std::thread::sleep(ACCEPT_POLL);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::FrankApp;
    use crate::remote::{Access, RemoteServer, poll_with};
    use fc_core::remote::{AgentTurn, Request, Response, request_line};
    use std::io::{BufRead, BufReader, Write};
    use std::path::PathBuf;
    use std::time::Instant;

    fn app_with_live_pipe(root: PathBuf, ctx: &egui::Context) -> FrankApp {
        let writer = WriterLease::acquire(&root).unwrap();
        let mut app = FrankApp::new(Some(root));
        let remote = RemoteServer::start_windows(writer, ctx.clone());
        assert!(remote.is_live(), "{:?}", remote.note());
        app.remote = Some(remote);
        app
    }

    #[test]
    fn windows_live_pipe_tracks_agent_presence_without_allowing_a_second_workspace_writer() {
        let root = std::env::temp_dir().join(format!("fc-t6-pipe-test-{}", std::process::id()));
        let ctx = egui::Context::default();
        let mut app = app_with_live_pipe(root.clone(), &ctx);
        assert!(WriterLease::acquire(&root).is_err());
        let board = app.current;
        let request = Request::Apply {
            command: fc_core::Command::ItemCreate(fc_core::command::ItemCreate {
                board,
                kind: fc_core::ItemKind::Note { text: "Local presence".to_owned() },
                pos: None,
                size: None,
                name: None,
                wall: None,
                index: None,
            }),
            agent: Some(AgentTurn { client: "Review agent".to_owned(), turn: 1 }),
        };
        let client_root = root.clone();
        let client = std::thread::spawn(move || {
            let address = Address::new(&windows_pipe_key(&client_root).unwrap()).unwrap();
            let mut pipe = address.connect(Duration::from_secs(5)).unwrap();
            let req = request_line(&request, None).unwrap();
            pipe.write_all(req.as_bytes()).unwrap();
            let mut line = String::new();
            BufReader::new(pipe).read_line(&mut line).unwrap();
            serde_json::from_str::<Response>(&line).unwrap()
        });
        let end = Instant::now() + Duration::from_secs(5);
        while !client.is_finished() && Instant::now() < end {
            poll_with(&mut app, &ctx, Access::default());
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(client.join().unwrap().ok);
        let cursors = app.remote.as_ref().unwrap().cursors();
        assert!(cursors.iter().any(|cursor| cursor.agent == "Review agent" && cursor.board == board));
        drop(app);
        std::fs::remove_file(root.join(".workspace-writer")).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    /// Launched only by the scenario when the regular app startup has not yet been integrated.
    #[test]
    #[ignore = "spawned by the T6 scenario with an isolated workspace"]
    fn windows_live_fixture() {
        let root = PathBuf::from(std::env::var_os("FC_T6_FIXTURE_ROOT").expect("scenario supplies its workspace"));
        let ctx = egui::Context::default();
        let mut app = app_with_live_pipe(root, &ctx);
        let end = Instant::now() + Duration::from_secs(60);
        while Instant::now() < end {
            poll_with(&mut app, &ctx, Access::default());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
