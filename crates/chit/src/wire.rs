//! The wire: find chit blocks in an ESC/POS stream.
//!
//! Outside a block the walker steps through the stream one ESC/POS command
//! at a time, so bytes inside a command's arguments (raster data, QR
//! payloads, ...) are never mistaken for `FS {`. See [`command_len`]. While
//! walking it also tracks the printer state the sender has set up, so a
//! block can put it back on exit.
//!
//! Inside a block it looks only for `FS }` (exit) and `CAN` (abandon).

use crate::diag::{self, Diag, Span};

pub const CAN: u8 = 0x18;
pub const DLE: u8 = 0x10;
pub const ESC: u8 = 0x1B;
pub const FS: u8 = 0x1C;
pub const GS: u8 = 0x1D;

/// The printer state that chit touches and puts back on exit. Values are
/// the raw ESC/POS arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct HostState {
    /// `ESC a`: 0 left, 1 centre, 2 right.
    pub align: u8,
    /// `ESC E`.
    pub bold: bool,
    /// `ESC -`: 0, 1 or 2 dots.
    pub underline: u8,
    /// `GS B`.
    pub inverse: bool,
    /// `GS !`: width in the high nibble, height in the low.
    pub size: u8,
    /// `ESC M`: 0 = Font A, 1 = Font B.
    pub font: u8,
    /// `ESC t`.
    pub codepage: u8,
    /// `ESC 3 n`, or `None` for the default spacing (`ESC 2`).
    pub spacing: Option<u8>,
    /// Text has been sent since the last line feed.
    pub mid_line: bool,
}

impl HostState {
    /// Update from one command (or plain byte) `cmd`.
    fn track(&mut self, cmd: &[u8]) {
        let arg = |k: usize| cmd.get(k).copied().unwrap_or(0);
        match cmd {
            [ESC, b'@', ..] => *self = HostState::default(),
            [ESC, b'a', ..] => self.align = arg(2) % 48,
            [ESC, b'E', ..] => self.bold = arg(2) & 1 == 1,
            [ESC, b'-', ..] => self.underline = arg(2) % 48,
            [ESC, b'!', ..] => {
                let n = arg(2);
                self.font = n & 1;
                self.bold = n & 8 != 0;
                self.underline = if n & 0x80 != 0 { 1 } else { 0 };
                self.size =
                    (if n & 0x20 != 0 { 0x10 } else { 0 }) | (if n & 0x10 != 0 { 1 } else { 0 });
            }
            [ESC, b'M', ..] => self.font = arg(2) % 48,
            [ESC, b't', ..] => self.codepage = arg(2),
            [ESC, b'3', ..] => self.spacing = Some(arg(2)),
            [ESC, b'2', ..] => self.spacing = None,
            [GS, b'B', ..] => self.inverse = arg(2) & 1 == 1,
            [GS, b'!', ..] => self.size = arg(2),
            [b'\n'] | [b'\r'] => self.mid_line = false,
            [ESC, b'd', ..] | [ESC, b'J', ..] => self.mid_line = false,
            [b] if *b >= 0x20 => self.mid_line = true,
            _ => {}
        }
    }
}

/// One piece of a stream.
#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub enum Segment<'a> {
    /// Bytes to copy to the output unchanged.
    Pass(&'a [u8]),
    /// The text of a chit block, without its `FS { n` and `FS }`.
    Block {
        version: u8,
        body: &'a [u8],
        /// Where the `FS {` started.
        offset: usize,
        /// The sender's printer state on entry, to restore on exit.
        host: HostState,
    },
    /// A block abandoned with `CAN`: nothing from it prints.
    Cancelled { offset: usize },
    /// An `FS |` query.
    Query { offset: usize },
}

/// The version byte of `FS { n`: the byte itself or its ASCII digit.
pub fn version_of(n: u8) -> u8 {
    if n.is_ascii_digit() {
        n - b'0'
    } else {
        n
    }
}

/// Byte `k` of a command, or 0 if it's cut short.
pub fn arg(cmd: &[u8], k: usize) -> u8 {
    cmd.get(k).copied().unwrap_or(0)
}

/// How long is the command at `data[i]`?
///
/// This is a deliberately small table: the fixed-length commands whose
/// argument bytes could be anything, and the data-carrying commands whose
/// length comes from a count in their header. An unknown command counts as
/// its prefix and command byte; its arguments, if any, are then walked as
/// plain bytes, which is safe unless they happen to be `1C 7B`.
pub fn command_len(data: &[u8], i: usize) -> Len {
    match measure(&data[i..]) {
        Measure::Fixed(n) if n <= data.len() - i => Len::Whole(n),
        Measure::Fixed(_) | Measure::Short => Len::Truncated,
        Measure::Unknown => Len::Unknown,
    }
}

