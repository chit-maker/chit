//! Sending a job to a printer, over TCP, USB or a device file, and
//! finishing properly. Everything in chit that talks to a printer
//! (`chit print`, `chit serve`, `chit logo`) does it through a
//! [`Connection`], so each takes the same addresses.
//!
//! A printer answers real-time commands (`DLE EOT n`, a status question)
//! wherever their bytes appear, even inside a picture's data, so it may
//! send bytes back that nobody asked for. A socket closed with received
//! bytes still unread is reset by the operating system, which throws away
//! whatever of the job it hadn't sent yet: the printer gets part of a
//! picture and waits for the rest for ever. So every sender here, after
//! writing the whole job, shuts down its write side and reads until the
//! printer closes or has been quiet for a while, and reports what came back.
//! Over TCP the write side is shut only once the printer has acknowledged
//! the whole job, where the operating system can say: a printer that resets
//! the connection on seeing the end then can't seem to have lost any of it.
//! A USB printer or a device file is finished the same way, though nothing
//! is lost there by closing early: what came back is still worth saying.

use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(unix)]
mod device;
#[cfg(not(target_arch = "wasm32"))]
pub mod usb;

/// How long to wait for the printer after the job is written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wait {
    /// Stop once the printer has sent nothing for this long, and the
    /// operating system has nothing of the job left to send (where it can
    /// say: Linux, macOS and Windows).
    pub quiet: Duration,
    /// Stop after this long in any case, for a printer that never stops
    /// talking or never takes the rest of the job.
    pub cap: Duration,
}

impl Default for Wait {
    fn default() -> Wait {
        Wait {
            quiet: Duration::from_secs(2),
            cap: Duration::from_secs(60),
        }
    }
}

/// What came back while finishing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Finished {
    /// Every byte the printer sent.
    pub replies: Vec<u8>,
    /// Bytes of the job the operating system still hadn't sent when chit
    /// stopped waiting (0 where it can't tell).
    pub unsent: usize,
    /// The printer closed the connection (rather than going quiet), or
    /// reset it once it had taken the whole job.
    pub closed: bool,
}

/// How long connecting and sending the job may take, before the [`Wait`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timeout {
    /// Connecting to each of the printer's addresses (`None`: as long as
    /// the operating system tries).
    pub connect: Option<Duration>,
    /// The printer taking nothing more of the job (`None`: for ever). It
    /// counts from the last bytes taken, so a long job to a printer that
    /// takes it as it prints isn't cut short.
    pub write: Option<Duration>,
}

impl Default for Timeout {
    fn default() -> Timeout {
        Timeout {
            connect: Some(Duration::from_secs(5)),
            write: None,
        }
    }
}

/// How often a blocked read wakes to look at the clock.
const TICK: Duration = Duration::from_millis(50);

/// Send `bytes` to `to` as `chit print --to` does: open a [`Connection`],
/// write the job, and [finish](Connection::finish).
pub fn to(to: &str, bytes: &[u8], timeout: &Timeout, wait: &Wait) -> io::Result<Finished> {
    let mut c = Connection::open(to, timeout)?;
    c.write_all(bytes)?;
    c.finish(wait)
}

/// The two ends of a connection to a printer: where the job goes, and
/// where its replies come from (none for a printer chit can only write to).
pub(crate) type Ends = (Box<dyn Sink + Send>, Option<Box<dyn Replies + Send>>);

/// A connection to a printer, by any address `chit print --to` takes: a
/// USB printer (`usb:VVVV:PPPP`, see [`usb`]), `host:port` (each of the
/// host's addresses tried in turn), or a file, unless a file by either
/// name exists. A file must already exist, and isn't emptied first: a
/// mistyped device name is an error ([`io::ErrorKind::NotFound`]), not a
/// new file. A device file (a printer's port, such as `/dev/usb/lp0`) is
/// read from too, for the printer's replies; nothing comes back from a
/// plain file. Every error names the address and keeps its kind: a port
/// that isn't a number is [`io::ErrorKind::InvalidInput`], a printer that
/// stops taking the job [`io::ErrorKind::TimedOut`].
pub struct Connection {
    out: Sender,
    back: Option<Receiver>,
}

/// The half of a [`Connection`] the job goes to.
pub(crate) struct Sender {
    to: String,
    sink: Box<dyn Sink + Send>,
}

/// The half of a [`Connection`] the printer's replies come from.
pub(crate) struct Receiver {
    to: String,
    replies: Box<dyn Replies + Send>,
}

impl Connection {
    /// Connect to the printer at `to`.
    pub fn open(to: &str, timeout: &Timeout) -> io::Result<Connection> {
        let ends = if is_usb(to) {
            usb_open(to, timeout)?
        } else if is_tcp(to) {
            tcp(to, timeout)?
        } else {
            file(to, timeout).map_err(|e| named(to, e))?
        };
        Ok(Connection::new(to, ends))
    }

    fn new(to: &str, (sink, back): Ends) -> Connection {
        Connection {
            out: Sender {
                to: to.to_owned(),
                sink,
            },
            back: back.map(|replies| Receiver {
                to: to.to_owned(),
                replies,
            }),
        }
    }

