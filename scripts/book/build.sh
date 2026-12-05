#!/usr/bin/env bash
# Regenerates the docs made from the code: the reference, the command pages,
# the book's sidebar, summary.html and language.md. Review and commit them.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo run -q -p chit-cli -- docs
