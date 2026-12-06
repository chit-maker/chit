# Rust

The `chit` crate is the engine itself: the `chit` command, the Python package and the browser build are each a thin layer over it. A Rust program can turn chit into ESC/POS bytes, draw the preview, list the problems and say which lines print natively, send the bytes to a printer, or run the proxy.

## Add it

Depend on it from the repository:

```toml
[dependencies]
chit = { git = "https://github.com/chit-maker/chit" }
```

That's compiling, the preview and the printer settings. The rest is in features, each adding the module of its name:

| Feature | | |
|---|---|---|
| `urls` | on | Fetch `{image https://…}`. Off, a URL is an error, as in the browser build. |
| `send` | | [Send to a printer](#sending-to-a-printer) over the network, USB or a device file, and read its replies. |
| `serve` | | [The proxy](#the-proxy), `chit serve`. Brings `send`. |
| `setup` | | Printer settings files and the printer tests, as `chit printer` makes and prints them. |
| `logos` | | Store logos in a printer and keep its settings file in step, as `chit logo` does. Brings `send` and `setup`. |
| `docs` | | The generator of the reference, `language.md` and `summary.html`, as `chit docs` runs it. Brings `setup`. |

```toml
chit = { git = "https://github.com/chit-maker/chit", features = ["send"] }
```

## A first program

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let src = "{center}{big}{bold}Hello{/bold}{/big}{/center}\nFlat white{leader}4.50\n{cut}\n";
    let opts = chit::Options::default(); // the default printer: 80 mm, 576 dots
    let out = chit::compile(src, &opts);

    for d in &out.diags {
        eprint!("{}", d.render(Some(src))); // as `chit check` shows it
    }
    // look at it first
    std::fs::write("hello.png", chit::preview_png(&out.bytes, &opts.printer))?;
    std::fs::write("hello.bin", &out.bytes)?;
    Ok(())
}
```

Look at the preview before anything prints: it's drawn from the same bytes the printer gets. When it's right, [send it](#sending-to-a-printer).

## Options

`chit::Options` holds everything the caller decides: the printer, the files a chit may read, the time, the values, the strictness. Build it with `chit::Config`, which takes plain values as the command line, Python and the browser build do, and applies the defaults and the rules for `safe` and each switch in one place:

```rust
let opts = chit::Config {
    printer: chit::PrinterFrom::Path("kitchen.toml".into()),
    base: Some("templates".into()),
    now: Some("2026-11-23T19:05:00+09:30".into()),
    strict: true,
    params: [("name".to_owned(), "Jordan".to_owned())].into(),
    ..chit::Config::default()
}
.options()?;
```

| Field | | |
|---|---|---|
| `printer` | `PrinterFrom` | `Default` (an 80 mm printer, 576 dots, code page 437), `Toml(text)`, or `Path(file)`: the [printer settings](../printers/settings.md), as `--printer`. A file's fonts and logos are found from its folder. |
| `source` | `Source` | Where files are read from: `Source::Disk` (the default), or `Source::memory(files)`, every file given as `(path, bytes)`, as the browser build takes them. |
| `base` | `Option<PathBuf>` | The folder the chit's relative paths start from. |
| `safe` | `bool` | For chits, or values, from people you don't trust, as `--safe`: every switch below starts on its safe side. See [Security](../security.md). |
| `raw` | `Option<bool>` | Allow `{raw}`, and `{drawer}`, `{beep}` and `{status}`. `None`: on, or off under `safe`. |
| `urls` | `Option<bool>` | Fetch `{image https://…}`. `None`: `urls_by_default`, or off under `safe`; turned on under `safe`, public addresses only. |
| `param_sources` | `Option<bool>` | Let a parameter's value decide which file, URL or `{raw}` bytes chit uses. `None`: on, or off under `safe`. |
| `folders` | `Option<Vec<PathBuf>>` | As `--files`: files only inside these folders; `Some(vec![])`: none. `None`: any file, or none under `safe`. |
| `urls_by_default` | `bool` | Whether URLs are fetched when nothing else says. `false` here; `Config::command()` starts from `true`, as the command line does. |
| `tags`, `escape` | `Option<String>` | Other [tag markers](../reference/syntax.md#changing-the-tag-markers) and escape, as `--tags` and `--escape` take them: `"<< >>"`, `"~"`. |
| `encoding` | `Option<String>` | What chit files and their includes are written in, when it isn't UTF-8 or UTF-16, as `--encoding`. |
| `now` | `Option<String>` | The time `{now}` prints: a date, time and offset from UTC (RFC 3339 or ISO 8601), such as `2026-11-23T19:05:00+09:30` or `2026-11-23 09:35Z`. `None`: the clock, at each compile. Fix it for repeatable output. |
| `strict`, `strictest` | `bool` | Refuse to print on errors, or on errors and warnings ([How problems are reported](../problems/reporting.md)). |
| `params` | `BTreeMap<String, String>` | Values for the chit's [`{params}`](../reference/params.md). |
| `limits` | `BTreeMap<String, String>` | [Paper limits](../security.md#paper-limits) raised for the run, as `--limit`: `job` → `5000mm`. |

`options()` returns a `ConfigError` only for settings it can't use: printer settings that don't read, bad markers, a bad time, an unknown encoding, a limit it can't read. Its `setting` says which.

`Options` can be changed directly afterwards too: `opts.now` (a `chit::Time`: a moment and its offset, from `Time::parse(text)`, `Time::now()` or `Time::from_unix_millis(ms, offset_seconds)`), `opts.params`, `opts.file_name` (the name problems give), `opts.files` (`Files::anywhere(base)`, `Files::only(dirs)`), `opts.urls`, `opts.allow_raw`, `opts.param_sources`. `Options::default()` reads no files and fetches no URLs. `opts.make_safe()` (or `.safe()`) puts every switch on its safe side, as `--safe` does.

## Compiling

`chit::compile(src, &opts)` compiles chit text and returns an `Output`. Problems in the chit are in it, never an `Err`.

| Field | | |
|---|---|---|
| `bytes` | `Vec<u8>` | The ESC/POS, as `chit compile` writes it. Empty when the job is refused. |
| `diags` | `Vec<Diag>` | The problems, hints included. |
| `plan` | `Vec<Step>` | Each line, picture or code: `how` (`"native"` or `"raster"`), `kind`, `what`, `reasons` (each a `Reason`: its `cause`, whose `code` is a name such as `"outline-font"`, and its `text`) and `at`, where it was written. `step.why()` is the sentence `chit explain` prints, `step.to_json()` the object `chit explain --format json` gives ([Results as data](results.md)). |
| `refused` | `bool` | Nothing was printed: the strictness refused it, or a limit or guard did. |
| `asked` | `Vec<usize>` | Where in `bytes` the chit asks for the printer's status (`{status}`), for [`send::heard`](#sending-to-a-printer) to tell its answer from other replies. |

`out.png(&opts.printer)` draws the preview of the bytes, and `out.to_json(&opts.printer)` gives everything as one JSON object, as `chit compile --format json` writes it.

A `Diag` has a `level` (`Level::Error`, `Warning` or `Hint`), a `code` (`code.id` such as `"C001"`, `code.name` such as `"unknown-tag"`; every code is in `chit::codes`, so `d.code == chit::codes::UNKNOWN_TAG`), a `message`, an optional `help`, and a `span` with `file`, `line` and `col`. `d.render(Some(src))` is the text `chit check` prints, and `d.to_json()` one object as `chit check --format json` gives it.

### More

| | |
|---|---|
| `chit::check(src, &opts)` | Only the problems: `Vec<Diag>`. |
| `chit::explain(src, &opts)` | The plan as `chit explain` prints it. |
| `chit::explain_json(src, &opts)` | The plan as `chit explain --format json` gives it. |
| `chit::params(src, &opts)` | The values a chit declares with `{params}`: `Vec<Param>`, each a `name` and a `default` (`None` when it must be given). Build a form from it. |
| `chit::preview_png(&bytes, &printer)` | The preview PNG of any ESC/POS, as `chit preview` draws it. `chit::preview(&bytes, &printer)` gives the `Preview` itself: its `image` (a `Bitmap`: `w`, `h`, `get(x, y)`), where the paper was cut, and its `notes` on commands it couldn't draw. |
| `chit::filter(&stream, &opts)` | A stream with chit blocks in it (`FS { 1` … `FS }`) to plain ESC/POS, as `chit filter` makes it. |
| `chit::Stream` | The same a piece at a time: `Stream::new(opts)`, then `push(&data, &mut out)` as data arrives and `finish(&mut out)` at the end. Passthrough bytes come out at once, a block when its `FS }` arrives. |
| `chit::escape(text, &opts.delimiters)` | `text` as chit that prints exactly that text, for a program that builds chit as text. |
| `chit::clean(text, max)`, `chit::clean_joined(text, max)` | Outside data made plain: [below](#data-from-outside). |
| `chit::VERSION` | The interpreter's version. |

## Printer settings and fonts

`Printer::load(path)` reads a settings file, its fonts and logos found from its folder; `Printer::from_toml(text)` reads settings text. Either can go in `opts.printer`. To add a font in code, set `printer.fonts`: paths are relative to `printer.dir`, or absolute.

```rust
let mut opts = chit::Options::default();
opts.printer = chit::Printer::load(std::path::Path::new("kitchen.toml"))?;
```

## Parameters

```rust
let src = "{params name role=Volunteer}\n{center}{big}{bold}{$name}{/bold}{/big}\n{$role}{/center}\n";
let mut opts = chit::Options::default();
opts.params.insert("name".into(), "Jordan Example".into());
let out = chit::compile(src, &opts);
```

A value prints as plain text, whatever it holds, and a newline in it breaks the line.

## Data from outside

**Clean anything you didn't write before it goes on a receipt:** a customer's name, a note, a field from a web form. `chit::clean(text, max)` keeps its first line, plain and at most `max` characters, without control or direction characters; `chit::clean_joined` joins every line instead, for free text such as a note. [Data from outside](python.md#data-from-outside) says exactly what they do.

```rust
opts.params.insert("name".into(), chit::clean(&form.name, 32));
```

Values passed as parameters print as plain text already. A program that builds chit as text also escapes: `chit::escape(&chit::clean_joined(&note, 48), &opts.delimiters)`.

## Sending to a printer

With the `send` feature, `chit::send::to` sends bytes as `chit print --to` does: to `host:port`, or to a device file that exists. To a network printer it then reads whatever the printer sends back until the printer closes or goes quiet, so the end of the job isn't lost ([why](../printers/connecting.md#why-chit-waits-after-sending)).

```rust
let mut job = b"\x1b@".to_vec(); // ESC @: start from the printer's defaults
job.extend(&out.bytes);
let sent = chit::send::to("192.168.1.100:9100", &job, &Default::default(), &Default::default())?;
if sent.unsent > 0 {
    eprintln!("the printer hadn't taken {} bytes", sent.unsent);
}
```

The third argument is a `send::Timeout` (connecting: 5 s; the printer taking more of the job: no limit), the fourth a `send::Wait` (quiet for 2 s, 60 s at most). `Finished` has the printer's `replies`, the bytes `unsent`, and whether it `closed`. `send::heard(&job, &asked, &sent.replies)` says what they mean: the `status` that answers the chit's `{status}` questions, and a note on anything `unasked`. `asked` is where in the job those questions are: `out.asked`, each moved on by what goes in front (2 for the `ESC @`).

`compile` doesn't reset the printer, so its bytes can go into another program's stream. To send them on their own, put `ESC @` in front, as above and as `chit print` does.

## The proxy

With the `serve` feature, `chit::serve::Proxy` is `chit serve`: a POS app prints to it, and it prints to the printer.

```rust
let cfg = chit::serve::Config::new("192.168.1.100:9100", opts.safe());
chit::serve::Proxy::bind("127.0.0.1:9100", cfg)?.run()?;
```

It uses the `Options` it's given: make them safe for a proxy others can reach ([Security](../security.md)). `serve::Config` also sets the time a block may take (`block_timeout`), the largest block (`max_block`), how long to relay the printer's replies (`linger`) and logging (`log`). `Proxy::spawn` runs it on a thread of its own. A program talking to the proxy splits what comes back into chit's replies and the printer's bytes with `chit::read_replies` ([The proxy protocol](../proxy.md)).
