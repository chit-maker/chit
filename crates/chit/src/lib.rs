//! Chit is a small language for thermal receipt printers, and this crate is
//! its engine: it turns chit into the ESC/POS for the printer in hand, draws
//! the preview from those same bytes, and says what it found.
//!
//! ```
//! let src = "{center}{big}{bold}Hello{/bold}{/big}{/center}\nFlat white{leader}4.50\n{cut}\n";
//! let opts = chit::Options::default(); // an 80 mm printer, 576 dots
//! let out = chit::compile(src, &opts);
//! assert!(out.diags.is_empty());
//! let png = chit::preview_png(&out.bytes, &opts.printer); // look before printing
//! # assert!(!png.is_empty());
//! ```
//!
//! - **Compiling:** [`compile`] (and [`check`], [`explain`], [`params`])
//!   with [`Options`], built from plain values by [`Config`]; [`filter`] and
//!   [`Stream`] for ESC/POS with chit blocks in it.
//! - **The result:** [`Output`]: the bytes, the problems ([`Diag`], with
//!   their [`codes`]) and the plan ([`Step`]: what printed natively, what
//!   was drawn, and why).
//! - **Printer settings:** [`Printer`], from a settings file or TOML.
//! - **The preview:** [`preview_png`], or [`preview`] for the pixels and
//!   its notes.
//! - **Text from outside:** [`escape`], [`clean`] and [`clean_joined`].
//!
//! The book has the language and the rest of this API:
//! <https://chit-maker.github.io/chit/sdk/rust.html>.
//!
//! # Features
//!
//! Compiling, the preview and the printer settings are always there. The
//! rest is for programs that drive printers, as the `chit` command does;
//! each feature adds the module of its name.
//!
//! - `urls` (on by default): fetch `{image https://…}`. Off, a URL is an
//!   error, as in WebAssembly.
//! - `send`: send bytes to a printer over the network, USB or a device
//!   file, and read its replies.
//! - `serve`: the proxy, `chit serve`. Brings `send`.
//! - `setup`: printer settings files and the printer tests, `chit printer`.
//! - `logos`: store logos in a printer and keep its settings file in step,
//!   `chit logo`. Brings `send` and `setup`.
//! - `docs`: the generator of the reference, `language.md` and
//!   `summary.html`, `chit docs`. Brings `setup`.

// How it works: a chit block sits inside an ordinary ESC/POS stream,
// between `FS { n` (n = language version) and `FS }`; this crate turns
// those blocks into plain ESC/POS and passes everything else through. The
// core is a pipeline, each stage a module with a narrow input and output
// that knows nothing about particular tags:
//
//     bytes ─► wire ─► syntax ─► tree ─► expand ─► layout ─► plan ─► emit ─► bytes
//
// Tags (rule, box, table, qr, …) are features: plug-ins in `features`,
// looked up in a registry keyed by language version. Shortcuts that are
// only macros (`{center}`, `{big}`, `{beep}`, `{lb}`, the icons) live in
// the prelude, written in chit.

mod clean;
mod codepage;
mod config;
mod diag;
mod disasm;
mod draw;
mod emit;
mod emoji;
mod escape;
mod expand;
mod features;
mod fetch;
mod font;
mod hyphen;
mod layout;
mod limits;
mod modes;
mod outline;
mod plan;
mod preview;
mod raster;
mod realtime;
mod results;
mod settings;
mod source;
mod symbology;
mod syntax;
mod text;
mod tree;
mod wire;
mod writing;

#[cfg(feature = "docs")]
pub mod docs;
#[cfg(feature = "serve")]
mod listen;
#[cfg(feature = "logos")]
pub mod logos;
#[cfg(not(feature = "logos"))]
mod logos;
#[cfg(feature = "send")]
pub mod send;
#[cfg(feature = "serve")]
pub mod serve;
#[cfg(feature = "setup")]
pub mod setup;

#[cfg(test)]
#[path = "../tests/inside/mod.rs"]
mod inside;

use std::collections::BTreeMap;