    /// The address it was opened with.
    pub fn to(&self) -> &str {
        &self.out.to
    }

    /// Whether the printer's replies can be read.
    pub fn two_way(&self) -> bool {
        self.back.is_some()
    }

    /// Send `bytes` to the printer.
    pub fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.out.write_all(bytes)
    }

    /// Read what the printer has sent, waiting a tick at most: `Some(0)` if
    /// nothing came, `None` once it has closed its side, or if it can't
    /// answer at all.
    pub fn read_tick(&mut self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        match &mut self.back {
            Some(r) => r.read_tick(buf),
            None => Ok(None),
        }
    }

    /// The two halves, to write from one thread and read from another.
    pub(crate) fn split(self) -> (Sender, Option<Receiver>) {
        (self.out, self.back)
    }

    /// Finish once the whole job is written: say it's ended (a TCP
    /// connection's write side is shut), then read every reply until the
    /// printer closes, or is quiet with nothing left to send, or the cap
    /// runs out.
    pub fn finish(self, wait: &Wait) -> io::Result<Finished> {
        let (mut out, back) = self.split();
        out.end()?;
        match back {
            Some(mut r) => r.drain(wait),
            None => Ok(Finished::default()),
        }
    }
}

impl Sender {
    /// Send `bytes` to the printer.
    pub fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.sink.write_all(bytes).map_err(|e| named(&self.to, e))
    }

    /// Say the job has all been written, and wait for the printer to take
    /// what it hasn't yet, where that can be known (USB, and TCP on Linux,
    /// macOS and Windows).
    pub fn end(&mut self) -> io::Result<()> {
        self.sink.end().map_err(|e| named(&self.to, e))
    }
}

impl Receiver {
    /// As [`Connection::read_tick`].
    pub fn read_tick(&mut self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        self.replies.read_tick(buf).map_err(|e| named(&self.to, e))
    }

    /// Bytes of the job the operating system hasn't sent yet, where it can
    /// say.
    pub fn unsent(&self) -> Option<usize> {
        self.replies.unsent()
    }

    /// Read every reply until the printer closes or `wait` says stop.
    pub fn drain(&mut self, wait: &Wait) -> io::Result<Finished> {
        let mut f = drain(&mut *self.replies, wait).map_err(|e| named(&self.to, e))?;
        f.unsent = self.unsent().unwrap_or(0);
        Ok(f)
    }
}

/// `e`, its message starting with the address, in chit's words
/// ([`crate::source::plain`]).
fn named(to: &str, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{to}: {}", crate::source::plain(e)))
}

/// A USB printer's ends.
fn usb_open(to: &str, timeout: &Timeout) -> io::Result<Ends> {
    #[cfg(not(target_arch = "wasm32"))]
    return usb::open(to, timeout);
    #[cfg(target_arch = "wasm32")]
    {
        let _ = timeout;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("{to}: chit can't reach a USB printer here"),
        ))
    }
}

/// Where a job goes.
pub(crate) trait Sink {
    /// Send all of `bytes` on their way to the printer.
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()>;
    /// The job has all been written.
    fn end(&mut self) -> io::Result<()>;
}

/// The file `to`: a device's ends, or a plain file's.
fn file(to: &str, timeout: &Timeout) -> io::Result<Ends> {
    #[cfg(unix)]
    if device::is_device(to) {
        return device::open(to, timeout);
    }
    let _ = timeout;
    let f = std::fs::OpenOptions::new().write(true).open(to)?;
    Ok((Box::new(Plain(f)), None))
}

/// A plain file, which never answers.
struct Plain(std::fs::File);

impl Sink for Plain {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.write_all(bytes).and_then(|_| self.0.flush())
    }

    fn end(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Whether `to` is `host:port` rather than a file or a USB printer: it has
/// a colon, and is neither a file, a Windows path nor a `usb:` address.
pub(crate) fn is_tcp(to: &str) -> bool {
    to.contains(':')
        && !to.starts_with("usb:")
        && !windows_path(to)
        && !std::path::Path::new(to).exists()
}

/// Whether `to` is written as a Windows path, which can't be `host:port`:
/// a drive letter and a folder (`C:\out\lp0`, `C:/out/lp0`), or `\\`
/// (a device such as `\\.\COM3`, or a shared printer's
/// `\\server\printer`). Taken as a path on every system, so a file that
/// isn't there is said to be missing, not to have a bad port.
fn windows_path(to: &str) -> bool {
    let b = to.as_bytes();
    to.starts_with(r"\\")
        || (b.len() > 2
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'\\' | b'/'))
}

/// Whether `to` is a USB printer's address (`usb:…`, see [`usb`]) rather
/// than a file.
pub(crate) fn is_usb(to: &str) -> bool {
    to.starts_with("usb:") && !std::path::Path::new(to).exists()
}

/// Connect to `host:port`, trying each address the host has.
fn tcp(to: &str, timeout: &Timeout) -> io::Result<Ends> {
    let s = connect(&addresses(to)?, timeout.connect).map_err(|e| named(to, e))?;
    tcp_ends(s, timeout).map_err(|e| named(to, e))
}

