//! Talking to the printer both ways, for `chit logo`: send commands, read
//! the replies to the few that answer (the key list, the free space, the
//! status that says a write is finished).

use std::time::{Duration, Instant};

use super::commands;
use crate::send::{Connection, Finished, Timeout, Wait};

/// How long to wait for a reply to a question.
const REPLY_WAIT: Duration = Duration::from_secs(5);
/// How long a flash write may take before chit gives up waiting.
const WRITE_WAIT: Duration = Duration::from_secs(60);

/// The printer, at any address `chit print --to` takes (see
/// [`Connection`]): two-way if its replies can be read.
pub struct Link {
    c: Connection,
    /// Replies read but not used yet.
    buf: Vec<u8>,
}

/// Connect to the printer at `to`.
pub fn open(to: &str) -> Result<Link, String> {
    Connection::open(to, &Timeout::default())
        .map(Link::new)
        .map_err(|e| e.to_string())
}

impl Link {
    pub fn new(c: Connection) -> Link {
        Link { c, buf: Vec::new() }
    }

    /// Whether the printer's replies can be read.
    pub fn two_way(&self) -> bool {
        self.c.two_way()
    }

    /// Finish with the printer: end the job and read until it's quiet, so
    /// no reply is left unread (which would reset a TCP connection and
    /// could lose what chit sent last; see [`crate::send`]). Returns what
    /// came back that chit hadn't used.
    pub fn close(mut self) -> Result<Finished, String> {
        let buf = std::mem::take(&mut self.buf);
        let mut f = self.c.finish(&Wait::default()).map_err(|e| e.to_string())?;
        f.replies.splice(0..0, buf);
        Ok(f)
    }

    pub fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.c.write_all(bytes).map_err(|e| e.to_string())
    }

    /// Read until `parse` finds its reply in what's come back, or `wait` runs out.
    fn reply<T>(
        &mut self,
        wait: Duration,
        what: &str,
        mut parse: impl FnMut(&[u8]) -> Option<(T, usize)>,
    ) -> Result<T, String> {
        let until = Instant::now() + wait;
        let mut chunk = [0u8; 512];
        loop {
            if let Some((v, used)) = parse(&self.buf) {
                self.buf.drain(..used);
                return Ok(v);
            }
            if Instant::now() >= until {
                // Many printers lack GS ( L and keep logos with FS q, by number.
                let hint = match what.contains("GS ( L") {
                    true => "this printer may not have GS ( L: give logos numbered keys (1-255)",
                    false => "is it a two-way link to an Epson-compatible printer?",
                };
                return Err(format!(
                    "{}: no reply to {what} within {} s: {hint}",
                    self.c.to(),
                    wait.as_secs()
                ));
            }
            match self.c.read_tick(&mut chunk).map_err(|e| e.to_string())? {
                None => {
                    return Err(format!(
                        "{}: the printer closed the connection while chit waited for {what}",
                        self.c.to()
                    ))
                }
                Some(n) => self.buf.extend_from_slice(&chunk[..n]),
            }
        }
    }

    /// The NV graphics memory left, in bytes.
    pub fn free_space(&mut self) -> Result<usize, String> {
        self.send(&commands::free_space())?;
        self.reply(REPLY_WAIT, "the free-memory question (GS ( L fn 51)", |b| {
            commands::parse_number(b, 0x33)
        })?
        .map_err(|e| format!("{}: {e}", self.c.to()))
    }

    /// The keys of the NV graphics the printer holds. It answers in blocks,
    /// and waits for an ACK after each one that says more follow.
    pub fn list(&mut self) -> Result<Vec<[u8; 2]>, String> {
        self.send(&commands::list_graphics())?;
        let mut keys = Vec::new();
        loop {
            let (mut block, more) = self.reply(REPLY_WAIT, "the key list (GS ( L fn 64)", |b| {
                commands::parse_key_block(b).map(|(k, m, n)| ((k, m), n))
            })?;
            keys.append(&mut block);
            if !more {
                return Ok(keys);
            }
            self.send(&[0x06])?;
        }
    }

    /// Wait until the printer answers a status question: it doesn't while
    /// it's writing its flash memory.
    pub fn wait_written(&mut self) -> Result<(), String> {
        self.send(&commands::STATUS)?;
        self.reply(
            WRITE_WAIT,
            "the status question (DLE EOT 1) after writing",
            |b| {
                b.iter()
                    .position(|&x| crate::send::is_status(x))
                    .map(|i| ((), i + 1))
            },
        )
    }
}

#[cfg(test)]
pub(crate) mod fake {
    //! A fake Epson printer on a local port, for tests: it records what it
    //! gets and answers the questions `chit logo` asks.

