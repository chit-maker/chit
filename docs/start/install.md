# Install

The `chit` command, prebuilt for each system:

```
# macOS and Linux
curl -LsSf https://github.com/chit-maker/chit/releases/latest/download/chit-installer.sh | sh

# Windows (PowerShell)
powershell -c "irm https://github.com/chit-maker/chit/releases/latest/download/chit-installer.ps1 | iex"

# Homebrew
brew install chit-maker/tap/chit

# uv (or pipx), from PyPI
uv tool install chit-maker
```

Each release's downloads are also on the [releases page](https://github.com/chit-maker/chit/releases), to unpack and put on your `PATH` yourself.

To try it without installing it: `uvx --from chit-maker chit preview menu.chit -o menu.png`. uv fetches it from PyPI the first time and runs it from its cache after that. The command from PyPI runs through Python, which adds a moment to each start, but it is the same command and gives the same output.

To try chit with nothing to install, use the [playground](../play/) in your browser: write a chit and see the printout as you type.

For Python, the package is on PyPI: `pip install chit-maker`. See [Python](../sdk/python.md). For JavaScript and TypeScript, in Node or the browser, it's on npm: `npm install @chit-maker/chit`. See [JavaScript and TypeScript](../sdk/web.md).

## From source

With Rust's `cargo`:

```
git clone https://github.com/chit-maker/chit
cd chit
cargo build --release          # the `chit` command is in target/release
```

## Operating systems

Chit runs on macOS, Linux and Windows, and is built and tested on all three.

| System | Printing |
|---|---|
| macOS | Over the network (`--to host:9100`), or USB (`--to usb:0416:5011`; `chit usb` lists them). |
| Linux | Over the network, or a device file: `--to /dev/usb/lp0`, or a serial port such as `/dev/ttyUSB0`. |
| Windows | Over the network, USB (`--to usb:0416:5011`), or a serial port: `--to \\.\COM3`. |

Chit doesn't set a serial port's speed: set it first, to match the printer (`stty` on Linux, `mode` on Windows). [Connecting to your printer](../printers/connecting.md) says how each way works.

## Windows

What's different about using chit on Windows.

### Files from Windows

Windows programs save text in more than one encoding, and end lines with CRLF where macOS and Linux use LF. Chit reads them all the same way, wherever it reads a file: a chit, its `{include}`s and `{import}`s, printer settings, stdin, and the files given to the [Python](../sdk/python.md) and [JavaScript](../sdk/web.md) packages.

- **UTF-8**, with or without a byte-order mark (BOM), and **UTF-16**, little- or big-endian, are read as written, with nothing said. UTF-16 is known by its BOM, or, without one, by the pattern of zero bytes that mostly-ASCII text has, in a file of 16 bytes or more; a shorter file without a BOM is read as UTF-8. UTF-16 text that's mostly not ASCII needs the BOM.
- **Anything else** is read as Windows-1252 (Windows' "ANSI" for Western Europe and the Americas), with a warning at the first byte that wasn't UTF-8:

  ```
  warning[C054 not-utf8]: not UTF-8: read as Windows-1252, so byte E9 is `é`
    --> menu.chit:1:4
    help: if letters look wrong, save the file as UTF-8, or give its encoding with `--encoding`
  ```

  If the letters in the preview are right, the warning can be ignored, or silenced with `--encoding windows-1252`. If they're wrong, the file is in another encoding: give it.
- **`--encoding <label>`** says what the chit and its includes are written in: `cp1251` (Cyrillic), `cp1250`, `windows-1252`, `shift_jis`, `gbk`, `big5`, `euc-kr`, `utf-16le`, or a console code page such as `cp437` or `cp850` (any [WHATWG label](https://encoding.spec.whatwg.org/#names-and-labels), or `cp` and a DOS code page number). With it, nothing is said, unless a byte has no character in that encoding ([C055](../reference/diagnostic-codes.md)). A file's BOM still wins over it. Printer settings ignore it: they're found from their bytes, since another tool usually writes them. In Python and the browser it's the `encoding` option.
- **Line ends** may be LF, CRLF, or a lone CR (old Mac files), mixed even: each ends a line, and problems give the right line and column.

The traps, by what wrote the file:

| Written by | Encoding | |
|---|---|---|
| Notepad (Windows 10 version 1903 and later), VS Code | UTF-8 | Fine. |
| Notepad's "Unicode" | UTF-16LE with a BOM | Fine. |
| Windows PowerShell 5.1: `>`, `>>`, `Out-File` | UTF-16LE with a BOM | Fine. |
| Windows PowerShell 5.1: `Set-Content`, `Add-Content` (new file) | ANSI: Windows-1252 in Western Europe and the Americas | A warning if there's anything but ASCII. Use `-Encoding UTF8`, or `--encoding` for another ANSI page (`cp1251`…). |
| PowerShell 7 (`pwsh`) | UTF-8 without a BOM, for everything | Fine. |
| Excel's "CSV (Comma delimited)" | ANSI | A warning. Save as "CSV UTF-8 (Comma delimited)" instead. |
| `cmd`: `echo … > file`, and console programs | The console's code page, which `chcp` shows: often 437 (United States) or 850 (Western Europe) | Give it: `--encoding cp437`, `--encoding cp850`. |

**Piping into chit from Windows PowerShell 5.1** (`Get-Content order.chit | chit compile -`, `$text | chit check -`) turns every letter outside ASCII into `?` before chit sees it: PowerShell encodes text it sends to a program as `$OutputEncoding`, which is ASCII in 5.1. Chit can't undo that. Give chit the file instead (`chit compile order.chit`), or set UTF-8 first:

```powershell
$OutputEncoding = [Text.UTF8Encoding]::new()
```

PowerShell 7 sends UTF-8 already.