/// A TCP connection's ends: one socket, read and written from two handles.
fn tcp_ends(s: TcpStream, timeout: &Timeout) -> io::Result<Ends> {
    s.set_nodelay(true)?;
    s.set_write_timeout(timeout.write)?;
    // The read timeout is set now: once the write side is shut and the
    // printer has closed its own, macOS refuses any socket option with
    // EINVAL, and a printer may close as soon as it has the job.
    s.set_read_timeout(Some(TICK))?;
    #[cfg(windows)]
    unbuffered(&s)?;
    let job = Arc::new(Job::default());
    let back = TcpBack {
        s: s.try_clone()?,
        job: job.clone(),
    };
    let sink = TcpSink {
        s,
        stall: timeout.write.unwrap_or(Wait::default().cap),
        job,
    };
    Ok((Box::new(sink), Some(Box::new(back))))
}

/// Make Windows send straight from chit's writes, with no buffer of its
/// own (`SO_SNDBUF` 0): a write then returns only once its bytes are on
/// the wire, Microsoft says, so once the last has returned, all that's
/// unacknowledged is what Windows counts as in flight ([`tcp_info`]).
/// With its buffer, nothing says how much of the job is still in it.
#[cfg(windows)]
fn unbuffered(s: &TcpStream) -> io::Result<()> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{setsockopt, SOL_SOCKET, SO_SNDBUF};
    let zero: i32 = 0;
    // SAFETY: a setsockopt from an int of the right size, on a live socket.
    let r = unsafe {
        setsockopt(
            s.as_raw_socket() as usize,
            SOL_SOCKET,
            SO_SNDBUF,
            (&zero as *const i32).cast(),
            std::mem::size_of::<i32>() as i32,
        )
    };
    match r {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// How far a job sent over TCP has gone, shared by its two ends.
#[derive(Default)]
struct Job {
    /// Bytes handed to a write that hasn't returned yet.
    writing: AtomicU64,
    /// The write side has been shut: see [`job_unsent`].
    ended: AtomicBool,
    /// The printer had acknowledged the whole job when the write side was
    /// shut: nothing of it can be lost after that, whatever the printer does.
    whole: AtomicBool,
}

/// A TCP connection's read side.
struct TcpBack {
    s: TcpStream,
    job: Arc<Job>,
}

/// A TCP connection's write side.
struct TcpSink {
    s: TcpStream,
    /// How long to wait for the printer to acknowledge more of the job
    /// before ending it anyway: the write timeout, or the [`Wait`]'s
    /// default cap where there is none.
    stall: Duration,
    job: Arc<Job>,
}

/// How often to look again at what the printer hasn't acknowledged.
const ACK_POLL: Duration = Duration::from_millis(5);

/// The most handed to the operating system in one write. The write
/// timeout counts from the last piece the printer made room for, so a
/// long job to a printer that takes it as it prints isn't cut short. And
/// Windows with a send buffer takes the whole of any write while that
/// buffer isn't already full, so a job written in one piece would never
/// wait for the printer at all.
const WRITE_PIECE: usize = 64 * 1024;

impl Sink for TcpSink {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        for piece in bytes.chunks(WRITE_PIECE) {
            self.job.writing.store(piece.len() as u64, Ordering::SeqCst);
            let wrote = self.s.write_all(piece);
            self.job.writing.store(0, Ordering::SeqCst);
            wrote.map_err(stalled)?;
        }
        self.s.flush().map_err(stalled)
    }

    /// Waits for the printer to acknowledge the whole job, then shuts the
    /// write side. Some printers reset the
    /// connection once they see the end, even with some of the job still
    /// unacknowledged though they have it, and a reset then can't be told
    /// from a loss. A printer that acknowledges nothing more for `stall`
    /// has its job ended anyway, and a reset after that is reported.
    fn end(&mut self) -> io::Result<()> {
        let whole = acknowledged(&self.s, self.stall)?;
        self.job.whole.store(whole, Ordering::SeqCst);
        self.s.shutdown(Shutdown::Write)?;
        self.job.ended.store(true, Ordering::SeqCst);
        Ok(())
    }
}

/// Wait until everything written to `s` has been acknowledged, or nothing
/// more has been for `stall`, and say whether it all was. Returns at once
/// where the operating system can't say ([`unsent`] is `None`), and with
/// the error if the connection fails meanwhile (a printer that resets it
/// with the job unsent). No write is under way.
fn acknowledged(s: &TcpStream, stall: Duration) -> io::Result<bool> {
    let mut left = unsent(s, 0);
    let mut last = Instant::now();
    while let Some(n) = left.filter(|&n| n > 0) {
        if let Some(e) = s.take_error()? {
            return Err(match e.kind() {
                io::ErrorKind::ConnectionReset => reset_loss(e, unsent(s, 0)),
                _ => e,
            });
        }
        if last.elapsed() >= stall {
            break;
        }
        std::thread::sleep(ACK_POLL);
        left = unsent(s, 0);
        if left.is_some_and(|m| m < n) {
            last = Instant::now();
        }
    }
    Ok(left == Some(0))
}

