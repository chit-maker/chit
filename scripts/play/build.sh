#!/usr/bin/env bash
# Puts the playground, the live editor in crates/chit-wasm/demo, together in
# one folder that a static server can serve as it is: the page and its
# scripts, the browser build (`just build wasm` first), the repository files
# the page names (Chitty, its examples), and the book's examples with the
# files they read and how the book prints them (scripts/play/examples.mjs).
# Repository files keep their paths in the repository.
#
# The folder is target/book/play, where the book's site publishes it
# (book.yml); `mdbook build docs` empties target/book, so build the book
# first. Another folder can be given: scripts/play/build.sh /tmp/play
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)

# The folder, made absolute from where this was run, before anything moves.
# It's emptied first, so inside the repository only a folder under target/
# will do.
out=${1:-$root/target/book/play}
case $out in /*) ;; *) out=$PWD/$out ;; esac
out=${out%/}
case "$out/" in */./* | */../*) echo "give the folder without . or .. in it: $out" >&2; exit 1 ;; esac
case "$out/" in
    "$root/target/"?*) ;;
    "$root"/*) echo "won't empty $out: inside the repository, the playground goes under target/" >&2; exit 1 ;;
esac
# Anywhere, only a new folder or an earlier playground is emptied.
if [ -e "$out" ] && [ ! -f "$out/pkg/chit_wasm_bg.wasm" ] && [ -n "$(ls -A "$out" 2>/dev/null)" ]; then
    echo "won't empty $out: it isn't empty and doesn't hold an earlier playground" >&2
    exit 1
fi
cd "$root"

demo=crates/chit-wasm/demo
pkg=crates/chit-wasm/pkg
[ -f "$pkg/chit_wasm_bg.wasm" ] || { echo "no browser build in $pkg: run \`just build wasm\` first" >&2; exit 1; }
# A browser build older than the code it's built from is out of date.
newer=$(find crates/chit/src crates/chit/fonts crates/chit/hyphenation crates/chit-wasm/src Cargo.lock crates/chit/Cargo.toml crates/chit-wasm/Cargo.toml -newer "$pkg/chit_wasm_bg.wasm" -type f | head -1)
if [ -n "$newer" ]; then
    echo "the browser build in $pkg is older than $newer: run \`just build wasm\` first" >&2
    exit 1
fi
command -v node >/dev/null || { echo "Node isn't installed: see \`just setup\`" >&2; exit 1; }

rm -rf "$out"
mkdir -p "$out/pkg"
cp "$demo/index.html" "$demo/editor.bundle.js" "$demo/link.js" "$out/"
cp "$pkg/chit_wasm.js" "$pkg/chit_wasm_bg.wasm" "$out/pkg/"

# The repository files the page names: each quoted path under docs/ or
# crates/, so the page's own list is the only one.
missing=0
for f in $(grep -oE '"(docs|crates)/[^"]+\.[A-Za-z0-9]+"' "$demo/index.html" | tr -d '"' | sort -u); do
    if [ -f "$f" ]; then
        mkdir -p "$out/$(dirname "$f")"
        cp "$f" "$out/$f"
    else
        echo "the page names $f, which isn't there" >&2
        missing=1
    fi
done
[ $missing -eq 0 ] || exit 1

node scripts/play/examples.mjs "$out"

# The licences of what the page, its editor and the browser build carry.
lic=$out/licences
mkdir -p "$lic"
cp LICENSE "$lic/chit-LICENSE.txt"
cp "$demo/editor.bundle.licences.txt" "$lic/editor-packages.txt"
cp crates/chit/fonts/noto-emoji/OFL.txt "$lic/noto-emoji-OFL.txt"
cp crates/chit/fonts/printer-a/OFL.txt "$lic/chit-printer-a-OFL.txt"
cp crates/chit/fonts/spleen/LICENSE "$lic/spleen-LICENSE.txt"
command -v cargo >/dev/null || { echo "cargo isn't installed: see \`just setup\`" >&2; exit 1; }
{
    cat <<'TEXT'
The chit playground, and what it carries

chit, this page and the browser build: MIT (chit-LICENSE.txt).

The editor (editor.bundle.js): CodeMirror and Lezer, with the packages they
use, each with its licence in editor-packages.txt.

Built into the browser build (pkg/chit_wasm_bg.wasm):
- Noto Emoji, monochrome: SIL Open Font License 1.1 (noto-emoji-OFL.txt).
- Chit Printer A, a modified version of Iosevka: SIL Open Font License 1.1
  (chit-printer-a-OFL.txt).
- Spleen, by Frederic Cambus: BSD 2-Clause (spleen-LICENSE.txt).
- Hyphenation patterns for British and US English, from the TeX hyph-utf8
  package, as the hyphenation crate ships them. Each pattern file's header
  gives its licence (https://github.com/hyphenation/tex-hyphen); the British
  one, hyph-en-gb.tex by Dominik Wujastyk and Graham Toal, is MIT.
- The Rust crates below, under the licences their authors give.

The fonts the examples use are in ../fonts, each with its licence.

Rust crates in the browser build (name, version, licence):
TEXT
    cargo tree -p chit-wasm --target wasm32-unknown-unknown -e normal --prefix none -f '{p}|{l}' \
        | sed -E 's/ \(\*\)$//; s/ \(proc-macro\)//; s/ \([^)]*\/[^)]*\)//' | grep -v '^chit' | sort -u | tr '|' '\t' | sed 's/^/  /'
} > "$lic/THIRD-PARTY.txt"
echo "playground in $out ($(du -sh "$out" | awk '{print $1}'))"
