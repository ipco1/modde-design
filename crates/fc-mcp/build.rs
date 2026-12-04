//! Writes the git commit the server is built from into `FC_GIT_COMMIT`, so `serverInfo.version` shows it and a
//! stale `target/debug/fc-mcp` is easy to spot. "unknown" outside a git checkout.

use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8(output.stdout).ok()?.trim().to_owned())
}

fn main() {
    // The remote builder (scripts/builder/slot-run.sh) passes the sender's commit, because it rewrites its own
    // `.git/HEAD` on every run and watching that would rebuild fc-mcp and every test that links it each time.
    println!("cargo:rerun-if-env-changed=FC_GIT_COMMIT");
    if let Ok(commit) = std::env::var("FC_GIT_COMMIT") {
        println!("cargo:rustc-env=FC_GIT_COMMIT={commit}");
        return;
    }
    let commit = git(&["rev-parse", "--short=10", "HEAD"]).unwrap_or_else(|| "unknown".to_owned());
    let is_dirty = git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|status| !status.is_empty());
    let suffix = if is_dirty { "-dirty" } else { "" };
    println!("cargo:rustc-env=FC_GIT_COMMIT={commit}{suffix}");
    // A new commit moves HEAD's log; rebuild then. (Uncommitted edits rebuild the crate anyway when they touch it.)
    if let Some(git_dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        println!("cargo:rerun-if-changed={git_dir}/HEAD");
        println!("cargo:rerun-if-changed={git_dir}/logs/HEAD");
    }
}
