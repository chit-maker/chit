#!/usr/bin/env bash
# The Python package's tests, parity with the CLI among them. uv rebuilds the
# package first when the Rust has changed. Arguments go to pytest.
set -euo pipefail
cd "$(dirname "$0")/../../crates/chit-py"
command -v uv >/dev/null || { echo "uv isn't installed: see \`just setup\`" >&2; exit 1; }
uv run pytest -q "$@"
