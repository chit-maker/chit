// The chit language for CodeMirror: a stream tokenizer that follows chit's
// reader (crates/chit/src/syntax.rs) with the default delimiters.
//
//   {name opt=value "quoted" $param}   a tag; {/name} closes it, {name/} closes itself
//   {name=value}                       the assignment form, e.g. {size=2x}
//   {$name}                            a parameter in text
//   {-- … --}  {— … —}                  a comment, which may span lines
//   \{                                 a literal brace (and \\{ a backslash, then a tag)
//
// Token kinds are names from @lezer/highlight's `tags`, so any CodeMirror
// theme colours them: comment, tagName, angleBracket, attributeName,
// operator, string, atom, variableName, escape. Text is unstyled.
//
// It is tested against what the reader itself finds in every chit in the
// repo (crates/chit/tests/syntax/expected.json): `npm test`. Each tag is
// parsed whole, as the reader does. A stream tokenizer sees one line at a
// time, so a tag is taken to end on its line: one that doesn't is text, as
// the reader has it when another `{` follows (the usual case while typing),
// and a quote that doesn't close ends at the line's first `}`, as the reader
// has it when the quote never closes.

import { StreamLanguage, StringStream } from "@codemirror/language";

const COMMENT_OPEN = /^\{(--|—)/;
const SPACE = /\s/;
const PARAM_NAME = /^[\p{Alphabetic}\p{N}_.\-]+$/u;

function startState() {
  // mode: text | comment | queue (the pieces of a tag parsed whole).
  return { mode: "text", queue: [] };
}

function copyState(s) {
  return { ...s, queue: s.queue.slice() };
}

/** From just after a `{` at `from`, where the reader ends the tag: the
 * column of its `}`, or -1 if the `{` is text. */
function tagEnd(line, from) {
  let quote = false;
  for (let j = from; j < line.length; j++) {
    const c = line[j];
    if (quote) {
      if (c === "\\" && j + 1 < line.length) j++;
      else if (c === '"') quote = false;
    } else if (c === '"') quote = true;
    else if (c === "}") return j;
    else if (c === "{") return -1;
  }
  if (!quote) return -1;
  // A quote that never closes: the first `}`, if no `{` comes before it.
  const close = line.indexOf("}", from), open = line.indexOf("{", from);
  return close >= 0 && (open < 0 || open > close) ? close : -1;
}

/** The reader's parse_tag on a tag's inside, `line[from..to]`: the marks it
 * makes, as [from, to, kind] in line columns, or { param } for `{$name}`. */
function parseTag(line, from, to) {
  const marks = [];
  const mark = (a, b, kind) => { if (b > a) marks.push([a, b, kind]); };
  let a = from, b = to;
  while (a < b && SPACE.test(line[a])) a++;
  while (b > a && SPACE.test(line[b - 1])) b--;
  if (line[a] === "$") return { param: PARAM_NAME.test(line.slice(a + 1, b)) };
  let closing = false;
  if (line[a] === "/") {
    mark(a, a + 1, "angleBracket");
    closing = true;
    a++;
    while (a < b && SPACE.test(line[a])) a++;
  }
  if (!closing && b > a && line[b - 1] === "/") {
    mark(b - 1, b, "angleBracket");
    b--;
    while (b > a && SPACE.test(line[b - 1])) b--;
  }
  const wordEnd = (i) => { while (i < b && !SPACE.test(line[i]) && line[i] !== "=") i++; return i; };
  // A value from `i`: the end of it, or -1 for a quote never closed.
  const value = (i) => {
    if (line[i] === '"') {
      for (let k = i + 1; k < b; k++) {
        if (line[k] === "\\") k += line.codePointAt(k + 1) > 0xffff ? 2 : 1;
        else if (line[k] === '"') { mark(i, k + 1, "string"); return k + 1; }
      }
      mark(i, b, "string");
      return -1;
    }
    let e = i;
    while (e < b && !SPACE.test(line[e])) e++;
    mark(i, e, line[i] === "$" && e > i + 1 ? "variableName" : "atom");
    return e;
  };
  let i = wordEnd(a);
  if (i === a) return { marks }; // an empty tag: an error
  mark(a, i, "tagName");
  if (line[i] === "=") {
    mark(i, i + 1, "operator");
    i = value(i + 1);
  }
  while (i >= 0) {
    while (i < b && SPACE.test(line[i])) i++;
    if (i >= b) break;
    if (line[i] === '"') { i = value(i); continue; }
    const e = wordEnd(i);
    if (line[e] === "=" && e < b) {
      mark(i, e, "attributeName");
      mark(e, e + 1, "operator");
      i = value(e + 1);
    } else {
      mark(i, e, line[i] === "$" ? "variableName" : "atom");
      i = e;
    }
  }
  return { marks: marks.sort((x, y) => x[0] - y[0]) };
}

function token(stream, s) {
  if (s.mode === "comment") {
    if (stream.match(/^.*?(--|—)\}/)) s.mode = "text";
    else stream.skipToEnd();
    return "comment";
  }
  if (s.mode === "queue") return queued(stream, s);
  // Text.
  if (stream.match("\\\\{", false)) {
    stream.pos += 2;
    return "escape";
  }
  if (stream.match("\\{")) return "escape";
  if (stream.match(COMMENT_OPEN)) {
    s.mode = "comment";
    return token(stream, s);
  }
  if (stream.peek() === "{") {
    const line = stream.string, open = stream.pos;
    const end = tagEnd(line, open + 1);
    if (end === -1) {
      stream.next();
      return null;
    }
    const parsed = parseTag(line, open + 1, end);
    s.queue = parsed.param
      ? [[open, end + 1, "variableName"]]
      : [[open, open + 1, "angleBracket"], ...(parsed.marks || []), [end, end + 1, "angleBracket"]];
    s.mode = "queue";
    return queued(stream, s);
  }
  // Plain text up to the next brace or backslash.
  if (!stream.match(/^[^{\\]+/)) stream.next();
  return null;
}

/** The next piece of a tag parsed whole; the gaps between are unstyled. */
function queued(stream, s) {
  const next = s.queue[0];
  if (stream.pos < next[0]) {
    stream.pos = next[0];
    return null;
  }
  s.queue.shift();
  stream.pos = next[1];
  // The last piece is always the tag's `}`.
  if (!s.queue.length) s.mode = "text";
  return next[2];
}

export const chit = StreamLanguage.define({
  name: "chit",
  startState,
  copyState,
  token,
  languageData: { commentTokens: { block: { open: "{--", close: "--}" } } },
});

/** Tokens for `src` as the editor sees them: one { line, from, to, kind }
 * per styled run, lines from 1 and columns in UTF-16 code units from 0.
 * Unstyled text is left out. For tests that compare grammars. */
export function tokens(src) {
  const out = [];
  const state = startState();
  // Lines end as in the editor and chit's reader: LF, CRLF or a lone CR.
  src.split(/\r\n?|\n/).forEach((text, i) => {
    const stream = new StringStream(text, 4, 2);
    while (!stream.eol()) {
      stream.start = stream.pos;
      const kind = token(stream, state);
      if (stream.pos === stream.start) stream.next();
      if (kind) {
        const last = out[out.length - 1];
        if (last && last.line === i + 1 && last.kind === kind && last.to === stream.start) last.to = stream.pos;
        else out.push({ line: i + 1, from: stream.start, to: stream.pos, kind });
      }
    }
  });
  return out;
}
