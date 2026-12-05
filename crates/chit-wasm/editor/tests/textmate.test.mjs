// The VS Code extension's TextMate grammar
// (editors/vscode/syntaxes/chit.tmLanguage.json) against chit's reader, run
// by the same engine VS Code uses: vscode-textmate with Oniguruma.
import { test } from "node:test";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import vsctm from "vscode-textmate";
import oniguruma from "vscode-oniguruma";
import { check, merge, REPO } from "./golden.mjs";

// A token's innermost scope, as a kind; the scopes that only group pieces
// (the file, a whole tag) are unstyled.
const KINDS = {
  "comment.block.chit": "comment",
  "punctuation.definition.tag.begin.chit": "angleBracket",
  "punctuation.definition.tag.end.chit": "angleBracket",
  "punctuation.definition.tag.chit": "angleBracket",
  "entity.name.tag.chit": "tagName",
  "entity.other.attribute-name.chit": "attributeName",
  "keyword.operator.assignment.chit": "operator",
  "string.quoted.double.chit": "string",
  "support.constant.property-value.chit": "atom",
  "variable.other.chit": "variableName",
  "constant.character.escape.chit": "escape",
  "source.chit": null,
  "meta.tag.chit": null,
};

// TextMate reads a line at a time, so a tag must end on its line to be
// one; the reader lets a tag, or a quoted value, run on to the next.
const EXCEPTIONS = {
  "crates/chit/tests/syntax/cases/beyond-the-line.chit": { line: 2, why: "needs a look past the end of the line" },
};

const require = createRequire(import.meta.url);
const wasm = readFileSync(join(require.resolve("vscode-oniguruma"), "../onig.wasm")).buffer;
await oniguruma.loadWASM(wasm);
const registry = new vsctm.Registry({
  onigLib: Promise.resolve({
    createOnigScanner: (sources) => new oniguruma.OnigScanner(sources),
    createOnigString: (s) => new oniguruma.OnigString(s),
  }),
  loadGrammar: async () =>
    vsctm.parseRawGrammar(readFileSync(join(REPO, "editors/vscode/syntaxes/chit.tmLanguage.json"), "utf8"), "chit.tmLanguage.json"),
});
const grammar = await registry.loadGrammar("source.chit");

/** The grammar's tokens for `src`, as { line, from, to, kind }. */
function textmateTokens(src) {
  const out = [];
  let stack = vsctm.INITIAL;
  src.split(/\r\n?|\n/).forEach((text, i) => {
    const r = grammar.tokenizeLine(text, stack);
    for (const t of r.tokens) {
      const scope = t.scopes[t.scopes.length - 1];
      if (!(scope in KINDS)) throw new Error(`no kind for the scope ${scope}`);
      const to = Math.min(t.endIndex, text.length);
      if (KINDS[scope] && to > t.startIndex) out.push({ line: i + 1, from: t.startIndex, to, kind: KINDS[scope] });
    }
    stack = r.ruleStack;
  });
  return merge(out);
}

test("the TextMate grammar follows chit's reader on every chit in the repo", () => {
  check("TextMate", textmateTokens, EXCEPTIONS);
});