pub use clean::{clean, clean_joined};
pub use codepage::double::CellSize;
pub use codepage::{CodePage, CodePages, DoubleByte};
pub use config::{Config, ConfigError, PrinterFrom, Setting};
pub use diag::{codes, printable_lines, Code, Diag, Level, Span, Strictness};
pub use disasm::{describe as disassemble_in, describe_for as disassemble};
pub use escape::escape;
pub use expand::Files;
use features::Registry;
pub use fetch::Urls;
use layout::{Cx, Env, Piece};
pub use limits::{LimitTable, Limits};
pub use logos::{Key as LogoKey, Logo, Logos};
pub use plan::why::causes;
pub use plan::{Cause, Reason, Step};
pub use preview::{png as preview_png, read as preview, Preview};
pub use raster::Bitmap;
pub use results::compiled as compiled_json;
pub use settings::{FontSource, FontTable, Printer};
pub use source::{looks_like_escpos, Encoding, Source};
pub use syntax::{highlight, Delimiters, Highlight, Kind as HighlightKind};
pub use wire::{read_replies, Reply};
use wire::{Event, HostState, PreviewMode};

/// The interpreter's version. Its major number is the language version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The newest language version this interpreter speaks.
pub const LANGUAGE_VERSION: u8 = 1;

/// Everything the caller decides.
#[derive(Clone, Debug)]
pub struct Options {
    pub printer: Printer,
    pub delimiters: Delimiters,
    /// Values for `{params}`, e.g. from `--param name=…`.
    pub params: BTreeMap<String, String>,
    pub strictness: Strictness,
    /// The time `{now}` prints. Default: the current time.
    pub now: Option<chrono::DateTime<chrono::FixedOffset>>,
    /// Which files `{include}`, `{import}` and `{image}` may read: none,
    /// any, or only those inside some folders (for a proxy, where the
    /// sender isn't trusted). Default: none.
    pub files: Files,
    /// Where `files` are read from: the disk, or files the caller supplies.
    /// (The printer's fonts and logos are read from `printer.source`.)
    pub source: Source,
    /// Whether `{image https://…}` may be fetched, from where, and the limits.
    pub urls: Urls,
    /// Whether `{raw}` (and the built-ins that send it: `{drawer}`,
    /// `{beep}`, `{status}`) may send bytes. Default: yes.
    pub allow_raw: bool,
    /// Whether a parameter's value may decide which file, URL or `{raw}`
    /// bytes chit uses (`{image $p}`, `{include $p}`, `{raw $p}`). A value
    /// printed as text is always fine. Default: yes. Values come from
    /// outside the chit, so they can't be trusted with that when the chit can.
    pub param_sources: bool,
    /// The chit's file name, for messages.
    pub file_name: Option<String>,
    /// The encoding chit files and their `{include}`s and `{import}`s are
    /// written in. `None`: found from the bytes (UTF-8 or UTF-16, else
    /// Windows-1252 with a warning).
    pub encoding: Option<source::Encoding>,
    /// Problems found before compiling, reported with the compile's own:
    /// how the chit's file was read ([`Options::read_chit`]).
    pub notes: Vec<Diag>,
    /// The paper a job may use, its cuts, one feed and one picture.
    /// [`Config`] sets them from the printer settings and the run.
    pub limits: limits::Limits,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            printer: Printer::default(),
            delimiters: Delimiters::default(),
            params: BTreeMap::new(),
            strictness: Strictness::Lenient,
            now: None,
            files: Files::default(),
            source: Source::Disk,
            urls: Urls::default(),
            allow_raw: true,
            param_sources: true,
            file_name: None,
            encoding: None,
            notes: Vec::new(),
            limits: limits::Limits::default(),
        }
    }
}

impl Options {
    /// Every switch on its safe side, for chits or values from people you
    /// don't trust (`--safe`): no files, no `{raw}`, no URLs (and public
    /// addresses only, if they're turned back on), and no parameter deciding
    /// which file, URL or raw bytes chit uses. Turn one back on after this to
    /// allow just that: `files = Files::only(…)`, `allow_raw = true`,
    /// `urls.allowed = true`, `param_sources = true`. [`Config`] does this
    /// for a caller's switches.
    pub fn make_safe(&mut self) {
        self.files.allowed = false;
        self.files.dirs.clear();
        self.allow_raw = false;
        self.urls.allowed = false;
        self.urls.public_only = true;
        self.param_sources = false;
    }

    /// [`Options::make_safe`], for building.
    pub fn safe(mut self) -> Options {
        self.make_safe();
        self
    }

