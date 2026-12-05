/**
 * ChitEditor: a CodeMirror 6 editor for chit, with highlighting and chit's
 * problems underlined.
 *
 *   <script src="editor.bundle.js"></script>
 *   const ed = ChitEditor.create(element, { content, onChange(text) {}, language: "chit" });
 *   (language "toml" for printer settings)
 *   ed.setProblems(out.problems);   // from Chit.compile(): underlines, hints on hover
 *   ed.setContent(text); ed.getContent();
 */

import { EditorView, basicSetup } from "codemirror";
import { EditorState } from "@codemirror/state";
import { HighlightStyle, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { toml } from "@codemirror/legacy-modes/mode/toml";
import { setDiagnostics } from "@codemirror/lint";
import { tags as t } from "@lezer/highlight";
import { chit, tokens } from "./chit-language.js";

const style = HighlightStyle.define([
  { tag: t.comment, color: "#8a8f98", fontStyle: "italic" },
  { tag: t.angleBracket, color: "#7a7f88" },
  { tag: t.tagName, color: "#1f6fbf", fontWeight: "600" },
  { tag: t.attributeName, color: "#8a5a00" },
  { tag: t.operator, color: "#7a7f88" },
  { tag: t.string, color: "#2a7d3c" },
  { tag: t.atom, color: "#a1447a" },
  { tag: t.variableName, color: "#b5520b", fontWeight: "600" },
  { tag: t.escape, color: "#c22" },
  { tag: t.number, color: "#a1447a" },
  { tag: t.bool, color: "#a1447a" },
  { tag: t.heading, color: "#1f6fbf", fontWeight: "600" },
  { tag: t.propertyName, color: "#8a5a00" },
]);

const LANGUAGES = { chit, toml: StreamLanguage.define(toml) };

/** A problem's place in the document: from its line and column (in
 * characters, from 1) to the end of the tag or word there. */
function range(doc, p) {
  const lineNo = Math.min(Math.max(p.line || 1, 1), doc.lines);
  const line = doc.line(lineNo);
  // Columns count characters; CodeMirror counts UTF-16 units.
  const chars = Array.from(line.text);
  const col = Math.min(Math.max((p.column || 1) - 1, 0), chars.length);
  const from = line.from + chars.slice(0, col).join("").length;
  const rest = line.text.slice(from - line.from);
  let len = rest.startsWith("{") ? rest.indexOf("}") + 1 : (rest.match(/^\S+/) || [""])[0].length;
  if (len <= 0) len = Math.min(1, rest.length);
  return { from, to: from + len };
}

function create(element, options = {}) {
  const onChange = options.onChange || null;
  element.textContent = "";
  const language = LANGUAGES[options.language || "chit"];
  const extensions = [basicSetup, language, syntaxHighlighting(style), EditorView.lineWrapping];
  if (onChange) {
    extensions.push(EditorView.updateListener.of((u) => { if (u.docChanged) onChange(u.state.doc.toString()); }));
  }
  const view = new EditorView({
    doc: options.content || "",
    extensions,
    parent: element,
  });
  return {
    view,
    getContent: () => view.state.doc.toString(),
    setContent(text) {
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } });
    },
    setProblems(problems) {
      const doc = view.state.doc;
      const diagnostics = (problems || []).filter((p) => !p.file && p.line).map((p) => ({
        ...range(doc, p),
        severity: p.level === "error" ? "error" : p.level === "warning" ? "warning" : "info",
        source: p.code,
        message: p.message + (p.help ? `\n${p.help}` : ""),
      }));
      view.dispatch(setDiagnostics(view.state, diagnostics));
    },
  };
}

export { create, tokens };