/// The full length the command at `data[i]` declares, even when not all of
/// it has arrived yet. `None` if its header isn't complete or it's unknown.
pub fn declared_len(data: &[u8], i: usize) -> Option<usize> {
    match measure(&data[i..]) {
        Measure::Fixed(n) => Some(n),
        _ => None,
    }
}

enum Measure {
    /// The command is this long (possibly more than has arrived).
    Fixed(usize),
    /// A command this table doesn't know.
    Unknown,
    /// Its header isn't all there, so its length can't be told yet.
    Short,
}

fn measure(rest: &[u8]) -> Measure {
    let Some(&prefix) = rest.first() else {
        return Measure::Fixed(0);
    };
    let Some(&cmd) = rest.get(1) else {
        return if matches!(prefix, ESC | GS | FS | DLE) {
            Measure::Short
        } else {
            Measure::Fixed(1)
        };
    };
    // A header we can't read to the end is truncated too: each of these is
    // `None` then.
    let len = match prefix {
        ESC => esc_len(rest, cmd),
        GS => gs_len(rest, cmd),
        FS => fs_len(rest, cmd),
        DLE => dle_len(rest, cmd),
        _ => Some(Measure::Fixed(1)),
    };
    len.unwrap_or(Measure::Short)
}

/// The little-endian 16-bit number at `rest[k]`, if it's all there.
fn u16_at(rest: &[u8], k: usize) -> Option<usize> {
    Some(*rest.get(k)? as usize | (*rest.get(k + 1)? as usize) << 8)
}

/// The little-endian 32-bit number at `rest[k]`, if it's all there.
fn u32_at(rest: &[u8], k: usize) -> Option<usize> {
    Some(u16_at(rest, k)? | u16_at(rest, k + 2)? << 16)
}

/// The length of `ESC cmd …` at the start of `rest`; `None` if its header
/// isn't all there.
fn esc_len(rest: &[u8], cmd: u8) -> Option<Measure> {
    let b = |k: usize| rest.get(k).copied();
    // `need(n)` = a command n bytes long.
    let need = Measure::Fixed;
    Some(match cmd {
        b'*' => {
            let m = b(2)?;
            let n = u16_at(rest, 3)?;
            need(5 + n * if m >= 32 { 3 } else { 1 })
        }
        b'D' => match rest[2..].iter().take(33).position(|&x| x == 0) {
            Some(p) => need(3 + p),
            None => Measure::Fixed(2),
        },
        b'&' => {
            // ESC & y c1 c2 [x d1..d(y*x)]...
            let y = b(2)? as usize;
            let (c1, c2) = (b(3)?, b(4)?);
            let mut k = 5;
            for _ in c1..=c2 {
                let x = b(k)? as usize;
                k += 1 + y * x;
            }
            need(k)
        }
        b'(' => need(5 + u16_at(rest, 3)?),
        b'2' | b'<' | b'@' | b'L' | b'S' | b'i' | b'm' | b'v' | 0x0C => need(2),
        b' ' | b'!' | b'%' | b'-' | b'3' | b'=' | b'?' | b'E' | b'F' | b'G' | b'J' | b'K'
        | b'M' | b'R' | b'T' | b'U' | b'V' | b'a' | b'd' | b'e' | b'r' | b't' | b'u' | b'{' => {
            need(3)
        }
        // `ESC B n t`: the buzzer.
        b'$' | b'\\' | b'B' | b'c' => need(4),
        b'p' => need(5),
        b'W' => need(10),
        _ => Measure::Unknown,
    })
}

