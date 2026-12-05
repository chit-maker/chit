#!/usr/bin/env bash
# Clippy on the browser build, which isn't a default workspace member, so the
# rust part's lint leaves it out.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo clippy -p chit-wasm --all-targets -- -D warnings