    use std::io::{ErrorKind, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    pub struct Fake {
        pub addr: String,
        pub got: Arc<Mutex<Vec<u8>>>,
    }

    /// Start one. `keys` are the NV graphics it holds; it sends them 2 per
    /// block, so lists of more than 2 need ACKs. `free` is its free memory.
    pub fn start(keys: Vec<[u8; 2]>, free: usize) -> Fake {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        let got = Arc::new(Mutex::new(Vec::new()));
        let rec = got.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(s) = s else { return };
                serve(s, &keys, free, &rec);
            }
        });
        Fake { addr, got }
    }

    /// Answer one connection until chit closes it. Only what came on this
    /// connection is answered: `got` holds what earlier ones sent too.
    fn serve(mut s: TcpStream, keys: &[[u8; 2]], free: usize, got: &Mutex<Vec<u8>>) {
        s.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        let mut seen = got.lock().unwrap().len();
        let mut blocks = keys.chunks(2).collect::<Vec<_>>();
        if blocks.is_empty() {
            blocks.push(&[]);
        }
        let mut awaiting = None;
        let mut buf = [0u8; 4096];
        loop {
            match s.read(&mut buf) {
                Ok(0) => return,
                Ok(n) => got.lock().unwrap().extend_from_slice(&buf[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                // Reset: a link dropped with a reply unread. Windows says so
                // on every read after, so it must end here, or the next
                // connection is never served.
                Err(_) => return,
            }
            let all = got.lock().unwrap().clone();
            let new = &all[seen..];
            let mut reply = Vec::new();
            let find = |pat: &[u8]| new.windows(pat.len()).any(|w| w == pat);
            if find(&super::commands::free_space()) {
                reply.extend(format!("\x37\x33{free}\x00").bytes());
            }
            // The block to send: the first on a list question, the next on an ACK.
            let k = if find(&super::commands::list_graphics()) {
                Some(0)
            } else if new.contains(&0x06) {
                awaiting.take().map(|k: usize| k + 1)
            } else {
                None
            };
            if let Some(k) = k {
                let more = k + 1 < blocks.len();
                reply.extend([0x37, 0x72, if more { 0x41 } else { 0x40 }]);
                reply.extend(blocks[k].iter().flatten());
                reply.push(0);
                awaiting = more.then_some(k);
            }
            if find(&super::commands::STATUS) {
                reply.push(0x16);
            }
            seen = all.len();
            if !reply.is_empty() && s.write_all(&reply).is_err() {
                return;
            }
        }
    }

    impl Fake {
        /// A link to it.
        pub fn link(&self) -> super::Link {
            super::open(&self.addr).unwrap()
        }

        /// Everything it's been sent, once `n` bytes have come.
        pub fn received(&self, n: usize) -> Vec<u8> {
            for _ in 0..100 {
                if self.got.lock().unwrap().len() >= n {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            self.got.lock().unwrap().clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_and_reads_replies() {
        let f = fake::start(vec![*b"A1", *b"B2", *b"C3"], 12345);
        let mut l = f.link();
        assert_eq!(l.free_space().unwrap(), 12345);
        // Two blocks: the first says more follow, and chit ACKs it.
        assert_eq!(l.list().unwrap(), [*b"A1", *b"B2", *b"C3"]);
        l.wait_written().unwrap();
        let got = f.received(0);
        let mut want = commands::free_space();
        want.extend(commands::list_graphics());
        want.push(0x06);
        want.extend(commands::STATUS);
        assert_eq!(got, want);
    }

    #[test]
    fn closing_reads_what_is_left() {
        // A status question chit never reads the answer to: closing reads it.
        let f = fake::start(vec![], 0);
        let mut l = open(&f.addr).unwrap();
        l.send(&commands::STATUS).unwrap();
        let done = l.close().unwrap();
        assert_eq!(done.replies, [0x16]);
        assert_eq!(f.received(3), commands::STATUS);
    }

    #[cfg(unix)]
    #[test]
    fn a_device_file_is_a_printer_too() {
        // /dev/null takes everything, and closes at once when read.
        let mut l = open("/dev/null").unwrap();
        l.send(&commands::STATUS).unwrap();
        let e = l.wait_written().unwrap_err();
        assert!(e.starts_with("/dev/null: the printer closed"), "{e}");
        let done = open("/dev/null").unwrap().close().unwrap();
        assert!(done.replies.is_empty() && done.closed);
    }

    #[test]
    fn a_usb_address_is_looked_for() {
        // No printer has this vendor and product: the address is read, and
        // looked for (or, on Linux, pointed at the device file).
        let e = open("usb:ffff:fffe").err().unwrap();
        assert!(e.starts_with("usb:ffff:fffe: "), "{e}");
        assert!(!e.contains("can't reach a usb: address"), "{e}");
        let e = open("usb:fff:fffe").err().unwrap();
        assert!(e.contains("a USB printer is usb:VVVV:PPPP"), "{e}");
    }

    #[test]
    fn an_empty_list() {
        let f = fake::start(vec![], 0);
        assert_eq!(f.link().list().unwrap(), Vec::<[u8; 2]>::new());
    }
}
