#!/usr/bin/env bash
# Tests the library and the `chit` command: the snapshots, the syntax golden
# file and, through Node, the highlighters. Arguments go to cargo test
# (`-p chit --test syntax`, a test's name).
set -euo pipefail
cd "$(dirname "$0")/../.."

# The highlighter tests need the editor's packages, which a fresh checkout or
# worktree hasn't got (node_modules is git-ignored). Without Node, cargo test
# only warns, so there's nothing to install.
editor=crates/chit-wasm/editor
if [ ! -d "$editor/node_modules" ] && command -v npm >/dev/null; then
    echo "installing the highlighter tests' packages (npm ci in $editor)"
    (cd "$editor" && npm ci --no-audit --no-fund --silent)
fi

# --no-fail-fast: every test binary runs, so one failure doesn't hide the rest.
cargo test --no-fail-fast "$@"
