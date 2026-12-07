// The browser build is the same engine as the `chit` command.
//
// Every chit in the features' and the mode pages' `examples/` and `tests/`, the core, font,
// code-page, language and showcase tests, and the book's own examples, compiled two
// ways: with the WebAssembly build (`pkg/`, loaded in Node) and with the
// CLI (`target/debug/chit`). The ESC/POS bytes and the preview PNG must be
// the same byte for byte, the problems the same as `chit check --format
// json --hints` gives, and the plan as `chit explain --format json` gives
// it. All four come from the CLI in one JSON (`chit compile --format json
// --hints`) too, and must be the same there.
//
// Each chit is run as `crates/chit/tests/inside/features.rs` runs it: printer
// settings from `<name>.toml` next to it, else its folder's (or feature's)
// `printer.toml`, else the default printer; files relative to the chit's
// folder; parameters from `<name>.json` next to it (`--param` for the CLI,
// `params` for the browser); `{now}` at a fixed time. The CLI gets `--no-urls`, since the
// browser can't fetch: both then report `{image https://…}` the same way. A chit with
// the caller's switches (`<name>.switches`) is left to the CLI and Python, which read
// the disk: here the files given are the caller's own, and `safe` leaves them readable.
// The switches themselves are checked at the end.
//
// Then a few chits made here: includes in other encodings, and chits
// written with other tag markers and escape (`tags`, `escape`; `--tags`,
// `--escape`), from markers.json.
//
// Run from crates/chit-wasm: `npm test` (which builds both first). With
// CHIT_NPM set to a folder where the npm package is installed, the package's
// build is tested instead of `pkg/`, loaded as `import "@chit-maker/chit"` loads it
// in Node (scripts/npm/test.sh).

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, relative, resolve } from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "../../..");
const cli = join(root, "target/debug", process.platform === "win32" ? "chit.exe" : "chit");
const NOW = "2026-11-23T19:05:00+09:30";

const { Chit } = await loadChit();

async function loadChit() {
  if (process.env.CHIT_NPM) {
    // Resolved from that folder with Node's conditions, as an app there would import it.
    const entry = createRequire(join(resolve(process.env.CHIT_NPM), "package.json")).resolve("@chit-maker/chit");
    console.log(`testing the npm package: ${entry}`);
    return import(pathToFileURL(entry).href);
  }
  const pkg = await import("../pkg/chit_wasm.js");
  await pkg.default({ module_or_path: readFileSync(join(here, "../pkg/chit_wasm_bg.wasm")) });
  return pkg;
}

const ls = (dir) => (existsSync(dir) ? readdirSync(dir).sort() : []);
const chitsIn = (dir) => ls(dir).filter((f) => f.endsWith(".chit")).map((f) => join(dir, f));

// [chit, folder whose printer.toml it shares]
const cases = [];
for (const top of ["crates/chit/src/features", "crates/chit/src/modes"]) {
  const folders = join(root, top);
  for (const f of ls(folders)) {
    for (const kind of ["examples", "tests"]) {
      for (const c of chitsIn(join(folders, f, kind))) cases.push([c, join(folders, f)]);
    }
  }
}
for (const t of ["core", "fonts", "codepages", "languages", "showcase"]) {
  const dir = join(root, "crates/chit/tests", t);
  for (const kind of ["examples", "tests"]) {
    for (const c of chitsIn(join(dir, kind))) cases.push([c, dir]);
  }
}
for (const d of ["docs/start", "docs/guide/examples", "docs/readme"]) {
  const dir = join(root, d);
  for (const c of chitsIn(dir)) cases.push([c, dir]);
}

// Every file under `dir` (but snapshots), by its path relative to `dir`.
function filesUnder(dir, into, prefix = "") {
  for (const name of ls(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) {
      if (name !== "snapshots") filesUnder(p, into, prefix + name + "/");
    } else {
      into[prefix + name] = new Uint8Array(readFileSync(p));
    }
  }
  return into;
}

// The files a printer settings file names (fonts, logos), by the path as written.
function printerFiles(toml, into) {
  const dir = dirname(toml);
  for (const [, path] of readFileSync(toml, "utf8").matchAll(/"([^"\n]+\.[A-Za-z0-9]+)"/g)) {
    const p = resolve(dir, path);
    if (existsSync(p) && statSync(p).isFile()) into[path] = new Uint8Array(readFileSync(p));
  }
  return into;
}

const run = (args, cwd) => {
  try {
    return execFileSync(cli, args, { cwd, stdio: ["ignore", "pipe", "pipe"], maxBuffer: 1 << 28 });
  } catch (e) {
    if (e.stdout === undefined || e.status === null) throw e;
    return e.stdout; // `chit check` exits 1 on errors; its JSON is still the answer.
  }
};

