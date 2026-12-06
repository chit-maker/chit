//! `chit`: the command-line front end.
//!
//! Every command reads a file, or `-` for stdin, and writes to stdout
//! unless given `-o`.
//!
//! [`main`] is the whole command: the `chit` binary calls it, and so does
//! the Python package's `chit` command.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use chit::setup::SettingsFile;
use chit::{Config, Diag, Level, Options, Printer, PrinterFrom, Setting};
use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "chit",
    version,
    about = "Chit: a language for thermal receipt printers, interpreted into ESC/POS"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Chit text → ESC/POS bytes. They assume a printer just reset, as
    /// after `ESC @`: they may be added to another program's stream, so no
    /// reset is sent unless asked (--reset). `chit print` sends one.
    ///
    /// The output is raw bytes, not text: never decode it as text, and
    /// write it in binary (`open(path, "wb")`, `sock.sendall(data)`), or
    /// it is corrupted.
    ///
    /// `--format json` writes everything one compile gives, for a program
    /// to read: the bytes and the preview PNG (each base64), the problems
    /// (as `chit check --format json`) and the plan (as `chit explain
    /// --format json`), in one JSON object. Its problems aren't also said
    /// on stderr.
    Compile {
        #[command(flatten)]
        io: Io,
        /// Start with `ESC @`, resetting the printer, for bytes sent on
        /// their own: whatever mode another program left it in is cleared.
        #[arg(long)]
        reset: bool,
        /// `escpos`: the bytes. `json`: the bytes, preview, problems and plan.
        #[arg(long, value_enum, default_value = "escpos")]
        format: CompileFormat,
        #[command(flatten)]
        common: Common,
    },
    /// A stream with chit blocks in it → plain ESC/POS (the proxy's core).
    Filter {
        #[command(flatten)]
        io: Io,
        #[command(flatten)]
        common: Common,
    },
    /// Validate a chit and report problems.
    Check {
        /// The chit file, or - for stdin.
        input: String,
        #[arg(long, value_enum, default_value = "human")]
        format: Format,
        #[command(flatten)]
        common: Common,
    },
    /// Show the print plan: which lines are native and which raster, and why.
    ///
    /// `--format json` gives it as data: each line or picture with how it
    /// prints, why (each reason a code and its sentence), and where it
    /// was written.
    Explain {
        input: String,
        #[arg(long, value_enum, default_value = "human")]
        format: Format,
        #[command(flatten)]
        common: Common,
    },
    /// Render a chit or an ESC/POS stream to PNG.
    Preview {
        #[command(flatten)]
        io: Io,
        #[command(flatten)]
        common: Common,
    },
    /// Compile and send to a printer, after `ESC @` so the printer starts
    /// from a known state, whatever the last job left it in.
    ///
    /// Chit then waits briefly before closing: it reads whatever the printer
    /// sends back until the printer has been quiet for `--wait` seconds (60 s
    /// at most), since closing a network connection with replies unread can
    /// lose the end of the job. The printer's answer to `{status}` is
    /// printed on stdout (`kitchen:9100: status: online, no errors`).
    /// Replies nobody asked for (a picture's data can hold a status question
    /// by chance) are warned about on stderr. The book's "Connecting to your
    /// printer" says more.
    Print {
        input: String,
        /// The printer: host:port (e.g. kitchen:9100), a USB printer (usb:0416:5011 on macOS
        /// and Windows: `chit usb` lists them) or a device file (/dev/usb/lp0). Default: $CHIT_TO,
        /// then the printer settings' `address`.
        #[arg(long)]
        to: Option<String>,
        /// Seconds of quiet from the printer, after sending, before chit closes the connection.
        #[arg(long, default_value_t = 2.0, value_name = "SECONDS")]
        wait: f64,
        #[arg(long, default_value_t = 1)]
        copies: u32,
        /// Also write a PNG of exactly what was sent.
        #[arg(long)]
        png: Option<PathBuf>,
        /// Also keep the exact bytes sent.
        #[arg(long)]
        save: Option<PathBuf>,
        #[command(flatten)]
        common: Common,
    },
    /// List the printers plugged in by USB, each with the address to give `--to`.
    ///
    /// On macOS and Windows the address is usb:VVVV:PPPP:SERIAL, the
    /// printer's vendor and product numbers in hex and its serial number;
    /// usb:VVVV:PPPP alone does while only one such printer is plugged in. On
    /// Linux it's the printer's device file, such as /dev/usb/lp0.
    Usb,
    /// Set a printer up: make its settings file, print its tests, and record what they show.
    ///
    /// `chit printer new` writes a settings file with safe settings, `chit printer check` prints the
    /// quick check (T1 to T4), and `chit printer set` records the answers. The troubleshooting
    /// tests (T5 to T10) are printed one at a time, when something looks wrong: `chit printer test`
    /// lists them.
    #[command(subcommand)]
    Printer(PrinterCmd),
    /// Store, delete or list the logos a printer holds, keeping its settings' `[logos]` in step.
    ///
    /// The printer's flash memory wears with writes: store logos when setting a printer up, never on every print.
    #[command(subcommand)]
    Logo(LogoCmd),
    /// The proxy: listen for print jobs, expand chit blocks, send on to the printer.
    ///
    /// Plain ESC/POS streams straight through; a chit block is held until its
    /// `FS }`. The printer's replies are relayed back to the sender, with
    /// chit's own (version, block replies, previews). Each job is logged on
    /// stderr with what went each way: `120 bytes in, 122 to the printer,
    /// 1 block, 1 reply from chit, 1 byte from the printer`.
    ///
    /// It listens on this machine only (127.0.0.1:9100) unless --listen says where: another
    /// machine reaches it only through an address, interface or host name --listen names.
    ///
    /// Anyone who can reach it can send it a chit, so it starts safe, as `chit compile --safe`
    /// does: no files, no {raw}, no URLs, no parameter deciding which file, URL or raw bytes. Each
    /// switch below turns its own back on; --unsafe starts from the normal side.
    Serve(Serve),
    /// Regenerate the Markdown reference from the features' schemas and examples, the summary page (in HTML and in plain Markdown), the book's sidebar and command pages, and the pictures of the examples in docs/start and docs/guide/examples.
    Docs {
        /// The features folder (crates/chit/src/features).
        #[arg(long, default_value = "crates/chit/src/features")]
        features: PathBuf,
        /// Where to write (docs/reference).
        #[arg(long, default_value = "docs/reference")]
        out: PathBuf,
        /// Where to write the one-page summary. Its pictures use the fonts in
        /// `readme/printer.toml` beside it. The plain Markdown one goes
        /// beside it too, as `language.md`.
        #[arg(long, default_value = "docs/summary.html")]
        summary: PathBuf,
        /// Write nothing: list the files that are out of date, and fail if any are.
        #[arg(long)]
        check: bool,
    },
}

