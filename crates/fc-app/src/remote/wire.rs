//! Newline-delimited live requests, shared by the Unix socket and the Windows pipe.

use super::{ClientKey, Pending, REPLY_TIMEOUT, SERVER_STOPPED, Shared, clients, hello_reply};
use eframe::egui;
use fc_core::remote::{ASK_TIMEOUT, Request, RequestFrom, Response};
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

const MAX_LINE: u64 = 64 * 1024 * 1024;
const GRACE: Duration = Duration::from_secs(1);

pub(super) fn serve(stream: impl Read + Write, tx: &Sender<Pending>, ctx: &egui::Context, shared: &Shared) {
    let mut reader = BufReader::new(stream);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match (&mut reader).take(MAX_LINE).read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let is_complete = buf.last() == Some(&b'\n');
        if is_complete && buf.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let response = if is_complete {
            match serde_json::from_slice::<Request>(&buf) {
                Ok(req) => answer(req, &buf, tx, ctx, shared),
                Err(error) => Response::err(format!("invalid request: {error}")),
            }
        } else {
            Response::err("incomplete or oversized request")
        };
        let unencodable = r#"{"ok":false,"error":"could not encode the response"}"#;
        let mut line = serde_json::to_string(&response).unwrap_or_else(|_| unencodable.to_owned());
        line.push('\n');
        if reader.get_mut().write_all(line.as_bytes()).is_err() || !is_complete {
            return;
        }
    }
}

fn answer(req: Request, line: &[u8], tx: &Sender<Pending>, ctx: &egui::Context, shared: &Shared) -> Response {
    let from = serde_json::from_slice::<RequestFrom>(line).ok().and_then(|line| line.from);
    let from = from.map(fc_core::remote::ClientHello::capped);
    let now_ms = fc_core::author::unix_ms_now();
    let key = match shared.change_clients(|registry| registry.saw(from.as_ref(), &req, now_ms)) {
        Ok(key) => key,
        Err(clients::Disconnected) => return Response::err(clients::DISCONNECTED),
    };
    let is_accepting = shared.is_accepting.load(Ordering::Relaxed);
    if req == Request::Hello {
        return Response::ok(hello_reply(is_accepting));
    }
    if !is_accepting {
        return Response::err(SERVER_STOPPED);
    }
    // A named agent deletion can wait for confirmation; anonymous callers use the ordinary timeout.
    let is_deletion = matches!(&req, Request::Apply { command, .. } if fc_core::remote::deletion(command).is_some());
    let timeout = if is_deletion && from.is_some() { ASK_TIMEOUT } else { REPLY_TIMEOUT };
    ask_ui(req, key, tx, ctx, timeout)
}

fn ask_ui(
    req: Request,
    from: Option<ClientKey>,
    tx: &Sender<Pending>,
    ctx: &egui::Context,
    timeout: Duration,
) -> Response {
    let (reply, answer) = mpsc::channel();
    let deadline = Instant::now() + timeout;
    if tx.send(Pending { req, reply, deadline, from }).is_err() {
        return Response::err("the app is closing");
    }
    ctx.request_repaint();
    match answer.recv_timeout(timeout + GRACE) {
        Ok(response) => response,
        Err(RecvTimeoutError::Timeout) => Response::err(format!(
            "the app did not answer within {} s (is its window minimized?); nothing was applied",
            timeout.as_secs()
        )),
        Err(RecvTimeoutError::Disconnected) => Response::err("the app is closing"),
    }
}