/// The printer's reset `e`, said as a loss of the `unsent` bytes of the
/// job it hadn't taken (unless that's 0).
fn reset_loss(e: io::Error, unsent: Option<usize>) -> io::Error {
    match unsent {
        Some(0) => e,
        Some(n) => io::Error::new(e.kind(), format!("the printer reset the connection before it had taken the last {n} bytes of the job: it didn't get all of it")),
        None => io::Error::new(e.kind(), "the printer reset the connection before chit had finished: it may not have had all of the job"),
    }
}

/// A write that timed out, said as the printer having stopped taking the
/// job. A send timeout shows as "would block" on some systems.
pub(crate) fn stalled(e: io::Error) -> io::Error {
    match e.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => io::Error::new(
            io::ErrorKind::TimedOut,
            "timed out: the printer stopped taking the job",
        ),
        _ => e,
    }
}

/// The addresses of `host:port`. The port is after the last colon, and the
/// host may be in brackets (`[::1]:9100`) or not (`::1:9100`).
fn addresses(to: &str) -> io::Result<Vec<SocketAddr>> {
    let (host, port) = to.rsplit_once(':').unwrap_or(("", to));
    let port: u16 = port.parse().map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{to}: the port must be a number (host:port, e.g. kitchen:9100)"),
        )
    })?;
    let host = host.trim_matches(['[', ']']);
    let addrs: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|e| named(to, e))?
        .collect();
    if addrs.is_empty() {
        return Err(io::Error::other(format!("{to}: no address")));
    }
    Ok(addrs)
}

/// Connect to the first of `addrs` that answers: a name with an IPv6 and
/// an IPv4 address may be listening on only one of them.
fn connect(addrs: &[SocketAddr], timeout: Option<Duration>) -> io::Result<TcpStream> {
    let mut last = io::Error::other("no address");
    for a in addrs {
        let tried = match timeout {
            Some(t) => TcpStream::connect_timeout(a, t),
            None => TcpStream::connect(a),
        };
        match tried {
            Ok(s) => return Ok(s),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Where a printer's replies come from.
pub(crate) trait Replies {
    /// Read what the printer has sent, waiting a tick at most: `Some(0)`
    /// if nothing came, `None` once the printer has closed its side.
    fn read_tick(&mut self, buf: &mut [u8]) -> io::Result<Option<usize>>;
    /// Bytes of the job not sent yet, where that can be known.
    fn unsent(&self) -> Option<usize>;
}

impl Replies for TcpBack {
    fn read_tick(&mut self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        match self.s.read(buf) {
            Ok(0) => Ok(None),
            Ok(n) => Ok(Some(n)),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Ok(Some(0))
            }
            // Some printers reset the connection,
            // rather than close it, once they've had the whole job: that's
            // a loss only if some of the job was still unsent. The count
            // survives the reset on macOS and Linux; on Windows it's gone,
            // but a job acknowledged before it was ended is known whole.
            Err(e) if e.kind() == io::ErrorKind::ConnectionReset => match self.unsent() {
                Some(0) => Ok(None),
                n => Err(reset_loss(e, n)),
            },
            Err(e) => Err(e),
        }
    }

    fn unsent(&self) -> Option<usize> {
        if self.job.whole.load(Ordering::SeqCst) {
            return Some(0);
        }
        let ended = self.job.ended.load(Ordering::SeqCst);
        unsent(&self.s, self.job.writing.load(Ordering::SeqCst))
            .map(|n| job_unsent(n, ended && COUNTS_FIN))
    }
}

/// Whether [`unsent`] counts a sent FIN the printer hasn't acknowledged as
/// a byte, as Linux's count does (macOS's doesn't).
const COUNTS_FIN: bool = cfg!(any(target_os = "linux", target_os = "android"));

/// The bytes of the job not yet acknowledged, from the operating system's
/// count `n`, which includes the FIN if `fin_counted`: the write side has
/// been shut on a system that counts it. A printer that resets the
/// connection rather than acknowledge the FIN leaves
/// it counted, and it isn't part of the job.
fn job_unsent(n: usize, fin_counted: bool) -> usize {
    match fin_counted {
        true => n.saturating_sub(1),
        false => n,
    }
}

/// Read from `s` until it closes or `wait` says stop.
pub(crate) fn drain(s: &mut dyn Replies, wait: &Wait) -> io::Result<Finished> {
    let start = Instant::now();
    let mut last = start;
    let mut f = Finished::default();
    let mut buf = [0u8; 4096];
    loop {
        match s.read_tick(&mut buf)? {
            None => {
                f.closed = true;
                break;
            }
            Some(0) => {}
            Some(n) => {
                f.replies.extend_from_slice(&buf[..n]);
                last = Instant::now();
            }
        }
        // The quiet time counts only once the job has all gone: a printer
        // busy printing takes the rest slowly, and may answer a question
        // in it later.
        if s.unsent().is_some_and(|n| n > 0) {
            last = Instant::now();
        }
        if last.elapsed() >= wait.quiet || start.elapsed() >= wait.cap {
            break;
        }
    }
    Ok(f)
}

/// Bytes written to `s` that the operating system hasn't sent (or had
/// acknowledged) yet, where it can say. On Linux, once the write side is
/// shut, it counts the FIN too, until it's acknowledged ([`job_unsent`]).
/// `writing` is how many bytes are in a write to `s` that hasn't returned
/// yet: Windows counts them all as unsent ([`tcp_info`]); Linux and macOS
/// count the bytes queued.
pub(crate) fn unsent(s: &TcpStream, writing: u64) -> Option<usize> {
    #[cfg(not(windows))]
    let _ = writing;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        use std::os::fd::AsRawFd;
        let mut n: libc::c_int = 0;
        let mut len = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
        // SAFETY: a getsockopt into an int of the right size, on a live socket.
        let r = unsafe {
            libc::getsockopt(
                s.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_NWRITE,
                (&mut n as *mut libc::c_int).cast(),
                &mut len,
            )
        };
        (r == 0).then_some(n.max(0) as usize)
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        use std::os::fd::AsRawFd;
        let mut n: libc::c_int = 0;
        // SAFETY: SIOCOUTQ (= TIOCOUTQ) writes one int, on a live socket.
        let r = unsafe { libc::ioctl(s.as_raw_fd(), libc::TIOCOUTQ, &mut n) };
        (r == 0).then_some(n.max(0) as usize)
    }
    #[cfg(windows)]
    {
        tcp_info(s, writing)
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "linux",
        target_os = "android",
        windows
    )))]
    {
        let _ = s;
        None
    }
}

