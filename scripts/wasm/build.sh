#!/usr/bin/env bash
# Builds the browser build (crates/chit-wasm) into crates/chit-wasm/pkg.
set -euo pipefail
cd "$(dirname "$0")/../../crates/chit-wasm"
command -v wasm-pack >/dev/null || { echo "wasm-pack isn't installed: see \`just setup\`" >&2; exit 1; }
wasm-pack build --target web
