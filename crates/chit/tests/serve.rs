//! The proxy, end to end on 127.0.0.1: a sender, `chit serve`, and a fake
//! printer that records what it gets and answers status requests.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use chit::serve::{Config, Proxy};
use chit::Options;
use chit::{read_replies, Reply};

/// What the fake printer sends back for `DLE EOT n`.
const STATUS: u8 = 0x12;
/// Its reply to `GS ( H` (process ID response).
const DONE: &[u8] = b"\x37\x22ABCD\x00";

#[derive(Clone, Default)]
struct FakePrinter {
    got: Arc<Mutex<Vec<u8>>>,
    connections: Arc<Mutex<usize>>,
    /// Stop reading once this many bytes have come, until released.
    hold: Arc<Mutex<Option<usize>>>,
}

impl FakePrinter {
    /// Listen on a free port; returns the printer and its address.
    fn start() -> (FakePrinter, String) {
        FakePrinter::start_slow(Duration::ZERO)
    }

    /// One that pauses after each read, like a printer busy printing.
    fn start_slow(slow: Duration) -> (FakePrinter, String) {
        FakePrinter::listen(slow, None)
    }

    /// One that stops reading once `n` bytes have come, like a printer out
    /// of paper, until [`release`](FakePrinter::release)d.
    fn start_holding(n: usize) -> (FakePrinter, String) {
        FakePrinter::listen(Duration::ZERO, Some(n))
    }

    fn release(&self) {
        *self.hold.lock().unwrap() = None;
    }

    fn listen(slow: Duration, hold: Option<usize>) -> (FakePrinter, String) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        let p = FakePrinter {
            hold: Arc::new(Mutex::new(hold)),
            ..FakePrinter::default()
        };
        let p2 = p.clone();
        thread::spawn(move || {
            for c in l.incoming() {
                let mut c = c.unwrap();
                *p2.connections.lock().unwrap() += 1;
                let (got, hold) = (p2.got.clone(), p2.hold.clone());
                thread::spawn(move || {
                    let mut seen = Vec::new();
                    // Requests starting before this have been answered.
                    let mut next = 0;
                    let mut buf = [0u8; 4096];
                    while let Ok(n) = c.read(&mut buf) {
                        if n == 0 {
                            break;
                        }
                        seen.extend_from_slice(&buf[..n]);
                        got.lock().unwrap().extend_from_slice(&buf[..n]);
                        // Answer requests that are now complete (3 bytes in).
                        while next + 3 <= seen.len() {
                            match &seen[next..next + 3] {
                                [0x10, 0x04, _] => c.write_all(&[STATUS]).unwrap(),
                                b"\x1d(H" => c.write_all(DONE).unwrap(),
                                _ => {}
                            }
                            next += 1;
                        }
                        thread::sleep(slow);
                        while hold.lock().unwrap().is_some_and(|n| seen.len() >= n) {
                            thread::sleep(Duration::from_millis(10));
                        }
                    }
                });
            }
        });
        (p, addr)
    }

    fn got(&self) -> Vec<u8> {
        self.got.lock().unwrap().clone()
    }

    fn connections(&self) -> usize {
        *self.connections.lock().unwrap()
    }

    /// Wait until it has received `n` bytes (or two seconds have passed
    /// with nothing new).
    fn wait_for(&self, n: usize) -> Vec<u8> {
        let (mut t, mut had) = (Instant::now(), 0);
        while self.got().len() < n && t.elapsed() < Duration::from_secs(2) {
            if self.got().len() > had {
                (t, had) = (Instant::now(), self.got().len());
            }
            thread::sleep(Duration::from_millis(10));
        }
        self.got()
    }
}

fn opts() -> Options {
    Options {
        now: Some(chrono::DateTime::parse_from_rfc3339("2026-11-23T19:05:00+09:30").unwrap()),
        ..Options::default()
    }
}

fn proxy(to: &str, f: impl FnOnce(&mut Config)) -> String {
    let mut cfg = Config::new(to, opts());
    cfg.linger = Duration::from_millis(300);
    f(&mut cfg);
    let p = Proxy::bind("127.0.0.1:0", cfg).unwrap();
    let addr = p.local_addr().unwrap().to_string();
    p.spawn();
    addr
}

/// Send a whole job, close our side, and read everything that comes back.
fn job(proxy: &str, data: &[u8]) -> Vec<u8> {
    let mut c = TcpStream::connect(proxy).unwrap();
    c.write_all(data).unwrap();
    c.shutdown(Shutdown::Write).unwrap();
    let mut back = Vec::new();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c.read_to_end(&mut back).unwrap();
    back
}

