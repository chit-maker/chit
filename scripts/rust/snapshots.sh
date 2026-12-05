#!/usr/bin/env bash
# After an intended change: rewrites every snapshot that changed, then lists
# what changed. Review each one before committing.
#
# --no-fail-fast, because insta leaves the snapshots of a test binary after a
# failing one as they were.
set -uo pipefail
cd "$(dirname "$0")/../.."

# The highlighter tests need the editor's packages, as in test.sh.
editor=crates/chit-wasm/editor
if [ ! -d "$editor/node_modules" ] && command -v npm >/dev/null; then
    echo "installing the highlighter tests' packages (npm ci in $editor)"
    (cd "$editor" && npm ci --no-audit --no-fund --silent)
fi

INSTA_UPDATE=always cargo test --no-fail-fast
status=$?
git status --short -- '*.snap' '*.snap.png'
exit $status