#[derive(Subcommand)]
enum PrinterCmd {
    /// Write a new settings file, with safe settings: chit draws QR codes, barcodes and box
    /// lines until the quick check shows the printer does them well.
    ///
    /// It asks the paper width unless given --width; with no terminal to ask on, --width is
    /// needed.
    New {
        /// The settings file to write: it mustn't exist yet.
        file: PathBuf,
        /// The printer (host:port, usb:VVVV:PPPP or a device file): chit checks it answers, then
        /// writes it as the file's `address`, where the tests and prints go. Default: $CHIT_TO.
        #[arg(long)]
        to: Option<String>,
        /// The paper: 80mm, 58mm, or the printable width in dots, such as 512.
        #[arg(long)]
        width: Option<String>,
    },
    /// Print the quick check: T1 to T4, what the printer can do itself.
    Check {
        /// The printer's settings file.
        file: PathBuf,
        #[command(flatten)]
        out: SheetOut,
    },
    /// List every test, or print one: chit printer test kitchen.toml T6.
    ///
    /// T5 prints every code page the settings list, or only the one named:
    /// chit printer test kitchen.toml T5 cp1252.
    Test {
        /// The printer's settings file.
        file: Option<PathBuf>,
        /// The test to print, by its code, such as T6. Without it, every test is listed.
        test: Option<String>,
        /// For T5, the one code page to print, by its name in the settings, such as cp1252.
        page: Option<String>,
        #[command(flatten)]
        out: SheetOut,
    },
    /// Record tests' answers (T1=yes, T6=B, T5=cp437:A4,B5) or set any setting
    /// (feed_before_cut_mm=4), changing only those values in the file.
    Set {
        /// The printer's settings file.
        file: PathBuf,
        /// Each answer or setting, NAME=VALUE.
        #[arg(required = true, value_name = "ANSWER")]
        given: Vec<String>,
    },
    /// Show the settings in effect, and which the file gives and which are chit's defaults.
    Show {
        /// The printer's settings file.
        file: PathBuf,
    },
}

/// Where a printed test goes.
#[derive(Args)]
struct SheetOut {
    /// Send it to a printer (host:port, usb:VVVV:PPPP or a device file). Default, unless -o is
    /// given: $CHIT_TO, then the settings' `address`.
    #[arg(long)]
    to: Option<String>,
    /// Write its bytes here (preview them with chit preview). With no -o and nowhere to send,
    /// they go to stdout.
    #[arg(short, long)]
    output: Option<String>,
}

#[derive(Subcommand)]
enum LogoCmd {
    /// Store a picture on the printer under a key, and write its `[logos]` entry.
    Upload {
        /// The picture (PNG, JPEG, GIF or BMP).
        file: PathBuf,
        /// Two characters (NV graphics, `GS ( L`), or a number 1-255 (`FS q`, which re-stores every numbered logo).
        #[arg(long)]
        key: String,
        #[command(flatten)]
        at: LogoAt,
        /// How grey becomes black and white: threshold (the default), floyd or ordered.
        #[arg(long)]
        dither: Option<String>,
        /// Its width: mm, dots or % of the paper, like 40mm. Default: the picture's own.
        #[arg(long)]
        width: Option<String>,
        /// Swap black and white.
        #[arg(long)]
        inverse: bool,
        /// Store NV graphics even though that clears the numbered logos (they're marked `stored = false`).
        #[arg(long)]
        replace_numbered: bool,
    },
    /// Delete a logo from the printer, and its `[logos]` entry.
    Delete {
        /// The key. A numbered logo can only be deleted from the end.
        #[arg(required_unless_present = "all")]
        key: Option<String>,
        /// Every NV graphics logo.
        #[arg(long, conflicts_with = "key")]
        all: bool,
        #[command(flatten)]
        at: LogoAt,
    },
    /// Show which logos the printer holds next to what the settings say.
    List {
        #[command(flatten)]
        at: LogoAt,
        /// Mark each logo the printer is missing `stored = false`.
        #[arg(long)]
        fix: bool,
    },
}

#[derive(Args)]
struct LogoAt {
    /// The printer: any address `chit print --to` takes (host:port, usb:VVVV:PPPP or a device
    /// file). Default: $CHIT_TO, then the settings' `address`.
    #[arg(long)]
    to: Option<String>,
    /// Its settings file, whose `[logos]` is kept in step. Default: $CHIT_PRINTER.
    #[arg(long)]
    printer: Option<PathBuf>,
}

#[derive(Args)]
struct Serve {
    /// Where to listen: an address and port (192.168.1.20:9100, [::1]:9100), a network interface
    /// and port (en0:9100) for each of its addresses, or a host name and port (localhost:9100)
    /// for each address it resolves to. Give it again for more; port 0 is a free port the system
    /// picks, a different one each time. The default is this machine only; 0.0.0.0:9100 (or
    /// [::]:9100) is every network.
    #[arg(long, value_name = "WHERE", default_value = chit::serve::DEFAULT)]
    listen: Vec<String>,
    /// The printer: any address `chit print --to` takes (host:port, usb:VVVV:PPPP or a device
    /// file). Its replies are relayed to the sender. Default: $CHIT_TO, then the printer settings' `address`.
    #[arg(long)]
    to: Option<String>,
    /// Printer settings (TOML). Default: $CHIT_PRINTER.
    #[arg(long)]
    printer: Option<PathBuf>,
    /// A default for a parameter: --param name=value. A block's own values win.
    #[arg(long = "param", visible_alias = "params", value_name = "NAME=VALUE")]
    set: Vec<String>,
    /// Raise a paper limit for this run: --limit job=5000mm (once for
    /// each). The limits are job (2 m of paper), cuts (20), feed (50 cm)
    /// and picture (1 m tall), lengths in mm or dots; the printer settings'
    /// [limits] raise them for every run.
    #[arg(long = "limit", value_name = "NAME=VALUE")]
    limit: Vec<String>,
    /// Refuse to print a block with errors.
    #[arg(long)]
    strict: bool,
    /// Refuse to print a block with errors or warnings.
    #[arg(long)]
    strictest: bool,
    /// Tag markers, the opener and the closer: --tags '<< >>', for chit
    /// inside a template language that uses braces itself.
    #[arg(long)]
    tags: Option<String>,
    /// What makes an opener literal (default `\`): --escape '~' makes `~{`
    /// print `{`.
    #[arg(long)]
    escape: Option<String>,
    /// Trust every sender: the switches below start on their normal side (as for `chit
    /// compile`), not their safe side. Only for a proxy nobody else can reach.
    #[arg(long = "unsafe")]
    trusting: bool,
    #[command(flatten)]
    safety: Safety,
    /// The encoding included and imported files are written in, when it
    /// isn't UTF-8 or UTF-16: a label such as windows-1252 or cp1251.
    #[arg(long, value_name = "LABEL")]
    encoding: Option<String>,
    /// Drop a block not closed within this many seconds of its `FS {`.
    #[arg(long, default_value_t = 30.0, value_name = "SECONDS")]
    block_timeout: f64,
    /// Don't log jobs to stderr.
    #[arg(short, long)]
    quiet: bool,
}

