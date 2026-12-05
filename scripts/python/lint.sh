#!/usr/bin/env bash
# Ruff on the Python, and clippy on the PyO3 crate, which isn't a default
# workspace member. All three run, so one failing doesn't hide the others.
set -uo pipefail
cd "$(dirname "$0")/../.."
command -v uv >/dev/null || { echo "uv isn't installed: see \`just setup\`" >&2; exit 1; }
status=0
cargo clippy -p chit-py --all-targets -- -D warnings || status=1
(cd crates/chit-py && uvx ruff check python tests) || status=1
(cd crates/chit-py && uvx ruff format --check python tests) || { echo "ruff: \`uvx ruff format python tests\` in crates/chit-py fixes these" >&2; status=1; }
exit $status