    /// A chit file's bytes (or stdin's) as text, read in `encoding` or as
    /// found from the bytes. A warning about how it was read, naming
    /// `file_name`, is kept in `notes` for the compile to report.
    pub fn read_chit(&mut self, bytes: &[u8]) -> String {
        let t = source::decode(bytes, self.encoding, self.file_name.as_deref());
        self.notes.extend(t.notes);
        t.text
    }
}

/// The result of a run.
#[derive(Debug, Default)]
pub struct Output {
    pub bytes: Vec<u8>,
    pub diags: Vec<Diag>,
    /// What printed natively and what went raster, and why.
    pub plan: Vec<Step>,
    /// Nothing was printed because the caller's strictness refused it.
    pub refused: bool,
    /// Replies a proxy would send back: `ok`, an error, `cancelled`, or the
    /// version for a query.
    pub replies: Vec<String>,
    /// The laid-out pieces, for tests.
    pub(crate) pieces: Vec<Piece>,
    /// PNGs asked for by blocks with a preview header.
    pub previews: Vec<Vec<u8>>,
    /// The replies framed for the wire, in order, for a proxy to send back
    /// to the sender ([`read_replies`] reads them back).
    pub wire_replies: Vec<u8>,
    /// Where in `bytes` each status question the chit asks on purpose
    /// (`{status}`) starts, for `send::heard` to tell the printer's
    /// answers to them from answers to questions nobody meant.
    pub asked: Vec<usize>,
}

/// A value a chit asks its sender for, declared with `{params …}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    /// `name=default`; `None` when it must be supplied.
    pub default: Option<String>,
}

/// The values `src` declares with `{params …}`, in order, for a caller to
/// ask for: a form, `--param`, a proxy's JSON. Only the chit's own `{params}`
/// (not those of files it includes); problems in it are left to `compile`.
pub fn params(src: &str, opts: &Options) -> Vec<Param> {
    let mut diags = Vec::new();
    let mut out: Vec<Param> = Vec::new();
    for tok in syntax::read(src, &opts.delimiters, None, &mut diags) {
        let syntax::Tok::Tag(tag) = tok else { continue };
        if tag.name != "params" || tag.closing {
            continue;
        }
        for a in &tag.args {
            let (name, default) = match &a.key {
                Some(k) => (
                    k.trim_start_matches('&').to_owned(),
                    Some(a.value.as_str().to_owned()),
                ),
                None => (a.value.as_str().trim_start_matches('&').to_owned(), None),
            };
            // A name `{$…}` can't use is an error where it's compiled, not asked for.
            if expand::param_name_ok(&name) && !out.iter().any(|p| p.name == name) {
                out.push(Param { name, default });
            }
        }
    }
    out
}

/// Compile chit text (what sits inside a block) to ESC/POS, starting from
/// the printer's default state.
pub fn compile(src: &str, opts: &Options) -> Output {
    let mut out = Output::default();
    let notes: Vec<Diag> = opts
        .notes
        .iter()
        .chain(&opts.printer.notes)
        .cloned()
        .collect();
    compile_into(
        src,
        LANGUAGE_VERSION,
        &HostState::default(),
        opts,
        notes,
        &mut out,
    );
    out.diags = diag::cap(std::mem::take(&mut out.diags));
    out
}

/// Check chit text without producing bytes.
pub fn check(src: &str, opts: &Options) -> Vec<Diag> {
    compile(src, opts).diags
}

/// The print plan, as text.
pub fn explain(src: &str, opts: &Options) -> String {
    let out = compile(src, opts);
    let mut s = String::new();
    for st in &out.plan {
        let why = st.why();
        if why.is_empty() {
            s += &format!("{:<7} {}\n", st.how, st.what);
        } else {
            s += &format!("{:<7} {}  ({why})\n", st.how, st.what);
        }
    }
    let raster = out.plan.iter().filter(|s| s.how == "raster").count();
    s += &format!("\n{} native, {} raster.", out.plan.len() - raster, raster);
    if raster > 0 {
        s += " Raster prints nearly as fast as native text but a little less crisp, and a long raster job can pause while data arrives.";
    }
    s.push('\n');
    s
}

/// The print plan as JSON, as `chit explain --format json` gives it.
pub fn explain_json(src: &str, opts: &Options) -> String {
    results::plan(&compile(src, opts).plan)
}

