#!/usr/bin/env bash
# Fails if the committed docs don't match what the code generates, listing
# the files (`just build book` regenerates them), or if a page in docs/
# still says "To be written". Both run, so one failing doesn't hide the other.
set -uo pipefail
cd "$(dirname "$0")/../.."
status=0
cargo run -q -p chit-cli -- docs --check || status=1

# No page may say "To be written": a stub is either written or taken out.
if stubs=$(grep -rn --include='*.md' 'To be written' docs); then
    echo "$stubs" >&2
    echo "pages still to be written" >&2
    status=1
fi
exit $status
