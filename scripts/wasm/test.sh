#!/usr/bin/env bash
# The parity test: builds the CLI and the browser build, then compiles every
# chit with both and compares bytes, PNG and problems (tests/parity.mjs).
set -euo pipefail
cd "$(dirname "$0")/../../crates/chit-wasm"
command -v wasm-pack >/dev/null || { echo "wasm-pack isn't installed: see \`just setup\`" >&2; exit 1; }
command -v node >/dev/null || { echo "Node isn't installed: see \`just setup\`" >&2; exit 1; }
npm test