/// Run a mixed stream: passthrough bytes are copied, chit blocks compiled.
pub fn filter(input: &[u8], opts: &Options) -> Output {
    let mut out = Output::default();
    // How the printer settings were read, said once for the stream.
    out.diags.extend(opts.printer.notes.iter().cloned());
    let mut s = Stream::new(opts.clone());
    s.push(input, &mut out);
    s.finish(&mut out);
    out
}

/// The largest chit block a [`Stream`] keeps by default (16 MiB).
pub const MAX_BLOCK: usize = 16 * 1024 * 1024;

/// [`filter`] a piece at a time, for a proxy.
///
/// Each `push` adds to `out` the bytes that are ready for the printer:
/// passthrough bytes at once, a chit block when its `FS }` arrives. Replies
/// go into `out.replies` and `out.wire_replies` as they happen.
pub struct Stream {
    opts: Options,
    walker: wire::Walker,
    /// The problems of each code so far, to report at most
    /// [`diag::MAX_PER_CODE`] of each in the stream.
    cap: diag::Cap,
    /// The last byte sent on, and whether a chit block made it: where a
    /// block's output meets the sender's own bytes, the two may make a
    /// real-time command neither holds alone.
    tail: Option<(u8, bool)>,
}

impl Stream {
    pub fn new(opts: Options) -> Stream {
        Stream {
            opts,
            walker: wire::Walker::new().with_max_block(MAX_BLOCK),
            cap: diag::Cap::default(),
            tail: None,
        }
    }

    /// Drop any block larger than `n` bytes.
    pub fn with_max_block(mut self, n: usize) -> Stream {
        self.walker = std::mem::take(&mut self.walker).with_max_block(n);
        self
    }

    pub fn options(&self) -> &Options {
        &self.opts
    }

    /// The next piece of the stream.
    pub fn push(&mut self, data: &[u8], out: &mut Output) {
        let from = out.diags.len();
        let events = self.walker.push(data, &mut out.diags);
        self.handle(events, out);
        self.cap.retain_from(&mut out.diags, from);
    }

    /// The stream has ended: its last problems, and how many more of each
    /// code there were than were reported.
    pub fn finish(&mut self, out: &mut Output) {
        let from = out.diags.len();
        let events = self.walker.finish(&mut out.diags);
        self.handle(events, out);
        self.cap.retain_from(&mut out.diags, from);
        out.diags.extend(self.cap.rest());
    }

    /// Is a block being received? Its `FS {` offset.
    pub fn in_block(&self) -> Option<usize> {
        self.walker.in_block()
    }

    /// Give up on the block being received, e.g. after a time limit.
    pub fn drop_block(&mut self, why: &str, out: &mut Output) {
        let from = out.diags.len();
        let events = self.walker.drop_block(why, &mut out.diags);
        self.handle(events, out);
        self.cap.retain_from(&mut out.diags, from);
    }

    fn handle(&mut self, events: Vec<Event>, out: &mut Output) {
        for ev in events {
            let first_diag = out.diags.len();
            let reply = match ev {
                Event::Pass { at, bytes } => {
                    self.join(&bytes, false, at, out);
                    out.bytes.extend_from_slice(&bytes);
                    continue;
                }
                Event::Block {
                    version,
                    body,
                    offset,
                    host,
                } => {
                    let first_byte = out.bytes.len();
                    let reply = self.block(version, &body, offset, &host, out);
                    let made = out.bytes.split_off(first_byte);
                    self.join(&made, true, offset, out);
                    out.bytes.extend(made);
                    reply
                }
                Event::Cancelled { offset } => {
                    out.diags.push(Diag::hint(
                        diag::CANCELLED,
                        Span::offset(offset),
                        "block cancelled with CAN: nothing from it printed",
                    ));
                    "cancelled".to_owned()
                }
                Event::Dropped { why, .. } => format!("error: block dropped ({why})"),
                Event::Query { offset } => {
                    out.diags.push(Diag::hint(
                        diag::QUERY,
                        Span::offset(offset),
                        format!("query answered: {VERSION}"),
                    ));
                    out.replies.push(VERSION.into());
                    out.wire_replies
                        .extend(wire::reply_text(wire::REPLY_VERSION, VERSION));
                    continue;
                }
            };
            // The block reply: the status, then its errors and warnings.
            let mut text = reply.clone();
            let block_diags = out.diags[first_diag..]
                .iter()
                .filter(|d| d.level >= diag::Level::Warning)
                .cloned()
                .collect();
            for d in diag::cap(block_diags) {
                text.push('\n');
                text += &d.to_json();
            }
            out.wire_replies
                .extend(wire::reply_text(wire::REPLY_BLOCK, &text));
            out.replies.push(reply);
        }
    }