const tmp = mkdtempSync(join(tmpdir(), "chit-parity-"));
// A file that isn't there is missing from the disk for one, from the
// files given (`chit::source::NOT_GIVEN`) for the other.
const alike = (p) => ({
  ...p,
  message: p.message.replace("there's no such file", "not among the files given"),
});
const same = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);

let failed = 0;
let skipped = 0;
for (const [chit, folder] of cases) {
  if (existsSync(chit.replace(/\.chit$/, ".switches"))) {
    skipped++;
    continue;
  }
  const dir = dirname(chit);
  const name = basename(chit);
  const own = chit.replace(/\.chit$/, ".toml");
  const printer = [own, join(folder, "printer.toml")].find((p) => existsSync(p));

  const files = filesUnder(dir, {});
  if (printer) printerFiles(printer, files);
  const wasm = new Chit({ printer: printer && readFileSync(printer, "utf8"), files, now: NOW });
  const paramsFile = chit.replace(/\.chit$/, ".json");
  const params = existsSync(paramsFile) ? JSON.parse(readFileSync(paramsFile, "utf8")) : {};
  const out = wasm.compile(readFileSync(chit, "utf8"), { name, params });

  const paramArgs = Object.entries(params).flatMap(([k, v]) => ["--param", `${k}=${v}`]);
  const common = ["--now", NOW, "--no-urls", ...(printer ? ["--printer", printer] : []), ...paramArgs];
  const bin = join(tmp, "out.bin");
  const png = join(tmp, "out.png");
  // A job a limit refuses writes no bytes: none, not the last chit's.
  rmSync(bin, { force: true });
  run(["compile", name, "-o", bin, ...common], dir);
  run(["preview", name, "-o", png, ...common], dir);
  const problems = JSON.parse(run(["check", name, "--format", "json", "--hints", ...common], dir).toString());
  const plan = JSON.parse(run(["explain", name, "--format", "json", ...common], dir).toString()).plan;
  const all = JSON.parse(run(["compile", name, "--format", "json", "--hints", ...common], dir).toString());

  const why = [];
  if (!same(out.bytes, existsSync(bin) ? readFileSync(bin) : new Uint8Array())) why.push("bytes differ");
  if (!same(out.png, readFileSync(png))) why.push("PNG differs");
  const a = JSON.stringify(out.problems.map(alike));
  const b = JSON.stringify(problems.map(alike));
  if (a !== b) why.push(`problems differ:\n    wasm: ${a}\n    cli:  ${b}`);
  if (JSON.stringify(out.plan) !== JSON.stringify(plan)) why.push("plan differs from `chit explain --format json`");
  // The browser's preview of the bytes is the CLI's preview of them too.
  if (!same(wasm.preview(out.bytes), readFileSync(png))) why.push("preview(bytes) differs");
  // `chit compile --format json`: the same again, in one.
  const b64 = (u8) => Buffer.from(u8).toString("base64");
  if (all.bytes !== b64(out.bytes)) why.push("compile --format json: bytes differ");
  if (all.png !== b64(out.png)) why.push("compile --format json: PNG differs");
  if (JSON.stringify(all.problems.map(alike)) !== a) why.push("compile --format json: problems differ");
  if (JSON.stringify(all.plan) !== JSON.stringify(out.plan)) why.push("compile --format json: plan differs");
  if (all.refused !== out.refused || JSON.stringify(all.asked) !== JSON.stringify(out.asked)) why.push("compile --format json: refused or asked differs");

  const label = relative(root, chit);
  if (why.length) {
    failed++;
    console.log(`not ok  ${label}\n  ${why.join("\n  ")}`);
  } else if (process.env.VERBOSE) {
    console.log(`ok      ${label}`);
  }
}

