//! Host on this computer (collab-server.md §10): starts `fc-server` as a child process and, when `cloudflared` is
//! installed, a quick tunnel for a public `https://` link. Without it, the link works on the local network.
//!
//! `fc-server` is found next to the app (`fc_core::bundled::program`, so `target/debug/fc-server` in a dev build),
//! bound to a free port, and prints one JSON line on stdout with the address it listens on ([`parse_server_line`]).
//! `cloudflared tunnel --url <address>` prints the public address among its log lines on stderr
//! ([`parse_tunnel_url`]). Both stop when the session ends, when the app quits ([`Drop`]), or when told to.
//! // ponytail: a crash of the app leaves the two processes running; give them a pipe to die with later.

use std::io::{BufRead, BufReader};
use std::net::{IpAddr, UdpSocket};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const SERVER_START_TIMEOUT: Duration = Duration::from_secs(15);
const TUNNEL_START_TIMEOUT: Duration = Duration::from_secs(30);

pub struct Host {
    server: Child,
    tunnel: Option<Child>,
    /// How this app reaches its own server.
    pub local_url: String,
    /// What invite links carry: the tunnel, else the address on the local network.
    pub public_url: String,
    /// Whether `public_url` is on the internet (a tunnel), not just on the local network.
    pub is_public: bool,
}

impl Host {
    /// Starts the server with its rooms in `data_dir`, and a tunnel if `cloudflared` is installed. Blocking (a
    /// few seconds to half a minute): the caller runs it on a worker thread.
    pub fn start(data_dir: &Path) -> Result<Host, String> {
        let has_tunnel = has_cloudflared();
        // A server behind a tunnel listens on this computer only; without one it must be reachable from the network.
        let bind = if has_tunnel { "127.0.0.1:0" } else { "0.0.0.0:0" };
        let mut server = server_command(data_dir, bind)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .stdin(Stdio::null())
            .spawn()
            .map_err(|error| format!("could not start fc-server ({error}); build it with `cargo build -p fc-server`"))?;
        let lines = lines_of(server.stdout.take().ok_or("fc-server has no output")?);
        let url = match first_match(&lines, SERVER_START_TIMEOUT, parse_server_line) {
            Some(url) => url,
            None => {
                let _ = server.kill();
                return Err("fc-server didn't say where it listens".to_owned());
            }
        };
        let port = port_of(&url).ok_or_else(|| format!("fc-server said an address without a port: {url}"))?;
        let local_url = format!("http://127.0.0.1:{port}");
        if !has_tunnel {
            let public_url = match lan_address() {
                Some(ip) => format!("http://{}:{port}", host_of(ip)),
                None => local_url.clone(),
            };
            return Ok(Host { server, tunnel: None, local_url, public_url, is_public: false });
        }
        let mut tunnel = match tunnel_command(&local_url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn() {
            Ok(tunnel) => tunnel,
            Err(error) => {
                let _ = server.kill();
                return Err(format!("could not start cloudflared: {error}"));
            }
        };
        let log = lines_of(tunnel.stderr.take().ok_or("cloudflared has no output")?);
        match first_match(&log, TUNNEL_START_TIMEOUT, parse_tunnel_url) {
            Some(public_url) => Ok(Host { server, tunnel: Some(tunnel), local_url, public_url, is_public: true }),
            None => {
                let _ = tunnel.kill();
                let _ = server.kill();
                Err("cloudflared didn't open a tunnel (is this computer online?)".to_owned())
            }
        }
    }

    /// Stops the tunnel and the server.
    pub fn stop(&mut self) {
        if let Some(tunnel) = self.tunnel.as_mut() {
            let _ = tunnel.kill();
            let _ = tunnel.wait();
        }
        self.tunnel = None;
        let _ = self.server.kill();
        let _ = self.server.wait();
    }

    pub fn is_running(&mut self) -> bool {
        matches!(self.server.try_wait(), Ok(None))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The command that starts the server. The only place that knows its flags.
fn server_command(data_dir: &Path, bind: &str) -> Command {
    let mut command = fc_core::bundled::command("fc-server");
    command.arg("--listen").arg(bind).arg("--data").arg(data_dir);
    command
}

fn tunnel_command(local_url: &str) -> Command {
    let mut command = fc_core::bundled::command("cloudflared");
    command.args(["tunnel", "--no-autoupdate", "--url", local_url]);
    command
}

fn has_cloudflared() -> bool {
    fc_core::bundled::command("cloudflared")
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Reads a child's output line by line on a thread, so a full pipe never stops the child.
fn lines_of(output: impl std::io::Read + Send + 'static) -> Receiver<String> {
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            // Once nobody reads, the lines are dropped but still drained, so the child never blocks on its output.
            let _ = sender.send(line);
        }
    });
    receiver
}

fn first_match(lines: &Receiver<String>, timeout: Duration, parse: fn(&str) -> Option<String>) -> Option<String> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        let left = deadline.checked_duration_since(std::time::Instant::now())?;
        let line = lines.recv_timeout(left).ok()?;
        if let Some(found) = parse(&line) {
            return Some(found);
        }
    }
}

