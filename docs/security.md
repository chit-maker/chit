# Security

A chit is a small program: it can read files, fetch pictures and send bytes straight to the printer. That's what you want from your own chits. It's not what you want from a stranger's. This page says what a chit can reach, how to keep it in, and what that doesn't cover.

## Whom to trust

- **Your own chits,** written by you or your team and kept with your code, can do anything chit allows. Nothing here is needed for them.
- **Chits from outside:** a customer's design, a template uploaded to your site, anything sent over the network to `chit serve`. Treat them as you would a file a stranger emailed you. Use `--safe`.
- **Values from outside** in your own chit: a customer's name, an order note, a field from a web form. As `{params}` values they print as plain text, whatever they hold, so they can't add tags. But a value can still decide which file, URL or raw bytes chit uses (`{image $logo}`, `{raw $code}`). If the values aren't yours, use `--safe` there too, or at least `--no-param-sources`.

## `--safe` and its switches

`--safe` puts every switch on its safe side. Any switch given with it turns just that one back on, so you allow only what the job needs:

```
chit compile --safe --files logos/ --files templates/ order.chit
```

| Switch | Normal | Under `--safe` | Turn back on with | Off on its own |
|---|---|---|---|---|
| Files | read anywhere | none (files given in memory, in Python and the browser build, stay readable) | `--files DIR` | `--no-files`, or `--files DIR` to keep to folders |
| `{raw}` | allowed | refused | `--raw` | `--no-raw` |
| URLs | fetched (CLI) | refused | `--urls` | `--no-urls` |
| Parameters deciding files, URLs and `{raw}` | allowed | refused | `--param-sources` | `--no-param-sources` |

Each refusal is an error at what was written, saying which switch allows it, and nothing is read or sent in its place. A chit with problems still prints the rest unless you ask for `--strict`.

**Files.** `{include}`, `{import}` and `{image}` read files. `--files DIR` allows the files inside DIR and nothing else; give it once for each folder. A relative path is looked for beside the chit first, if that folder is allowed, then in each `--files` folder in order. Paths are resolved before they're checked, so `..`, an absolute path or a link can't leave the folders. A file that isn't found in them is a `file-outside` error, which doesn't say whether it's somewhere else. The printer settings' own fonts and logos are always read: they're your files, not the chit's. Use `--files` for templates and logos kept on the machine; without `--safe` it confines your own chits the same way.

**`{raw}`** sends bytes straight to the printer, and some bytes change the printer rather than print on it: they write its flash memory (as [stored logos](reference/stored-logos.md) do), change its network settings or reset it. `{drawer}`, `{beep}` and `{status}` send raw bytes too, so they follow `{raw}`: a till that opens the drawer needs `--raw`.

**URLs.** `{image https://…}` makes the machine running chit fetch an address the chit chooses. Under `--safe`, `--urls` allows public addresses only: never the machine itself, its local network or a cloud's metadata service, and every redirect is checked again. Without `--safe`, the command line fetches any address, and the library and Python fetch none unless asked.

**Parameters deciding files, URLs and `{raw}`.** This switch says whether a parameter's value may decide which file, URL or `{raw}` bytes chit uses. A value printed as text is always fine, under any switch. Take a loyalty card that prints a customer's logo:

```chit
{params name logo=star.png code="1b 42 02 01"}
{image $logo}
Welcome back, {$name}{raw $code}
```