/// The length of `GS cmd …` at the start of `rest`: as [`esc_len`].
fn gs_len(rest: &[u8], cmd: u8) -> Option<Measure> {
    let b = |k: usize| rest.get(k).copied();
    let need = Measure::Fixed;
    Some(match cmd {
        b'(' => need(5 + u16_at(rest, 3)?),
        b'8' => need(7 + u32_at(rest, 3)?),
        b'*' => {
            let (x, y) = (b(2)? as usize, b(3)? as usize);
            need(4 + x * y * 8)
        }
        // Can't tell `GS v 0` from an unknown `GS v` until the next byte.
        b'v' | b'Q' if b(2).is_none() => return None,
        b'v' | b'Q' if b(2) == Some(b'0') => {
            let x = u16_at(rest, 4)?;
            let y = u16_at(rest, 6)?;
            let data = if cmd == b'v' {
                x * y
            } else {
                x * y.div_ceil(8)
            };
            need(8 + data)
        }
        b'k' => {
            let m = b(2)?;
            if m <= 6 {
                need(4 + rest[3..].iter().position(|&x| x == 0)?)
            } else {
                need(4 + b(3)? as usize)
            }
        }
        b'V' => match b(2)? {
            65 | 66 | 97 | 98 | 103 | 104 => need(4),
            _ => need(3),
        },
        b':' | b'c' => need(2),
        b'!' | b'/' | b'B' | b'E' | b'H' | b'I' | b'T' | b'a' | b'b' | b'f' | b'h' | b'j'
        | b'r' | b'w' => need(3),
        b'$' | b'L' | b'P' | b'W' | b'\\' => need(4),
        b'^' => need(5),
        b'g' => need(6),
        _ => Measure::Unknown,
    })
}

/// The length of `FS cmd …` at the start of `rest`: as [`esc_len`].
fn fs_len(rest: &[u8], cmd: u8) -> Option<Measure> {
    let need = Measure::Fixed;
    Some(match cmd {
        b'(' => need(5 + u16_at(rest, 3)?),
        b'2' => need(4 + 72),
        b'q' => {
            // FS q n [xL xH yL yH d...]n
            let n = *rest.get(2)?;
            let mut k = 3;
            for _ in 0..n {
                let x = u16_at(rest, k)?;
                let y = u16_at(rest, k + 2)?;
                k += 4 + x * y * 8;
            }
            need(k)
        }
        b'&' | b'.' => need(2),
        b'!' | b'-' | b'C' | b'W' => need(3),
        b'S' | b'?' | b'p' => need(4),
        _ => Measure::Unknown,
    })
}

/// The length of `DLE cmd …` at the start of `rest`: as [`esc_len`].
fn dle_len(rest: &[u8], cmd: u8) -> Option<Measure> {
    let need = Measure::Fixed;
    Some(match cmd {
        0x04 | 0x05 => need(3),
        0x14 => match *rest.get(2)? {
            1 | 2 => need(5),
            3 => need(8),
            7 => need(4),
            8 => need(10),
            _ => need(3),
        },
        _ => Measure::Fixed(1),
    })
}

/// The warning for a real-time command found at stream offset `at`,
/// inside the data of the command `whose`: passed through as it is, as
/// the bytes are the sender's.
fn hidden_realtime(at: usize, whose: &str, what: &str) -> Diag {
    Diag::warning(diag::REALTIME_IN_DATA, Span::offset(at), format!("{whose} holds a real-time command in its data ({what}): passed through as it is"))
        .help("a printer acts on these bytes wherever they come, even inside another command's data: whatever sent them should change the data that makes it")
}

/// Length of the command starting at `data[i]`.
#[derive(Debug, PartialEq, Eq)]
pub enum Len {
    /// A complete command (or a single plain byte) of this many bytes.
    Whole(usize),
    /// A command this table doesn't know. Its prefix and command byte are
    /// skipped; any arguments are then walked as plain bytes.
    Unknown,
    /// The command says it is longer than the bytes that remain.
    Truncated,
}

/// Split `data` into segments. Adjacent passthrough bytes come out as one
/// segment. This is [`Walker`] run over a whole stream at once.
#[cfg(test)]
pub fn split<'a>(data: &'a [u8], diags: &mut Vec<Diag>) -> Vec<Segment<'a>> {
    let mut w = Walker::new();
    let mut events = w.push(data, diags);
    events.extend(w.finish(diags));
    events
        .into_iter()
        .filter_map(|e| match e {
            Event::Pass { at, bytes } => Some(Segment::Pass(&data[at..at + bytes.len()])),
            Event::Block {
                version,
                body,
                offset,
                host,
            } => Some(Segment::Block {
                version,
                body: &data[offset + 3..offset + 3 + body.len()],
                offset,
                host,
            }),
            Event::Cancelled { offset } => Some(Segment::Cancelled { offset }),
            Event::Query { offset } => Some(Segment::Query { offset }),
            Event::Dropped { .. } => None,
        })
        .collect()
}

