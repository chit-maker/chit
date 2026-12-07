#!/usr/bin/env bash
# The npm packages as people get them: builds and packs both (build.sh),
# installs the two tarballs into an empty project outside the repository, and
# runs smoke.mjs there against the chit command. Then tsc checks
# crates/chit-wasm/npm/test/types.ts against the installed packages' types, as
# a strict Node project with no DOM library and no skipLibCheck would (that
# folder pins TypeScript and Node's types). With PARITY=1, the parity test too
# (crates/chit-wasm/tests/parity.mjs), every chit compiled with the installed
# package; the wasm part's test already runs it on the same build, so only
# the release does both.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
command -v node >/dev/null || { echo "Node isn't installed: see \`just setup\`" >&2; exit 1; }

scripts/npm/build.sh
cargo build -q -p chit-cli
types=$root/crates/chit-wasm/npm/test
if [ ! -d "$types/node_modules" ]; then
    echo "installing the type check's packages (npm ci in $types)"
    (cd "$types" && npm ci --no-audit --no-fund --silent)
fi
# The repository as Node on this system names it (C:/… under Git Bash).
repo=$(pwd -W 2>/dev/null || pwd)

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
version=$(node -p 'require("./target/npm/chit/package.json").version')
(
    cd "$tmp"
    echo '{ "name": "smoke", "private": true, "type": "module" }' > package.json
    # Both at once, so chit-maker's dependency is met by the tarball beside it.
    npm install --silent --no-audit --no-fund \
        "$root/target/npm/chit-maker-chit-$version.tgz" "$root/target/npm/chit-maker-$version.tgz"
    cp "$root/scripts/npm/smoke.mjs" .
    CHIT_REPO="$repo" node smoke.mjs
    cp "$types/types.ts" .
    node "$types/node_modules/typescript/bin/tsc" --noEmit --strict --module nodenext --lib es2022 \
        --typeRoots "$types/node_modules/@types" --types node types.ts
    echo "types.ts type-checks against both packages"
)
if [ "${PARITY:-}" = 1 ]; then
    cd crates/chit-wasm
    CHIT_NPM="$tmp" node tests/parity.mjs
fi
