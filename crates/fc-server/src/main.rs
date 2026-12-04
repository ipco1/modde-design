//! `fc-server`: the live collaboration server. `fc-server --help` lists the flags. The app runs the same server as
//! `modde-design serve` ([`fc_server::run_cli`]), which is what "Host on this computer" starts.

fn main() -> std::process::ExitCode {
    fc_server::run_cli(std::env::args().skip(1).collect())
}