/// The bytes the printer hasn't acknowledged, from what Windows counts
/// for the connection (`SIO_TCP_INFO`, from Windows 10 1703), with
/// `writing` bytes in a write that hasn't returned: those it counts as
/// sent but not acknowledged, and all of those being written. With no
/// send buffer ([`unbuffered`]) nothing else is waiting. Its count of
/// bytes sent isn't needed. `None` before 1703, or once the connection
/// has gone.
#[cfg(windows)]
fn tcp_info(s: &TcpStream, writing: u64) -> Option<usize> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{TCP_INFO_v0, WSAIoctl, SIO_TCP_INFO};
    let version: u32 = 0;
    // SAFETY: TCP_INFO_v0 is plain data, all zero a valid value.
    let mut info: TCP_INFO_v0 = unsafe { std::mem::zeroed() };
    let mut got: u32 = 0;
    // SAFETY: SIO_TCP_INFO reads one DWORD (the version) and writes at most
    // the TCP_INFO_v0 it's given the size of, on a live socket, without
    // overlapped I/O.
    let r = unsafe {
        WSAIoctl(
            s.as_raw_socket() as usize,
            SIO_TCP_INFO,
            (&version as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
            (&mut info as *mut TCP_INFO_v0).cast(),
            std::mem::size_of::<TCP_INFO_v0>() as u32,
            &mut got,
            std::ptr::null_mut(),
            None,
        )
    };
    if r != 0 || (got as usize) < std::mem::size_of::<TCP_INFO_v0>() {
        return None;
    }
    usize::try_from(u64::from(info.BytesInFlight) + writing).ok()
}

/// What the printer's replies to a job say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    /// The answer to the status questions the job asked on purpose
    /// (`{status}`), such as `online, no errors`.
    pub status: Option<String>,
    /// What to say about replies nobody asked for: `None` if there were none.
    pub unasked: Option<String>,
}

/// What the printer's `replies` to `job` say. `asked` is where in `job`
/// each status question (`DLE EOT n`) asked on purpose starts (see
/// [`crate::Output::asked`]); any other in the job may be in a picture's
/// data by chance. Each status byte answers the question at the same place
/// in the job: one answering an asked question is the status, the rest
/// are unasked.
pub fn heard(job: &[u8], asked: &[usize], replies: &[u8]) -> Heard {
    if replies.is_empty() {
        return Heard::default();
    }
    let questions: Vec<(usize, u8)> = job
        .windows(3)
        .enumerate()
        .filter(|(_, w)| w[0] == 0x10 && w[1] == 0x04 && (1..=4).contains(&w[2]))
        .map(|(at, w)| (at, w[2]))
        .collect();
    let hidden = questions
        .iter()
        .filter(|(at, _)| !asked.contains(at))
        .count();
    if !replies.iter().all(|&b| is_status(b)) {
        return Heard {
            status: None,
            unasked: Some(unasked_bytes(replies, hidden)),
        };
    }
    let (mut mine, mut stray) = (Vec::new(), Vec::new());
    for (&b, &(at, q)) in replies.iter().zip(&questions) {
        match asked.contains(&at) {
            true => mine.push((q, b)),
            false => stray.push((q, b)),
        }
    }
    let n = replies.len() - mine.len();
    let unasked = match (n, stray.is_empty()) {
        (0, _) => None,
        // More replies than questions, none of them to a hidden one.
        (_, true) => Some(unasked_bytes(&replies[mine.len()..], hidden)),
        (_, false) => Some(format!(
            "the printer sent {n} status byte{} unasked: {}{}",
            if n == 1 { "" } else { "s" },
            state(&stray),
            why(hidden)
        )),
    };
    Heard {
        status: (!mine.is_empty()).then(|| state(&mine)),
        unasked,
    }
}

