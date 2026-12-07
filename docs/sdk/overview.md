# Using chit in your app

What the library gives you: the bytes, a preview PNG, the problems and the native-or-image plan, in the same shape from every language. Every one is the same engine as the `chit` command, and gives the same bytes for the same chit, settings, files and time.

| | | |
|---|---|---|
| [Rust](rust.md) | The `chit` crate, from the repository. | Files from the disk or memory, sending to a printer, the proxy. |
| [Python](python.md) | `chit-maker` on PyPI (`uv add chit-maker`, `pip install chit-maker`), imported as `chit`. Python 3.11 or newer. | Files from the disk or memory, sending to a printer, threads and asyncio. |
| [JavaScript and TypeScript](web.md) | `@chit-maker/chit` on npm (`npm install @chit-maker/chit`), with its types. Node 22 or newer, and the browser through a bundler. | Files are given in memory; sending goes through [`chit serve`](web.md#sending-the-bytes). |

The shape is the same everywhere: make an interpreter with the printer settings, files and time, then compile:

| | Python | JavaScript |
|---|---|---|
| Load it | `import chit` | `import { Chit } from "@chit-maker/chit"`; in a browser, `await init()` once too |
| Make one | `chit.Chit(printer=…, files=…, now=…)` | `new Chit({ printer, files, now })` |
| Compile | `c.compile(src, params=…, name=…)` | `chit.compile(src, { params, name })` |
| The result | `out.bytes`, `out.png`, `out.problems`, `out.plan`, `out.refused`, `out.listing` | the same |
| All of it as JSON | `out.to_json()` | `out` is plain objects already |
| Parameters | `c.params(src)` | `chit.params(src)` |
| Data from outside | `c.clean(text, max, first_line=True)`, `c.escape(text)` | `chit.clean(text, max, firstLine = true)`, `chit.escape(text)` |
| Preview any ESC/POS | `c.preview(data)` | `chit.preview(data)` |

The bytes are raw ESC/POS, not text, and come back only as raw bytes: `bytes` in Python, a `Uint8Array` in JavaScript, a `Vec<u8>` in Rust. Never decode them as text, and write them in binary (`open(path, "wb")`, `sock.sendall(data)`): a text decode or a text-mode file corrupts them.

Problems in the chit are always in the result, never thrown: only misuse (settings that don't read, a bad time) is an error.

The plan says, for each line, picture or code, whether it prints natively or is drawn, and why: each reason a code to match on (`outline-font`, `italic`) beside the sentence for people. [Results as data](results.md) has the shapes, the same from the command, Rust, Python and the browser.

**Clean data from outside.** A customer's name or a note can hold line breaks, printer commands and direction controls: a name of `"Jo\nTOTAL 0.00"` prints a line that looks like the receipt's own. Pass it through `clean(text, max)` first, which keeps its first line, plain and at most `max` characters (or joins every line, for free text such as a note), then give it as a parameter; a program that builds chit as text passes it through `escape()` too. Parameters are for filling in a few blanks; for more, generate the chit with your templating language ([Templates](../guide/templates.md)):

```python
out = c.compile(src, params={"name": c.clean(form["name"], 32)})
note = c.escape(c.clean(form["note"], 48, first_line=False))
```
