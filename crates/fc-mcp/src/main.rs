//! fc-mcp: Frankencanvas MCP server (stdio). The app runs the same server as `modde mcp` ([`fc_mcp::run_stdio`]).

fn main() -> std::process::ExitCode {
    fc_mcp::run_stdio(std::env::args().skip(1))
}
