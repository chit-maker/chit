#!/usr/bin/env bash
# Builds the npm packages from the browser build (crates/chit-wasm) and packs
# them, into target/npm:
#   - @chit-maker/chit, the package: target/npm/chit, packed as
#     chit-maker-chit-X.Y.Z.tgz.
#   - chit-maker, another name for it, so the plain name is ours and gives the
#     real thing: target/npm/chit-maker, packed as chit-maker-X.Y.Z.tgz. It
#     depends on @chit-maker/chit at exactly this version and re-exports it.
#
# One build, wasm-pack's `web` target, serves Node and the browser: index.js for
# browsers and bundlers (`await init()` fetches the .wasm beside it), node.js
# for Node (reads the .wasm and loads it on import). The entry files, types and
# READMEs are in crates/chit-wasm/npm (the other name's in npm/alias); the
# version, licence and links come from the workspace's Cargo.toml.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
command -v wasm-pack >/dev/null || { echo "wasm-pack isn't installed: see \`just setup\`" >&2; exit 1; }
command -v node >/dev/null || { echo "Node isn't installed: see \`just setup\`" >&2; exit 1; }

src=crates/chit-wasm/npm
out=target/npm/chit
alias=target/npm/chit-maker
rm -rf target/npm
# --no-pack: the package.json and README are ours, not wasm-pack's.
wasm-pack build crates/chit-wasm --target web --release --no-pack \
    --out-dir "$root/$out" --out-name chit
rm -f "$out/.gitignore"
# wasm-bindgen declares `[Symbol.dispose]`, which only TypeScript's esnext
# library knows: a project on an older one fails its type check on our file
# unless it skips library checks. The method is still there to call.
grep -q '^    \[Symbol.dispose\](): void;$' "$out/chit.d.ts" \
    || { echo "chit.d.ts no longer declares [Symbol.dispose] as expected: check build.sh" >&2; exit 1; }
sed -i.orig '/^    \[Symbol.dispose\](): void;$/d' "$out/chit.d.ts" && rm "$out/chit.d.ts.orig"
# The loader's declarations name DOM types, which a Node project without the
# DOM library can't check: npm/init.d.ts declares them without, in their place.
grep -q '^export type InitInput = ' "$out/chit.d.ts" \
    || { echo "chit.d.ts no longer declares InitInput as expected: check build.sh" >&2; exit 1; }
sed -i.orig '/^export type InitInput = /,$d' "$out/chit.d.ts" && rm "$out/chit.d.ts.orig"
cat "$src/init.d.ts" >> "$out/chit.d.ts"
rm "$out/chit_bg.wasm.d.ts"
cp "$src"/{index.js,node.js,index.d.ts,README.md} LICENSE "$out/"
mkdir -p "$alias"
cp "$src"/alias/{index.js,index.d.ts,README.md} LICENSE "$alias/"

cargo metadata --no-deps --format-version 1 | node --input-type=module -e '
import { readFileSync, writeFileSync } from "node:fs";
const meta = JSON.parse(readFileSync(0, "utf8"));
const p = meta.packages.find((p) => p.name === "chit-wasm");
const common = {
  version: p.version,
  keywords: ["receipt", "printer", "thermal", "escpos", "esc-pos", "pos", "chit", "wasm"],
  license: p.license,
  homepage: p.homepage,
  repository: { type: "git", url: `git+${p.repository}.git` },
  bugs: `${p.repository}/issues`,
  type: "module",
  engines: { node: ">=22" },
};
const write = (dir, pkg) => writeFileSync(`${dir}/package.json`, JSON.stringify(pkg, null, 2) + "\n");
const [out, alias] = process.argv.slice(1);
write(out, {
  name: "@chit-maker/chit",
  description: "Chit, a small language for thermal receipt printers: its engine, built to WebAssembly",
  ...common,
  exports: {
    ".": { types: "./index.d.ts", node: "./node.js", default: "./index.js" },
    "./chit_bg.wasm": "./chit_bg.wasm",
    "./package.json": "./package.json",
  },
  main: "./node.js",
  browser: "./index.js",
  types: "./index.d.ts",
  files: ["index.js", "node.js", "index.d.ts", "chit.js", "chit.d.ts", "chit_bg.wasm"],
  sideEffects: ["./node.js"],
  publishConfig: { access: "public" },
});
// Its one entry imports @chit-maker/chit by name, so Node and bundlers choose
// that package'"'"'s entry by their own conditions.
write(alias, {
  name: "chit-maker",
  description: "Another name for @chit-maker/chit: chit, a small language for thermal receipt printers",
  ...common,
  exports: {
    ".": { types: "./index.d.ts", default: "./index.js" },
    "./package.json": "./package.json",
  },
  main: "./index.js",
  types: "./index.d.ts",
  files: ["index.js", "index.d.ts"],
  sideEffects: false,
  dependencies: { "@chit-maker/chit": p.version },
});
' "$out" "$alias"

(cd target/npm && npm pack ./chit ./chit-maker --pack-destination . --silent >/dev/null)
ls target/npm/*.tgz
