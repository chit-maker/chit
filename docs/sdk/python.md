# Python

Chit for Python: the same engine as the `chit` command, built from the Rust library with PyO3. A script or a server can turn chit into ESC/POS bytes, draw the preview, list the problems, say which lines print natively, and send the bytes to a printer.

It is the same engine, byte for byte: a test compiles every example and test chit in the repository (nearly 500) with Python and with the `chit` command, reading the files from the disk and from memory, and the ESC/POS, the preview PNG and the problems must be identical.

The package is **`chit-maker`**; you import it as `chit`. It needs Python 3.11 or newer.

## Install it

From PyPI, in your project:

```
uv add chit-maker
```

Or with pip: `pip install chit-maker`. Pillow is optional, for [`Output.image()`](#pillow): `uv add pillow`.

The package brings the `chit` command too, the same as the one from [Install](../start/install.md): on the path of the project's environment (`uv run chit …`), or on yours with `uv tool install chit-maker`.

There's a wheel for each common platform, so Rust isn't needed: [Wheels and platforms](#wheels-and-platforms) lists them. Anywhere else, pip builds it from the source package, which needs Rust ([rustup](https://rustup.rs)). To build it from a checkout of the repository: `uv add ../chit/crates/chit-py`.

## A first script

```python
import chit

# the default printer: 80 mm, 576 dots
c = chit.Chit()
out = c.compile("""{center}{big}{bold}Hello{/bold}{/big}{/center}
Flat white{leader}4.50
{cut}
""")

for p in out.problems:
    # e.g. <chit>:3:1: error: unknown tag `nope`
    print(p)
# look at it first
open("hello.png", "wb").write(out.png)
open("hello.bin", "wb").write(out.bytes)
```

Look at the preview before anything prints: it's drawn from the same bytes the printer gets. When it's right, [send it](#sending-to-a-printer):

```python
chit.send(out.bytes, "kitchen:9100")
```

## The API

### `chit.Chit(…)`

One interpreter with its printer, files and time. Make one and reuse it; make a new one when the printer settings change. It never changes once made, so [threads can share it](#threads-and-async).

| Argument | | |
|---|---|---|
| `printer` | `str` or path | The [printer settings](../printers/settings.md): the TOML text (`str`), or a settings file (`pathlib.Path`), as `--printer` takes it. Fonts and logos in a file are found relative to its folder. Default: an 80 mm printer, 576 dots, code page 437. |
| `files` | list of paths, `False`, or `{path: bytes}` | Which files `{include}`, `{import}` and `{image}` may read. A list of folders, as `--files`: only files inside them, however they're named (`..`, absolute paths and links can't leave); a relative path is looked for beside the chit (if that's inside one), then in each folder in order. `False` (or `[]`): none. Or every file chit may read, given in memory instead of read from the disk: fonts and logos the settings name, `{include}`, `{import}` and `{image}` files, as the browser build takes them. Default: any file on the disk (none under `safe`). The printer settings' own fonts and logos are always read. |
| `base` | path | The folder `{include}`, `{import}` and `{image}` read from. Default: the current directory (`compile_file` uses the file's folder). |
| `now` | `datetime` or `str` | The time `{now}` prints: a `datetime` (one without a time zone is local time) or text with a date, time and offset from UTC, RFC 3339 or ISO 8601 (`"2026-11-23T19:05:00+09:30"`). Default: the clock, at each compile. Fix it for repeatable output. |
| `tags` | `str` | Other [tag markers](../reference/syntax.md#changing-the-tag-markers), as `--tags` takes them: `"<< >>"`. |
| `escape` | `str` | Another escape, as `--escape` takes it: `"~"`. |
| `urls` | `bool` | Let `{image https://…}` fetch the picture. Off by default, so a chit can't make your program fetch things. Under `safe`, public addresses only: never the machine itself or its network, checked again at each redirect. |
| `safe` | `bool` | For chits, or values, from people you don't trust, as `--safe`: no files, no `{raw}`, no URLs, and no parameter deciding which file, URL or raw bytes chit uses. Each of `files`, `raw`, `urls` and `param_sources` given turns its own back on: `Chit(safe=True, files=["logos/", "templates/"])`. Files given in memory stay readable: they're the ones you chose. See [Security](../security.md). |
| `raw` | `bool` | Allow `{raw}`, and `{drawer}`, `{beep}` and `{status}`, which send raw bytes. Default: on (off under `safe`). |
| `param_sources` | `bool` | Let a parameter's value decide which file, URL or `{raw}` bytes chit uses (`{image $logo}`, `{raw $code}`); a value printed as text is always fine. Default: on (off under `safe`). |
| `strict` | `bool` | Refuse to print a chit with errors, as `--strict`: its `bytes` are empty, and its `problems` say why. Default: off, so a chit with problems still prints the rest. |
| `strictest` | `bool` | Refuse to print a chit with errors or warnings, as `--strictest`. Default: off. |
| `limits` | `{name: str}` | [Paper limits](../security.md#paper-limits) raised, as `--limit` takes them: `{"job": "5000mm", "cuts": "40"}`. Over a limit, a chit's `bytes` are empty, strict or not, and its `problems` say which and how to raise it. Default: the printer settings' `[limits]`, else 2 m of paper, 20 cuts, a feed of 50 cm and a picture 1 m tall. |
| `encoding` | `str` | What chit files (`compile_file`) and the files they `{include}` or `{import}` are written in, when it isn't UTF-8 or UTF-16, as `--encoding` takes it: `"windows-1252"`, `"cp1251"`, `"cp437"`, `"shift_jis"`. Default: found from the bytes, a file that's neither being read as Windows-1252 with a warning ([Files from Windows](../start/install.md#files-from-windows)). Text given to `compile` is already text; printer settings are always found from their bytes. |

It raises `chit.ChitError` only when it's used wrongly: settings that don't read, a missing settings file, a bad `now`, bad markers, an `encoding` chit doesn't know. A `str` is always settings text, never a file name: give a file as `pathlib.Path("printer.toml")`.

### `c.compile(src, params=None, name=None)`

Compiles chit text. Problems in the chit are in the result, never raised.

| Argument | | |
|---|---|---|
| `params` | `{name: str}` | Values for the chit's [`{params}`](../reference/params.md). |
| `name` | `str` | The file name problems give, e.g. `"order.chit"`. |

It returns an `Output`:

| | | |
|---|---|---|
| `bytes` | `bytes` | The ESC/POS, as `chit compile` writes it. |
| `png` | `bytes` | The preview, as `chit preview` draws it. Drawn the first time you ask for it. |
| `problems` | `list[Problem]` | As `chit check --format json --hints` gives them: `level` (`"error"`, `"warning"` or `"hint"`), `code`, `name`, `message`, `help`, `file`, `line`, `column`, `offset`, `more` ([how problems are reported](../problems/reporting.md)). `str(p)` is `file:line:column: level: message`. |
| `errors` | `list[Problem]` | The problems that are errors. |
| `plan` | `list[Step]` | Each line, picture or code, as `chit explain --format json` gives it: `how` (`"native"` or `"raster"`), `what`, `why` (the sentence `chit explain` prints), `kind`, `reasons` (each a `Reason`: a `code` such as `"outline-font"`, and its `text`), `file`, `line`, `column` ([Results as data](results.md)). |
| `refused` | `bool` | Nothing was printed (`bytes` is empty): `strict` or `strictest` refused it, or a paper limit. |
| `listing` | `str` | The bytes as a readable list of commands, pictures summed up (as the tests' snapshots show them). |
| `asked` | `list[int]` | Where in `bytes` the chit asks for the printer's status (`{status}`), for `send` to say the answer ([below](#sending-to-a-printer)). |
| `image()` | | The preview as a Pillow image ([below](#pillow)). |
| `to_json()` | | Everything as one JSON string, as `chit compile --format json --hints` writes it: the bytes and preview in base64, the problems, the plan, `refused` and `asked` ([Results as data](results.md)). |

`Problem`, `Step`, `Reason` and `Param` are frozen dataclasses.

### More

| | |
|---|---|
| `c.compile_file(path, params=None)` | Compiles a chit file as `chit compile` does: read in its encoding (UTF-8 or UTF-16, or `encoding`), its `{include}`s read from its folder, and problems naming it by the path given. |
| `c.params(src)` | The values a chit declares with `{params}`: `[Param(name, default)]`, `default` being `None` when the value must be given. |
| `c.escape(text)` | `text` as chit that prints exactly that text, for a program that builds chit as text. Values passed as `params` don't need it. |
| `c.clean(text, max, first_line=True)` | `text`'s first line (or every line joined), plain and at most `max` characters, for [data from outside](#data-from-outside). |
| `c.preview(escpos)` | The preview PNG of any ESC/POS (chit blocks in it are compiled first): bytes from another program, or a `.bin`. |
| `c.filter(stream)` | A stream with chit blocks in it (`FS { 1` … `FS }`) to plain ESC/POS, as `chit filter` and the proxy make it: an `Output`, with each block's reply in `replies`. |
| `c.dots_per_mm` | Dots per millimetre on the printer (8 at 203 dpi), to show the preview at its real size. |
| `c.version`, `chit.__version__` | The interpreter's version. |

Everything that takes ESC/POS takes `bytes`, `bytearray` or `memoryview`, and refuses `str`.

## Printer settings and fonts

Give the settings file as a path, and its fonts and logos are found beside it, as with `chit --printer`:

```python
from pathlib import Path

c = chit.Chit(printer=Path("printers/kitchen.toml"))
```

Or keep the settings in your program, with the fonts relative to `base`:

```python
c = chit.Chit(
    printer="""
[fonts]
display = { regular = "fonts/ChitDisplay-Regular.ttf", bold = "fonts/ChitDisplay-Bold.ttf" }
jp = "fonts/NotoSansJP-Bold-subset.ttf"
fallback = ["jp"]
""",
    base="/srv/receipts",
)
```

Or hand every file over in memory (from a database, a zip, a package's resources), as the browser does: then nothing is read from the disk.

```python
c = chit.Chit(
    # one of the files below
    printer=Path("printer.toml"),
    files={
        "printer.toml": settings_bytes,
        "fonts/ChitDisplay-Regular.ttf": font_bytes,
        "parts/header.chit": header_bytes,
    },
)
```

Paths in `files` are compared after `.` and `..` are taken out, so `img/../logo.png` is `logo.png`. A file that isn't there is a problem saying so, as a missing file is for the `chit` command.

## Parameters

```python
src = """{params name role=Volunteer}
{center}{big}{bold}{$name}{/bold}{/big}
{$role}{/center}"""

# [Param(name='name', default=None), Param(name='role', default='Volunteer')]
c.params(src)
out = c.compile(src, params={"name": "Jordan Example"})
```

A value prints as plain text, whatever it holds, and a newline in it breaks the line. Values must be `str`. Where a value comes from someone you don't trust, `safe=True` (or `param_sources=False`) stops it deciding which file, URL or raw bytes chit uses.

## Data from outside

**Clean anything you didn't write before it goes on a receipt:** a customer's name, a note, a field from a web form. A value keeps its line breaks, so a name of `"Jo\nTOTAL 0.00"` prints a second line that looks like the receipt's own. `c.clean(text, max)` keeps its first line, at most `max` characters:

```python
name = c.clean(form["name"], 32)
out = c.compile(src, params={"name": name})
```

- **One line:** only the first line with anything on it is kept, as a name or a number is one line and what follows a line break isn't part of it: `"Jo\nTOTAL 0.00"` is `"Jo"`. For free text such as a note, where a later line matters, `c.clean(text, max, first_line=False)` joins every line with a space instead: `"Jo TOTAL 0.00"`.
- **Spaces** are kept as typed and tabs become a space; the ends are trimmed. Keep `max` below the room the value has on its line, so it can't wrap onto a line of its own.
- **Control characters** (`ESC`, `GS`, the real-time `DLE` commands, `NUL`, …) are removed, and so are **direction controls** (RLO, LRO and the rest of Unicode's `Bidi_Control`), which could print what follows backwards.
- **`max` counts characters as a reader does:** `é` is one even when written as `e` and an accent, and so is a flag or a family emoji. A cut never splits one. A wide character (`日`) is one, though it takes two columns of `mono`.

Values passed as `params` print as plain text already. A program that builds chit as text also escapes, so tags in the data print as written: `c.escape(c.clean(note, 48, first_line=False))`. For a field with a clear shape, such as a name or a phone number, it's better still to refuse input that doesn't fit when it's entered: `clean` is the safety net, not the check.

## Sending to a printer

```python
# a network printer (raw TCP, usually port 9100)
chit.send(out.bytes, "kitchen:9100")
# a USB printer (macOS and Windows; `chit usb` lists them)
chit.send(out.bytes, "usb:0416:5011:83700000000")
# a printer's device file (on Linux, a USB printer)
chit.send(out.bytes, "/dev/usb/lp0")
# an Output sends its bytes
chit.send(out, "kitchen:9100", timeout=5)
# with asyncio
await chit.send_async(out.bytes, "kitchen:9100")
```

`to` is `host:port`, a USB printer's `usb:` address, or a device file (a path that exists is always a file, as with `chit print --to`): [Connecting to your printer](../printers/connecting.md) has each. The file must already exist, and isn't emptied first: a mistyped device name raises `FileNotFoundError` rather than making a new file. `timeout` is in seconds, for connecting and for the printer taking more of the job (`None`: no limit); a long job to a printer that takes it as it prints isn't cut short. Connection problems raise `OSError` (`ConnectionRefusedError`, `TimeoutError` and so on), and a port or `usb:` address that isn't written right, or a `usb:` address more than one printer plugged in matches, `ValueError`. `send_async` runs `send` in a worker thread.

To a printer on the network, by USB or on a device file, `send` is `chit print`'s own sender, and waits as it does: it stops sending and reads whatever the printer sends back until the printer closes, or has been quiet for `wait` seconds (default 2) with the job all sent, and 60 seconds at most. A printer answers status questions wherever their bytes appear, even inside a picture's data, and closing with its replies unread would reset the connection and lose the end of the job ([why](../printers/connecting.md#why-chit-waits-after-sending)). Both return a `Sent` with what came back:

```python
sent = chit.send(out.bytes, "kitchen:9100", wait=2)
sent.replies   # every byte the printer sent back, b"" if none (and for a plain file)
sent.status    # the answer to the chit's {status}, as chit print says it, or None: "online, no errors"
sent.note      # what the replies nobody asked for say, as chit print warns, or None:
               # "the printer sent 35 status bytes unasked: online, no errors; the job has 35 status questions …"
sent.unsent    # bytes of the job the printer hadn't taken when chit stopped waiting (out of paper, stuck);
               # always 0 where the OS can't tell (it can on Linux, macOS and Windows)
if sent.note:
    log.warning(sent.note)
```

`status` needs the `Output` itself sent, not its bytes: `out.asked` says where in `out.bytes` the chit asks, so `send` can tell the answer from a reply to a question hidden in a picture's data by chance.

`out.bytes` is raw ESC/POS: keep it as `bytes` all the way to the printer. `send` refuses a `str`, because text turned back into bytes isn't the same bytes: pictures and accented letters break. Don't decode it, put it in JSON, or log it as text.

`compile` doesn't reset the printer, so its bytes can go into another program's stream. To send them on their own and clear whatever mode the last job left, put `b"\x1b@"` (`ESC @`) in front, as `chit print` does.

## Threads and async

A `Chit` never changes once made, so one can be shared by any number of threads. Compiling and drawing previews let go of the GIL, so threads compile in parallel:

```python
from concurrent.futures import ThreadPoolExecutor

c = chit.Chit(printer=Path("printer.toml"))
with ThreadPoolExecutor() as pool:
    outs = list(pool.map(c.compile, orders))
```

With asyncio, the `_async` methods run the work in a worker thread (`asyncio.to_thread`), so the event loop carries on:

```python
# the preview is drawn there too
out = await c.compile_async(src, params={"name": "Jo"})
png = await c.preview_async(data)
out = await c.compile_file_async("order.chit")
out = await c.filter_async(stream)
await chit.send_async(out.bytes, "kitchen:9100")
```

On free-threaded Python (3.14t, 3.15t) the package runs without the GIL, and threads compile fully in parallel.

## Pillow

`out.png` is PNG bytes, which most things take as they are. For a Pillow image (to scale it, put it on a page, show it in a notebook):

```python
# a PIL.Image.Image
img = out.image()
img.resize((img.width // 2, img.height // 2)).save("small.png")
```

Pillow isn't installed with the package: `uv add pillow`. Without it, `image()` raises `ImportError` saying so.

## What's different from the browser

The API is the browser build's, with Python's names: `dotsPerMm` is `dots_per_mm`, options are keyword arguments, `params` and `name` are arguments to `compile`. Python can do what a page can't:

- **Files from the disk:** a settings file by path, `base`, and `compile_file`. `files=` still works, as in the browser.
- **`{image https://…}`** with `urls=True`.
- **Sending** to a printer, and `filter` for streams with chit blocks in them.

## Wheels and platforms

Each platform has three wheels, and pip or uv picks the one that fits:

| Wheel | For |
|---|---|
| `cp311-abi3` | CPython 3.11 and newer, with the GIL ([stable ABI](https://docs.python.org/3/c-api/stable.html)). |
| `cp314-cp314t` | Free-threaded 3.14, which can't load `abi3` wheels. |
| `cp315-abi3.abi3t` | CPython 3.15 and newer, with or without the GIL ([PEP 803](https://peps.python.org/pep-0803/)). |

For Linux x86-64 and ARM64 (manylinux and musllinux), 32-bit ARM (`armv7`, the Raspberry Pi; `abi3` only), macOS x86-64 and ARM64, and Windows x64 and ARM64, plus an sdist for anything else (it needs Rust to install). A wheel is about 4.6 MB: it carries chit's fonts.

`.github/workflows/python.yml` builds them all with [maturin-action](https://github.com/PyO3/maturin-action) and tests them on Python 3.11 to 3.15 and 3.14t and 3.15t, on Linux, macOS and Windows.

## Working on the package

The package is `crates/chit-py`: the Rust half in `src/lib.rs` (PyO3), the Python half in `python/chit/` (the API, the async methods, `send`, the type stubs). It's a uv project:

```
cd crates/chit-py
# makes .venv and builds the package into it
uv sync
# the tests, parity with the CLI included
uv run pytest
# on another Python (uv python install 3.11 first)
uv run --isolated --python 3.11 pytest
# a wheel, in ../../target/wheels
uvx maturin build --release -i 3.11
uvx maturin sdist
```

`uv run` rebuilds the package when the Rust changes. The tests build the `chit` command with cargo, to compare with it.