#[derive(Args)]
struct Io {
    /// Input file, or - for stdin.
    input: String,
    /// Output file. Default: stdout.
    #[arg(short, long)]
    output: Option<String>,
}

#[derive(Args, Clone)]
struct Common {
    /// Printer settings (TOML). Default: $CHIT_PRINTER.
    #[arg(long)]
    printer: Option<PathBuf>,
    /// Supply a parameter: --param name=value (once for each).
    #[arg(long = "param", visible_alias = "params", value_name = "NAME=VALUE")]
    set: Vec<String>,
    /// Raise a paper limit for this run: --limit job=5000mm (once for
    /// each). The limits are job (2 m of paper), cuts (20), feed (50 cm)
    /// and picture (1 m tall), lengths in mm or dots; the printer settings'
    /// [limits] raise them for every run.
    #[arg(long = "limit", value_name = "NAME=VALUE")]
    limit: Vec<String>,
    /// Refuse to print on errors.
    #[arg(long)]
    strict: bool,
    /// Refuse to print on errors or warnings.
    #[arg(long)]
    strictest: bool,
    /// Tag markers, the opener and the closer: --tags '<< >>', for chit
    /// inside a template language that uses braces itself.
    #[arg(long)]
    tags: Option<String>,
    /// What makes an opener literal (default `\`): --escape '~' makes `~{`
    /// print `{`.
    #[arg(long)]
    escape: Option<String>,
    /// For a chit, or values, from people you don't trust: every switch below starts on its
    /// safe side (no files, no {raw}, no URLs, no parameter deciding which file, URL or raw bytes).
    /// A switch given with it turns that one back on.
    #[arg(long)]
    safe: bool,
    #[command(flatten)]
    safety: Safety,
    /// The encoding the chit and its includes are written in, when it isn't
    /// UTF-8 or UTF-16 (which are found from the bytes): a label such as
    /// windows-1252, cp1251, cp437, shift_jis or gbk. Without it, a file
    /// that's neither is read as Windows-1252, with a warning.
    #[arg(long, value_name = "LABEL")]
    encoding: Option<String>,
    /// The time {now} prints, RFC 3339 (for tests).
    #[arg(long)]
    now: Option<String>,
    /// Show hints as well as errors and warnings.
    #[arg(long)]
    hints: bool,
}

/// What a chit may reach beyond its own text. Each switch has a normal side
/// and a safe side; `--safe` (and `chit serve`) starts them all on the safe
/// side, and a switch given turns that one either way.
#[derive(Args, Clone)]
struct Safety {
    /// Allow {raw}, and {drawer}, {beep} and {status}, which send raw bytes. Normal: on; safe: off.
    #[arg(long, conflicts_with = "no_raw")]
    raw: bool,
    /// Don't allow {raw} (nor {drawer}, {beep}, {status}).
    #[arg(long)]
    no_raw: bool,
    /// Let include, import and images read files only inside DIR: once for each folder. A
    /// relative path is looked for beside the chit (if that's inside one), then in each
    /// DIR in order. Normal: files anywhere; safe: none. The printer settings' own fonts
    /// and logos are always read.
    #[arg(long, value_name = "DIR", conflicts_with = "no_files")]
    files: Vec<PathBuf>,
    /// Don't read other files (include, import, images).
    #[arg(long)]
    no_files: bool,
    /// Allow {image https://…}. Normal: on; safe: off, and turned back on, public addresses
    /// only: never the machine itself or its network, checked again at each redirect.
    #[arg(long, conflicts_with = "no_urls")]
    urls: bool,
    /// Don't fetch {image https://…}.
    #[arg(long)]
    no_urls: bool,
    /// Let a parameter's value decide which file, URL or {raw} bytes chit uses ({image $p},
    /// {include $p}, {raw $p}). A value printed as text is always fine. Normal: on; safe: off.
    #[arg(long, conflicts_with = "no_param_sources")]
    param_sources: bool,
    /// Don't let a parameter's value decide which file, URL or {raw} bytes chit uses.
    #[arg(long)]
    no_param_sources: bool,
}

