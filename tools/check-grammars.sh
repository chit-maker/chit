#!/bin/sh
# Every chit highlighter against chit's reader, for CI: checks the golden
# file is up to date, installs the highlighters' test packages, and runs
# their tests (CodeMirror's tokenizer, the book's highlight.js, the VS Code
# extension's TextMate grammar).
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
cargo test -q -p chit --test syntax
cd crates/chit-wasm/editor
npm ci --no-audit --no-fund
npm test
