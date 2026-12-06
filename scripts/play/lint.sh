#!/usr/bin/env bash
# Fails if the playground's list of the book's examples has fallen behind
# what `chit docs` prints: an example printed with settings, values or files
# that scripts/play/examples.mjs doesn't know of would open in the playground
# without them.
set -euo pipefail
cd "$(dirname "$0")/../.."
command -v node >/dev/null || { echo "Node isn't installed: see \`just setup\`" >&2; exit 1; }
node scripts/play/examples.mjs --check
