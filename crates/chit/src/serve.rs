//! The proxy: `chit serve`.
//!
//! Listens on TCP. Each connection is a job: its bytes go through a
//! [`Stream`] (passthrough copied at once, chit blocks expanded when their
//! `FS }` arrives) and on to the printer, over a [`Connection`], so at any
//! address `chit print` takes. What the printer sends back
//! (`DLE EOT`, `GS a`, `GS ( H` replies) is relayed to the sender, and
//! chit's own replies (version, block replies, previews) are sent too, each
//! as one frame ([`crate::read_replies`] reads them).
//!
//! Replies wait while the sender is still sending, and go once it has been
//! quiet for a moment ([`TICK`]) or has finished: a sender that hangs up
//! with replies unread, or gets one after it has closed, is reset by its
//! own system, which drops whatever of the job it hadn't sent yet. A
//! sender that asks and waits for the answer is quiet, so it gets it.
//!
//! One thread per connection, std only. Jobs take turns at the printer: a
//! connection takes the printer when it first has bytes for it and keeps it
//! until it closes, so two jobs never interleave on paper, and resets it
//! (`ESC @`) before the job's first byte. A connection that
//! only asks for the version or a preview never touches the printer.

use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::diag::Level;
pub use crate::listen::{addrs, reach, DEFAULT};
use crate::send::{Connection, Receiver, Sender, Timeout};
use crate::{Options, Output, Stream, MAX_BLOCK};

/// `ESC @`, sent to the printer before each job's first byte.
const RESET: &[u8] = b"\x1b@";

/// How the proxy behaves.
#[derive(Clone, Debug)]
pub struct Config {
    /// The printer: any address `chit print --to` takes (see
    /// [`Connection`]). Its replies are relayed, from any printer that
    /// answers.
    pub to: String,
    /// Strictness, raw, files, URLs, parameter defaults, printer settings.
    pub opts: Options,
    /// A block not closed this long after its `FS {` is dropped.
    pub block_timeout: Duration,
    /// A block larger than this is dropped.
    pub max_block: usize,
    /// After the sender has finished, keep relaying the printer's replies
    /// until it has been quiet this long with the job all sent (or until
    /// it closes, or for 60 s at most).
    pub linger: Duration,
    /// Log each job and its problems to stderr.
    pub log: bool,
}

impl Config {
    pub fn new(to: impl Into<String>, opts: Options) -> Config {
        Config {
            to: to.into(),
            opts,
            block_timeout: Duration::from_secs(30),
            max_block: MAX_BLOCK,
            linger: Duration::from_secs(2),
            log: false,
        }
    }
}

/// A bound proxy, ready to [`run`](Proxy::run).
pub struct Proxy {
    listeners: Vec<TcpListener>,
    cfg: Arc<Config>,
    printer: Arc<Mutex<()>>,
}

/// How often blocked reads wake up to check the time limits, and how long
/// a sender must be quiet before replies are written to it.
const TICK: Duration = Duration::from_millis(100);

impl Proxy {
    pub fn bind(addr: impl ToSocketAddrs, cfg: Config) -> io::Result<Proxy> {
        Ok(Proxy::listening(vec![TcpListener::bind(addr)?], cfg))
    }

    /// Listen on each of `addrs`, jobs from them all taking turns at the
    /// printer. An address that can't be listened on is the error, named.
    /// IPv6 addresses are IPv6-only.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn bind_all(addrs: &[SocketAddr], cfg: Config) -> io::Result<Proxy> {
        let listeners = addrs
            .iter()
            .map(|a| {
                crate::listen::bind(*a).map_err(|e| io::Error::new(e.kind(), format!("{a}: {e}")))
            })
            .collect::<io::Result<_>>()?;
        Ok(Proxy::listening(listeners, cfg))
    }

    fn listening(listeners: Vec<TcpListener>, cfg: Config) -> Proxy {
        Proxy {
            listeners,
            cfg: Arc::new(cfg),
            printer: Arc::new(Mutex::new(())),
        }
    }

    /// The first address listened on.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        match self.listeners.first() {
            Some(l) => l.local_addr(),
            None => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "no address to listen on",
            )),
        }
    }

    /// Each address listened on, in order.
    pub fn local_addrs(&self) -> io::Result<Vec<SocketAddr>> {
        self.listeners.iter().map(TcpListener::local_addr).collect()
    }

    /// Accept connections for ever, each on its own thread.
    pub fn run(mut self) -> io::Result<()> {
        // Each listener after the first on a thread of its own, sharing the printer.
        let more = self.listeners.split_off(self.listeners.len().min(1));
        for l in more {
            Proxy {
                listeners: vec![l],
                cfg: self.cfg.clone(),
                printer: self.printer.clone(),
            }
            .spawn();
        }
        let Some(listener) = self.listeners.first() else {
            return Ok(());
        };
        for conn in listener.incoming() {
            let conn = match conn {
                Ok(c) => c,
                Err(e) => {
                    if self.cfg.log {
                        eprintln!("accept: {e}");
                    }
                    continue;
                }
            };
            let (cfg, printer) = (self.cfg.clone(), self.printer.clone());
            thread::spawn(move || {
                let peer = conn
                    .peer_addr()
                    .map(|a| a.to_string())
                    .unwrap_or_else(|_| "?".into());
                match job(conn, &cfg, &printer) {
                    Ok(s) if cfg.log => eprintln!("{peer}: {s}"),
                    Err(e) if cfg.log => {
                        eprintln!("{peer}: {}", crate::diag::printable(&e.to_string()))
                    }
                    _ => {}
                }
            });
        }
        Ok(())
    }

    /// Run on a background thread (for tests and embedding).
    pub fn spawn(self) -> JoinHandle<io::Result<()>> {
        thread::spawn(move || self.run())
    }
}

