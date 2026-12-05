//! A readable listing of an ESC/POS byte stream, one command per line. Used
//! by the snapshot tests, so a change in the bytes reads as a change in
//! commands rather than in hex.

use crate::codepage::{CodePages, DoubleByte};
use crate::preview::commands;
use crate::settings::Printer;
use crate::wire::{arg, command_len, Len, DLE, ESC, FS, GS};

/// List `data`, reading text in the printer's code `pages` as `ESC t`
/// selects them.
pub fn describe(data: &[u8], pages: &CodePages) -> String {
    describe_with(data, pages, None, false)
}

/// List `data` as the printer in the settings reads it: text in its code
/// pages, in double-byte mode (`FS &`) in its double-byte set, and defined
/// characters kept after `ESC @` if it has `esc_at_keeps_defined_chars`.
pub fn describe_for(data: &[u8], p: &Printer) -> String {
    describe_with(
        data,
        &p.codepages,
        p.double_byte,
        p.has_quirk(crate::emit::ESC_AT_KEEPS_DEFINED_CHARS),
    )
}

/// `keeps_defined`: `ESC @` switches defined characters off but leaves
/// them defined, rather than clearing them as Epson's does.
fn describe_with(
    data: &[u8],
    pages: &CodePages,
    double: Option<DoubleByte>,
    keeps_defined: bool,
) -> String {
    let mut l = Listing {
        pages,
        double,
        keeps_defined,
        page: 0,
        out: Vec::new(),
        text: String::new(),
        kanji: false,
        wide: (String::new(), Vec::new()),
        user: false,
        defined: [false; 128],
        codes: Vec::new(),
    };
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        if let Some(n) = l.double_byte_char(&data[i..]) {
            i += n;
            continue;
        }
        l.flush_wide();
        if b >= 0x20 && !matches!(b, ESC | GS | FS | DLE) {
            l.text_byte(b);
            i += 1;
            continue;
        }
        l.flush();
        let n = match command_len(data, i) {
            Len::Whole(n) => n.max(1),
            Len::Unknown => 2,
            Len::Truncated => data.len() - i,
        };
        let cmd = &data[i..(i + n).min(data.len())];
        let line = match b {
            b'\n' => "LF".to_owned(),
            ESC => l.esc(cmd),
            GS => gs(cmd),
            FS => l.fs(cmd),
            DLE => named(format!("DLE {:02X?}", &cmd[1..]), cmd),
            _ => named(format!("{:02X}", b), cmd),
        };
        l.out.push(line);
        i += if matches!(b, ESC | GS | FS | DLE) {
            n
        } else {
            1
        };
    }
    l.flush_wide();
    l.flush();
    l.out.join("\n")
}

/// A listing as it's made: its lines so far, and what the bytes read have
/// set in the printer that changes how the next ones read.
struct Listing<'a> {
    pages: &'a CodePages,
    double: Option<DoubleByte>,
    keeps_defined: bool,
    /// The code page selected (`ESC t`).
    page: u8,
    out: Vec<String>,
    /// Text not yet listed.
    text: String,
    /// Double-byte mode is on (`FS &`), and its characters not yet listed,
    /// with their bytes.
    kanji: bool,
    wide: (String, Vec<u8>),
    /// User-defined characters are on (`ESC %`), and the codes defined
    /// (`ESC &`): those print the defined dots, so they're listed as codes.
    user: bool,
    defined: [bool; 128],
    /// Defined characters' codes not yet listed.
    codes: Vec<String>,
}