// Included files in other encodings and with other line ends, given to
// the browser build as bytes in `files`: the same bytes and problems as
// the CLI reading them from the disk, with `encoding` as `--encoding`.
const cp1251 = (s) => Buffer.from([...s].map((c) => (c >= "А" && c <= "я" ? c.codePointAt(0) - 0x410 + 0xc0 : c.codePointAt(0))));
const encCases = [
  {
    label: "a UTF-16 include, a Windows-1252 one and one with lone CRs, in a UTF-8 chit",
    main: "{include a.chit}\n{include b.chit}\n{include c.chit}\n",
    files: {
      "a.chit": Buffer.concat([Buffer.from([0xff, 0xfe]), Buffer.from("Café{leader}€4.50\r\n", "utf16le")]),
      "b.chit": Buffer.from("Crème brûlée\n", "latin1"),
      "c.chit": Buffer.from("Tea\r\rEnd\r"),
    },
  },
  {
    label: "includes in cp1251, given",
    main: "Привет\n{include a.chit}\n",
    mainBytes: cp1251("Привет\n{include a.chit}\n"),
    files: { "a.chit": cp1251("Чай{leader}4.50\n") },
    encoding: "cp1251",
  },
];
for (const c of encCases) {
  const dir = join(tmp, "enc", String(encCases.indexOf(c)));
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "main.chit"), c.mainBytes ?? c.main);
  const files = {};
  for (const [name, bytes] of Object.entries(c.files)) {
    writeFileSync(join(dir, name), bytes);
    files[name] = new Uint8Array(bytes);
  }
  const wasm = new Chit({ files, now: NOW, ...(c.encoding ? { encoding: c.encoding } : {}) });
  const out = wasm.compile(c.main, { name: "main.chit" });
  const common = ["--now", NOW, "--no-urls", ...(c.encoding ? ["--encoding", c.encoding] : [])];
  const bin = join(dir, "out.bin");
  run(["compile", "main.chit", "-o", bin, ...common], dir);
  const problems = JSON.parse(run(["check", "main.chit", "--format", "json", "--hints", ...common], dir).toString());
  const why = [];
  if (!same(out.bytes, readFileSync(bin))) why.push("bytes differ");
  const a = JSON.stringify(out.problems.map(alike));
  const b = JSON.stringify(problems.map(alike));
  if (a !== b) why.push(`problems differ:\n    wasm: ${a}\n    cli:  ${b}`);
  if (!c.encoding && !out.problems.some((p) => p.code === "C054" && p.file === "b.chit")) why.push(`no C054 for b.chit: ${a}`);
  if (c.encoding && out.problems.length) why.push(`problems: ${a}`);
  if (why.length) {
    failed++;
    console.log(`not ok  ${c.label}\n  ${why.join("\n  ")}`);
  }
}
// Other tag markers and escape: the browser build's `tags` and `escape`
// against `--tags` and `--escape` on each command, with the bytes, PNG and
// problems compared. Includes are read with the same markers unless they
// say `syntax=default`; the problems point into the chit as written. The
// cases are in markers.json, which the Python package's parity test reads too.
const markerCases = JSON.parse(readFileSync(join(here, "markers.json"), "utf8"));
for (const c of markerCases) {
  const dir = join(tmp, "markers", String(markerCases.indexOf(c)));
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "main.chit"), c.main);
  const files = {};
  for (const [name, text] of Object.entries(c.files ?? {})) {
    writeFileSync(join(dir, name), text);
    files[name] = new Uint8Array(Buffer.from(text));
  }
  const params = c.params ?? {};
  const wasm = new Chit({ files, now: NOW, tags: c.tags, ...(c.escape ? { escape: c.escape } : {}) });
  const out = wasm.compile(c.main, { name: "main.chit", params });
  const common = [
    "--now", NOW, "--no-urls", "--tags", c.tags,
    ...(c.escape ? ["--escape", c.escape] : []),
    ...Object.entries(params).flatMap(([k, v]) => ["--param", `${k}=${v}`]),
  ];
  const bin = join(dir, "out.bin");
  const png = join(dir, "out.png");
  run(["compile", "main.chit", "-o", bin, ...common], dir);
  run(["preview", "main.chit", "-o", png, ...common], dir);
  const problems = JSON.parse(run(["check", "main.chit", "--format", "json", "--hints", ...common], dir).toString());
  const why = [];
  if (!same(out.bytes, readFileSync(bin))) why.push("bytes differ");
  if (!same(out.png, readFileSync(png))) why.push("PNG differs");
  const a = JSON.stringify(out.problems.map(alike));
  const b = JSON.stringify(problems.map(alike));
  if (a !== b) why.push(`problems differ:\n    wasm: ${a}\n    cli:  ${b}`);
  // The markers took: each chit turns bold on (ESC E 1) with them.
  if (!Buffer.from(out.bytes).includes(Buffer.from([0x1b, 0x45, 0x01]))) why.push("no bold: the markers weren't read");
  if (why.length) {
    failed++;
    console.log(`not ok  ${c.label}\n  ${why.join("\n  ")}`);
  } else if (process.env.VERBOSE) {
    console.log(`ok      ${c.label}`);
  }
}

try {
  new Chit({ encoding: "klingon" });
  failed++;
  console.log("not ok  a bad encoding was taken");
} catch (e) {
  if (!String(e.message).includes("`klingon` isn't an encoding")) {
    failed++;
    console.log(`not ok  a bad encoding's message: ${e.message}`);
  }
}

