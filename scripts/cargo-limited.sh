#!/usr/bin/env bash
# Runs cargo within the owner's build limits on the Linux machine (owner, 2026-12-02): one build at a time, at most
# 5 cores and 8 GB of memory for cargo and everything it starts. Every agent and every worktree builds through it:
#
#   scripts/cargo-limited.sh build --workspace
#   scripts/cargo-limited.sh test --workspace
#   scripts/cargo-limited.sh clippy --workspace --all-targets
#
# A second build waits on the lock until the first one ends. All builds share the main checkout's `target/`, so a
# worktree never recompiles every dependency. The Windows twin is `scripts/cargo-limited.ps1`.
set -euo pipefail

MAIN_CHECKOUT=/home/longrun/.t3/projects/kiroween1
LOCK_FILE=/tmp/modde-cargo.lock
MAX_JOBS=5
MAX_MEMORY=8G
CPUS=0-4

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$MAIN_CHECKOUT/target}"
export CARGO_BUILD_JOBS=$MAX_JOBS

exec flock "$LOCK_FILE" \
    systemd-run --user --scope --quiet -p MemoryMax=$MAX_MEMORY -p MemorySwapMax=0 -p AllowedCPUs=$CPUS \
    nice -n 10 cargo "$@"
