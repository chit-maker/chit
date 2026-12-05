#!/usr/bin/env bash
# Builds the library and the `chit` command (the workspace's default members).
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build "$@"