/// One piece of a stream, from [`Walker`]. Like [`Segment`], but owned, as
/// a streaming caller's buffer moves on.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// Bytes to copy to the output unchanged. `at` is their offset in the
    /// whole stream.
    Pass { at: usize, bytes: Vec<u8> },
    /// A whole chit block, without its `FS { n` and `FS }`.
    Block {
        version: u8,
        body: Vec<u8>,
        offset: usize,
        host: HostState,
    },
    /// A block abandoned with `CAN`.
    Cancelled { offset: usize },
    /// An `FS |` query.
    Query { offset: usize },
    /// A block dropped for being too large or too slow. The rest of it, up
    /// to `FS }` or `CAN`, is thrown away.
    Dropped { offset: usize, why: String },
}

#[derive(Debug)]
enum State {
    Outside,
    Inside {
        offset: usize,
        version: u8,
        host: HostState,
        body: Vec<u8>,
    },
    /// Throwing away a dropped block up to its end.
    Skipping,
}

/// The wire walker, fed a piece of the stream at a time.
///
/// Passthrough bytes come out as soon as they're walked; only a chit block
/// (and the few bytes of an ESC/POS command split across two pieces) is
/// held back. A long data command (a raster image, say) is passed on as it
/// arrives, once its header has said how long it is.
#[derive(Debug)]
pub struct Walker {
    /// Bytes received and not yet dealt with.
    buf: Vec<u8>,
    /// The stream offset of `buf[0]`.
    base: usize,
    host: HostState,
    state: State,
    /// Bytes of a long command still to pass through unexamined.
    pass_left: usize,
    /// While a long command passes through: its last byte so far, for a
    /// real-time command split across two pieces, and whether one in it
    /// has been warned about.
    pass_last: Option<u8>,
    pass_warned: bool,
    /// The largest block body kept before it's dropped.
    max_block: usize,
}

impl Default for Walker {
    fn default() -> Self {
        Walker::new()
    }
}

/// Commands longer than this are passed on as they arrive.
const STREAM_COMMANDS_OVER: usize = 64;

impl Walker {
    pub fn new() -> Walker {
        Walker {
            buf: Vec::new(),
            base: 0,
            host: HostState::default(),
            state: State::Outside,
            pass_left: 0,
            pass_last: None,
            pass_warned: false,
            max_block: usize::MAX,
        }
    }

    /// Drop any block whose body grows past `n` bytes.
    pub fn with_max_block(mut self, n: usize) -> Walker {
        self.max_block = n;
        self
    }

    /// The stream offset of the `FS {` of the block being received, if any.
    pub fn in_block(&self) -> Option<usize> {
        match self.state {
            State::Inside { offset, .. } => Some(offset),
            _ => None,
        }
    }

    /// Give up on the block being received (e.g. it took too long). The
    /// rest of it is thrown away when it arrives.
    pub fn drop_block(&mut self, why: &str, diags: &mut Vec<Diag>) -> Vec<Event> {
        let mut events = Vec::new();
        if let State::Inside { offset, .. } = self.state {
            diags.push(Diag::error(
                diag::BLOCK_TIMED_OUT,
                Span::offset(offset),
                format!("chit block dropped: {why}"),
            ));
            events.push(Event::Dropped {
                offset,
                why: why.to_owned(),
            });
            self.state = State::Skipping;
        }
        events
    }

    /// Walk the next piece of the stream.
    pub fn push(&mut self, data: &[u8], diags: &mut Vec<Diag>) -> Vec<Event> {
        self.buf.extend_from_slice(data);
        self.walk(false, diags)
    }

    /// The stream has ended: deal with whatever is left.
    pub fn finish(&mut self, diags: &mut Vec<Diag>) -> Vec<Event> {
        let mut events = self.walk(true, diags);
        match std::mem::replace(&mut self.state, State::Outside) {
            State::Inside { offset, .. } => diags.push(
                Diag::error(
                    diag::BLOCK_NOT_CLOSED,
                    Span::offset(offset),
                    "chit block not closed by end of stream: dropped",
                )
                .help("end the block with `FS }` (bytes 1C 7D)"),
            ),
            State::Skipping | State::Outside => {}
        }
        if !self.buf.is_empty() {
            // Only an `FS {` without its version byte can be left over.
            diags.push(Diag::warning(
                diag::BLOCK_NOT_CLOSED,
                Span::offset(self.base),
                "stream ends inside `FS {`: dropped",
            ));
            self.base += self.buf.len();
            self.buf.clear();
        }
        events.retain(|e| !matches!(e, Event::Pass { bytes, .. } if bytes.is_empty()));
        events
    }

