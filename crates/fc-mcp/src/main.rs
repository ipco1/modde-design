//! fc-mcp: Frankencanvas MCP server (stdio). OWNER: agent `mcp-server`.
//!
//! stdout carries only protocol messages (one JSON-RPC message per line); logs go to stderr.

use std::io::{BufRead, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let cfg = match fc_mcp::parse_args(std::env::args().skip(1)) {
        Ok(Some(cfg)) => cfg,
        Ok(None) => {
            eprintln!("{}", fc_mcp::USAGE);
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("fc-mcp: {e}\n{}", fc_mcp::USAGE);
            return ExitCode::from(2);
        }
    };
    eprintln!(
        "fc-mcp {}: project {}{}",
        env!("CARGO_PKG_VERSION"),
        cfg.root.display(),
        if cfg.force_offline { " (offline)" } else { "" }
    );
    let mut server = fc_mcp::Server::new(cfg.root, cfg.force_offline);
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                eprintln!("fc-mcp: stdin: {e}");
                break;
            }
        };
        if let Some(reply) = server.handle_line(&line)
            && writeln!(stdout, "{reply}").and_then(|()| stdout.flush()).is_err()
        {
            break; // The client went away.
        }
    }
    ExitCode::SUCCESS
}
