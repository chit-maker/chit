# @chit-maker/chit

[Chit](https://chit-maker.github.io/chit/) is a small language for thermal receipt printers. This is its engine for JavaScript and TypeScript, built to WebAssembly: the same engine as the `chit` command, giving the same ESC/POS bytes, preview PNG and problems for the same chit, in Node and in the browser.

```
npm install @chit-maker/chit
```

## Node

Node 22 or newer. The WebAssembly loads as the module is imported:

```js
import { writeFileSync } from "node:fs";
import { Chit } from "@chit-maker/chit";

const chit = new Chit();                // the default printer: 80 mm, 576 dots
const out = chit.compile(`{center}{big}{bold}Hello{/bold}{/big}{/center}
Flat white{leader}4.50
{cut}`);

for (const p of out.problems) console.log(`${p.line}:${p.column} ${p.level}: ${p.message}`);
writeFileSync("hello.png", out.png);    // look at it first
writeFileSync("hello.bin", out.bytes);  // the ESC/POS
```

## Browser

With a bundler (Vite, webpack, esbuild), call `init()` once to load the WebAssembly:

```js
import { init, Chit } from "@chit-maker/chit";

await init();
const out = new Chit().compile("Hello\n{cut}");
img.src = URL.createObjectURL(new Blob([out.png], { type: "image/png" }));
```

`init()` fetches `chit_bg.wasm` from beside the module, which bundlers copy for you. In Node it does nothing, so the same code runs in both.

## More

The book's [JavaScript and TypeScript](https://chit-maker.github.io/chit/sdk/web.html) page has the whole API, printer settings and fonts, parameters, cleaning data from outside, and sending the bytes to a printer. The [playground](https://chit-maker.github.io/chit/play/) is a page built on this package's engine.

MIT licence.