    /// Walk the bytes in hand as far as they go, a step at a time by the
    /// state the walker is in. What's left (a command or block not all
    /// here yet) is kept for the next piece; at `eof` there's no more.
    fn walk(&mut self, eof: bool, diags: &mut Vec<Diag>) -> Vec<Event> {
        let buf = std::mem::take(&mut self.buf);
        let mut w = Walk {
            buf: &buf,
            base: self.base,
            eof,
            i: 0,
            pass_start: 0,
            events: Vec::new(),
        };
        while w.i < buf.len() {
            let next = match self.state {
                State::Outside => self.outside(&mut w, diags),
                State::Inside { .. } => self.inside(&mut w, diags),
                State::Skipping => self.skipping(&mut w),
            };
            if next == Next::Wait {
                break;
            }
        }
        if matches!(self.state, State::Outside) {
            w.pass_on();
        }
        self.buf = buf[w.i..].to_vec();
        self.base += w.i;
        w.events
    }

    /// Outside a block: pass one command on, or start a block (`FS {`) or
    /// note a query (`FS |`).
    fn outside(&mut self, w: &mut Walk, diags: &mut Vec<Diag>) -> Next {
        let (buf, base, i) = (w.buf, w.base, w.i);
        if self.pass_left > 0 {
            self.long_command_rest(w, diags);
            return Next::Go;
        }
        if buf[i] == FS {
            match buf.get(i + 1) {
                None if !w.eof => return Next::Wait,
                Some(b'{') => {
                    w.pass_on();
                    w.pass_start = i;
                    let Some(&n) = buf.get(i + 2) else {
                        return Next::Wait;
                    };
                    self.state = State::Inside {
                        offset: base + i,
                        version: version_of(n),
                        host: self.host,
                        body: Vec::new(),
                    };
                    w.i += 3;
                    w.pass_start = w.i;
                    return Next::Go;
                }
                Some(b'|') => {
                    w.pass_on();
                    w.events.push(Event::Query { offset: base + i });
                    w.i += 2;
                    w.pass_start = w.i;
                    return Next::Go;
                }
                _ => {}
            }
        }
        self.command(w, diags)
    }

    /// More of a long command that's passing through unexamined, but for a
    /// real-time command hidden in it, which is warned about once.
    fn long_command_rest(&mut self, w: &mut Walk, diags: &mut Vec<Diag>) {
        let (buf, base, i) = (w.buf, w.base, w.i);
        let n = self.pass_left.min(buf.len() - i);
        if !self.pass_warned {
            let piece: Vec<u8> = self
                .pass_last
                .into_iter()
                .chain(buf[i..i + n].iter().copied())
                .collect();
            let found = crate::realtime::find(&piece).next();
            if let Some(k) = found {
                let at = (base + i + k).saturating_sub(usize::from(self.pass_last.is_some()));
                diags.push(hidden_realtime(
                    at,
                    "a long command",
                    &crate::realtime::kind(&piece, k),
                ));
                self.pass_warned = true;
            }
        }
        self.pass_last = buf[..i + n].last().copied();
        self.pass_left -= n;
        w.i += n;
    }

    /// One ESC/POS command outside a block: tracked for the sender's
    /// state, checked for a real-time command hidden in its data, and
    /// passed on. One that isn't all here waits for the rest, unless it's
    /// long, when what's here goes on now.
    fn command(&mut self, w: &mut Walk, diags: &mut Vec<Diag>) -> Next {
        let (buf, base, i) = (w.buf, w.base, w.i);
        match command_len(buf, i) {
            Len::Whole(n) => {
                let n = n.max(1);
                if let Some((k, what)) =
                    crate::realtime::hidden(&buf[i..i + n], buf.get(i + n).copied())
                {
                    diags.push(hidden_realtime(
                        base + i + k,
                        &crate::preview::commands::spell(&buf[i..i + n]),
                        &what,
                    ));
                }
                self.host.track(&buf[i..i + n]);
                w.i += n;
            }
            Len::Unknown => {
                diags.push(
                    Diag::warning(
                        diag::UNKNOWN_VENDOR_COMMAND,
                        Span::offset(base + i),
                        format!("unknown command {:02X} {:02X}: passed through", buf[i], buf[i + 1]),
                    )
                    .help("its arguments are walked as plain bytes, so a chit block hidden in them could be missed"),
                );
                w.i += 2;
            }
            Len::Truncated if w.eof => {
                diags.push(Diag::warning(
                    diag::TRUNCATED_COMMAND,
                    Span::offset(base + i),
                    "command runs past end of stream: passed through",
                ));
                w.i = buf.len();
            }
            Len::Truncated => match declared_len(buf, i) {
                Some(n) if n > STREAM_COMMANDS_OVER => {
                    let found = crate::realtime::hidden(&buf[i..], None);
                    if let Some((k, what)) = &found {
                        diags.push(hidden_realtime(
                            base + i + k,
                            &crate::preview::commands::spell(&buf[i..]),
                            what,
                        ));
                    }
                    (self.pass_last, self.pass_warned) = (buf.last().copied(), found.is_some());
                    self.host.track(&buf[i..]);
                    self.pass_left = n - (buf.len() - i);
                    w.i = buf.len();
                }
                // Wait for the rest of the command.
                _ => return Next::Wait,
            },
        }
        Next::Go
    }