/// Replies nobody asked for, shown as hex; `hidden` status questions in
/// the job.
fn unasked_bytes(replies: &[u8], hidden: usize) -> String {
    let n = replies.len();
    let s = if n == 1 { "" } else { "s" };
    format!("the printer sent {n} byte{s} unasked: {}", hex(replies)) + &why(hidden)
}

/// Why the printer may have answered questions nobody asked: `hidden` of
/// them in the job.
fn why(hidden: usize) -> String {
    match hidden {
        0 => String::new(),
        q => format!(
            "; the job has {q} status question{} (DLE EOT, 10 04 n) in it, which a picture's data may contain by chance",
            if q == 1 { "" } else { "s" }
        ),
    }
}

/// What status bytes say together, each with the question it answers.
fn state(answers: &[(u8, u8)]) -> String {
    let mut found: Vec<&str> = Vec::new();
    for &(q, b) in answers {
        for c in conditions(q, b) {
            if !found.contains(&c) {
                found.push(c);
            }
        }
    }
    if found.is_empty() {
        "online, no errors".to_owned()
    } else {
        found.join(", ")
    }
}

/// A `DLE EOT` status byte: `0xx1xx10`.
pub(crate) fn is_status(b: u8) -> bool {
    b & 0x93 == 0x12
}

/// What a `DLE EOT n` reply says is wrong, by Epson's manual.
fn conditions(n: u8, b: u8) -> Vec<&'static str> {
    let bit = |i: u8| b & (1 << i) != 0;
    let mut c = Vec::new();
    match n {
        1 if bit(3) => c.push("offline"),
        2 => {
            if bit(2) {
                c.push("cover open");
            }
            if bit(3) {
                c.push("paper being fed by the button");
            }
            if bit(5) {
                c.push("stopped for paper");
            }
            if bit(6) {
                c.push("error");
            }
        }
        3 => {
            if bit(2) {
                c.push("mechanical error");
            }
            if bit(3) {
                c.push("cutter error");
            }
            if bit(5) {
                c.push("unrecoverable error");
            }
            if bit(6) {
                c.push("error it will recover from (e.g. head too hot)");
            }
        }
        4 => {
            if bit(2) || bit(3) {
                c.push("paper near its end");
            }
            if bit(5) || bit(6) {
                c.push("out of paper");
            }
        }
        _ => {}
    }
    c
}