    /// Before `next` is sent on (from a chit block or not, at stream offset
    /// `at`): warn if it and the byte before, from the other side of a
    /// block's edge, make a real-time command. Each side was checked alone,
    /// so only the join is new; the bytes are sent as they are.
    fn join(&mut self, next: &[u8], from_block: bool, at: usize, out: &mut Output) {
        let Some(&first) = next.first() else {
            return;
        };
        if let Some((last, last_from_block)) = self.tail {
            if last_from_block != from_block && realtime::starts(last, first) {
                let mut meet = vec![last];
                meet.extend(next.iter().take(9));
                let what = realtime::describe(&meet, 0);
                let edge = if from_block { "start" } else { "end" };
                out.diags.push(
                    Diag::warning(
                        diag::REALTIME_IN_DATA,
                        Span::offset(at),
                        format!("a chit block's output and the bytes next to it make a real-time command where they meet, at the block's {edge} ({what}): passed through as it is"),
                    )
                    .help("a printer acts on these bytes wherever they come: whatever sent the bytes either side of the block should change the one that makes it"),
                );
            }
        }
        self.tail = next.last().map(|&b| (b, from_block));
    }

    /// Compile one block into `out`; returns its reply.
    fn block(
        &mut self,
        version: u8,
        body: &[u8],
        offset: usize,
        host: &HostState,
        out: &mut Output,
    ) -> String {
        if Registry::for_version(version).is_none() {
            out.diags.push(
                Diag::error(
                    diag::UNKNOWN_VERSION,
                    Span::offset(offset),
                    format!("chit version {version} isn't supported: block skipped"),
                )
                .help(format!(
                    "this interpreter speaks version {LANGUAGE_VERSION} ({VERSION})"
                )),
            );
            return format!("error: unknown version {version}");
        }
        let start = out.diags.len();
        let (headers, body) = wire::block_headers(body, offset, &mut out.diags);
        let text = match std::str::from_utf8(body) {
            Ok(t) => t.to_owned(),
            Err(_) => {
                out.diags.push(Diag::warning(
                    diag::INVALID_UTF8,
                    Span::offset(offset),
                    "block isn't valid UTF-8: bad bytes replaced",
                ));
                String::from_utf8_lossy(body).into_owned()
            }
        };
        let mut opts = std::borrow::Cow::Borrowed(&self.opts);
        if !headers.params.is_empty() {
            opts.to_mut().params.extend(headers.params);
        }
        let refused_before = out.refused;
        out.refused = false;
        let first_byte = out.bytes.len();
        compile_into(&text, version, host, &opts, Vec::new(), out);
        for d in &mut out.diags[start..] {
            if d.span.offset.is_none() {
                d.span.offset = Some(offset);
            }
        }
        if headers.preview != PreviewMode::Print && !out.refused {
            match guarded(|| preview::png(&out.bytes[first_byte..], &opts.printer)) {
                Ok(png) => {
                    out.wire_replies.extend(wire::reply_png(&png));
                    out.previews.push(png);
                }
                Err(d) => out.diags.push(*d),
            }
            if headers.preview == PreviewMode::PreviewOnly {
                out.bytes.truncate(first_byte);
                out.asked.retain(|&a| a < first_byte);
            }
        }
        let errors = out.diags[start..]
            .iter()
            .filter(|d| d.level == diag::Level::Error)
            .count();
        let reply = if out.refused {
            format!("error: refused ({errors} errors)")
        } else if errors > 0 {
            format!("ok with {errors} errors")
        } else {
            "ok".into()
        };
        out.refused |= refused_before;
        reply
    }
}