    /// Inside a block: take its body up to `CAN`, which cancels it, or
    /// `FS }`, which ends it. One that grows too large is dropped.
    fn inside(&mut self, w: &mut Walk, diags: &mut Vec<Diag>) -> Next {
        let buf = w.buf;
        let State::Inside { offset, body, .. } = &mut self.state else {
            return Next::Go;
        };
        let offset = *offset;
        let rest = &buf[w.i..];
        let stop = rest.iter().position(|&b| b == CAN || b == FS);
        let take = stop.unwrap_or(rest.len());
        body.extend_from_slice(&rest[..take]);
        w.i += take;
        let i = w.i;
        let too_big = body.len() > self.max_block;
        // An FS not followed by `}` is part of the body (block headers).
        let fs_in_body =
            stop.is_some() && buf[i] == FS && buf.get(i + 1).is_some_and(|&b| b != b'}');
        if fs_in_body {
            body.push(FS);
        }
        if too_big {
            diags.push(
                Diag::error(
                    diag::BLOCK_TOO_LARGE,
                    Span::offset(offset),
                    format!(
                        "chit block is larger than {} bytes: dropped",
                        self.max_block
                    ),
                )
                .help("the rest of it, up to `FS }`, is thrown away"),
            );
            w.events.push(Event::Dropped {
                offset,
                why: format!("larger than {} bytes", self.max_block),
            });
            self.state = State::Skipping;
            return Next::Go;
        }
        if stop.is_none() {
            return Next::Wait;
        }
        if fs_in_body {
            w.i += 1;
        } else if buf[i] == CAN {
            w.events.push(Event::Cancelled { offset });
            self.state = State::Outside;
            w.i += 1;
            w.pass_start = w.i;
        } else if i + 1 == buf.len() {
            return Next::Wait;
        } else {
            let State::Inside {
                version,
                host,
                body,
                ..
            } = std::mem::replace(&mut self.state, State::Outside)
            else {
                unreachable!()
            };
            w.events.push(Event::Block {
                version,
                body,
                offset,
                host,
            });
            // Whatever the block printed, it ends on a new
            // line with the sender's state restored.
            self.host.mid_line = false;
            w.i += 2;
            w.pass_start = w.i;
        }
        Next::Go
    }

    /// Throwing a dropped block away: skip to the `CAN` or `FS }` that
    /// ends it.
    fn skipping(&mut self, w: &mut Walk) -> Next {
        let buf = w.buf;
        let rest = &buf[w.i..];
        let Some(p) = rest.iter().position(|&b| b == CAN || b == FS) else {
            w.i = buf.len();
            return Next::Go;
        };
        w.i += p;
        if buf[w.i] == CAN {
            self.state = State::Outside;
            w.i += 1;
            w.pass_start = w.i;
            return Next::Go;
        }
        match buf.get(w.i + 1) {
            None => return Next::Wait,
            Some(b'}') => {
                self.state = State::Outside;
                self.host.mid_line = false;
                w.i += 2;
                w.pass_start = w.i;
            }
            Some(_) => w.i += 1,
        }
        Next::Go
    }
}

/// A walk over the bytes in hand.
struct Walk<'a> {
    buf: &'a [u8],
    /// The stream offset of `buf[0]`.
    base: usize,
    /// The stream has ended: no more bytes will come.
    eof: bool,
    /// How far the walk has got.
    i: usize,
    /// Where the bytes walked but not yet passed on start.
    pass_start: usize,
    events: Vec<Event>,
}

impl Walk<'_> {
    /// Pass on the bytes walked so far that haven't been.
    fn pass_on(&mut self) {
        if self.i > self.pass_start {
            self.events.push(Event::Pass {
                at: self.base + self.pass_start,
                bytes: self.buf[self.pass_start..self.i].to_vec(),
            });
        }
    }
}

/// Whether a walk can go on with the bytes in hand.
#[derive(PartialEq)]
enum Next {
    Go,
    /// The next thing isn't all here: wait for more of the stream.
    Wait,
}

