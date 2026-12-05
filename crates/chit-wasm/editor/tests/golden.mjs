// The golden file every chit highlighter is tested against: what chit's own
// reader finds in every chit in the repo (crates/chit/tests/syntax.rs writes
// it). A highlighter's tokens are compared with it file by file.

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";

export const REPO = join(dirname(fileURLToPath(import.meta.url)), "../../../..");
const GOLDEN = join(REPO, "crates/chit/tests/syntax/expected.json");

/** Each corpus file: { path, src, expected: [{ line, from, to, kind }] }. */
export function corpus() {
  const golden = JSON.parse(readFileSync(GOLDEN, "utf8"));
  const stale = "the golden file is out of date: INSTA_UPDATE=always cargo test -p chit --test syntax";
  return Object.entries(golden).map(([path, rows]) => ({
    path,
    src: (() => {
      try { return readFileSync(join(REPO, path), "utf8"); } catch { assert.fail(`${path} is gone; ${stale}`); }
    })(),
    expected: rows.flatMap(([line, ...toks]) => toks.map(([from, to, kind]) => ({ line, from, to, kind }))),
  }));
}

/** Join touching runs of the same kind on a line, as the golden file does. */
export function merge(tokens) {
  const out = [];
  for (const t of tokens) {
    if (t.from === t.to) continue;
    const last = out[out.length - 1];
    if (last && last.line === t.line && last.kind === t.kind && last.to === t.from) last.to = t.to;
    else out.push({ ...t });
  }
  return out;
}

/** Every token of `actual` and `expected` from line `from` on is dropped. */
const before = (toks, line) => (line ? toks.filter((t) => t.line < line) : toks);

/** Compare a highlighter with the golden file for every corpus file.
 * `exceptions`: { [path]: { line, why } }, differences allowed from that
 * line on. Fails listing the first differences, with the text they cover. */
export function check(name, tokensOf, exceptions = {}) {
  const failures = [];
  const files = corpus();
  for (const [path, ex] of Object.entries(exceptions)) {
    assert.ok(files.some((f) => f.path === path), `${name}: the exception for ${path} names no corpus file`);
    assert.ok(ex.why, `${name}: the exception for ${path} needs a reason`);
  }
  const same = (a, e) => a.length === e.length && a.every((t, i) => ["line", "from", "to", "kind"].every((k) => t[k] === e[i][k]));
  for (const f of files) {
    const ex = exceptions[f.path];
    if (ex && same(tokensOf(f.src), f.expected)) failures.push(`${f.path}: agrees now, so drop its exception`);
    const actual = before(tokensOf(f.src), ex?.line);
    const expected = before(f.expected, ex?.line);
    const show = (t) => {
      const text = f.src.split(/\r\n?|\n/)[t.line - 1]?.slice(t.from, t.to);
      return `${t.line}:${t.from}-${t.to} ${t.kind} ${JSON.stringify(text)}`;
    };
    const n = Math.max(actual.length, expected.length);
    for (let i = 0; i < n; i++) {
      const a = actual[i], e = expected[i];
      if (a && e && a.line === e.line && a.from === e.from && a.to === e.to && a.kind === e.kind) continue;
      failures.push(`${f.path}\n    reader: ${e ? show(e) : "(nothing more)"}\n    ${name}: ${a ? show(a) : "(nothing more)"}`);
      break;
    }
  }
  assert.ok(
    failures.length === 0,
    `${name} disagrees with chit's reader in ${failures.length} file(s); fix the grammar ` +
      `(or, if the language changed, regenerate the golden file first: INSTA_UPDATE=always cargo test -p chit --test syntax):\n  ` +
      failures.slice(0, 20).join("\n  "),
  );
  return files.length;
}