impl Listing<'_> {
    /// List the double-byte characters read so far.
    fn flush_wide(&mut self) {
        if !self.wide.1.is_empty() {
            let hex = self
                .wide
                .1
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(" ");
            self.out
                .push(format!("double-byte \"{}\" ({hex})", self.wide.0));
            self.wide = (String::new(), Vec::new());
        }
    }

    /// List the text and the defined characters' codes read so far.
    fn flush(&mut self) {
        if !self.text.is_empty() {
            self.out
                .push(format!("\"{}\"", std::mem::take(&mut self.text)));
        }
        if !self.codes.is_empty() {
            self.out.push(format!(
                "defined characters {}",
                std::mem::take(&mut self.codes).join(" ")
            ));
        }
    }

    /// In double-byte mode, read the double-byte character `rest` starts
    /// with, if it does, and say how many bytes it took.
    fn double_byte_char(&mut self, rest: &[u8]) -> Option<usize> {
        let b = rest[0];
        let set = self.double.filter(|_| self.kanji)?;
        if b < 0x80 || matches!(b, ESC | GS | FS | DLE) || !set.is_lead(b) {
            return None;
        }
        self.flush();
        let n = set.len(rest).min(rest.len());
        let bytes = &rest[..n];
        self.wide.0.push(set.decode(bytes).unwrap_or('?'));
        self.wide.1.extend_from_slice(bytes);
        Some(n)
    }

    /// Read a byte that prints: a defined character's code, or text in the
    /// code page selected. Text and codes are listed in the order they come.
    fn text_byte(&mut self, b: u8) {
        if self.user && b < 0x80 && self.defined[b as usize] {
            if !self.text.is_empty() {
                self.flush();
            }
            self.codes.push(format!("{b}"));
        } else {
            if !self.codes.is_empty() {
                self.flush();
            }
            self.text.push(self.pages.decode(self.page, b).0);
        }
    }

    /// The line for an `ESC` command, noting what it sets.
    fn esc(&mut self, cmd: &[u8]) -> String {
        let arg = |k: usize| arg(cmd, k);
        match arg(1) {
            b'@' => {
                self.page = 0;
                (self.user, self.kanji) = (false, false);
                if !self.keeps_defined {
                    self.defined = [false; 128];
                }
                "ESC @ (reset)".into()
            }
            b'a' => format!("ESC a {} (align)", arg(2)),
            b'E' => format!("ESC E {} (bold)", arg(2)),
            b'-' => format!("ESC - {} (underline)", arg(2)),
            b'M' => format!("ESC M {} (font)", arg(2)),
            b'3' => format!("ESC 3 {} (line spacing)", arg(2)),
            b'2' => "ESC 2 (default line spacing)".into(),
            b't' => {
                self.page = arg(2);
                let page = self.page;
                match self.pages.get(page) {
                    Some(p) => format!("ESC t {} (code page {})", page, p.name),
                    None => format!("ESC t {page} (code page, not in the settings)"),
                }
            }
            b'J' => format!("ESC J {} (feed dots)", arg(2)),
            b'%' => {
                self.user = arg(2) & 1 == 1;
                format!(
                    "ESC % {} (user characters {})",
                    arg(2),
                    if self.user { "on" } else { "off" }
                )
            }
            b'?' => {
                self.defined[arg(2) as usize & 0x7F] = false;
                format!("ESC ? {} (forget defined character)", arg(2))
            }
            b'&' => {
                for c in arg(3)..=arg(4) {
                    self.defined[c as usize & 0x7F] = true;
                }
                let sum = digest(&cmd[5.min(cmd.len())..]);
                format!(
                    "ESC & {} {} {} (define characters {} to {}, {} bytes tall, digest {sum:08x})",
                    arg(2),
                    arg(3),
                    arg(4),
                    arg(3),
                    arg(4),
                    arg(2)
                )
            }
            b'd' => format!("ESC d {} (feed lines)", arg(2)),
            c => named(format!("ESC {} {:02X?}", c as char, &cmd[2..]), cmd),
        }
    }

    /// The line for an `FS` command, noting double-byte mode going on or off.
    fn fs(&mut self, cmd: &[u8]) -> String {
        let arg = |k: usize| arg(cmd, k);
        match arg(1) {
            b'p' => format!("FS p {} {} (print NV image {})", arg(2), arg(3), arg(2)),
            b'&' => {
                self.kanji = true;
                "FS & (kanji mode on)".into()
            }
            b'.' => {
                self.kanji = false;
                "FS . (kanji mode off)".into()
            }
            b'!' => format!(
                "FS ! {:#04x} (kanji size {}x{})",
                arg(2),
                (arg(2) >> 2 & 1) + 1,
                (arg(2) >> 3 & 1) + 1
            ),
            b'-' => format!("FS - {} (kanji underline)", arg(2)),
            c => named(format!("FS {} {:02X?}", c as char, &cmd[2..]), cmd),
        }
    }
}