/// What a sender asks for in a block's headers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Headers {
    /// Values for `{params}`, from `FS $ {json} NUL`.
    pub params: std::collections::BTreeMap<String, String>,
    /// From `FS ? n NUL`.
    pub preview: PreviewMode,
}

/// What to do with a block: print it, preview it, or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreviewMode {
    #[default]
    Print,
    /// Return a PNG and print nothing.
    PreviewOnly,
    /// Print, and return a PNG of exactly what was sent.
    PrintAndPreview,
}

/// Read the headers at the start of a block body.
///
/// A header is `FS`, a kind byte, UTF-8 text, and `NUL`. They come before
/// the chit text, and the walker never sends them on. Known kinds:
///
/// - `FS $ {"name":"Jo"} NUL`: parameter values, a JSON object. Strings are
///   used as they are; numbers and true/false as their text; null is left out.
/// - `FS ? n NUL`: `0` print (the default), `1` preview only, `2` print and
///   preview. The byte or its ASCII digit.
///
/// Returns the headers and the chit text that follows them. An unknown kind
/// is skipped with a warning.
pub fn block_headers<'a>(
    body: &'a [u8],
    offset: usize,
    diags: &mut Vec<Diag>,
) -> (Headers, &'a [u8]) {
    let mut h = Headers::default();
    let mut rest = body;
    while rest.first() == Some(&FS) {
        let Some(&kind) = rest.get(1) else { break };
        let Some(end) = rest.iter().position(|&b| b == 0) else {
            diags.push(
                Diag::error(
                    diag::BAD_BLOCK_HEADER,
                    Span::offset(offset),
                    "block header has no closing NUL: ignored",
                )
                .help("end each header with a 00 byte"),
            );
            rest = &rest[rest.len()..];
            break;
        };
        let text = String::from_utf8_lossy(&rest[2..end]).into_owned();
        rest = &rest[end + 1..];
        let bad = |diags: &mut Vec<Diag>, msg: String| {
            diags.push(Diag::error(
                diag::BAD_BLOCK_HEADER,
                Span::offset(offset),
                msg,
            ))
        };
        match kind {
            b'$' => {
                match serde_json::from_str::<serde_json::Value>(&text) {
                    Ok(serde_json::Value::Object(map)) => {
                        for (k, v) in map {
                            let v = match v {
                                serde_json::Value::String(s) => s,
                                serde_json::Value::Number(n) => n.to_string(),
                                serde_json::Value::Bool(b) => b.to_string(),
                                serde_json::Value::Null => continue,
                                _ => {
                                    bad(diags, format!("parameter `{k}` must be a string, number or true/false"));
                                    continue;
                                }
                            };
                            h.params.insert(k, v);
                        }
                    }
                    Ok(_) => bad(diags, "parameters header must be a JSON object".into()),
                    Err(e) => bad(diags, format!("parameters header isn't valid JSON: {e}")),
                }
            }
            b'?' => {
                h.preview = match text.as_bytes() {
                    [] | [0] | [b'0'] => PreviewMode::Print,
                    [1] | [b'1'] => PreviewMode::PreviewOnly,
                    [2] | [b'2'] => PreviewMode::PrintAndPreview,
                    _ => {
                        bad(
                            diags,
                            format!("preview header must be 0, 1 or 2, not `{text}`"),
                        );
                        PreviewMode::Print
                    }
                }
            }
            k => diags.push(Diag::warning(
                diag::BAD_BLOCK_HEADER,
                Span::offset(offset),
                format!("unknown block header `FS {}`: skipped", k as char),
            )),
        }
    }
    (h, rest)
}

/// Reply kinds chit sends back to the sender. Each is `FS` and one of these
/// bytes. None can be mistaken for a printer's own reply: a `DLE EOT` status
/// byte is never `1C`, and the second byte of `GS a` status always has bit 4
/// clear, which these all have set.
pub const REPLY_VERSION: u8 = b'|';
pub const REPLY_BLOCK: u8 = b'}';
pub const REPLY_PREVIEW: u8 = b'?';

/// A text reply: `FS kind text NUL`.
pub fn reply_text(kind: u8, text: &str) -> Vec<u8> {
    let mut v = vec![FS, kind];
    v.extend(text.bytes().filter(|&b| b != 0));
    v.push(0);
    v
}

/// A PNG reply: `FS ? n1 n2 n3 n4 png`, with the PNG's length as four bytes,
/// least significant first.
pub fn reply_png(png: &[u8]) -> Vec<u8> {
    let mut v = vec![FS, REPLY_PREVIEW];
    v.extend_from_slice(&(png.len() as u32).to_le_bytes());
    v.extend_from_slice(png);
    v
}

