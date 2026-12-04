//! The server as a program: flags in, the listening line out, then serve until stopped.
//!
//! Two programs run it: `fc-server` (a VPS, development) and the app as `modde-design serve ...`, so the zip ships
//! one executable. The first line on standard output, once it listens, is one JSON object
//! (`fc_sync::protocol::Listening`): `{"event":"listening","url":"http://127.0.0.1:41233","port":41233,"protocol":1}`,
//! plus `"admin_token"` when the server made one up and `"public_url"` when it was given one. Everything else it says
//! goes to standard error.

use crate::{Config, Plugins};
use std::io::Write;
use std::process::ExitCode;
use tokio::io::AsyncReadExt;

/// Parses `args` (after the program name, or after `serve`), serves until Ctrl+C, SIGTERM or (with
/// `--exit-when-stdin-closes`) the end of standard input. `--help` prints the flags; a bad flag exits with code 2.
pub fn run_cli(args: Vec<String>) -> ExitCode {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{}", crate::config::HELP);
        return ExitCode::SUCCESS;
    }
    let config = match Config::from_args(args, |name| std::env::var(name).ok()) {
        Ok(config) => config,
        Err(message) => {
            eprintln!("fc-server: {message}");
            return ExitCode::from(2);
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("fc-server: can't start its runtime: {error}");
            return ExitCode::FAILURE;
        }
    };
    runtime.block_on(serve(config))
}

async fn serve(config: Config) -> ExitCode {
    let exit_with_stdin = config.exit_when_stdin_closes;
    let plugins = match Plugins::self_hosted(&config.data_dir) {
        Ok(plugins) => plugins,
        Err(error) => {
            eprintln!("fc-server: can't use the data folder {}: {error}", config.data_dir.display());
            return ExitCode::FAILURE;
        }
    };
    let server = match crate::start(config, plugins).await {
        Ok(server) => server,
        Err(error) => {
            eprintln!("fc-server: can't listen: {error}");
            return ExitCode::FAILURE;
        }
    };
    let line = serde_json::to_string(&server.listening()).expect("the listening line serializes");
    println!("{line}");
    // The app reads this line to learn the port; a failed flush shows up as "didn't say where it listens" there.
    let _ = std::io::stdout().flush();
    eprintln!("fc-server: listening on {}", server.url());
    wait_for_stop(exit_with_stdin).await;
    eprintln!("fc-server: stopping");
    server.shutdown().await;
    ExitCode::SUCCESS
}

/// Returns on Ctrl+C, on SIGTERM, or (when asked) when standard input ends, which is how a child process learns that
/// its parent app is gone.
async fn wait_for_stop(exit_with_stdin: bool) {
    let stdin_closed = async {
        if !exit_with_stdin {
            return std::future::pending::<()>().await;
        }
        let mut stdin = tokio::io::stdin();
        let mut buffer = [0_u8; 256];
        while matches!(stdin.read(&mut buffer).await, Ok(read) if read > 0) {}
    };
    #[cfg(unix)]
    let terminated = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminated = std::future::pending::<()>();
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        () = terminated => {}
        () = stdin_closed => {}
    }
}