/// What one job did.
#[derive(Debug, Default)]
pub struct Summary {
    pub bytes_in: usize,
    pub bytes_out: usize,
    pub blocks: usize,
    /// Chit's own replies sent back: one a block, and the version.
    pub replies: usize,
    /// Bytes from the printer passed back to the sender (status bytes and
    /// other replies).
    pub relayed: usize,
}

/// The proxy's log line for a job: `120 bytes in, 122 to the printer,
/// 1 block, 1 reply from chit, 1 byte from the printer`.
impl std::fmt::Display for Summary {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let n =
            |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        write!(
            f,
            "{} in, {} to the printer, {}, {} from chit, {} from the printer",
            n(self.bytes_in, "byte", "bytes"),
            self.bytes_out,
            n(self.blocks, "block", "blocks"),
            n(self.replies, "reply", "replies"),
            n(self.relayed, "byte", "bytes"),
        )
    }
}

/// The printer side of a job, opened when first needed.
struct PrinterSide<'a> {
    _turn: MutexGuard<'a, ()>,
    out: Sender,
    /// Relays the printer's replies; gives how many bytes it relayed.
    relay: Option<JoinHandle<usize>>,
}

/// What goes back to the sender: replies wait here while it is still
/// sending.
struct Back {
    sock: TcpStream,
    waiting: Vec<u8>,
    /// Replies may be written: the sender has been quiet for a [`TICK`],
    /// or has finished.
    open: bool,
    /// Writing to the sender failed: it has gone, and replies are dropped.
    gone: bool,
}

impl Back {
    fn send(&mut self, bytes: &[u8]) {
        if !self.gone {
            self.waiting.extend_from_slice(bytes);
            self.flush();
        }
    }

    fn open(&mut self, open: bool) {
        self.open = open;
        self.flush();
    }

    /// Write what is waiting, if the sender may be written to, for at most
    /// a [`TICK`] (the socket's write time limit): a sender slow to read
    /// never holds up the job.
    fn flush(&mut self) {
        let start = Instant::now();
        while self.open && !self.gone && !self.waiting.is_empty() && start.elapsed() < TICK {
            match self.sock.write(&self.waiting) {
                Ok(0) => self.gone = true,
                Ok(n) => drop(self.waiting.drain(..n)),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if is_timeout(&e) => return,
                Err(_) => self.gone = true,
            }
        }
        if self.gone {
            self.waiting.clear();
        }
    }

    /// Write what is still waiting, for up to `limit`.
    fn drain(&mut self, limit: Duration) {
        let start = Instant::now();
        self.open(true);
        while !self.gone && !self.waiting.is_empty() && start.elapsed() < limit {
            self.flush();
        }
    }
}

fn is_timeout(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

/// Serve one connection.
pub fn job(client: TcpStream, cfg: &Config, printer: &Mutex<()>) -> io::Result<Summary> {
    client.set_nodelay(true)?;
    client.set_read_timeout(Some(TICK))?;
    client.set_write_timeout(Some(TICK))?;
    let mut reader = client.try_clone()?;
    let peer = client
        .peer_addr()
        .map(|a| a.to_string())
        .unwrap_or_default();
    let mut to = Delivery {
        cfg,
        printer,
        side: None,
        back: Arc::new(Mutex::new(Back {
            sock: client,
            waiting: Vec::new(),
            open: false,
            gone: false,
        })),
        done: Arc::new(AtomicBool::new(false)),
        sum: Summary::default(),
        peer,
    };
    let mut stream = Stream::new(cfg.opts.clone()).with_max_block(cfg.max_block);
    let mut block_since: Option<(usize, Instant)> = None;
    let mut buf = vec![0u8; 64 * 1024];
    // Why the sender stopped, if not by finishing (a reset, say). What came
    // before it is still the job, and goes to the printer.
    let mut lost = None;

    let result = (|| -> io::Result<()> {
        loop {
            let mut out = Output::default();
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    to.back.lock().unwrap().open(false);
                    to.sum.bytes_in += n;
                    stream.push(&buf[..n], &mut out);
                }
                Err(e) if is_timeout(&e) => to.back.lock().unwrap().open(true),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => {
                    lost = Some(e);
                    break;
                }
            }
            // The time limit on a block, from its `FS {`.
            match (stream.in_block(), block_since) {
                (None, _) => block_since = None,
                (Some(o), Some((so, t))) if o == so => {
                    if t.elapsed() > cfg.block_timeout {
                        stream.drop_block(
                            &format!("not closed within {} s", cfg.block_timeout.as_secs_f32()),
                            &mut out,
                        );
                        block_since = None;
                    }
                }
                (Some(o), _) => block_since = Some((o, Instant::now())),
            }
            to.deliver(out)?;
        }
        // Everything the sender sent is in: replies can go.
        to.back.lock().unwrap().open(true);
        let mut out = Output::default();
        stream.finish(&mut out);
        to.deliver(out)
    })();

    // The sender is done: end the job, let the printer finish answering,
    // then close.
    let mut ended = Ok(());
    if let Some(mut p) = to.side.take() {
        ended = p.out.end();
        to.done.store(true, Ordering::SeqCst);
        if let Some(r) = p.relay.take() {
            to.sum.relayed = r.join().unwrap_or(0);
        }
    }
    let mut back = to.back.lock().unwrap();
    back.drain(cfg.linger);
    let _ = back.sock.shutdown(Shutdown::Both);
    drop(back);
    result
        .and(ended)
        .and(lost.map_or(Ok(()), Err))
        .map(|_| to.sum)
}