/// A reply read back from the proxy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// Answer to `FS |`.
    Version(String),
    /// Sent when a block ends: `ok`, or the error, then the block's errors
    /// and warnings, one JSON object per line.
    Block(String),
    /// A PNG, for a block with a preview header.
    Preview(Vec<u8>),
    /// Bytes from the printer, relayed as they came.
    Printer(Vec<u8>),
}

/// Split what came back from a proxy into chit's replies and the printer's
/// bytes. For senders and tests; an incomplete reply at the end is left in
/// the printer bytes.
pub fn read_replies(data: &[u8]) -> Vec<Reply> {
    let mut out = Vec::new();
    let mut printer = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let frame = match (data[i], data.get(i + 1)) {
            (FS, Some(&k @ (REPLY_VERSION | REPLY_BLOCK))) => {
                data[i + 2..].iter().position(|&b| b == 0).map(|p| {
                    let t = String::from_utf8_lossy(&data[i + 2..i + 2 + p]).into_owned();
                    (
                        if k == REPLY_VERSION {
                            Reply::Version(t)
                        } else {
                            Reply::Block(t)
                        },
                        3 + p,
                    )
                })
            }
            (FS, Some(&REPLY_PREVIEW)) => data.get(i + 2..i + 6).and_then(|n| {
                let n = u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize;
                data.get(i + 6..i + 6 + n)
                    .map(|png| (Reply::Preview(png.to_vec()), 6 + n))
            }),
            _ => None,
        };
        match frame {
            Some((r, len)) => {
                if !printer.is_empty() {
                    out.push(Reply::Printer(std::mem::take(&mut printer)));
                }
                out.push(r);
                i += len;
            }
            None => {
                printer.push(data[i]);
                i += 1;
            }
        }
    }
    if !printer.is_empty() {
        out.push(Reply::Printer(printer));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(data: &[u8]) -> (Vec<Segment<'_>>, Vec<Diag>) {
        let mut d = Vec::new();
        (split(data, &mut d), d)
    }

    #[test]
    fn plain_stream_is_one_segment() {
        let data = b"\x1b@hello\n\x1dV\x42\x00";
        let (s, d) = run(data);
        assert_eq!(s, vec![Segment::Pass(data)]);
        assert!(d.is_empty());
    }

    #[test]
    fn block_between_passthrough() {
        let data = b"ab\x1c{\x01hi\x1c}cd";
        let (s, _) = run(data);
        assert_eq!(s.len(), 3);
        assert_eq!(s[0], Segment::Pass(b"ab"));
        assert!(matches!(
            s[1],
            Segment::Block {
                version: 1,
                body: b"hi",
                offset: 2,
                ..
            }
        ));
        assert_eq!(s[2], Segment::Pass(b"cd"));
    }

    #[test]
    fn version_as_digit() {
        let (s, _) = run(b"\x1c{1hi\x1c}");
        assert!(matches!(s[0], Segment::Block { version: 1, .. }));
    }

    #[test]
    fn tracks_host_state() {
        let (s, _) = run(b"\x1ba\x01\x1bE\x01abc\x1c{\x01x\x1c}");
        let Segment::Block { host, .. } = s[1] else {
            panic!()
        };
        assert_eq!(host.align, 1);
        assert!(host.bold);
        assert!(host.mid_line);
    }

    #[test]
    fn fs_brace_inside_raster_data_is_not_a_block() {
        // GS v 0, 1 byte wide, 2 rows: data happens to be 1C 7B.
        let data = b"\x1dv0\x00\x01\x00\x02\x00\x1c\x7b";
        let (s, _) = run(data);
        assert_eq!(s, vec![Segment::Pass(data)]);
    }

    #[test]
    fn can_abandons_at_once() {
        let (s, _) = run(b"\x1c{\x01abc\x18tail");
        assert_eq!(
            s,
            vec![Segment::Cancelled { offset: 0 }, Segment::Pass(b"tail")]
        );
    }

    #[test]
    fn unclosed_block_is_an_error() {
        let (s, d) = run(b"x\x1c{\x01abc");
        assert_eq!(s, vec![Segment::Pass(b"x")]);
        assert_eq!(d[0].code, diag::BLOCK_NOT_CLOSED);
    }

    #[test]
    fn query_is_its_own_segment() {
        let (s, _) = run(b"\x1c|");
        assert_eq!(s, vec![Segment::Query { offset: 0 }]);
    }
}