/// Read until `n` bytes have arrived.
fn read_n(c: &mut TcpStream, n: usize) -> Vec<u8> {
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut v = vec![0; n];
    c.read_exact(&mut v).unwrap();
    v
}

#[test]
fn a_job_is_filtered_on_to_the_printer() {
    let (printer, paddr) = FakePrinter::start();
    let addr = proxy(&paddr, |_| {});
    let data =
        b"\x1b@Plain\n\x1c{\x01{center}{bold}Chit{/bold}{/center}\n{rule}\x1c}after\n\x1dVB\x00";
    let back = job(&addr, data);
    // The proxy resets the printer (`ESC @`) before the job's first byte.
    let want = [b"\x1b@".as_slice(), &chit::filter(data, &opts()).bytes].concat();
    assert_eq!(printer.wait_for(want.len()), want);
    assert_eq!(read_replies(&back), [Reply::Block("ok".into())]);
}

#[test]
fn plain_escpos_is_not_held_until_the_end() {
    let (printer, paddr) = FakePrinter::start();
    let addr = proxy(&paddr, |_| {});
    let mut c = TcpStream::connect(&addr).unwrap();
    c.write_all(b"\x1b@line one\n").unwrap();
    assert_eq!(printer.wait_for(13), b"\x1b@\x1b@line one\n");
    // A block is held until FS }, while what came before it goes on.
    c.write_all(b"two\n\x1c{\x01{big}three").unwrap();
    assert_eq!(printer.wait_for(17), b"\x1b@\x1b@line one\ntwo\n");
    thread::sleep(Duration::from_millis(200));
    assert_eq!(printer.got().len(), 17);
    c.write_all(b"\x1c}").unwrap();
    let reply = read_n(&mut c, 5);
    assert_eq!(reply, b"\x1c}ok\x00");
    assert!(printer.wait_for(27).windows(5).any(|w| w == b"three"));
}

#[test]
fn printer_status_is_relayed_while_the_job_is_open() {
    let (_printer, paddr) = FakePrinter::start();
    let addr = proxy(&paddr, |_| {});
    let mut c = TcpStream::connect(&addr).unwrap();
    c.write_all(b"\x10\x04\x01").unwrap();
    assert_eq!(read_n(&mut c, 1), [STATUS]);
    // And `GS ( H` after a block: did it print?
    c.write_all(b"\x1c{\x01hello\x1c}\x1d(H\x06\x00\x30\x30ABCD")
        .unwrap();
    let back = read_n(&mut c, 5 + DONE.len());
    let r = read_replies(&back);
    assert!(r.contains(&Reply::Block("ok".into())), "{r:?}");
    assert!(r.contains(&Reply::Printer(DONE.to_vec())), "{r:?}");
}

#[test]
fn version_query_needs_no_printer() {
    let (printer, paddr) = FakePrinter::start();
    let addr = proxy(&paddr, |_| {});
    let back = job(&addr, b"\x1c|");
    assert_eq!(read_replies(&back), [Reply::Version(chit::VERSION.into())]);
    assert_eq!(printer.connections(), 0);
}

#[test]
fn preview_only_returns_a_png_and_prints_nothing() {
    let (printer, paddr) = FakePrinter::start();
    let addr = proxy(&paddr, |_| {});
    let back = job(
        &addr,
        b"\x1c{1\x1c?1\x00{center}{big}Preview{/big}{/center}\x1c}",
    );
    let r = read_replies(&back);
    let Reply::Preview(png) = &r[0] else {
        panic!("{r:?}")
    };
    assert!(png.starts_with(b"\x89PNG"));
    assert_eq!(r[1], Reply::Block("ok".into()));
    assert_eq!(printer.connections(), 0);
}

#[test]
fn print_and_preview_returns_the_png_of_what_printed() {
    let (printer, paddr) = FakePrinter::start();
    let addr = proxy(&paddr, |_| {});
    let back = job(
        &addr,
        b"\x1c{1\x1c?2\x00\x1c${\"who\":\"Jordan\"}\x00{params who}Hello {$who}\x1c}",
    );
    let printed = printer.wait_for(10);
    assert!(printed.windows(12).any(|w| w == b"Hello Jordan"));
    let r = read_replies(&back);
    assert_eq!(
        r[0],
        Reply::Preview(chit::preview_png(&printed, &chit::Printer::default()))
    );
}

