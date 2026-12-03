//! fc-clip-host: the browser extension's native messaging host (DR15.1). The browser starts it and talks to it over
//! stdin and stdout (`fc_mcp::native_host`); stdout carries only those messages, and logs go to stderr.
//!
//! `fc-clip-host [--project <dir>] [--offline]`, like `fc-mcp`. The browser adds arguments of its own, which are
//! ignored.

use fc_mcp::native_host;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments = native_host::own_arguments(std::env::args().skip(1));
    let config = match fc_mcp::parse_args(arguments) {
        Ok(Some(config)) => config,
        Ok(None) => {
            eprintln!("usage: fc-clip-host [--project <dir>] [--offline]");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("fc-clip-host: {error}");
            return ExitCode::from(2);
        }
    };
    let limits = fc_mcp::limits::Limits::from_env();
    let mut server = fc_mcp::Server::with_limits(config.root, config.force_offline, limits);
    match native_host::run(&mut server, &mut std::io::stdin().lock(), &mut std::io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("fc-clip-host: {error}");
            ExitCode::FAILURE
        }
    }
}
