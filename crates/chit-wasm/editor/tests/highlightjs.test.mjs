// The book's highlight.js definition (docs/chit-highlight.js) against chit's
// reader, on highlight.js 10.1.1, the version mdBook bundles.
import { test } from "node:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import vm from "node:vm";
import hljs from "highlight.js/lib/core.js";
import { check, merge, REPO } from "./golden.mjs";

const KINDS = {
  comment: "comment",
  punctuation: "angleBracket",
  title: "tagName",
  attr: "attributeName",
  operator: "operator",
  string: "string",
  literal: "atom",
  variable: "variableName",
  symbol: "escape",
};

vm.runInNewContext(readFileSync(join(REPO, "docs/chit-highlight.js"), "utf8"), { hljs });

/** highlight.js's HTML back into { line, from, to, kind }: the innermost
 * span's class is the kind; text outside any span is unstyled. */
export function hljsTokens(src) {
  const html = hljs.highlight("chit", src).value;
  const out = [];
  const stack = [];
  let line = 1, col = 0;
  const text = (s) => {
    const kind = stack[stack.length - 1];
    // A line ends at LF, CRLF or a lone CR, as chit's reader takes them.
    for (const [k, part] of s.replace(/\r(?!\n)/g, "\n").split("\n").entries()) {
      if (k > 0) { line++; col = 0; }
      const shown = part.replace(/\r$/, "");
      if (kind && shown.length) out.push({ line, from: col, to: col + shown.length, kind });
      col += part.length;
    }
  };
  const unescape = (s) => s.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&#x27;/g, "'").replace(/&amp;/g, "&");
  for (const piece of html.split(/(<span class="[^"]*">|<\/span>)/)) {
    const open = piece.match(/^<span class="hljs-([^"]*)">$/);
    if (open) {
      const kind = KINDS[open[1]];
      if (!kind) throw new Error(`no kind for the class hljs-${open[1]}`);
      stack.push(kind);
    } else if (piece === "</span>") stack.pop();
    else text(unescape(piece));
  }
  return merge(out);
}

test("highlight.js is mdBook's version", () => {
  if (!hljs.versionString.startsWith("10.")) throw new Error(`highlight.js ${hljs.versionString}; mdBook bundles 10.1.1`);
});

test("highlight.js follows chit's reader on every chit in the repo", () => {
  check("highlight.js", hljsTokens);
});
