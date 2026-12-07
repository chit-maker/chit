# chit-wasm

The chit interpreter for JavaScript, built to WebAssembly: the same engine as the `chit` command, in a browser or Node.

## Build

Needs rustup's toolchain with the `wasm32-unknown-unknown` target, and `wasm-pack` (`cargo install wasm-pack`):

```
cd crates/chit-wasm
wasm-pack build --target web      # writes pkg/ (git-ignored)
```

It isn't one of the workspace's default members, so plain `cargo test` doesn't need any of this.

## Use

Published to npm as `@chit-maker/chit`, with `chit-maker` as another name for it (`scripts/npm/build.sh` makes both from this build and `crates/chit-wasm/npm`). The full guide is the book's [JavaScript and TypeScript](../../docs/sdk/web.md) page.

```js
import init, { Chit } from "./pkg/chit_wasm.js";
await init();                       // in Node: await init({ module_or_path: fs.readFileSync("pkg/chit_wasm_bg.wasm") })

const chit = new Chit({
  printer: tomlText,                // optional: the printer settings, as a settings file holds them
  files: { "fonts/x.ttf": bytes },  // optional: path -> Uint8Array
  now: "2026-11-23T19:05:00+09:30", // optional: date, time and offset; default the JavaScript clock
  tags: "<< >>", escape: "~",       // optional: other tag markers, as --tags and --escape
});
const out = chit.compile(src, { params: { name: "Jo" }, name: "order.chit" }); // both optional
out.bytes     // Uint8Array: the ESC/POS
out.problems  // [{ level, code, name, message, help, file, line, column, offset, more }], as `chit check --format json --hints`
out.plan      // [{ how: "native" | "raster", what, why }], as `chit explain`
out.png       // Uint8Array: the preview, as `chit preview` draws it
out.listing   // string: the bytes as a readable list of commands
chit.params(src)      // [{ name, default }]: what the chit declares with {params}
chit.escape(text)     // text as chit that prints exactly that text
chit.clean(text, max) // text's first line, plain, at most max characters, for data from elsewhere (false third: all lines joined)
chit.preview(escpos)  // Uint8Array PNG of any ESC/POS stream, as `chit preview` draws a .bin
chit.dotsPerMm        // 8 at 203 dpi, for showing the preview at real size
chit.version
```

- **Files.** The browser has no files, so every file chit reads comes from `files`: `{include}`, `{import}` and `{image}` paths, and the fonts and logos the printer settings name. Paths are compared after `.` and `..` are taken out (`img/../logo.png` is `logo.png`); a leading `..` stays, so settings that name `../../fonts/x.ttf` find the file given under that path.
- **URLs** (`{image https://…}`) are refused with the same problem `chit --no-urls` gives.
- **Errors in the chit are problems**, never exceptions. Only misuse throws: settings TOML that doesn't read, a `now` that isn't a date, time and offset, a `files` value that isn't a `Uint8Array`.
- `name` is the file name problems give (`file` in each problem); without it, `file` is `null`.

## Demo

A page with the chit on the left and its preview, problems and plan on the right, updated as you type, plus the printer settings and a button to download the `.bin`. It's published, next to the book, as the [playground](https://chit-maker.github.io/chit/play/).

It names the files it loads (examples, fonts, Chitty) by their paths in the repository. `scripts/play/build.sh` puts it together in `target/book/play` with those files and `pkg/`, the same for the published site and on your machine. From the repository's root:

```
just build wasm play     # after mdbook build docs, which empties target/book
python3 -m http.server 8000 --directory target/book
# open http://localhost:8000/play/
```

A link can open a chit instead of the sushi example, with its printer settings, values and files: `#c=…&s=…&v=…&d=…`, as `demo/link.js` makes and reads them, for **Share** and the book's playground buttons. The book's examples, and the files they read, are put in the folder by `scripts/play/examples.mjs`. See the book's [JavaScript and TypeScript](../../docs/sdk/web.md#the-live-editor) page.

## Parity test

`tests/parity.mjs` compiles every chit in the features' `examples/` and `tests/`, the core, font, code-page and showcase tests, and `docs/start` and `docs/readme`, both with this build (in Node) and with `target/debug/chit`, with the same printer settings, files and `--now`. The bytes and the preview PNG must be identical byte for byte, and the problems the same as `chit check --format json --hints`. Settings and files are found as `crates/chit/tests/inside/features.rs` finds them. Then the chits in `tests/markers.json`, written with other tag markers and escape, compiled with `tags` and `escape` here and `--tags` and `--escape` there (the Python package's parity test reads the same file).

```
cd crates/chit-wasm
npm test        # builds the CLI and pkg/, then runs node tests/parity.mjs (VERBOSE=1 lists each chit)
```

One difference is allowed, and only this: a file that isn't there is `there's no such file` on the disk and `not among the files given` here.