Its author meant `logo` to be one of a few pictures, and `code` a beep. But whoever fills in the values decides. `logo=../../home/you/.ssh/id_rsa` makes chit read your private key (it won't print as a picture, but the problem reported can still say whether the file is there), and `code=1b 70 00 19 fa` opens the cash drawer. Under `--safe` both are `param-refused` errors and nothing is read or sent, while `{$name}` prints whatever it holds, as text. Write file names, URLs and raw bytes in the chit; let the values be text. (A value is a whole option, `$logo`, not part of one: `logos/$logo.png` is the file name `logos/$logo.png`, as written.)

**Who is safe by default.** The command line, the library, Python and the browser build start on the normal side, since the chit is usually yours. **`chit serve` starts as `--safe`**, since anyone who can reach it can send it a chit; `--unsafe` starts it from the normal side, for a proxy nobody else can reach. The proxy listens on this machine only unless `--listen` names an address, network interface or host name, and there's no password, since tills sending to port 9100 can't give one: whoever can reach an address it listens on can send it a chit ([Through the proxy](printers/connecting.md#through-the-proxy)). In Python and the browser build the same switches are options: `Chit(safe=True, files=["logos/", "templates/"])` (see [Python](sdk/python.md), [Web](sdk/web.md)).

## Limits

Two kinds of limit keep a chit from running away, with or without `--safe`. Going over either refuses the whole job, strict or not: nothing is printed, and the problem says which limit and what the chit would have used. `chit check` and `chit explain` report it as they do any problem. In a stream (`chit filter`, `chit serve`) only that block is refused; the other blocks, and the bytes around them, go through.

### Paper limits

A chit can be valid and still waste a roll: a typo in `{feed 300}`, a picture scaled a metre tall. So each job has paper limits:

| Limit | Default | Problem |
|---|---|---|
| `job`: the paper the whole job uses | 2 m | `job-too-long` |
| `cuts`: how many times it cuts | 20 | `too-many-cuts` |
| `feed`: one `{feed}` | 50 cm | `feed-too-long` |
| `picture`: one picture's height | 1 m | `picture-too-tall` |

The paper a job uses is measured as it's laid out: each line as far as it moves the paper (its spacing), each picture, barcode or QR code its height, each feed its length, and each cut what's fed to the blade. Bytes sent with `{raw}` aren't counted, since chit can't follow what they do; nor are another program's bytes passing through `chit filter` or `chit serve`.

Raise a limit for a printer in its settings, with lengths in `mm` or `dots`:

```toml
[limits]
job = "5000mm"
cuts = 40
```

or for one run, with `--limit job=5000mm` (once for each), `limits={"job": "5000mm"}` in [Python](sdk/python.md), or `limits` in the [browser build](sdk/web.md). The run's value wins over the settings'. A chit can never raise its own.

### The engine's guards

Some chits are valid and would still hang chit, or exhaust its memory or stack. These guards are fixed, far above anything a receipt needs, and turn each into an ordinary error:

| Guard | Problem |
|---|---|
| A million macro calls and includes per job, together | `too-many-expansions` |
| Blocks, macros and includes nested 256 deep; a macro that uses itself stops here | `nested-too-deep` |
| A length over 10 m, or any number over a million | `value-too-large` |
| A file a chit names: a regular file, at most 32 MB (a URL's picture: 8 MB) | `file-too-large` |

A shape larger than its picture is drawn only where it shows, and an arc goes round once at most. If chit itself fails while compiling, the job is refused with `engine-failed` instead of stopping the program that called it: that's a bug in chit, worth reporting.

## Building chit from outside data

Clean each piece of outside data with `clean(text, max)` (Rust `chit::clean`, Python `c.clean`, the browser's `chit.clean`). It keeps the value's first line, or joins every line for free text such as a note; removes printer commands and direction controls; and caps the length at `max` characters, so the value can't add lines that pass for the receipt's own. Prefer `{params}` for the blanks in a chit: a value prints as written, never as tags. If your program builds chit as text instead, pass each cleaned piece through `escape()` too (Rust `chit::escape`, Python `c.escape`, the browser's `chit.escape`), which returns chit that prints exactly that text. [Data from outside](guide/templates.md#data-from-outside) says more: parameters for blanks against templating for the rest, and cleaning, capping and escaping.

## Real-time commands

A printer acts on a few commands wherever they come, even inside a picture's data: a status question, the cash drawer, power off. Chit never sends one by accident, under `--safe` or not. See [Real-time commands](printers/connecting.md#real-time-commands).

## What `--safe` doesn't cover

`--safe` keeps a chit from reaching things, and the [limits](#limits) keep it from running away. Within them, a chit can still take a lot of CPU and memory to lay out. If you run chits from strangers, run chit with an operating system limit on time and memory, as you would any program working on untrusted input.