/// `notes` are problems found before: how the files were read.
fn compile_into(
    src: &str,
    version: u8,
    host: &HostState,
    opts: &Options,
    notes: Vec<Diag>,
    out: &mut Output,
) {
    let mut diags = notes;
    let made = guarded(|| pipeline(src, version, host, opts, &mut diags));
    let (bytes, asked, mut steps, pieces) = made.unwrap_or_else(|d| {
        diags.push(*d);
        Default::default()
    });
    // Problems and steps name the chit's file where they don't name another.
    let spans = diags.iter_mut().map(|d| &mut d.span);
    for span in spans.chain(steps.iter_mut().map(|s| &mut s.at)) {
        if span.file.is_none() && span.line > 0 {
            span.file = opts.file_name.clone();
        }
    }
    diags.sort_by_key(|d| (d.span.line == 0, d.span.line, d.span.col));
    let refused = opts.strictness.refuses(&diags);
    if !refused {
        let at = out.bytes.len();
        out.asked.extend(asked.iter().map(|a| at + a));
        out.bytes.extend(bytes);
    }
    out.refused |= refused;
    out.diags.extend(diags);
    out.plan.extend(steps);
    out.pieces.extend(pieces);
}

/// What a job made: its bytes, where in them it asks for the printer's
/// status, its plan and its laid-out pieces.
type Made = (Vec<u8>, Vec<usize>, Vec<Step>, Vec<Piece>);

/// Expand, lay out, check the limits, plan and emit one chit.
fn pipeline(
    src: &str,
    version: u8,
    host: &HostState,
    opts: &Options,
    diags: &mut Vec<Diag>,
) -> Made {
    let registry = Registry::for_version(version).unwrap_or_else(Registry::v1);
    let items = expand::Expander::new(
        registry,
        opts.delimiters.clone(),
        opts.files.clone(),
        opts.params.clone(),
        diags,
    )
    .param_sources(opts.param_sources)
    .source(opts.source.clone())
    .encoding(opts.encoding)
    .run(src, opts.file_name.as_deref());
    let now = opts
        .now
        .unwrap_or_else(|| chrono::Local::now().fixed_offset());
    let fonts = outline::load(&opts.printer, diags);
    let env = Env {
        fonts,
        warned: Default::default(),
        warned_size: Default::default(),
        warned_spacing: Default::default(),
        printer: opts.printer.clone(),
        registry,
        now,
        allow_raw: opts.allow_raw,
        param_sources: opts.param_sources,
        files: opts.files.clone(),
        source: opts.source.clone(),
        urls: opts.urls.clone(),
        fetched: Default::default(),
        limits: opts.limits,
        too_long: Default::default(),
    };
    let pieces = {
        let mut cx = Cx::new(&env, diags, modes::Style::default());
        cx.run(&items);
        cx.flush();
        std::mem::take(&mut cx.pieces)
    };
    for (at, dots) in env.too_long.take() {
        diags.push(limits::too_long(at, dots, &opts.printer));
    }
    diags.extend(limits::check(&pieces, &opts.printer, &opts.limits));
    let (bands, steps) = plan::plan(&pieces, &opts.printer, host.codepage, diags);
    // Made before the strictness decides, as making the bytes finds
    // problems of its own (real-time commands in them); but not for a job
    // a limit refuses, whose bytes may be many and are never sent.
    let (mut bytes, mut asked) = (Vec::new(), Vec::new());
    if !diags.iter().any(|d| diag::REFUSING.contains(&d.code)) {
        diags.extend(emit::emit_block(
            &bands,
            host,
            &opts.printer,
            &mut bytes,
            &mut asked,
        ));
    }
    (bytes, asked, steps, pieces)
}

/// Run `f`, a panic in it caught as an `engine-failed` problem. A panic is
/// a bug in chit: it fails this job, never the program compiling it (a
/// proxy, Python, a browser page).
fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, Box<Diag>> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .map_err(|p| Box::new(engine_failed(p.as_ref())))
}

/// The problem for a panic inside chit, with its message.
fn engine_failed(panic: &(dyn std::any::Any + Send)) -> Diag {
    let msg = panic
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "no message".to_owned());
    Diag::error(
        diag::ENGINE_FAILED,
        Span::default(),
        format!("chit failed inside ({msg}): nothing is printed"),
    )
    .help("this is a bug in chit: please report it, with the chit that made it")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_an_error_not_a_crash() {
        let d = guarded(|| -> u8 { panic!("a bug") }).unwrap_err();
        assert_eq!(d.code, diag::ENGINE_FAILED);
        assert!(d.message.contains("a bug"), "{}", d.message);
        assert!(Strictness::Lenient.refuses(&[*d]));
    }
}