#[test]
fn strict_refuses_and_says_why() {
    let (printer, paddr) = FakePrinter::start();
    let addr = proxy(&paddr, |c| c.opts.strictness = chit::Strictness::Strict);
    let back = job(&addr, b"a\x1c{\x01{nonsense}\x1c}b");
    assert_eq!(printer.wait_for(4), b"\x1b@ab");
    let r = read_replies(&back);
    let Reply::Block(t) = &r[0] else {
        panic!("{r:?}")
    };
    assert!(
        t.starts_with("error: refused (1 errors)\n{\"level\":\"error\",\"code\":\"C001\""),
        "{t}"
    );
}

#[test]
fn a_block_left_open_too_long_is_dropped() {
    let (printer, paddr) = FakePrinter::start();
    let addr = proxy(&paddr, |c| c.block_timeout = Duration::from_millis(300));
    let mut c = TcpStream::connect(&addr).unwrap();
    c.write_all(b"a\x1c{\x01{big}slow").unwrap();
    let back = read_n(&mut c, 2);
    assert_eq!(back, b"\x1c}");
    c.write_all(b" rest of it\x1c}b").unwrap();
    c.shutdown(Shutdown::Write).unwrap();
    let mut rest = Vec::new();
    c.read_to_end(&mut rest).unwrap();
    assert!(String::from_utf8_lossy(&rest)
        .starts_with("error: block dropped (not closed within 0.3 s)"));
    assert_eq!(printer.wait_for(4), b"\x1b@ab");
}

#[test]
fn jobs_take_turns_at_the_printer() {
    let (printer, paddr) = FakePrinter::start();
    let addr = proxy(&paddr, |_| {});
    let mut first = TcpStream::connect(&addr).unwrap();
    first.write_all(b"AAAA").unwrap();
    printer.wait_for(6);
    let a2 = addr.clone();
    let second = thread::spawn(move || job(&a2, b"BBBB"));
    thread::sleep(Duration::from_millis(200));
    first.write_all(b"aaaa").unwrap();
    first.shutdown(Shutdown::Write).unwrap();
    let mut sink = Vec::new();
    first.read_to_end(&mut sink).unwrap();
    second.join().unwrap();
    // Each job starts with its own reset, so nothing one leaves behind reaches the next.
    assert_eq!(printer.wait_for(16), b"\x1b@AAAAaaaa\x1b@BBBB");
}

#[test]
fn files_are_confined_to_the_allowed_folder() {
    let dir = std::env::temp_dir().join(format!("chit-serve-{}", std::process::id()));
    let inside = dir.join("inside");
    std::fs::create_dir_all(&inside).unwrap();
    std::fs::write(inside.join("part.chit"), "from inside").unwrap();
    std::fs::write(dir.join("secret.chit"), "secret").unwrap();
    let (printer, paddr) = FakePrinter::start();
    let addr = proxy(&paddr, |c| {
        c.opts.files = chit::Files::only(vec![inside.clone()]);
    });
    job(
        &addr,
        b"\x1c{\x01{include part.chit}\n{include ../secret.chit}\x1c}",
    );
    let got = printer.wait_for(11);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(got.windows(11).any(|w| w == b"from inside"));
    assert!(!got.windows(6).any(|w| w == b"secret"));
}

#[test]
fn every_byte_reaches_a_printer_that_answers_mid_job() {
    // A picture whose data holds status questions by chance: the printer
    // answers them while the job is still arriving. The sender leaves at
    // once without reading; the proxy must still read every reply before
    // it closes, or the reset loses the end of the job.
    let (printer, paddr) = FakePrinter::start_slow(Duration::from_millis(2));
    let addr = proxy(&paddr, |_| {});
    let (w, h) = (72usize, 3612usize);
    let mut data = vec![0x55u8; w * h];
    for i in 0..35 {
        data[1000 + i * 7000..][..3].copy_from_slice(&[0x10, 0x04, 1]);
    }
    let mut picture = vec![
        0x1d,
        b'v',
        b'0',
        0,
        w as u8,
        0,
        (h & 0xff) as u8,
        (h >> 8) as u8,
    ];
    picture.extend(data);
    let mut c = TcpStream::connect(&addr).unwrap();
    c.write_all(&picture).unwrap();
    c.shutdown(Shutdown::Write).unwrap();
    drop(c);
    let want = [b"\x1b@".as_slice(), &picture].concat();
    let got = printer.wait_for(want.len());
    assert_eq!(got.len(), want.len());
    assert!(got == want);
}