fn hex(b: &[u8]) -> String {
    const SHOW: usize = 32;
    let mut s: Vec<String> = b.iter().take(SHOW).map(|x| format!("{x:02x}")).collect();
    if b.len() > SHOW {
        s.push("…".into());
    }
    s.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What to say about replies the printer sent to a job that asked for
    /// none: `None` if it sent nothing. `job` is what was sent, to find the
    /// status questions (`DLE EOT n`) hidden in it.
    fn unasked(job: &[u8], replies: &[u8]) -> Option<String> {
        heard(job, &[], replies).unasked
    }

    #[test]
    fn a_status_byte() {
        assert!(is_status(0x16) && is_status(0x12) && !is_status(0x00));
    }

    /// Linux counts the unacknowledged FIN once the write side is shut: a
    /// printer that resets rather than acknowledge it has lost nothing,
    /// and one that resets with job bytes unacknowledged still has.
    #[test]
    fn the_fin_is_not_part_of_the_job() {
        assert_eq!(job_unsent(1, true), 0);
        assert_eq!(job_unsent(0, true), 0);
        assert_eq!(job_unsent(5, true), 4);
        assert_eq!(job_unsent(1, false), 1);
        assert_eq!(job_unsent(5, false), 5);
    }

    #[test]
    fn nothing_back_says_nothing() {
        assert_eq!(unasked(b"\x10\x04\x01", b""), None);
    }

    #[test]
    fn status_bytes_answer_the_questions_in_the_job() {
        let job = [
            &b"\x1dv0\x00"[..],
            &[0x10, 0x04, 0x01],
            &[0xff; 9],
            &[0x10, 0x04, 0x02],
        ]
        .concat();
        assert_eq!(
            unasked(&job, &[0x16, 0x12]).unwrap(),
            "the printer sent 2 status bytes unasked: online, no errors; the job has 2 status questions (DLE EOT, 10 04 n) in it, which a picture's data may contain by chance"
        );
        // Cover open answers question 2; offline answers question 1.
        assert!(unasked(&job, &[0x1e, 0x16])
            .unwrap()
            .contains("unasked: offline, cover open;"));
        assert!(unasked(&[0x10, 0x04, 0x04], &[0x7e])
            .unwrap()
            .contains("paper near its end, out of paper"));
    }

    #[test]
    fn an_answer_to_a_question_asked_on_purpose_is_the_status() {
        // A picture's data holds a question by chance at 4; the chit asks at 9.
        let job = [
            &b"\x1dv0\x00"[..],
            &[0x10, 0x04, 0x01],
            &[0xff; 2],
            &[0x10, 0x04, 0x04],
        ]
        .concat();
        assert_eq!(
            heard(&job, &[9], &[0x16, 0x12]),
            Heard {
                status: Some("online, no errors".into()),
                unasked: Some("the printer sent 1 status byte unasked: online, no errors; the job has 1 status question (DLE EOT, 10 04 n) in it, which a picture's data may contain by chance".into()),
            }
        );
        assert_eq!(
            heard(&job[9..], &[0], &[0x7e]),
            Heard {
                status: Some("paper near its end, out of paper".into()),
                unasked: None,
            }
        );
        // A reply that isn't a status byte is unasked, whatever was asked.
        assert_eq!(
            heard(&job[9..], &[0], &[0x00]).unasked.unwrap(),
            "the printer sent 1 byte unasked: 00"
        );
    }

    #[test]
    fn other_replies_are_shown_as_hex() {
        assert_eq!(
            unasked(b"\x1ba\x01", &[0x14, 0x00, 0x00, 0x0f]).unwrap(),
            "the printer sent 4 bytes unasked: 14 00 00 0f"
        );
        let long = unasked(b"", &[0xab; 40]).unwrap();
        assert!(long.ends_with("ab …"), "{long}");
    }

    /// Make a fake printer's end of the connection close with a reset
    /// (RST) rather than a FIN when dropped, as some printers do after a job.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn reset(s: TcpStream) {
        use std::os::fd::AsRawFd;
        let l = libc::linger {
            l_onoff: 1,
            l_linger: 0,
        };
        // SAFETY: a setsockopt from a linger of the right size, on a live socket.
        unsafe {
            libc::setsockopt(
                s.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_LINGER,
                (&l as *const libc::linger).cast(),
                std::mem::size_of::<libc::linger>() as libc::socklen_t,
            )
        };
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_reset_after_the_whole_job_is_not_a_loss() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = l.local_addr().unwrap().to_string();
        let printer = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut job = Vec::new();
            s.read_to_end(&mut job).unwrap();
            reset(s);
            job.len()
        });
        let f = super::to(
            &to,
            &[b'a'; 100_000],
            &Timeout::default(),
            &Wait {
                quiet: Duration::from_secs(5),
                cap: Duration::from_secs(10),
            },
        )
        .unwrap();
        assert_eq!(printer.join().unwrap(), 100_000);
        assert!(f.closed);
        assert_eq!(f.unsent, 0);
    }

    /// Connect to `addr`, a printer that reads nothing, and write until
    /// every buffer is full: some of the job is then unsent.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn filled(addr: SocketAddr) -> TcpStream {
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_nonblocking(true).unwrap();
        let chunk = [b'a'; 65536];
        let start = Instant::now();
        // Write until a write blocks and stays blocked: the printer's window is full.
        let mut blocked_since: Option<Instant> = None;
        while blocked_since.is_none_or(|t| t.elapsed() < Duration::from_millis(200))
            && start.elapsed() < Duration::from_secs(10)
        {
            match s.write(&chunk) {
                Ok(n) => {
                    assert!(n > 0);
                    blocked_since = None;
                }
                Err(_) => {
                    blocked_since.get_or_insert_with(Instant::now);
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
        s.set_nonblocking(false).unwrap();
        assert!(unsent(&s, 0).unwrap() > 0);
        s
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_reset_with_the_job_unsent_is_a_loss() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        // The printer reads nothing, and resets once chit has filled every buffer.
        let (full, wait_full) = std::sync::mpsc::channel::<()>();
        let printer = std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            wait_full.recv().unwrap();
            std::thread::sleep(Duration::from_millis(100));
            reset(s);
        });
        let s = filled(addr);
        full.send(()).unwrap();
        let c = Connection::new("printer", tcp_ends(s, &Timeout::default()).unwrap());
        let e = c
            .finish(&Wait {
                quiet: Duration::from_secs(5),
                cap: Duration::from_secs(10),
            })
            .err()
            .unwrap();
        printer.join().unwrap();
        assert_eq!(e.kind(), io::ErrorKind::ConnectionReset);
        assert!(
            e.to_string().contains("before it had taken the last"),
            "{e}"
        );
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn the_job_is_acknowledged_before_it_is_ended() {
        // The printer takes the job slowly, and resets as soon as it ends.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = l.local_addr().unwrap().to_string();
        let printer = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut buf = [0u8; 16384];
            let mut got = 0;
            loop {
                std::thread::sleep(Duration::from_millis(2));
                match s.read(&mut buf).unwrap() {
                    0 => break,
                    n => got += n,
                }
            }
            reset(s);
            got
        });
        let job = vec![b'a'; 4 << 20];
        let (mut out, back) = Connection::open(&to, &Timeout::default()).unwrap().split();
        let mut back = back.unwrap();
        out.write_all(&job).unwrap();
        assert!(back.unsent().unwrap() > 0);
        out.end().unwrap();
        // Ended only once the printer had acknowledged all of it.
        assert_eq!(back.unsent(), Some(0));
        let f = back
            .drain(&Wait {
                quiet: Duration::from_secs(5),
                cap: Duration::from_secs(10),
            })
            .unwrap();
        assert_eq!(printer.join().unwrap(), job.len());
        assert!(f.closed);
        assert_eq!(f.unsent, 0);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_printer_that_acknowledges_nothing_more_has_its_job_ended_anyway() {
        // The printer reads nothing, and resets once chit has ended the job.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let (ended, wait_end) = std::sync::mpsc::channel::<()>();
        let printer = std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            wait_end.recv().unwrap();
            reset(s);
        });
        let s = filled(addr);
        let timeout = Timeout {
            write: Some(Duration::from_millis(200)),
            ..Timeout::default()
        };
        let (mut out, back) = Connection::new("printer", tcp_ends(s, &timeout).unwrap()).split();
        let mut back = back.unwrap();
        let start = Instant::now();
        out.end().unwrap();
        assert!(start.elapsed() >= Duration::from_millis(200));
        assert!(start.elapsed() < Duration::from_secs(5));
        ended.send(()).unwrap();
        printer.join().unwrap();
        let e = back
            .drain(&Wait {
                quiet: Duration::from_secs(5),
                cap: Duration::from_secs(10),
            })
            .unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::ConnectionReset);
        assert!(
            e.to_string().contains("before it had taken the last"),
            "{e}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_device_file_is_read_until_it_ends() {
        // /dev/null takes the job and has nothing to say.
        let start = Instant::now();
        let f = to("/dev/null", b"hi", &Timeout::default(), &Wait::default()).unwrap();
        assert!(f.replies.is_empty());
        assert!(f.closed);
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_usb_address_is_not_host_and_port() {
        assert!(!is_tcp("usb:0416:5011"));
        assert!(is_usb("usb:0416:5011:83700000000"));
        assert!(is_tcp("kitchen:9100"));
        assert!(!is_usb("kitchen:9100"));
    }

    /// A Windows path is a file on every system, there or not: a drive
    /// letter isn't a host.
    #[test]
    fn a_windows_path_is_not_host_and_port() {
        for path in [
            r"C:\Users\me\lp1",
            "C:/Users/me/lp1",
            r"d:\out.bin",
            r"\\.\COM3",
            r"\\server\printer",
            r"\\?\C:\out.bin",
        ] {
            assert!(!is_tcp(path), "{path}");
            assert!(!is_usb(path), "{path}");
        }
        assert!(is_tcp("c:9100"));
        assert!(is_tcp("[::1]:9100"));
    }

    #[test]
    fn a_file_is_written_but_never_made_or_emptied() {
        let dir = std::env::temp_dir().join(format!("chit-send-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = dir.join("lp1");
        let missing = missing.to_str().unwrap();
        let e = to(missing, b"hi", &Timeout::default(), &Wait::default()).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::NotFound);
        assert_eq!(e.to_string(), format!("{missing}: there's no such file"));
        assert!(!dir.join("lp1").exists());
        // One that exists is written from the start, and nothing comes back.
        let lp0 = dir.join("lp0");
        std::fs::write(&lp0, b"0123456789").unwrap();
        let f = to(
            lp0.to_str().unwrap(),
            b"hi",
            &Timeout::default(),
            &Wait::default(),
        )
        .unwrap();
        assert_eq!(f, Finished::default());
        assert_eq!(std::fs::read(&lp0).unwrap(), b"hi23456789");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_port_is_after_the_last_colon() {
        let v6: SocketAddr = "[::1]:9100".parse().unwrap();
        assert_eq!(addresses("[::1]:9100").unwrap(), [v6]);
        assert_eq!(addresses("::1:9100").unwrap(), [v6]);
        let e = addresses("kitchen:lp").unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(
            e.to_string(),
            "kitchen:lp: the port must be a number (host:port, e.g. kitchen:9100)"
        );
    }

    #[test]
    fn every_address_of_a_name_is_tried() {
        // `localhost` may give ::1 first; the printer listens on IPv4 only.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let printer = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut job = Vec::new();
            s.read_to_end(&mut job).unwrap();
            job
        });
        let f = to(
            &format!("localhost:{port}"),
            b"hello",
            &Timeout::default(),
            &Wait::default(),
        )
        .unwrap();
        assert_eq!(printer.join().unwrap(), b"hello");
        assert!(f.closed);
    }

    #[test]
    fn a_printer_that_takes_nothing_times_out() {
        // The printer accepts, then reads nothing: the job fills every buffer.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = l.local_addr().unwrap().to_string();
        let (done, wait_done) = std::sync::mpsc::channel::<()>();
        let printer = std::thread::spawn(move || {
            let (_s, _) = l.accept().unwrap();
            let _ = wait_done.recv();
        });
        let start = Instant::now();
        let e = super::to(
            &to,
            &vec![b'a'; 64 << 20],
            &Timeout {
                connect: Some(Duration::from_secs(5)),
                write: Some(Duration::from_millis(200)),
            },
            &Wait::default(),
        )
        .unwrap_err();
        done.send(()).unwrap();
        printer.join().unwrap();
        assert_eq!(e.kind(), io::ErrorKind::TimedOut, "{e}");
        assert!(
            e.to_string().starts_with(&format!("{to}: timed out")),
            "{e}"
        );
        assert!(start.elapsed() < Duration::from_secs(10));
    }
}