/// The address from the server's one JSON line, `{"url":"http://127.0.0.1:PORT"}`.
pub fn parse_server_line(line: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    let url = value.get("url")?.as_str()?;
    (super::http::is_server_address(url)).then(|| url.trim_end_matches('/').to_owned())
}

/// The `https://<words>.trycloudflare.com` address in one of `cloudflared`'s log lines.
pub fn parse_tunnel_url(line: &str) -> Option<String> {
    let start = line.find("https://")?;
    let rest = &line[start..];
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, ':' | '/' | '.' | '-'))).unwrap_or(rest.len());
    let url = &rest[..end];
    let host = url.strip_prefix("https://")?;
    (host.ends_with(".trycloudflare.com")
        && host.len() > ".trycloudflare.com".len()
        && !host.contains('/')
        && host != "api.trycloudflare.com")
        .then(|| url.to_owned())
}

fn port_of(url: &str) -> Option<u16> {
    url.rsplit_once(':')?.1.trim_end_matches('/').parse().ok()
}

fn host_of(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    }
}

/// This computer's address on the local network: the one the OS would use to reach the internet. A UDP "connect"
/// sends nothing; it only makes the OS pick the route.
pub fn lan_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_servers_json_line_gives_its_address() {
        assert_eq!(parse_server_line(r#"{"url":"http://127.0.0.1:41233"}"#).as_deref(), Some("http://127.0.0.1:41233"));
        assert_eq!(parse_server_line(" {\"url\":\"http://0.0.0.0:80/\"}\n").as_deref(), Some("http://0.0.0.0:80"));
        for line in ["", "listening on 127.0.0.1:4000", r#"{"port":4000}"#, r#"{"url":"file:///etc/passwd"}"#, r#"{"url":3}"#] {
            assert_eq!(parse_server_line(line), None, "{line:?}");
        }
        assert_eq!(port_of("http://127.0.0.1:41233"), Some(41233));
        assert_eq!(port_of("http://host"), None);
    }

    #[test]
    fn the_tunnels_address_is_found_in_its_log_and_nothing_else_counts() {
        let line = "2026-12-04T10:00:00Z INF |  https://quiet-fox-sings.trycloudflare.com                |";
        assert_eq!(parse_tunnel_url(line).as_deref(), Some("https://quiet-fox-sings.trycloudflare.com"));
        for line in [
            "INF Requesting new quick Tunnel on trycloudflare.com...",
            "https://api.trycloudflare.com/tunnel",
            "failed: https://api.trycloudflare.com",
            "https://evil.example.com/x.trycloudflare.com",
            "https://.trycloudflare.com",
            "",
        ] {
            assert_eq!(parse_tunnel_url(line), None, "{line:?}");
        }
    }
}