#[test]
fn a_sender_that_hangs_up_without_reading_loses_nothing() {
    // The printer answers the job's first status question, then stops
    // reading, so the job backs up to the sender, which still has bytes
    // waiting to go when it hangs up without reading anything. A reply in
    // its socket then resets the connection, and the system drops what it
    // hadn't sent: Linux does that when a socket closes with replies unread
    // (done here with SO_LINGER 0, so it happens on every system), the
    // others when a reply arrives after it has closed. The proxy must hold
    // replies while the sender is still sending.
    let (printer, paddr) = FakePrinter::start_holding(5);
    let addr = proxy(&paddr, |_| {});
    let mut c = TcpStream::connect(&addr).unwrap();
    let mut piece = vec![b'U'; 64 * 1024];
    piece[..3].copy_from_slice(&[0x10, 0x04, 1]);
    let mut sent = Vec::new();
    c.write_all(&piece).unwrap();
    sent.extend_from_slice(&piece);
    // Fill every buffer on the way, until the sender's own is full: the
    // proxy is then stuck behind the printer, and some of the job unsent.
    c.set_nonblocking(true).unwrap();
    let mut full_since: Option<Instant> = None;
    while full_since.is_none_or(|t| t.elapsed() < Duration::from_millis(200)) {
        match c.write(&piece) {
            Ok(n) => {
                sent.extend_from_slice(&piece[..n]);
                full_since = None;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                full_since.get_or_insert_with(Instant::now);
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("{e}"),
        }
        assert!(sent.len() < 256 << 20, "the buffers never filled");
    }
    c.set_nonblocking(false).unwrap();
    c.shutdown(Shutdown::Write).unwrap();
    // Hang up as Linux does with a reply unread.
    let mut peek = [0u8; 1];
    c.set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    if c.peek(&mut peek).is_ok_and(|n| n > 0) {
        socket2::SockRef::from(&c)
            .set_linger(Some(Duration::ZERO))
            .unwrap();
    }
    drop(c);
    printer.release();
    let want = [b"\x1b@".as_slice(), &sent].concat();
    let got = printer.wait_for(want.len());
    assert_eq!(got.len(), want.len());
    assert!(got == want);
}

#[test]
fn every_address_of_a_host_name_is_tried() {
    // `localhost` may give ::1 first; the printer listens on IPv4 only.
    let (printer, paddr) = FakePrinter::start();
    let port = paddr.rsplit_once(':').unwrap().1;
    let addr = proxy(&format!("localhost:{port}"), |_| {});
    let back = job(&addr, b"\x10\x04\x01hello\n");
    assert_eq!(printer.wait_for(11), b"\x1b@\x10\x04\x01hello\n");
    assert_eq!(read_replies(&back), [Reply::Printer(vec![STATUS])]);
}

#[test]
fn the_log_counts_what_the_printer_sent_back() {
    let (printer, paddr) = FakePrinter::start();
    let mut cfg = Config::new(paddr, opts());
    cfg.linger = Duration::from_millis(300);
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
    let (conn, _) = l.accept().unwrap();
    let served = thread::spawn(move || chit::serve::job(conn, &cfg, &Mutex::new(())));
    c.write_all(b"\x1c{\x01Hi\x1c}\x10\x04\x01").unwrap();
    c.shutdown(Shutdown::Write).unwrap();
    let mut back = Vec::new();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c.read_to_end(&mut back).unwrap();
    let sum = served.join().unwrap().unwrap();
    assert!(printer.got().ends_with(b"\x10\x04\x01"));
    assert_eq!(
        read_replies(&back),
        [Reply::Block("ok".into()), Reply::Printer(vec![STATUS])]
    );
    assert_eq!(sum.relayed, 1);
    assert!(
        sum.to_string()
            .ends_with("1 block, 1 reply from chit, 1 byte from the printer"),
        "{sum}"
    );
}

#[test]
fn a_job_can_go_to_a_file() {
    let path = std::env::temp_dir().join(format!("chit-serve-lp-{}", std::process::id()));
    std::fs::write(&path, b"").unwrap();
    let addr = proxy(path.to_str().unwrap(), |_| {});
    assert!(job(&addr, b"hello\n").is_empty());
    assert_eq!(std::fs::read(&path).unwrap(), b"\x1b@hello\n");
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_usb_printer_is_looked_for() {
    // No printer has this vendor and product: the job fails finding it
    // (or, on Linux, says to give the device file), never because the
    // proxy refuses USB.
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
    let (server, _) = l.accept().unwrap();
    c.write_all(b"hello\n").unwrap();
    c.shutdown(Shutdown::Write).unwrap();
    let cfg = Config::new("usb:ffff:fffe", opts());
    let e = chit::serve::job(server, &cfg, &Mutex::new(()))
        .err()
        .unwrap()
        .to_string();
    assert!(e.starts_with("usb:ffff:fffe: "), "{e}");
    assert!(e.contains("USB printer"), "{e}");
}
