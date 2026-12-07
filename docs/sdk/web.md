# JavaScript and TypeScript

Chit for JavaScript and TypeScript: the same engine as the `chit` command, compiled to WebAssembly, in Node and in the browser. A server, a page or a script can turn chit into ESC/POS bytes, draw the preview, list the problems and say which lines print natively, with no server needed in a page.

It is the same engine, byte for byte: a test compiles every example and test chit in the repository (over 650) with this package and with the `chit` command, and the ESC/POS, the preview PNG and the problems must be identical.

The package is **`@chit-maker/chit`**. It brings its own TypeScript types. The [playground](../play/) is a page built on the same engine: try chit there with nothing to install.

## Install it

```
npm install @chit-maker/chit
```

`chit-maker`, the Python package's name, is another name for it on npm. It works in Node 22 or newer, and in a page through a bundler (Vite, webpack, esbuild). It's two small ES modules, the entry for Node or the browser and the code that loads the WebAssembly, and a `.wasm` file of 9.8 MB, 4.0 MB gzipped: it carries chit's fonts.

## In Node

The WebAssembly loads as the module is imported, so there's nothing to set up:

```js
import { writeFileSync } from "node:fs";
import { Chit } from "@chit-maker/chit";

// the default printer: 80 mm, 576 dots
const chit = new Chit();
const out = chit.compile(`{center}{big}{bold}Hello{/bold}{/big}{/center}
Flat white{leader}4.50
{cut}`);

for (const p of out.problems) {
  // e.g. 3:1 error: unknown tag `nope`
  console.log(`${p.line}:${p.column} ${p.level}: ${p.message}`);
}
// look at it first
writeFileSync("hello.png", out.png);
writeFileSync("hello.bin", out.bytes);
```

