#!/usr/bin/env bash
# Prepares a worktree for this multi-agent run: a private cargo build dir seeded with hard links to already-built
# dependencies, so the first build only compiles our three crates and costs almost no disk.
#
# Why private: worktrees sharing one build dir overwrite each other's fc-core/fc-app/fc-mcp artifacts (same package
# names), which gives stale "Fresh" builds. The seed holds only third-party dependencies, which never rebuild as long
# as every worktree uses the same profile settings below.
#
# Run once from the worktree root: bash /home/longrun/.t3/projects/kiroween1/docs/agents/setup-worktree.sh
set -euo pipefail

SEED=/home/longrun/.t3/fc-dep-seed/debug
root=$(git rev-parse --show-toplevel)
cd "$root"

mkdir -p .cargo
cat > .cargo/config.toml <<'EOF'
[build]
build-dir = "{workspace-root}/target/build"
incremental = false
[profile.dev]
debug = "line-tables-only"
[profile.dev.package."*"]
debug = false
EOF

if [ ! -d target/build/debug/deps ]; then
    mkdir -p target/build/debug
    cp -al "$SEED/deps" "$SEED/build" "$SEED/.fingerprint" target/build/debug/
fi
echo "worktree ready: build dir $root/target/build (dependencies hard-linked from $SEED)"
