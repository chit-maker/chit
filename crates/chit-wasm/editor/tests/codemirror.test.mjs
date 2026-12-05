// The CodeMirror tokenizer (chit-language.js) against chit's reader.
import { test } from "node:test";
import { tokens } from "../chit-language.js";
import { check } from "./golden.mjs";

// A stream tokenizer sees one line at a time, so it takes a tag to end on
// its line; the reader lets a tag, or a quoted value, run on to the next.
const EXCEPTIONS = {
  "crates/chit/tests/syntax/cases/beyond-the-line.chit": { line: 2, why: "needs a look past the end of the line" },
};

test("CodeMirror follows chit's reader on every chit in the repo", () => {
  check("CodeMirror", tokens, EXCEPTIONS);
});