// Markers a chit could be read two ways with are refused.
for (const [tags, escape] of [["<< <", undefined], ["<< >>", "<~"], ["<< >>", ">>"]]) {
  try {
    new Chit({ tags, ...(escape ? { escape } : {}) });
    failed++;
    console.log(`not ok  markers ${tags} ${escape} were taken`);
  } catch (e) {}
}

// `safe` and its switches: each refused, then turned back on by its own switch.
const job = "{include parts/a.chit}\n{raw 1b 40}\n{params p=parts/a.chit}{include $p}\n";
const given = { "parts/a.chit": new Uint8Array(Buffer.from("from parts")) };
const errs = (config) =>
  new Chit({ files: given, now: NOW, ...config })
    .compile(job, {})
    .problems.filter((p) => p.level === "error")
    .map((p) => p.code)
    .join(" ");
for (const [config, want] of [
  [{}, ""],
  [{ safe: true }, "C024 C062"],
  [{ safe: true, folders: [] }, "C028 C024 C062"],
  [{ safe: true, raw: true, paramSources: true }, ""],
  [{ safe: true, raw: true, paramSources: true, folders: ["other"] }, "C063 C063"],
  [{ raw: false }, "C024"],
  [{ paramSources: false }, "C062"],
]) {
  const got = errs(config);
  if (got !== want) {
    failed++;
    console.log(`not ok  switches ${JSON.stringify(config)}: ${got}, not ${want}`);
  }
}
// `strict` refuses a chit with errors, `strictest` one with warnings too: no bytes, the problems kept.
for (const [src, config, printed] of [
  ["hi {nosuch}", {}, true],
  ["hi {nosuch}", { strict: true }, false],
  ["\u2605", { strict: true }, true],
  ["\u2605", { strictest: true }, false],
]) {
  const out = new Chit({ now: NOW, ...config }).compile(src, {});
  if ((out.bytes.length > 0) !== printed || out.problems.length === 0) {
    failed++;
    console.log(`not ok  ${JSON.stringify(config)} on ${src}: ${out.bytes.length} bytes`);
  }
}
// Over a paper limit nothing prints, strict or not; `limits` raises it, as `--limit` does.
for (const [config, printed] of [
  [{}, false],
  [{ limits: { feed: "600mm" } }, true],
  [{ printer: '[limits]\nfeed = "600mm"\n' }, true],
]) {
  const out = new Chit({ now: NOW, ...config }).compile("{feed 600mm}", {});
  if ((out.bytes.length > 0) !== printed) {
    failed++;
    console.log(`not ok  limits ${JSON.stringify(config)}: ${out.bytes.length} bytes`);
  }
}
try {
  new Chit({ limits: { job: "5m" } });
  failed++;
  console.log("not ok  a limit that can't be read was taken");
} catch (e) {}
// Without `now`, `{now}` is the clock's time at each compile.
const year = new Chit({}).compile("{now format=\"%Y\"}", {}).listing;
if (!year.includes(String(new Date().getFullYear()))) {
  failed++;
  console.log(`not ok  {now} without \`now\`: ${year}`);
}
try {
  new Chit({ safe: "yes" });
  failed++;
  console.log("not ok  a switch that isn't true or false was taken");
} catch (e) {}

// `clean` is the library's: the same answers as its own tests, and a bad `max` throws.
for (const [text, max, want, firstLine] of [
  ["Jo\r\nTOTAL   0.00", 40, "Jo"],
  ["\n\nJo\nSmith", 40, "Jo"],
  ["Jo\r\nTOTAL   0.00", 40, "Jo TOTAL   0.00", false],
  ["Jo\r\nTOTAL   0.00", 40, "Jo", true],
  ["‮00.0\x1b@", 40, "00.0@"],
  ["Réne", 2, "Ré"],
  ["Jo Smith", 3, "Jo"],
]) {
  const got = firstLine === undefined ? new Chit({}).clean(text, max) : new Chit({}).clean(text, max, firstLine);
  if (got !== want) {
    failed++;
    console.log(`not ok  clean(${JSON.stringify(text)}, ${max}, ${firstLine}) gave ${JSON.stringify(got)}`);
  }
}
for (const max of [-1, 2.5, NaN]) {
  try {
    new Chit({}).clean("Jo", max);
    failed++;
    console.log(`not ok  clean took max ${max}`);
  } catch (e) {
    if (!String(e.message).includes("`max` must be")) {
      failed++;
      console.log(`not ok  clean's message for max ${max}: ${e.message}`);
    }
  }
}

const total = cases.length - skipped + encCases.length + markerCases.length;
console.log(`\n${total - failed} of ${total} chits the same from the browser build and the CLI (chit ${new Chit({}).version}); ${skipped} with switches left to the CLI and Python.`);
process.exit(failed ? 1 : 0);