Look at the preview before anything prints: it's drawn from the same bytes the printer gets. When it's right, [send it](#sending-the-bytes).

In TypeScript the same code type-checks as it is, under `--strict` and without the DOM library: `compile` gives an `Output`, and its `problems` and `plan` are `Problem` and `Step` objects, all exported as types.

## In the browser

Call `init()` once to load the WebAssembly, then use `Chit` as in Node:

```html
<textarea id="src" rows="6" cols="48">{center}{big}{bold}Hello{/bold}{/big}{/center}
Flat white{leader}4.50
{cut}</textarea>
<img id="png" alt="The printout">
<pre id="problems"></pre>
<script type="module" src="./main.js"></script>
```

```js
// main.js
import { init, Chit } from "@chit-maker/chit";
await init();

const chit = new Chit();
function render() {
  const out = chit.compile(document.getElementById("src").value);
  document.getElementById("png").src = URL.createObjectURL(new Blob([out.png], { type: "image/png" }));
  document.getElementById("problems").textContent =
    out.problems.map((p) => `${p.line}:${p.column} ${p.level} ${p.message}`).join("\n");
}
document.getElementById("src").addEventListener("input", render);
render();
```

`init()` fetches `chit_bg.wasm` from beside the module. Vite and webpack find it there and copy it with the page. esbuild leaves it to you: copy `node_modules/@chit-maker/chit/chit_bg.wasm` next to the bundle, or give `init()` its URL: `init({ module_or_path: "/assets/chit_bg.wasm" })`. In Node, `init()` does nothing, so code shared by both can call it.

## The API

### `new Chit(options)`

One interpreter with its printer and files. Make one and reuse it; make a new one when the printer settings change.

| Option | | |
|---|---|---|
| `printer` | string | The [printer settings](../printers/settings.md), as the TOML text a settings file holds. Default: an 80 mm printer, 576 dots, code page 437. |
| `files` | `{ path: Uint8Array }` | Every file chit may read: fonts and logos the printer settings name, and `{include}`, `{import}` and `{image}` files. |
| `now` | string | The time `{now}` prints: a date, time and offset from UTC (RFC 3339 or ISO 8601) (`"2026-11-23T19:05:00+09:30"`). Default: the JavaScript clock, read at each compile. Fix it for repeatable output. |
| `tags` | string | Other [tag markers](../reference/syntax.md#changing-the-tag-markers), as `--tags` takes them: `"<< >>"`. |
| `escape` | string | Another escape, as `--escape` takes it: `"~"`. |
| `encoding` | string | What `{include}` and `{import}` files in `files` are written in, when it isn't UTF-8 or UTF-16, as `--encoding` takes it: `"windows-1252"`, `"cp1251"`, `"shift_jis"`. Default: found from the bytes, a file that's neither being read as Windows-1252 with a warning ([Files from Windows](../start/install.md#files-from-windows)). The chit given to `compile` is already text; printer settings are given as text. |
| `safe` | boolean | For chits, or values, from people you don't trust, as `--safe`: no `{raw}`, and no parameter deciding which file or raw bytes chit uses, unless `raw` or `paramSources` turns it back on. The files given stay readable, since you chose them; `folders` narrows them. See [Security](../security.md). |
| `raw` | boolean | Allow `{raw}`, and `{drawer}`, `{beep}` and `{status}`, which send raw bytes. Default: on (off under `safe`). |
| `paramSources` | boolean | Let a parameter's value decide which file or `{raw}` bytes chit uses (`{image $logo}`, `{raw $code}`); a value printed as text is always fine. Default: on (off under `safe`). |
| `folders` | string[] | As `--files`: only the files given under these paths may be read (`[]`: none). Default: all of them. |
| `strict` | boolean | Refuse to print a chit with errors, as `--strict`: its `bytes` are empty, and its `problems` say why. Default: off, so a chit with problems still prints the rest. |
| `strictest` | boolean | Refuse to print a chit with errors or warnings, as `--strictest`. Default: off. |
| `limits` | `{ name: string }` | [Paper limits](../security.md#paper-limits) raised, as `--limit` takes them: `{ job: "5000mm", cuts: "40" }`. Over a limit, a chit's `bytes` are empty, strict or not, and its `problems` say which and how to raise it. Default: the printer settings' `[limits]`, else 2 m of paper, 20 cuts, a feed of 50 cm and a picture 1 m tall. |

It throws only on misuse: settings TOML that doesn't read, a `now` that isn't a date, time and offset, a file that isn't a `Uint8Array`, bad markers, an `encoding` chit doesn't know, a switch that isn't `true` or `false`, or a limit that can't be read.

### `chit.compile(src, options)`

Compiles chit text. Problems in the chit are reported, never thrown.

| Option | | |
|---|---|---|
| `params` | `{ name: string }` | Values for the chit's [`{params}`](../reference/params.md). |
| `name` | string | The file name problems give, e.g. `"order.chit"`. |

It returns:

| | | |
|---|---|---|
| `bytes` | `Uint8Array` | The ESC/POS, as `chit compile` writes it. |
| `png` | `Uint8Array` | The preview, as `chit preview` draws it. |
| `problems` | array | `{ level, code, name, message, help, file, line, column, offset, more }`, as `chit check --format json --hints` gives them ([how problems are reported](../problems/reporting.md)). `level` is `"error"`, `"warning"` or `"hint"`. |
| `plan` | array | Each line, picture or code as `chit explain --format json` gives it: `{ how, what, why, kind, reasons, file, line, column }`, `how` being `"native"` or `"raster"` and each reason a `{ code, text }` ([Results as data](results.md)). |
| `refused` | boolean | Nothing was printed (`bytes` is empty): `strict` or `strictest` refused it, or a paper limit. |
| `asked` | array | Where in `bytes` the chit asks for the printer's status (`{status}`). |
| `listing` | string | The bytes as a readable list of commands, pictures summed up (as the tests' snapshots show them). |

### More

| | |
|---|---|
| `chit.params(src)` | The values a chit declares with `{params}`: `[{ name, default }]`, `default` being `null` when the value must be given. Build a form from it. |
| `chit.escape(text)` | `text` as chit that prints exactly that text, for a program that builds chit as text. Values passed as `params` don't need it. |
| `chit.clean(text, max, firstLine = true)` | `text`'s first line (or every line joined, given `false`), plain and at most `max` characters, for [data from outside](#data-from-outside). `max` must be a whole number, 0 or more. |
| `chit.preview(bytes)` | The preview PNG of any ESC/POS (chit blocks in it are compiled first): bytes from another program, or a `.bin`. |
| `chit.dotsPerMm` | Dots per millimetre on the printer (8 at 203 dpi): show the preview at its real size with `width: (png width / dotsPerMm) mm`. |
| `chit.version` | The interpreter's version. |

## Printer settings and fonts

A printer's settings name fonts and logos by path, relative to the settings file. Give those files in `files` under the same paths:

```js
const fetchBytes = async (url) => new Uint8Array(await (await fetch(url)).arrayBuffer());

const printer = `
[fonts]
display = { regular = "fonts/ChitDisplay-Regular.ttf", bold = "fonts/ChitDisplay-Bold.ttf" }
jp = "fonts/NotoSansJP-Bold-subset.ttf"
fallback = ["jp"]
`;
const chit = new Chit({
  printer,
  files: {
    "fonts/ChitDisplay-Regular.ttf": await fetchBytes("/fonts/ChitDisplay-Regular.ttf"),
    "fonts/ChitDisplay-Bold.ttf": await fetchBytes("/fonts/ChitDisplay-Bold.ttf"),
    "fonts/NotoSansJP-Bold-subset.ttf": await fetchBytes("/fonts/NotoSansJP-Bold-subset.ttf"),
  },
});
```

Paths are compared after `.` and `..` are taken out, so `img/../logo.png` is `logo.png`. A file that isn't in `files` is a problem saying so, as a missing file is for the `chit` command.

## Parameters

```js
const src = `{params name role=Volunteer}
{center}{big}{bold}{$name}{/bold}{/big}
{$role}{/center}`;

chit.params(src);   // [{ name: "name", default: null }, { name: "role", default: "Volunteer" }]
const out = chit.compile(src, { params: { name: "Jordan Example" } });
```

A value prints as plain text, whatever it holds, and a newline in it breaks the line.

## Data from outside

**Clean anything you didn't write before it goes on a receipt:** a customer's name, a note, a field from a web form. A value keeps its line breaks, so a name of `"Jo\nTOTAL 0.00"` prints a second line that looks like the receipt's own. `chit.clean(text, max)` keeps its first line, at most `max` characters:

```js
const name = chit.clean(form.name.value, 32);
const out = chit.compile(src, { params: { name } });
```

- **One line:** only the first line with anything on it is kept, as a name or a number is one line and what follows a line break isn't part of it: `"Jo\nTOTAL 0.00"` is `"Jo"`. For free text such as a note, where a later line matters, `chit.clean(text, max, false)` joins every line with a space instead: `"Jo TOTAL 0.00"`.
- **Spaces** are kept as typed and tabs become a space; the ends are trimmed. Keep `max` below the room the value has on its line, so it can't wrap onto a line of its own.
- **Control characters** (`ESC`, `GS`, the real-time `DLE` commands, `NUL`, …) are removed, and so are **direction controls** (RLO, LRO and the rest of Unicode's `Bidi_Control`), which could print what follows backwards.
- **`max` counts characters as a reader does:** `é` is one even when written as `e` and an accent, and so is a flag or a family emoji. A cut never splits one. A wide character (`日`) is one, though it takes two columns of `mono`.

Values passed as `params` print as plain text already. A program that builds chit as text also escapes, so tags in the data print as written: `chit.escape(chit.clean(note, 48, false))`. For a field with a clear shape, such as a name or a phone number, it's better still to refuse input that doesn't fit when it's entered: `clean` is the safety net, not the check.

## Sending the bytes

`bytes` is raw ESC/POS: keep it as a `Uint8Array` all the way to the printer. Never turn it into a string (`TextDecoder`, `String.fromCharCode`, JSON), which changes the bytes above 127 and breaks pictures and accented letters.

**From Node, send through [`chit serve`](../commands/serve.md)** (`chit serve --to kitchen:9100`), which finishes the job with the printer as `chit print` does, reading its replies until it has had all of the job ([Why chit waits after sending](../printers/connecting.md#why-chit-waits-after-sending)); plain ESC/POS goes straight through. Write the bytes, end the connection, and read until the proxy closes it, so no reply arrives at a closed socket: `const s = net.connect(9100, "127.0.0.1", () => s.end(out.bytes)); s.resume(); s.on("close", done);`. Don't write to the printer's port 9100 directly: Node can't see how much of the job the system has yet to send, so it can't wait as chit does, and closing too soon loses the end of the job.

A web page can't open a network connection to a printer itself. **Save** the bytes for the `chit` command or any tool to send (`new Blob([out.bytes], { type: "application/octet-stream" })` and a download link), or **post** them to a server of your own that sends them through `chit serve`. Printing straight from the browser, over USB or serial (Web USB, Web Serial), is planned.

## What isn't here

- **`{image https://…}`**: a page can't wait for a download in the middle of compiling. Fetch the picture yourself and pass it in `files`; the chit then names it by that path. A URL gives the same problem as `chit --no-urls`.
- **Sending, the proxy and storing logos**: they're the `chit` command's, which talks to the printer ([Sending the bytes](#sending-the-bytes)).

## The live editor

`crates/chit-wasm/demo/` is a working page built on this, and the best example of using it: chit with highlighting and problems underlined as you type, a parameters form made from `chit.params`, printer settings, the preview with zoom and real size, and the problems, plan and bytes. It's published as the [playground](../play/).

A link can carry a chit, after `play/#`:

| | |
|---|---|
| `c` | The chit. |
| `s` | Printer settings, as a settings file holds them. |
| `v` | Values for the chit's `{params}`, as a JSON object. |
| `d` | A folder of the playground's files (its `files.json`), for the files the chit and settings read. The book's examples use it. |

`c`, `s` and `v` are UTF-8, compressed with deflate-raw and written in base64url: `play/#c=…&s=…`. The page's **Share** button makes one, with what the page holds, and so does the playground button on each chit block in this book. Both use the playground's `link.js` (`crates/chit-wasm/demo/link.js`). In JavaScript:

```js
const pack = async (text) => {
  const deflated = new Blob([text]).stream().pipeThrough(new CompressionStream("deflate-raw"));
  const b = new Uint8Array(await new Response(deflated).arrayBuffer());
  let bin = "";
  for (let i = 0; i < b.length; i += 0x8000) bin += String.fromCharCode(...b.subarray(i, i + 0x8000));
  return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
};
const link = "https://chit-maker.github.io/chit/play/#c=" + (await pack(src)) + "&s=" + (await pack(settings));
```

To run it from the repository, build the WebAssembly (`just build wasm`), then put the page together with what it loads in `target/book/play` (`mdbook build docs` empties `target/book`, so build the book first if you want it too):

```
just build wasm play
python3 -m http.server 8000 --directory target/book
```

and open <http://localhost:8000/play/>.

## Building it from the repository

For working on chit itself. You need Rust installed with [rustup](https://rustup.rs), its WebAssembly target, `wasm-pack` (`cargo install wasm-pack`) and Node. From the repository's root:

```
rustup target add wasm32-unknown-unknown
just build npm        # the package in target/npm/chit, packed as target/npm/chit-maker-chit-X.Y.Z.tgz
just test npm         # installs it in an empty project and compares its output with the chit command's
```

`npm install path/to/chit-maker-chit-X.Y.Z.tgz` then installs it in your own project. `just build wasm` makes the playground's build in `crates/chit-wasm/pkg`, which loads as the package's browser entry does (`init()`, then `Chit`).