/// Where one connection's job goes: the sender it came from, the printer
/// (opened when first needed), and what has gone each way so far.
struct Delivery<'a> {
    cfg: &'a Config,
    printer: &'a Mutex<()>,
    side: Option<PrinterSide<'a>>,
    back: Arc<Mutex<Back>>,
    done: Arc<AtomicBool>,
    sum: Summary,
    peer: String,
}

impl Delivery<'_> {
    /// Send what a piece of the stream produced: bytes to the printer,
    /// replies to the sender.
    fn deliver(&mut self, out: Output) -> io::Result<()> {
        let Delivery {
            cfg,
            printer,
            side,
            back,
            done,
            sum,
            peer,
        } = self;
        if cfg.log {
            for d in out.diags.iter().filter(|d| d.level >= Level::Warning) {
                eprint!("{peer}: {}", d.render(None));
            }
        }
        if !out.bytes.is_empty() {
            if side.is_none() {
                let mut p = open_printer(cfg, printer, back, done)?;
                // Every job starts on a reset printer (`ESC @`), so settings a
                // previous sender left behind can't leak into this one.
                p.out.write_all(RESET)?;
                sum.bytes_out += RESET.len();
                *side = Some(p);
            }
            side.as_mut().unwrap().out.write_all(&out.bytes)?;
            sum.bytes_out += out.bytes.len();
        }
        sum.blocks += out
            .replies
            .iter()
            .filter(|r| !looks_like_version(r))
            .count();
        sum.replies += out.replies.len();
        if !out.wire_replies.is_empty() {
            back.lock().unwrap().send(&out.wire_replies);
        }
        Ok(())
    }
}

fn looks_like_version(r: &str) -> bool {
    r == crate::VERSION
}

/// Take the printer (waiting for any other job to finish with it), connect,
/// and start relaying its replies to the sender.
fn open_printer<'a>(
    cfg: &Config,
    printer: &'a Mutex<()>,
    back: &Arc<Mutex<Back>>,
    done: &Arc<AtomicBool>,
) -> io::Result<PrinterSide<'a>> {
    let turn = printer.lock().unwrap_or_else(|e| e.into_inner());
    let (out, replies) = Connection::open(&cfg.to, &Timeout::default())?.split();
    let relay = replies.map(|from| {
        let (back, done, linger) = (back.clone(), done.clone(), cfg.linger);
        thread::spawn(move || relay(from, &back, &done, linger))
    });
    Ok(PrinterSide {
        _turn: turn,
        out,
        relay,
    })
}

/// Relay what the printer sends to the sender (see [`Back`] for when it
/// goes). Every reply is read, even once the sender has gone, until the
/// printer closes or has been quiet for `linger` after the job ended
/// (`done`) with all of it sent: a printer connection closed with replies
/// unread is reset, and the end of the job lost (see `crate::send`).
/// Returns how many bytes were passed back to the sender.
fn relay(mut from: Receiver, back: &Mutex<Back>, done: &AtomicBool, linger: Duration) -> usize {
    let mut buf = [0u8; 4096];
    let mut relayed = 0;
    let mut last = Instant::now();
    let mut done_at: Option<Instant> = None;
    let cap = crate::send::Wait::default().cap;
    loop {
        match from.read_tick(&mut buf) {
            Ok(Some(0)) => {}
            Ok(Some(n)) => {
                last = Instant::now();
                let mut back = back.lock().unwrap();
                if !back.gone {
                    back.send(&buf[..n]);
                    relayed += n;
                }
            }
            Ok(None) | Err(_) => break,
        }
        if done.load(Ordering::SeqCst) {
            let at = *done_at.get_or_insert_with(|| {
                last = Instant::now();
                last
            });
            if from.unsent().is_some_and(|n| n > 0) {
                last = Instant::now();
            }
            if last.elapsed() >= linger || at.elapsed() >= cap {
                break;
            }
        }
    }
    relayed
}