/// A short digest of a command's data, so pictures and defined characters
/// show up as changed or not.
fn digest(data: &[u8]) -> u32 {
    data.iter().enumerate().fold(0u32, |a, (k, &x)| {
        a.wrapping_mul(31).wrapping_add(x as u32 ^ k as u32)
    })
}

/// The line for a `GS` command.
fn gs(cmd: &[u8]) -> String {
    let arg = |k: usize| arg(cmd, k);
    match arg(1) {
        b'!' => format!(
            "GS ! {:#04x} (size {}x{})",
            arg(2),
            (arg(2) >> 4) + 1,
            (arg(2) & 7) + 1
        ),
        b'B' => format!("GS B {} (inverse)", arg(2)),
        b'V' => format!("GS V {} {} (cut)", arg(2), arg(3)),
        b'v' => {
            let bw = arg(4) as usize | (arg(5) as usize) << 8;
            let h = arg(6) as usize | (arg(7) as usize) << 8;
            let sum = digest(&cmd[8.min(cmd.len())..]);
            format!("GS v 0 raster {}x{} dots, digest {:08x}", bw * 8, h, sum)
        }
        b'(' if arg(2) == b'k' && arg(5) == 49 => match arg(6) {
            80 => format!(
                "GS ( k QR store \"{}\"",
                String::from_utf8_lossy(&cmd[8.min(cmd.len())..])
            ),
            81 => "GS ( k QR print".into(),
            65 => "GS ( k QR model 2".into(),
            67 => format!("GS ( k QR module {}", arg(7)),
            69 => format!("GS ( k QR level {}", arg(7)),
            f => named(format!("GS ( k fn {f}"), cmd),
        },
        b'(' if arg(2) == b'L' && arg(6) == 69 => format!(
            "GS ( L print NV graphics \"{}{}\" {}x{}",
            arg(7) as char,
            arg(8) as char,
            arg(9),
            arg(10)
        ),
        b'(' if arg(2) == b'k' => named(format!("GS ( k fn {}", arg(6)), cmd),
        b'k' => {
            // Function A (m 0-6) ends with NUL; function B gives a length first.
            let data = if arg(2) <= 6 {
                cmd.get(3..cmd.len().saturating_sub(1))
            } else {
                cmd.get(4..)
            }
            .unwrap_or_default();
            let shown = if arg(2) == 73 {
                code128_text(data)
            } else {
                String::from_utf8_lossy(data).into_owned()
            };
            format!("GS k {} \"{shown}\" (barcode)", arg(2))
        }
        b'h' => format!("GS h {} (bar height)", arg(2)),
        b'w' => format!("GS w {} (bar width)", arg(2)),
        b'H' => format!("GS H {} (bar text)", arg(2)),
        c => named(format!("GS {} {:02X?}", c as char, &cmd[2..]), cmd),
    }
}

/// Code 128 data as sent, with each set C byte shown as its two digits
/// (the byte itself is a value 0-99, often unprintable).
fn code128_text(data: &[u8]) -> String {
    let mut out = String::new();
    let mut set_c = false;
    let mut i = 0;
    while i < data.len() {
        match (data[i], data.get(i + 1)) {
            (b'{', Some(&n)) => {
                set_c = match n {
                    b'C' => true,
                    b'A' | b'B' => false,
                    _ => set_c,
                };
                out.push('{');
                out.push(n as char);
                i += 2;
            }
            (b, _) if set_c => {
                out.push_str(&format!("{b:02}"));
                i += 1;
            }
            (b, _) => {
                out.push(b as char);
                i += 1;
            }
        }
    }
    out
}

/// `line` with the command's name from the preview's table, or marked
/// unknown if the table doesn't have it.
fn named(line: String, cmd: &[u8]) -> String {
    match commands::lookup(cmd) {
        Some(c) => format!("{line} ({})", c.name),
        None => format!("{line} (unknown)"),
    }
}
