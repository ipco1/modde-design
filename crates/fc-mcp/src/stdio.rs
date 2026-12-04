//! The server's stdio loop: reads one JSON-RPC message per line on stdin and writes each reply on stdout.
//!
//! Two programs run it: `fc-mcp` (for development and machines without the app) and the app itself as
//! `modde-design mcp ...`, so the zip ships one executable and the MCP server is always the app's own version.
//! stdout carries only protocol messages; logs go to stderr.

use std::io::Write;
use std::process::ExitCode;

/// Parses `args` (the arguments after the program name, or after `mcp`), then serves MCP over stdio until stdin
/// closes. `--help` prints the usage and succeeds; a bad argument prints it and fails with exit code 2.
pub fn run_stdio(args: impl IntoIterator<Item = String>) -> ExitCode {
    let cfg = match crate::parse_args(args) {
        Ok(Some(cfg)) => cfg,
        Ok(None) => {
            eprintln!("{}", crate::USAGE);
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("fc-mcp: {e}\n{}", crate::USAGE);
            return ExitCode::from(2);
        }
    };
    eprintln!(
        "fc-mcp {}: project {}{}{}",
        env!("CARGO_PKG_VERSION"),
        cfg.root.display(),
        if cfg.force_offline { " (offline)" } else { "" },
        if cfg.tools.is_everything() { String::new() } else { format!(" (tools: {})", cfg.tools.toolset) }
    );
    let limits = crate::limits::Limits::from_env();
    let mut server = crate::Server::with_limits(cfg.root, cfg.force_offline, limits);
    server.filter_tools(&cfg.tools);
    let mut stdin = std::io::stdin().lock();
    let mut stdout = std::io::stdout().lock();
    loop {
        let line = match crate::limits::read_request_line(&mut stdin) {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(e) => {
                eprintln!("fc-mcp: stdin: {e}");
                break;
            }
        };
        let reply = match line {
            crate::limits::Line::Text(text) => server.handle_line(&text),
            crate::limits::Line::TooLong(bytes) => Some(crate::request_too_large(bytes)),
        };
        if let Some(reply) = reply
            && writeln!(stdout, "{reply}").and_then(|()| stdout.flush()).is_err()
        {
            break; // The client went away.
        }
    }
    ExitCode::SUCCESS
}
