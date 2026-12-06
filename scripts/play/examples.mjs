// The book's examples for the playground, run by scripts/play/build.sh with
// the playground's folder (node scripts/play/examples.mjs target/book/play).
//
// Each example is compiled for the book as the parity test compiles it
// (crates/chit-wasm/tests/parity.mjs): printer settings from its own .toml,
// else its folder's (or feature's) printer.toml; values from its own .json;
// files from its folder, and those the settings name. This copies those files
// into the playground's folder, under their paths in the repository, and
// writes:
//
//   files.json  { folder: { name: path } }: the files each folder's chits and
//               settings may read, by the name they use, and where each is
//               in the playground's folder. A link's `d` is one of these
//               folders (crates/chit-wasm/demo/link.js).
//   book.json   { settings: [toml], chits: { sha: { d, s, v } } }: for each
//               example's text (SHA-256, the newlines at the end taken off),
//               its folder, settings (an index into settings) and values, so
//               the book's playground buttons open it as the book prints it
//               (docs/chit-play.js).
//
// With --check it writes nothing, only checks that it keeps up with what
// `chit docs` prints (scripts/play/lint.sh, part of `just check`).
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";

const root = resolve(import.meta.dirname, "../..");
const out = resolve(process.argv.slice(2).find((a) => !a.startsWith("--")) ?? join(root, "target/book/play"));
const repo = (p) => relative(root, p).split("\\").join("/");
const ls = (dir) => (existsSync(dir) ? readdirSync(dir).sort() : []);

// [chit, folder whose printer.toml it shares], as the parity test finds them.
const cases = [];
for (const top of ["crates/chit/src/features", "crates/chit/src/modes"]) {
  for (const f of ls(join(root, top))) {
    const examples = join(root, top, f, "examples");
    for (const c of ls(examples).filter((n) => n.endsWith(".chit"))) cases.push([join(examples, c), join(root, top, f)]);
  }
}
for (const d of ["docs/start", "docs/guide/examples", "docs/readme"]) {
  for (const c of ls(join(root, d)).filter((n) => n.endsWith(".chit"))) cases.push([join(root, d, c), join(root, d)]);
}

const folders = {};
const settings = [];
const chits = {};
const sha = (text) => createHash("sha256").update(text.replace(/\n+$/, "")).digest("hex");

// Every file in a folder (but snapshots), by its path in the folder, leaving
// out a chit's picture (`name.png` beside `name.chit`).
function folderFiles(dir, into, prefix = "") {
  for (const name of ls(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) {
      if (name !== "snapshots") folderFiles(p, into, prefix + name + "/");
    } else if (!(name.endsWith(".png") && existsSync(p.replace(/\.png$/, ".chit")))) {
      into[prefix + name] = repo(p);
    }
  }
}

// The files a settings file names (fonts, logos), by the path as written,
// found from the folder the settings are read from.
function settingsFiles(toml, dir, into) {
  for (const [, path] of toml.matchAll(/"([^"\n]+\.[A-Za-z0-9]+)"/g)) {
    const p = resolve(dir, path);
    if (!repo(p).startsWith("..") && existsSync(p) && statSync(p).isFile()) into[path] = repo(p);
  }
}

function addSettings(toml) {
  const i = settings.indexOf(toml);
  return i >= 0 ? i : settings.push(toml) - 1;
}

for (const [chit, shared] of cases) {
  const dir = dirname(chit);
  const d = repo(dir);
  if (!folders[d]) folderFiles(dir, (folders[d] = {}));
  const entry = { d };
  const printer = [chit.replace(/\.chit$/, ".toml"), join(shared, "printer.toml")].find((p) => existsSync(p));
  if (printer) {
    const toml = readFileSync(printer, "utf8");
    settingsFiles(toml, dirname(printer), folders[d]);
    entry.s = addSettings(toml);
  }
  const values = chit.replace(/\.chit$/, ".json");
  if (existsSync(values)) entry.v = JSON.parse(readFileSync(values, "utf8"));
  chits[sha(readFileSync(chit, "utf8"))] = entry;
}

// The examples `chit docs` prints from crates/chit/src/docs.rs with settings,
// values or files of their own, read from there. Rust string literals:
const docsRs = readFileSync(join(root, "crates/chit/src/docs.rs"), "utf8");
function rustString(src, at) {
  if (src[at] !== '"') throw new Error(`no string at ${at} in docs.rs`);
  let s = "";
  let i = at + 1;
  for (; src[i] !== '"'; i++) {
    if (src[i] !== "\\") { s += src[i]; continue; }
    const c = src[++i];
    if (c === "\n") { while (/\s/.test(src[i + 1])) i++; continue; } // a line continuation
    s += { n: "\n", t: "\t", r: "\r", 0: "\0" }[c] ?? c;
  }
  return { text: s, end: i + 1 };
}
function constString(name) {
  const m = docsRs.indexOf(`const ${name}: &str =`);
  if (m < 0) throw new Error(`${name} isn't in crates/chit/src/docs.rs: update scripts/play/examples.mjs`);
  return rustString(docsRs, docsRs.indexOf('"', m)).text;
}
// The ("a", "b") pairs in the text from `from` to the next `]`.
function pairs(from) {
  const out = [];
  const end = docsRs.indexOf("]", from);
  let i = from;
  for (;;) {
    const open = docsRs.indexOf("(", i);
    if (open < 0 || open > end) return out;
    const a = rustString(docsRs, docsRs.indexOf('"', open));
    const b = rustString(docsRs, docsRs.indexOf('"', a.end));
    out.push([a.text, b.text]);
    i = docsRs.indexOf(")", b.end) + 1;
  }
}

