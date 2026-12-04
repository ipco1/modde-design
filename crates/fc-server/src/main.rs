//! `fc-server`: the live collaboration server. `fc-server --help` lists the flags.
//!
//! The first line on standard output, once it listens, is one JSON object (`fc_sync::protocol::Listening`):
//! `{"event":"listening","url":"http://127.0.0.1:41233","port":41233,"protocol":1}`, plus `"admin_token"` when the
//! server made one up and `"public_url"` when it was given one. Everything else it says goes to standard error.

use fc_server::{Config, Plugins};
use std::io::Write;
use tokio::io::AsyncReadExt;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{}", fc_server::config::HELP);
        return;
    }
    let config = match Config::from_args(args, |name| std::env::var(name).ok()) {
        Ok(config) => config,
        Err(message) => {
            eprintln!("fc-server: {message}");
            std::process::exit(2);
        }
    };
    let exit_with_stdin = config.exit_when_stdin_closes;
    let plugins = match Plugins::self_hosted(&config.data_dir) {
        Ok(plugins) => plugins,
        Err(error) => {
            eprintln!("fc-server: can't use the data folder {}: {error}", config.data_dir.display());
            std::process::exit(1);
        }
    };
    let server = match fc_server::start(config, plugins).await {
        Ok(server) => server,
        Err(error) => {
            eprintln!("fc-server: can't listen: {error}");
            std::process::exit(1);
        }
    };
    let line = serde_json::to_string(&server.listening()).expect("the listening line serializes");
    println!("{line}");
    let _ = std::io::stdout().flush();
    eprintln!("fc-server: listening on {}", server.url());
    wait_for_stop(exit_with_stdin).await;
    eprintln!("fc-server: stopping");
    server.shutdown().await;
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
