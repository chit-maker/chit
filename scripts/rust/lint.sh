#!/usr/bin/env bash
# Clippy, with warnings as errors, and rustfmt's check. Both run, so one
# failing doesn't hide the other.
set -uo pipefail
cd "$(dirname "$0")/../.."
status=0
cargo clippy --all-targets -- -D warnings || status=1
cargo fmt --check || { echo "rustfmt: \`cargo fmt\` fixes these" >&2; status=1; }
exit $status
