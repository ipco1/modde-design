//! fc-mcp: Frankencanvas MCP server (stdio).
//!
//! stdout carries only protocol messages (one JSON-RPC message per line); logs go to stderr.

use std::io::Write;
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
        "fc-mcp {}: project {}{}{}",
        env!("CARGO_PKG_VERSION"),
        cfg.root.display(),
        if cfg.force_offline { " (offline)" } else { "" },
        if cfg.tools.is_everything() { String::new() } else { format!(" (tools: {})", cfg.tools.toolset) }
    );
    let limits = fc_mcp::limits::Limits::from_env();
    let mut server = fc_mcp::Server::with_limits(cfg.root, cfg.force_offline, limits);
    server.filter_tools(&cfg.tools);
    let mut stdin = std::io::stdin().lock();
    let mut stdout = std::io::stdout().lock();
    loop {
        let line = match fc_mcp::limits::read_request_line(&mut stdin) {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(e) => {
                eprintln!("fc-mcp: stdin: {e}");
                break;
            }
        };
        let reply = match line {
            fc_mcp::limits::Line::Text(text) => server.handle_line(&text),
            fc_mcp::limits::Line::TooLong(bytes) => Some(fc_mcp::request_too_large(bytes)),
        };
        if let Some(reply) = reply
            && writeln!(stdout, "{reply}").and_then(|()| stdout.flush()).is_err()
        {
            break; // The client went away.
        }
    }
    ExitCode::SUCCESS
}