impl Safety {
    /// The switches given, into `c`: `None` for each one not given.
    fn set(&self, c: &mut Config) {
        let given = |on: bool, off: bool| (on || off).then_some(on);
        c.raw = given(self.raw, self.no_raw);
        c.folders = if self.no_files {
            Some(Vec::new())
        } else {
            (!self.files.is_empty()).then(|| self.files.clone())
        };
        c.urls = given(self.urls, self.no_urls);
        c.param_sources = given(self.param_sources, self.no_param_sources);
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Human,
    Json,
}

/// What `chit compile` writes.
#[derive(Clone, Copy, ValueEnum)]
enum CompileFormat {
    Escpos,
    Json,
}

fn read_input(input: &str) -> std::io::Result<Vec<u8>> {
    if input == "-" {
        let mut v = Vec::new();
        std::io::stdin().read_to_end(&mut v)?;
        Ok(v)
    } else {
        chit::Source::Disk
            .read(Path::new(input))
            .map_err(|e| std::io::Error::new(e.kind(), format!("{input}: {e}")))
    }
}

fn write_output(output: Option<&str>, bytes: &[u8]) -> std::io::Result<()> {
    match output {
        None | Some("-") => std::io::stdout().write_all(bytes),
        Some(p) => std::fs::write(p, bytes),
    }
}

/// The settings shared by every command that compiles, as the command
/// line gives them: URLs fetched unless a switch says not.
fn base_config(
    printer: Option<&Path>,
    set: &[String],
    strict: bool,
    strictest: bool,
    tags: Option<&str>,
    escape: Option<&str>,
    encoding: Option<&str>,
) -> Result<Config, String> {
    let mut c = Config {
        printer: printer.map_or(PrinterFrom::Default, |p| PrinterFrom::Path(p.to_path_buf())),
        strict,
        strictest,
        tags: tags.map(str::to_owned),
        escape: escape.map(str::to_owned),
        encoding: encoding.map(str::to_owned),
        ..Config::command()
    };
    for kv in set {
        let (k, v) = kv
            .split_once('=')
            .ok_or_else(|| format!("--param needs NAME=VALUE, not `{kv}`"))?;
        c.params.insert(k.to_owned(), v.to_owned());
    }
    Ok(c)
}

/// The paper limits `--limit` raises, into `c`.
fn limits(c: &mut Config, given: &[String]) -> Result<(), String> {
    for kv in given {
        let (k, v) = kv
            .split_once('=')
            .ok_or_else(|| format!("--limit needs NAME=VALUE, like job=5000mm, not `{kv}`"))?;
        c.limits.insert(k.trim().to_owned(), v.trim().to_owned());
    }
    Ok(())
}

/// The settings' [`Options`], an error naming the option as written here.
fn config_options(c: &Config) -> Result<Options, String> {
    c.options().map_err(|e| {
        e.named(|s| match s {
            Setting::Folders => "--files".to_owned(),
            Setting::Limits => "--limit".to_owned(),
            s => format!("--{}", s.name()),
        })
    })
}

fn options(c: &Common, input: &str) -> Result<Options, String> {
    let mut cfg = base_config(
        settings_file(c.printer.as_deref()).as_deref(),
        &c.set,
        c.strict,
        c.strictest,
        c.tags.as_deref(),
        c.escape.as_deref(),
        c.encoding.as_deref(),
    )?;
    cfg.base = if input == "-" {
        std::env::current_dir().ok()
    } else {
        Path::new(input).parent().map(|p| {
            if p.as_os_str().is_empty() {
                PathBuf::from(".")
            } else {
                p.to_path_buf()
            }
        })
    };
    limits(&mut cfg, &c.limit)?;
    cfg.safe = c.safe;
    cfg.now.clone_from(&c.now);
    c.safety.set(&mut cfg);
    let mut o = config_options(&cfg)?;
    if input != "-" {
        o.file_name = Some(input.to_owned());
    }
    Ok(o)
}

fn serve(a: Serve) -> Result<u8, String> {
    // Blocks come from the network, from no folder of their own (no `base`).
    let mut c = base_config(
        settings_file(a.printer.as_deref()).as_deref(),
        &a.set,
        a.strict,
        a.strictest,
        a.tags.as_deref(),
        a.escape.as_deref(),
        a.encoding.as_deref(),
    )?;
    limits(&mut c, &a.limit)?;
    c.safe = !a.trusting;
    a.safety.set(&mut c);
    let mut o = config_options(&c)?;
    // How the settings were read, said once here rather than with every job.
    report(&std::mem::take(&mut o.printer.notes), None, None, false);
    if !a.block_timeout.is_finite() || a.block_timeout <= 0.0 {
        return Err("--block-timeout must be more than 0".into());
    }
    let to = address(a.to.as_deref(), &o.printer)?;
    let mut cfg = chit::serve::Config::new(to.clone(), o);
    cfg.block_timeout = std::time::Duration::from_secs_f64(a.block_timeout);
    cfg.log = !a.quiet;
    let mut addrs = Vec::new();
    for spec in &a.listen {
        for addr in chit::serve::addrs(spec)? {
            // Port 0 is any free port, so each one given is a listener of its own.
            if addr.port() == 0 || !addrs.contains(&addr) {
                addrs.push(addr);
            }
        }
    }
    let proxy = chit::serve::Proxy::bind_all(&addrs, cfg).map_err(|e| e.to_string())?;
    // A line for each address, then the jobs' log.
    eprintln!("chit {} printing to {to}, listening on:", chit::VERSION);
    for addr in proxy.local_addrs().map_err(|e| e.to_string())? {
        eprintln!("  {addr}, reached from {}", chit::serve::reach(&addr));
    }
    proxy.run().map_err(|e| e.to_string())?;
    Ok(0)
}

/// `chit logo …`: each step it takes is said on stderr.
fn logo(c: LogoCmd) -> Result<u8, String> {
    use chit::logos::{manage, Key};
    let mut say = |s: String| eprintln!("{s}");
    let at = match &c {
        LogoCmd::Upload { at, .. } | LogoCmd::Delete { at, .. } | LogoCmd::List { at, .. } => at,
    };
    let sfile = settings_file(at.printer.as_deref())
        .ok_or("give the printer's settings file: --printer FILE, or set CHIT_PRINTER")?;
    let settings = Printer::load(&sfile)?;
    let to = &address(at.to.as_deref(), &settings)?;
    // What `chit print` would need told: a `--to` given here, unless it
    // would find the same address itself.
    let to_told = at
        .to
        .clone()
        .filter(|t| *t != address(None, &settings).unwrap_or_default());
    match c {
        LogoCmd::Upload {
            file,
            key,
            at: _,
            dither,
            width,
            inverse,
            replace_numbered,
        } => {
            let u = manage::Upload {
                file,
                key: Key::parse(&key)?,
                dither,
                width,
                inverse,
                replace_numbered,
            };
            let mut link = chit::logos::link::open(to)?;
            manage::upload(&sfile, &u, &mut link, &mut say)?;
            finish_link(to, link)?;
            for line in manage::after_upload(u.key, &sfile, to_told.as_deref()) {
                say(line);
            }
        }
        LogoCmd::Delete { key, all, .. } => {
            let which = match key {
                Some(k) if !all => manage::Which::One(Key::parse(&k)?),
                _ => manage::Which::All,
            };
            let mut link = chit::logos::link::open(to)?;
            manage::delete(&sfile, which, &mut link, &mut say)?;
            finish_link(to, link)?;
        }
        LogoCmd::List { fix, .. } => {
            let mut link = chit::logos::link::open(to)?;
            manage::list(&sfile, fix, &mut link, &mut say)?;
            finish_link(to, link)?;
        }
    }
    Ok(0)
}

/// Close `chit logo`'s link to the printer properly, saying what came back
/// that chit didn't ask for.
fn finish_link(to: &str, link: chit::logos::link::Link) -> Result<(), String> {
    say_finished(to, b"", &[], &link.close()?);
    Ok(())
}

/// Print diagnostics to stderr. The source line is shown for problems in
/// the main chit (`main`); problems in included files show their place only.
/// Returns true if any were errors.
fn report(diags: &[Diag], source: Option<&str>, main: Option<&str>, hints: bool) -> bool {
    let mut err = false;
    for d in diags {
        if d.level == Level::Hint && !hints {
            continue;
        }
        err |= d.level == Level::Error;
        let same_file = d.span.file.is_none() || d.span.file.as_deref() == main;
        eprint!("{}", d.render(if same_file { source } else { None }));
    }
    err
}

/// Send bytes to the printer at `to`, wait for it to go quiet, and report
/// what it sent back (see [`chit::send`]).
fn send(to: &str, bytes: &[u8], wait: f64) -> Result<(), String> {
    send_asking(to, bytes, &[], wait)
}

/// [`send`] a job that asks for the printer's status at `asked` (see
/// [`chit::Output::asked`]), saying the answers.
fn send_asking(to: &str, bytes: &[u8], asked: &[usize], wait: f64) -> Result<(), String> {
    if !wait.is_finite() || wait <= 0.0 {
        return Err("--wait must be more than 0".into());
    }
    let wait = chit::send::Wait {
        quiet: std::time::Duration::from_secs_f64(wait),
        ..Default::default()
    };
    let f = chit::send::to(to, bytes, &Default::default(), &wait).map_err(|e| e.to_string())?;
    say_finished(to, bytes, asked, &f);
    Ok(())
}

/// Say the printer's answer to the status questions the job asked
/// (`asked`, see [`chit::send::heard`]), and warn about what it sent back
/// unasked, and about any of the job still unsent when chit stopped waiting.
fn say_finished(to: &str, job: &[u8], asked: &[usize], f: &chit::send::Finished) {
    let heard = chit::send::heard(job, asked, &f.replies);
    if let Some(s) = heard.status {
        println!("{to}: status: {s}");
    }
    if let Some(m) = heard.unasked {
        eprintln!("warning: {to}: {m}");
    }
    if f.unsent > 0 {
        eprintln!("warning: {to}: the printer hadn't taken the last {} bytes of the job when chit stopped waiting: it may be out of paper or stuck", f.unsent);
    }
}

fn run(cli: Cli) -> Result<u8, String> {
    match cli.cmd {
        Cmd::Compile {
            io,
            reset,
            format,
            common,
        } => compile(&io, reset, format, &common),
        Cmd::Filter { io, common } => filter(&io, &common),
        Cmd::Check {
            input,
            format,
            common,
        } => check(&input, format, &common),
        Cmd::Explain {
            input,
            format,
            common,
        } => {
            let mut o = options(&common, &input)?;
            let src = o.read_chit(&read_input(&input).map_err(|e| e.to_string())?);
            match format {
                Format::Human => print!("{}", chit::explain(&src, &o)),
                Format::Json => println!("{}", chit::explain_json(&src, &o)),
            }
            Ok(0)
        }
        Cmd::Preview { io, common } => preview(&io, &common),
        Cmd::Print {
            input,
            to,
            wait,
            copies,
            png,
            save,
            common,
        } => print(&input, (to.as_deref(), wait), copies, (png, save), &common),
        Cmd::Printer(c) => printer(c),
        Cmd::Usb => usb(),
        Cmd::Logo(c) => logo(c),
        Cmd::Serve(a) => serve(a),
        Cmd::Docs {
            features,
            out,
            summary,
            check,
        } if check => docs_check(&features, &out, &summary),
        Cmd::Docs {
            features,
            out,
            summary,
            ..
        } => docs_write(&features, &out, &summary),
    }
}

/// `chit compile`: a chit to the bytes for the printer, after an `ESC @`
/// if `reset`; or, as JSON, those bytes with their preview, problems and plan.
fn compile(io: &Io, reset: bool, format: CompileFormat, common: &Common) -> Result<u8, String> {
    let mut o = options(common, &io.input)?;
    let src = o.read_chit(&read_input(&io.input).map_err(|e| e.to_string())?);
    let mut out = chit::compile(&src, &o);
    if reset && !out.refused {
        out.bytes.splice(0..0, *b"\x1b@");
        out.asked.iter_mut().for_each(|a| *a += 2);
    }
    let failed = 1;
    if let CompileFormat::Json = format {
        // The problems are in the JSON, hints only if asked for, as `chit check` gives them.
        out.diags.retain(|d| d.level != Level::Hint || common.hints);
        let json = out.to_json(&o.printer) + "\n";
        write_output(io.output.as_deref(), json.as_bytes()).map_err(|e| e.to_string())?;
        return Ok(if out.refused { failed } else { 0 });
    }
    report(&out.diags, Some(&src), o.file_name.as_deref(), common.hints);
    if out.refused {
        return Ok(failed);
    }
    write_output(io.output.as_deref(), &out.bytes).map_err(|e| e.to_string())?;
    Ok(0)
}

/// `chit filter`: a byte stream with its chit blocks compiled in place.
fn filter(io: &Io, common: &Common) -> Result<u8, String> {
    let data = read_input(&io.input).map_err(|e| e.to_string())?;
    let o = options(common, &io.input)?;
    let out = chit::filter(&data, &o);
    report(&out.diags, None, None, common.hints);
    for r in &out.replies {
        eprintln!("reply: {r}");
    }
    write_output(io.output.as_deref(), &out.bytes).map_err(|e| e.to_string())?;
    Ok(0)
}

/// `chit check`: a chit's problems, for a person or as JSON. Fails if
/// there's an error, or a problem the strictness refuses.
fn check(input: &str, format: Format, common: &Common) -> Result<u8, String> {
    let mut o = options(common, input)?;
    let src = o.read_chit(&read_input(input).map_err(|e| e.to_string())?);
    let diags = chit::check(&src, &o);
    match format {
        Format::Json => {
            let items: Vec<String> = diags
                .iter()
                .filter(|d| d.level != Level::Hint || common.hints)
                .map(Diag::to_json)
                .collect();
            println!("[{}]", items.join(","));
        }
        Format::Human => {
            report(&diags, Some(&src), o.file_name.as_deref(), common.hints);
            // A line for the problems over the cap stands for `more` of them.
            let count = |l: Level| -> usize {
                diags
                    .iter()
                    .filter(|d| d.level == l)
                    .map(|d| d.more.max(1))
                    .sum()
            };
            let (e, w) = (count(Level::Error), count(Level::Warning));
            eprintln!(
                "{e} error{}, {w} warning{}",
                if e == 1 { "" } else { "s" },
                if w == 1 { "" } else { "s" }
            );
        }
    }
    Ok(
        if o.strictness.refuses(&diags) || diags.iter().any(|d| d.level == Level::Error) {
            1
        } else {
            0
        },
    )
}

/// `chit preview`: a picture of what a chit, or a byte stream, prints.
fn preview(io: &Io, common: &Common) -> Result<u8, String> {
    let data = read_input(&io.input).map_err(|e| e.to_string())?;
    let mut o = options(common, &io.input)?;
    let bytes = if chit::looks_like_escpos(&data) {
        let out = chit::filter(&data, &o);
        report(&out.diags, None, None, common.hints);
        out.bytes
    } else {
        let src = o.read_chit(&data);
        let out = chit::compile(&src, &o);
        report(&out.diags, Some(&src), o.file_name.as_deref(), common.hints);
        out.bytes
    };
    // The preview's own notes: what in the bytes it can't draw. A
    // real-time command in another command's data was reported
    // already, by `filter` or (in `{raw}`) by the compile.
    let preview = chit::preview(&bytes, &o.printer);
    let notes: Vec<Diag> = preview
        .notes
        .iter()
        .filter(|d| d.code != chit::codes::REALTIME_IN_DATA)
        .cloned()
        .collect();
    report(&notes, None, None, common.hints);
    write_output(io.output.as_deref(), &preview.png()).map_err(|e| e.to_string())?;
    Ok(0)
}

/// `chit print`: send a chit, or a byte stream, to the printer at `to`,
/// `copies` times, waiting `wait` seconds for it to take the job. The
/// bytes sent and a preview are saved to `save` and `png` if given.
fn print(
    input: &str,
    (to, wait): (Option<&str>, f64),
    copies: u32,
    (png, save): (Option<PathBuf>, Option<PathBuf>),
    common: &Common,
) -> Result<u8, String> {
    let data = read_input(input).map_err(|e| e.to_string())?;
    let mut o = options(common, input)?;
    let to = &address(to, &o.printer)?;
    let out = if chit::looks_like_escpos(&data) {
        chit::filter(&data, &o)
    } else {
        let src = o.read_chit(&data);
        chit::compile(&src, &o)
    };
    report(&out.diags, None, None, common.hints);
    if out.refused {
        return Ok(1);
    }
    // A reset first: a mode another program left on (a code page, a
    // size) would otherwise carry into this job.
    let mut all = b"\x1b@".to_vec();
    let mut asked = Vec::new();
    for _ in 0..copies.max(1) {
        asked.extend(out.asked.iter().map(|a| all.len() + a));
        all.extend_from_slice(&out.bytes);
    }
    if let Some(p) = save {
        std::fs::write(&p, &all).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    if let Some(p) = png {
        std::fs::write(&p, chit::preview_png(&out.bytes, &o.printer))
            .map_err(|e| format!("{}: {e}", p.display()))?;
    }
    send_asking(to, &all, &asked, wait)?;
    Ok(0)
}

/// `chit usb`: the USB printers plugged in, one a line.
fn usb() -> Result<u8, String> {
    let found = chit::send::usb::list().map_err(|e| e.to_string())?;
    if found.is_empty() {
        eprintln!("chit: no USB printers are plugged in");
    }
    for l in &found {
        println!("{}", chit::send::usb::line(l));
    }
    Ok(0)
}

/// `chit printer …`.
fn printer(c: PrinterCmd) -> Result<u8, String> {
    match c {
        PrinterCmd::New { file, to, width } => printer_new(
            &file,
            to.or_else(|| env_var("CHIT_TO")).as_deref(),
            width.as_deref(),
        ),
        PrinterCmd::Check { file, out } => {
            let p = load_settings(&file)?;
            sheet_out(
                &out,
                &chit::setup::quick_check(&p, &file.to_string_lossy()),
                &p,
            )
        }
        PrinterCmd::Test {
            file,
            test,
            page,
            out,
        } => printer_test(file.as_deref(), test.as_deref(), page.as_deref(), &out),
        PrinterCmd::Set { file, given } => {
            if !file.is_file() {
                return Err(format!(
                    "{}: no such settings file: make one with `chit printer new {}`",
                    file.display(),
                    file.display()
                ));
            }
            let mut f = SettingsFile::open(&file)?;
            let done = chit::setup::set(&mut f, &given)?;
            f.save()?;
            for d in done {
                eprintln!("set {d}");
            }
            eprintln!("wrote {}", file.display());
            Ok(0)
        }
        PrinterCmd::Show { file } => {
            let p = load_settings(&file)?;
            let text =
                std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            println!(
                "The settings in effect for {}: from the file, or chit's default.",
                file.display()
            );
            print!("{}", chit::setup::show(&text, &p));
            Ok(0)
        }
    }
}

/// A settings file the tests are printed for: it must exist.
fn load_settings(file: &Path) -> Result<Printer, String> {
    if !file.is_file() {
        return Err(format!(
            "{}: no such settings file: make one with `chit printer new {}`",
            file.display(),
            file.display()
        ));
    }
    Printer::load(file)
}

/// Send a printed test to its printer, or write its bytes: `--to`, then
/// `-o`, then `CHIT_TO`, then the settings' `address`, then stdout.
fn sheet_out(out: &SheetOut, bytes: &[u8], p: &Printer) -> Result<u8, String> {
    let to = match (&out.to, &out.output) {
        (Some(t), _) => Some(t.clone()),
        (None, Some(_)) => None,
        (None, None) => address(None, p).ok(),
    };
    match to {
        Some(t) => send(&t, bytes, 2.0)?,
        None => write_output(out.output.as_deref(), bytes).map_err(|e| e.to_string())?,
    }
    Ok(0)
}

/// Where to send: `--to`, else `CHIT_TO`, else the printer settings'
/// `address`.
fn address(to: Option<&str>, p: &Printer) -> Result<String, String> {
    to.map(str::to_owned)
        .or_else(|| env_var("CHIT_TO"))
        .or_else(|| p.address.clone())
        .ok_or_else(|| {
            "no printer to send to: give --to ADDRESS, set CHIT_TO, or put `address = \"ADDRESS\"` in the printer settings".to_owned()
        })
}

/// The printer settings file: `--printer`, else `CHIT_PRINTER`.
fn settings_file(given: Option<&Path>) -> Option<PathBuf> {
    given
        .map(Path::to_path_buf)
        .or_else(|| env_var("CHIT_PRINTER").map(PathBuf::from))
}

/// An environment variable chit reads, unless it's unset or blank.
fn env_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// `chit printer test`: every test listed, or one printed.
fn printer_test(
    file: Option<&Path>,
    test: Option<&str>,
    page: Option<&str>,
    out: &SheetOut,
) -> Result<u8, String> {
    // `chit printer test T6`: a test, but no file to print it for.
    if let (Some(f), None) = (file, test) {
        if chit::setup::find(&f.to_string_lossy()).is_ok() && !f.is_file() {
            return Err(format!(
                "give the printer's settings file first: chit printer test FILE {}",
                f.display()
            ));
        }
    }
    match (file, test) {
        (Some(f), Some(t)) => {
            let p = load_settings(f)?;
            sheet_out(
                out,
                &chit::setup::one_test_page(&p, &f.to_string_lossy(), t, page)?,
                &p,
            )
        }
        (f, _) => {
            let name = f.map_or("FILE".into(), |f| f.display().to_string());
            print!("{}", chit::setup::list(&name));
            Ok(0)
        }
    }
}

/// `chit printer new`: a settings file for a printer whose paper is
/// `width` (asked for if not given), after checking it answers at `to`.
fn printer_new(file: &Path, to: Option<&str>, width: Option<&str>) -> Result<u8, String> {
    if file.exists() {
        return Err(format!(
            "{} already exists: change it with `chit printer set`, or give another name",
            file.display()
        ));
    }
    if let Some(t) = to {
        eprint!("Looking for the printer at {t}... ");
        let c = chit::send::Connection::open(t, &Default::default()).map_err(|e| {
            eprintln!();
            format!("{t}: {e}")
        })?;
        drop(c);
        eprintln!("found it.");
    }
    let dots = match width {
        Some(w) => width_dots(w)?,
        None => ask_width(to.is_some())?,
    };
    let date = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .format("%Y-%m-%d")
        .to_string();
    let name = file.to_string_lossy();
    let text = chit::setup::new_file(&name, dots, &date, to);
    std::fs::write(file, &text).map_err(|e| format!("{}: {e}", file.display()))?;
    let paper = match dots {
        576 => "an 80 mm printer".to_owned(),
        384 => "a 58 mm printer".to_owned(),
        d => format!("a printer {d} dots wide"),
    };
    let p = Printer::load(file)?;
    let cm = chit::setup::quick_check_cm(&p, &name);
    let at = to.map_or(String::new(), |t| format!(" at {t}"));
    eprintln!("Wrote {name}: {paper}{at}, with safe settings.");
    eprintln!("Chit draws QR codes, barcodes and box lines itself until the quick check");
    eprintln!("shows your printer does them well.");
    let n = chit::setup::TESTS.iter().filter(|t| t.quick).count();
    eprintln!("Next, if you like ({n} tests, about {cm} cm of paper):");
    eprintln!("  chit printer check {name}");
    Ok(0)
}

/// The printable width `--width` gives: `80mm`, `58mm`, or dots.
fn width_dots(w: &str) -> Result<usize, String> {
    match w.trim() {
        "80mm" | "80" => Ok(576),
        "58mm" | "58" => Ok(384),
        d => d
            .trim_end_matches("dots")
            .parse::<usize>()
            .ok()
            .filter(|&n| (8..=4096).contains(&n))
            .ok_or_else(|| {
                format!("--width {w}: give 80mm, 58mm, or the printable width in dots, such as 512")
            }),
    }
}

/// Ask the paper width on the terminal; with none, say to give --width.
fn ask_width(connected: bool) -> Result<usize, String> {
    use std::io::{BufRead, IsTerminal};
    if !std::io::stdin().is_terminal() {
        return Err(
            "give the paper width: --width 80mm or --width 58mm (or the printable width in dots)"
                .into(),
        );
    }
    if connected {
        eprintln!("Chit can't ask a printer its paper width, so:");
    }
    let mut line = String::new();
    let mut ask = |q: &str| -> Result<String, String> {
        eprint!("{q}");
        line.clear();
        std::io::stdin()
            .lock()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        Ok(line.trim().to_owned())
    };
    loop {
        let a = ask("  Paper width?  1) 80 mm   2) 58 mm   3) other\n  > ")?;
        if a.is_empty() {
            return Err("no width given".into());
        }
        match width_choice(&a) {
            Ok(Some(d)) => return Ok(d),
            Ok(None) => break,
            Err(why) => eprintln!("{why}"),
        }
    }
    loop {
        let a = ask("  The printable width, in dots?\n  > ")?;
        if a.is_empty() {
            return Err("no width given".into());
        }
        match other_width(&a) {
            Ok(d) => return Ok(d),
            Err(why) => eprintln!("{why}"),
        }
    }
}

/// An answer as typed, for matching: lower case, without spaces.
fn squeezed(a: &str) -> String {
    a.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The answer to "Paper width?": the menu's number or the paper's width
/// (`80`, `80mm`, `80 mm`), as dots; `None` for another width.
fn width_choice(a: &str) -> Result<Option<usize>, String> {
    match squeezed(a).as_str() {
        "1" | "80" | "80mm" => Ok(Some(576)),
        "2" | "58" | "58mm" => Ok(Some(384)),
        "3" | "other" => Ok(None),
        _ => Err(format!(
            "  \"{}\" isn't one of these: type 1 or 80 for 80 mm paper, 2 or 58 for 58 mm, 3 for another width.",
            a.trim()
        )),
    }
}

/// The answer to "The printable width, in dots?": dots, or `80mm`, `58mm`.
fn other_width(a: &str) -> Result<usize, String> {
    width_dots(&squeezed(a)).map_err(|_| {
        format!(
            "  \"{}\" isn't a width chit knows: type the printable width in dots, from 8 to 4096, such as 512.",
            a.trim()
        )
    })
}

/// `chit docs`: write the generated docs: the reference from `features`
/// into `out`, and the pages that go beside `summary`.
fn docs_write(features: &Path, out: &Path, summary: &Path) -> Result<u8, String> {
    let written =
        chit::docs::generate(features, out, &Options::default()).map_err(|e| e.to_string())?;
    eprintln!("wrote {} files to {}", written.len(), out.display());
    let pages = docs_pages(summary);
    let dir = summary.parent().unwrap_or(Path::new(".")).join("commands");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (path, text) in &pages {
        put_if_changed(path, text)?;
    }
    eprintln!(
        "wrote {} more pages beside {}",
        pages.len(),
        summary.display()
    );
    let pictures = chit::docs::page_pictures(docs_dir(summary)).map_err(|e| e.to_string())?;
    for (path, png) in &pictures {
        if std::fs::read(path).ok().as_ref() != Some(png) {
            std::fs::write(path, png).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    eprintln!("drew {} examples of the hand-written pages", pictures.len());
    Ok(0)
}

/// The generated pages outside the reference, each with where it goes: the
/// summary page, the same in plain Markdown beside it (`language.md`, not
/// `summary.md`, which is `SUMMARY.md` on a filesystem that ignores case), the
/// book's sidebar, and a page per command from its help.
fn docs_pages(summary: &Path) -> Vec<(PathBuf, String)> {
    let docs = docs_dir(summary);
    let opts = Options::default();
    let mut pages = vec![
        (
            summary.to_path_buf(),
            chit::docs::summary::page(docs, &opts),
        ),
        (
            docs.join("language.md"),
            chit::docs::plain::page(docs, &opts),
        ),
        (docs.join("SUMMARY.md"), chit::docs::book_summary()),
    ];
    for (name, page) in command_pages() {
        pages.push((docs.join("commands").join(format!("{name}.md")), page));
    }
    pages
}

/// The book's folder: the one the summary page goes in.
fn docs_dir(summary: &Path) -> &Path {
    summary.parent().unwrap_or(Path::new("."))
}

/// `chit docs --check`: generates everything somewhere else and compares it
/// with what's there, so the committed docs are known to match the code.
fn docs_check(features: &Path, out: &Path, summary: &Path) -> Result<u8, String> {
    let tmp = std::env::temp_dir().join(format!("chit-docs-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let written = chit::docs::generate(features, &tmp, &Options::default());
    let mut expected = Vec::new();
    for f in written.as_deref().unwrap_or_default() {
        let f = Path::new(f);
        let rel = f.strip_prefix(&tmp).unwrap_or(f);
        expected.push((out.join(rel), std::fs::read(f).unwrap_or_default()));
    }
    let _ = std::fs::remove_dir_all(&tmp);
    written.map_err(|e| e.to_string())?;
    for (path, text) in docs_pages(summary) {
        expected.push((path, text.into_bytes()));
    }
    expected.extend(chit::docs::page_pictures(docs_dir(summary)).map_err(|e| e.to_string())?);
    let stale: Vec<_> = expected
        .iter()
        .filter(|(path, bytes)| std::fs::read(path).ok().as_ref() != Some(bytes))
        .map(|(path, _)| path.display().to_string())
        .collect();
    if stale.is_empty() {
        eprintln!("{} generated files, all up to date", expected.len());
        return Ok(0);
    }
    eprintln!("out of date (`chit docs` regenerates them):");
    for path in &stale {
        eprintln!("  {path}");
    }
    Ok(1)
}

/// Write `text` to `path` unless it's already there.
fn put_if_changed(path: &Path, text: &str) -> Result<(), String> {
    if std::fs::read_to_string(path).ok().as_deref() != Some(text) {
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// A book page for each command (`docs/commands/<name>.md`): what it's for
/// and an example, from the summary's list, and its full help.
fn command_pages() -> Vec<(String, String)> {
    use clap::CommandFactory;
    let mut cli = Cli::command();
    cli.build();
    chit::docs::summary::COMMANDS
        .iter()
        .map(|(name, what, example)| {
            let mut sub = cli.find_subcommand_mut(name).unwrap_or_else(|| panic!("no command `{name}`")).clone().bin_name(format!("chit {name}"));
            let help = sub.render_long_help().to_string();
            let mut what = what.to_string();
            what[..1].make_ascii_uppercase();
            // Hand-written pages that go with a command.
            let more = match *name {
                "serve" => "\nWhat a program sends to the proxy, and what comes back: [The proxy protocol](../proxy.md). `--to` takes any printer [`chit print`](print.md) does: on the network, by USB, or a device file ([Connecting to your printer](../printers/connecting.md)). Without `--to`, it sends to `CHIT_TO`, else the printer settings' `address` ([Where chit sends](../printers/connecting.md#where-chit-sends)).\n",
                "logo" => "\n`--to` takes any printer [`chit print`](print.md) does: on the network, by USB, or a device file ([Connecting to your printer](../printers/connecting.md)). Without `--to`, it sends to `CHIT_TO`, else the printer settings' `address` ([Where chit sends](../printers/connecting.md#where-chit-sends)).\n",
                "print" => "\nWithout `--to`, it sends to `CHIT_TO`, else the printer settings' `address` ([Where chit sends](../printers/connecting.md#where-chit-sends)).\n",
                "printer" => "\n`chit printer check` and `test` send to `CHIT_TO`, else the settings' `address`, when no `--to` or `-o` says otherwise ([Where chit sends](../printers/connecting.md#where-chit-sends)). See also [Set up your printer](../start/printer.md) and [The printer tests](../reference/printer-tests.md).\n",
                "usb" => "\nSee also [Connecting to your printer](../printers/connecting.md#by-usb).\n",
                "compile" | "explain" => "\n`--format json` is for programs: [Results as data](../sdk/results.md) has its shape.\n",
                _ => "",
            };
            let page = format!(
                "<!-- Generated by `chit docs` from the command's help: don't edit by hand. -->\n# `chit {name}`\n\n\
{what}.\n\n```\n{example}\n```\n{more}\n## Usage\n\n```text\n{}\n```\n",
                help.trim_end()
            );
            (name.to_string(), page)
        })
        .collect()
}

/// Runs the `chit` command with these arguments, the program's name first
/// (as `std::env::args_os` gives them), and gives its exit status: 0, 1 for
/// a chit with problems or a failed check, 2 for misuse. Misuse that clap
/// finds (an unknown option, `--help`) exits the process, as the binary does.
pub fn main<I, T>(args: I) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
{
    let code = match run(Cli::parse_from(args)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("chit: {}", chit::printable_lines(&e.to_string()));
            2
        }
    };
    // A Rust program flushes stdout as it exits; run from Python, it doesn't
    // exit, so the end of the output would be lost.
    let _ = std::io::stdout().flush();
    code
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    /// "Paper width?" takes the menu's numbers and the paper's width as
    /// people type it; anything else is explained, not taken.
    #[test]
    fn width_answers() {
        use super::{other_width, width_choice};
        for a in ["1", "80", "80mm", "80 mm", "80MM", " 80 Mm "] {
            assert_eq!(width_choice(a), Ok(Some(576)), "{a}");
        }
        for a in ["2", "58", "58mm", "58 mm"] {
            assert_eq!(width_choice(a), Ok(Some(384)), "{a}");
        }
        for a in ["3", "other", "Other"] {
            assert_eq!(width_choice(a), Ok(None), "{a}");
        }
        for a in ["4", "76", "80 cm", "eighty"] {
            let why = width_choice(a).unwrap_err();
            assert!(why.contains(a) && why.contains("type 1 or 80"), "{why}");
        }
        assert_eq!(other_width("512"), Ok(512));
        assert_eq!(other_width("512 dots"), Ok(512));
        assert_eq!(other_width("58 MM"), Ok(384));
        for a in ["3", "5000", "wide"] {
            let why = other_width(a).unwrap_err();
            assert!(why.contains("in dots, from 8 to 4096"), "{why}");
        }
    }

    /// The summary page has a line for every command.
    #[test]
    fn summary_lists_every_command() {
        let cli = super::Cli::command();
        let ours: Vec<&str> = cli.get_subcommands().map(|c| c.get_name()).collect();
        let listed: Vec<&str> = chit::docs::summary::COMMANDS.iter().map(|c| c.0).collect();
        assert_eq!(
            ours, listed,
            "update COMMANDS in crates/chit/src/docs/summary.rs"
        );
    }

    /// The book's sidebar and command pages in `docs` match what `chit docs`
    /// writes.
    #[test]
    fn book_pages_are_up_to_date() {
        let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
        let mut stale = Vec::new();
        if std::fs::read_to_string(docs.join("SUMMARY.md")).ok() != Some(chit::docs::book_summary())
        {
            stale.push("SUMMARY.md".to_owned());
        }
        for (name, page) in super::command_pages() {
            if std::fs::read_to_string(docs.join(format!("commands/{name}.md"))).ok() != Some(page)
            {
                stale.push(format!("commands/{name}.md"));
            }
        }
        assert!(stale.is_empty(), "out of date (run `chit docs`): {stale:?}");
    }
}
