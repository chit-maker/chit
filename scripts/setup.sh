#!/usr/bin/env bash
# Checks the tools chit's build and tests need, and says how to get any that
# are missing. It changes nothing. Fails if something `just check` needs is
# missing; tools it doesn't (the book's) are reported but don't fail it.
set -uo pipefail
cd "$(dirname "$0")/.."

green=$'\e[32m' yellow=$'\e[33m' red=$'\e[31m' plain=$'\e[0m'
[ -t 1 ] || { green='' yellow='' red='' plain=''; }
missing=0

ok()   { printf '  %s[ ok ]%s %s\n' "$green" "$plain" "$1"; }
part() { printf '  %s[ -- ]%s %s\n' "$yellow" "$plain" "$1"; }
bad()  { printf '  %s[FAIL]%s %s\n' "$red" "$plain" "$1"; missing=$((missing + 1)); }

# needed NAME COMMAND HINT: a tool the core build needs.
needed() {
    if out=$(eval "$2" 2>/dev/null | head -1) && [ -n "$out" ]; then ok "$1: $out"; else bad "$1: $3"; fi
}
# optional NAME COMMAND HINT: a tool one part needs.
optional() {
    if out=$(eval "$2" 2>/dev/null | head -1) && [ -n "$out" ]; then ok "$1: $out"; else part "$1: $3"; fi
}

echo "Rust (the library and the chit command)"
needed cargo   "cargo --version" \
    "not on PATH; with Homebrew's rustup it's in /opt/homebrew/opt/rustup/bin (keg-only), else https://rustup.rs"
needed clippy  "cargo clippy --version" "rustup component add clippy"
needed rustfmt "cargo fmt --version"    "rustup component add rustfmt"

echo "Highlighter tests (cargo test runs them)"
needed node "node --version" "install Node (brew install node); without it cargo test only warns"
if [ -d crates/chit-wasm/editor/node_modules ]; then
    ok "editor packages: installed"
else
    part "editor packages: not yet installed; \`just test\` runs npm ci for them"
fi

echo "The browser build and the Python package (just check runs their tests)"
needed "wasm32 target" "rustup target list --installed 2>/dev/null | grep wasm32-unknown-unknown" \
    "rustup target add wasm32-unknown-unknown"
needed wasm-pack "wasm-pack --version" "cargo install wasm-pack"
needed uv        "uv --version"        "brew install uv, or https://docs.astral.sh/uv/"

echo "Dependencies (CI runs cargo deny; deny.toml)"
optional cargo-deny "cargo deny --version" "brew install cargo-deny, or cargo install cargo-deny"

echo "The book"
optional mdbook         "mdbook --version"         "cargo install mdbook; ~/.cargo/bin on PATH (the book)"
optional mdbook-mermaid "mdbook-mermaid --version" "cargo install mdbook-mermaid (the book's diagrams)"
optional rsvg-convert   "rsvg-convert --version"   "brew install librsvg (Chitty's PNGs, \`just brand\`)"

echo
if [ $missing -gt 0 ]; then
    printf '%s%d needed tool(s) missing%s\n' "$red" "$missing" "$plain"
    exit 1
fi
printf '%sready%s\n' "$green" "$plain"