// The Languages page: fonts from the repository's fonts folder.
const langToml = constString("LANGUAGES_PRINTER");
folders.fonts = {};
settingsFiles(langToml, join(root, "fonts"), folders.fonts);
const langPage = readFileSync(join(root, "docs/reference/languages.md"), "utf8");
for (const [, text] of langPage.matchAll(/^```chit\n([\s\S]*?)^```$/gm)) {
  chits[sha(text)] = { d: "fonts", s: addSettings(langToml) };
}

// The {params} page's example, with its values (PARAMS_GIVEN).
const given = docsRs.indexOf("const PARAMS_GIVEN");
if (given < 0) throw new Error("PARAMS_GIVEN isn't in crates/chit/src/docs.rs: update scripts/play/examples.mjs");
const fromDocs = [{ text: constString("PARAMS_EXAMPLE"), page: "params" }];
chits[sha(fromDocs[0].text)] = { v: Object.fromEntries(pairs(docsRs.indexOf("= &[", given) + 3)) };

// The {def} page's examples, with the files they read held in memory: each
// one with files gets a folder of its own, generated/def-<n>.
const generated = {};
const defStart = docsRs.indexOf("const DEF_EXAMPLES");
if (defStart < 0) throw new Error("DEF_EXAMPLES isn't in crates/chit/src/docs.rs: update scripts/play/examples.mjs");
const defs = docsRs.slice(defStart, docsRs.indexOf("\n];", defStart)).split("DefExample {").slice(1);
let offset = docsRs.indexOf("DefExample {", defStart);
defs.forEach((body, n) => {
  const at = offset;
  offset += "DefExample {".length + body.length;
  const chit = rustString(docsRs, docsRs.indexOf('"', docsRs.indexOf("chit:", at))).text;
  const list = pairs(docsRs.indexOf("files: &[", at) + "files: &[".length);
  fromDocs.push({ text: chit, page: "def" });
  if (!list.length) return;
  const d = `generated/def-${n + 1}`;
  folders[d] = {};
  for (const [name, content] of list) {
    folders[d][name] = `${d}/${name}`;
    generated[`${d}/${name}`] = content;
  }
  chits[sha(chit)] = { d };
});

// A check that this keeps up with docs.rs: each example read from it is on
// its page, and docs.rs gives settings, values or files of their own nowhere
// this doesn't know of (the examples' folders, Languages, {params}, {def}).
for (const { text, page } of fromDocs) {
  const md = readFileSync(join(root, `docs/reference/${page}.md`), "utf8");
  if (!md.includes("```chit\n" + text + "\n```")) throw new Error(`an example read from docs.rs isn't on docs/reference/${page}.md:\n${text}`);
}
const KNOWN = { "o.printer =": 3, "o.params =": 2, "o.source =": 1 };
for (const [what, n] of Object.entries(KNOWN)) {
  const found = docsRs.split(what).length - 1;
  if (found !== n) {
    throw new Error(`crates/chit/src/docs.rs sets \`${what}\` ${found} times, not ${n}: an example may be printed with settings, values or files the playground doesn't know of. Update scripts/play/examples.mjs.`);
  }
}
if (process.argv.includes("--check")) {
  console.log(`${Object.keys(chits).length} book examples known`);
  process.exit(0);
}

// Copy what the folders name; fonts go with their licences, as the OFL asks.
const copy = (p) => {
  mkdirSync(dirname(join(out, p)), { recursive: true });
  if (p in generated) writeFileSync(join(out, p), generated[p]);
  else copyFileSync(join(root, p), join(out, p));
};
const paths = new Set(Object.values(folders).flatMap((f) => Object.values(f)));
for (const p of paths) copy(p);
if ([...paths].some((p) => p.startsWith("fonts/"))) {
  for (const f of ls(join(root, "fonts")).filter((n) => n.startsWith("OFL-") || n === "README.md")) copy("fonts/" + f);
}

writeFileSync(join(out, "files.json"), JSON.stringify(folders, null, 1) + "\n");
writeFileSync(join(out, "book.json"), JSON.stringify({ settings, chits }) + "\n");
console.log(`${Object.keys(chits).length} book examples, ${Object.keys(folders).length} folders, ${paths.size} files`);
