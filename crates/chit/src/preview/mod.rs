//! Preview: render an ESC/POS byte stream to an image, as an 80 mm
//! Epson-compatible printer would print it.
//!
//! It renders the bytes chit emits, so a PNG always shows what really went
//! to the printer, and other senders' bytes the same way. Font A is drawn
//! with Chit Printer A 12x24 (letters filling the cell, as a printer's do)
//! and Font B with Spleen 8x16, so it shows sizes, positions and
//! proportions, not the printer's exact glyphs.
//!
//! Every command is in one table ([`commands`]): drawn, skipped quietly
//! (it changes nothing printed), or noted. Anything it doesn't understand
//! comes back as a note ([`Preview::notes`]), naming the command and where
//! it is.

pub(crate) mod codes;
pub mod commands;
mod graphics;
mod page;
mod text;

use std::collections::HashMap;

use crate::codepage::DoubleByte;
use crate::diag::{self, Code, Diag, Span};
use crate::features::qr;
use crate::logos::Key;
use crate::raster::Bitmap;
use crate::settings::Printer;
use crate::wire::{arg, command_len, Len, DLE, ESC, FS, GS};
use commands::{spell, Effect};
use graphics::{Graphics, UserChars};
use page::{Ink, Page};
use text::{Line, Look, Place};

/// A rendered printout and the preview's notes on it.
pub struct Preview {
    /// The black dots.
    pub image: Bitmap,
    /// The red dots, if anything printed in red (two-colour printers).
    pub red: Option<Bitmap>,
    /// Where the paper was cut, in dots from the top; a cut at the bottom
    /// ends the paper.
    pub cuts: Vec<usize>,
    /// The blank the paper started with (`blade_gap_mm`), in dots: 0 with
    /// `preview_lead` off.
    pub lead: usize,
    /// Commands it doesn't understand or can't draw, a code page the
    /// settings don't list, data the printer would reject.
    pub notes: Vec<Diag>,
}

impl Preview {
    /// PNG bytes, with a paper margin, edged in grey with a grey gap at
    /// each cut: greyscale, or colour if there's red.
    pub fn png(&self) -> Vec<u8> {
        // The paper's own lead is the white above the first line; without
        // one, a margin keeps the dots off the grey edge.
        page::png(
            &self.image,
            self.red.as_ref(),
            &self.cuts,
            16,
            if self.lead == 0 { 16 } else { 0 },
        )
    }
}

/// Read `data` and render it the width of the printer, with notes.
pub fn read(data: &[u8], p: &Printer) -> Preview {
    let mut r = Reader::new(p);
    r.run(data);
    r.finish()
}

/// Render `data` to an image the width of the printer (black only).
#[cfg(any(test, feature = "docs", feature = "setup"))]
pub fn render(data: &[u8], p: &Printer) -> Bitmap {
    read(data, p).image
}

/// Render to PNG bytes, with a paper margin.
pub fn png(data: &[u8], p: &Printer) -> Vec<u8> {
    read(data, p).png()
}

/// The printer's settings, as the commands set them.
#[derive(Clone)]
struct St {
    look: Look,
    align: u8,
    spacing: usize,
    /// `ESC SP`: dots after each character.
    gap: usize,
    /// `GS L` and `GS W`, in dots.
    margin: usize,
    area: usize,
    /// `ESC D`: tab stops in dots from the start of the line.
    tabs: Vec<usize>,
    upside_down: bool,
    /// `ESC t`: the code page text prints from.
    page: u8,
    /// `ESC R`: the international character set.
    intl: u8,
    /// Double-byte (Kanji) mode: `FS &` on, `FS .` off.
    kanji: bool,
    /// The double-byte characters' size: `FS !`, `FS W` and `GS !` set
    /// it, and the last one sent counts.
    kanji_size: (usize, usize),
    /// Their underline (`FS -`, `FS !`), in dots.
    kanji_underline: u8,
    /// `FS S`: dots left and right of each double-byte character.
    kanji_space: (usize, usize),
    /// `FS C 0`: JIS codes, on a Shift-JIS printer. Epson's Japanese
    /// printers start in it, and `ESC @` puts it back; one that `lacks`
    /// `FS C` reads Shift-JIS only.
    jis: bool,
    hri: u8,
    bar_h: usize,
    bar_w: usize,
    qr_module: usize,
    qr_level: u8,
    qr_model: u8,
    symbols: codes::Symbols,
}

impl St {
    fn reset(p: &Printer) -> St {
        St {
            look: Look {
                size: (1, 1),
                ..Look::default()
            },
            align: 0,
            spacing: p.line_pitch_dots,
            gap: 0,
            margin: 0,
            area: p.width_dots,
            // Every 8 Font A characters.
            tabs: (1..=32).map(|k| k * 8 * 12).collect(),
            upside_down: false,
            page: 0,
            intl: 0,
            kanji: false,
            kanji_size: (1, 1),
            kanji_underline: 0,
            kanji_space: (0, 0),
            jis: !p.lacks.iter().any(|l| l == "FS C"),
            hri: 0,
            bar_h: 162,
            bar_w: 3,
            qr_module: 3,
            qr_level: 48,
            qr_model: 50,
            symbols: codes::Symbols::default(),
        }
    }
}

/// Notes, each said once with how many times it happened.
#[derive(Default)]
struct Notes {
    list: Vec<(Diag, usize)>,
    index: HashMap<String, usize>,
}

impl Notes {
    fn add(&mut self, code: Code, offset: usize, message: String, help: &str) {
        if let Some(&k) = self.index.get(&message) {
            self.list[k].1 += 1;
            return;
        }
        self.index.insert(message.clone(), self.list.len());
        self.list.push((
            Diag::warning(code, Span::offset(offset), message).help(help),
            1,
        ));
    }

    fn finish(self) -> Vec<Diag> {
        let notes = self
            .list
            .into_iter()
            .map(|(mut d, n)| {
                if n > 1 {
                    d.message += &format!(" ({n} times; the first is here)");
                }
                d
            })
            .collect();
        crate::diag::cap(notes)
    }
}

struct Reader<'a> {
    p: &'a Printer,
    st: St,
    page: Page,
    line: Line,
    graphics: Graphics,
    user: UserChars,
    /// `GS ( k` data stored for each symbol (by `cn`).
    symbol_data: HashMap<u8, Vec<u8>>,
    notes: Notes,
    /// Where the command being read starts.
    at: usize,
    /// The bytes so far of a double-byte character.
    lead: Vec<u8>,
    /// The `fallback` fonts double-byte characters are drawn from, loaded
    /// when the first one comes.
    cjk: Option<Vec<u16>>,
    /// The last thing printed was a picture (`GS v 0`), with nothing
    /// since that feeds the paper: on a printer with the quirk
    /// `codes_lost_after_picture`, a barcode or QR code now is lost.
    after_picture: bool,
}

impl<'a> Reader<'a> {
    fn new(p: &'a Printer) -> Reader<'a> {
        Reader {
            p,
            st: St::reset(p),
            page: Page::new(
                p.width_dots,
                if p.preview_lead {
                    p.mm(p.blade_gap_mm).round() as usize
                } else {
                    0
                },
            ),
            line: Line::default(),
            graphics: Graphics::default(),
            user: UserChars::default(),
            symbol_data: HashMap::new(),
            notes: Notes::default(),
            at: 0,
            lead: Vec::new(),
            cjk: None,
            after_picture: false,
        }
    }

    fn run(&mut self, data: &[u8]) {
        let mut i = 0;
        while i < data.len() {
            let n = match command_len(data, i) {
                Len::Whole(n) => n.max(1),
                Len::Unknown => 2,
                Len::Truncated => data.len() - i,
            };
            let cmd = &data[i..(i + n).min(data.len())];
            self.at = i;
            if let Some((k, what)) = crate::realtime::hidden(cmd, data.get(i + n).copied()) {
                self.at = i + k;
                self.note(diag::REALTIME_IN_DATA, format!("{} holds a real-time command in its data ({what}): the printer acts on it there", spell(cmd)), "the paper may differ from this picture, and the printer may answer or act mid-job: change the data that makes it");
                self.at = i;
            }
            let b = cmd[0];
            if b >= 0x20 && !matches!(b, ESC | GS | FS | DLE) {
                self.text(b);
                self.after_picture = false;
            } else {
                // A command between the bytes of a double-byte character
                // leaves it unprinted.
                self.lead.clear();
                match commands::lookup(cmd) {
                    Some(c) if commands::lacked(c, &self.p.lacks) => {
                        let what = if c.page_mode() && !self.p.lacks.contains(&c.form()) {
                            "page mode"
                        } else {
                            "it"
                        };
                        self.note(diag::PREVIEW_PRINTER_LACKS, format!("{} ({}): this printer lacks {what} (`lacks` in the printer settings), so it isn't drawn", spell(cmd), c.name), "the paper may show stray characters or blank paper here instead: don't send it to this printer")
                    }
                    None => self.note(
                        diag::PREVIEW_UNKNOWN_COMMAND,
                        format!(
                            "unknown {}: not drawn",
                            if matches!(cmd[0], ESC | GS | FS | DLE) {
                                format!("command {}", spell(cmd))
                            } else {
                                spell(cmd)
                            }
                        ),
                        "if it changes the printout, the paper won't match this picture",
                    ),
                    Some(c) => match c.effect {
                        Effect::Drawn => self.command(cmd),
                        Effect::Quiet => {}
                        Effect::Noted(why) => self.note(
                            diag::PREVIEW_NOT_DRAWN,
                            format!("{} ({}): {why}", spell(cmd), c.name),
                            "the paper won't match this picture here",
                        ),
                    },
                }
                self.after_picture = match (cmd[0], cmd.get(1).copied()) {
                    (GS, Some(b'v')) => true,
                    // What moves the paper or prints clears it; settings don't.
                    (0x0A | 0x0D | 0x0C, _)
                    | (ESC, Some(b'J' | b'd' | b'K' | b'e'))
                    | (GS, Some(b'k' | b'V' | b'8'))
                    | (FS, Some(b'p')) => false,
                    (GS, Some(b'(')) => {
                        // `GS ( k` fn 81 prints a symbol, `GS ( L` fn 50 and 69 graphics.
                        let prints = match cmd.get(2) {
                            Some(b'k') => cmd.get(6) == Some(&81),
                            Some(b'L') => matches!(cmd.get(6), Some(50 | 69)),
                            _ => false,
                        };
                        self.after_picture && !prints
                    }
                    _ => self.after_picture,
                };
            }
            i += n;
        }
    }

    fn finish(mut self) -> Preview {
        self.print_line(false);
        let lead = self.page.lead();
        let page::Printout { black, red, cuts } = self.page.finish(self.p.line_pitch_dots);
        Preview {
            image: black,
            red,
            cuts,
            lead,
            notes: self.notes.finish(),
        }
    }

    fn note(&mut self, code: Code, message: String, help: &str) {
        self.notes.add(code, self.at, message, help);
    }

    /// Where the line prints, from the settings now.
    fn place(&self) -> Place {
        let area = self
            .st
            .area
            .min(self.page.width.saturating_sub(self.st.margin));
        Place {
            margin: self.st.margin,
            area,
            align: self.st.align,
            upside_down: self.st.upside_down,
            spacing: self.st.spacing,
            min_step: self.p.min_line_dots,
        }
    }

    fn print_line(&mut self, force: bool) {
        let place = self.place();
        self.line.print(&mut self.page, &place, force);
    }

    /// Print a picture on its own: whatever is on the line first, then the
    /// picture aligned in the print area, and feed past it.
    fn block(&mut self, pictures: &[(Bitmap, Ink)]) {
        self.block_at(pictures, self.st.align);
    }

    /// [`block`](Self::block), aligned by `align` (as `ESC a`) rather than
    /// the alignment in force.
    fn block_at(&mut self, pictures: &[(Bitmap, Ink)], align: u8) {
        self.print_line(false);
        let place = self.place();
        let h = pictures.iter().map(|(b, _)| b.h).max().unwrap_or(0);
        for (b, ink) in pictures {
            let x = place.margin + text::align_shift(align, place.area.saturating_sub(b.w));
            self.page.blit(b, x as i64, self.page.y, *ink);
        }
        self.page.y += h;
    }

    fn text(&mut self, b: u8) {
        if let (true, Some(set)) = (self.st.kanji, self.p.double_byte) {
            // JIS codes (`FS C 0`) are all two bytes; the others start
            // with a byte from 0x80.
            let jis = self.st.jis && set == DoubleByte::ShiftJis;
            if !self.lead.is_empty()
                || (if jis {
                    (0x21..=0x7E).contains(&b)
                } else {
                    set.is_lead(b)
                })
            {
                self.lead.push(b);
                let need = if jis { 2 } else { set.len(&self.lead) };
                if self.lead.len() >= 2 && self.lead.len() >= need {
                    let bytes = std::mem::take(&mut self.lead);
                    let c = if jis {
                        DoubleByte::decode_jis([bytes[0], bytes[1]])
                    } else {
                        set.decode(&bytes)
                    };
                    self.wide(c, &bytes, set);
                }
                return;
            }
        }
        let place = self.place();
        let look = self.st.look;
        let gap = self.st.gap * look.size.0;
        if let Some(u) = self.user.get(b) {
            let bmp = u.scaled(look.size.0, look.size.1);
            self.line.user_char(bmp, look, gap, &mut self.page, &place);
            return;
        }
        // A page the settings don't list shows as CP437.
        let (mut ch, _) = self.p.codepages.decode(self.st.page, b);
        if self.st.intl != 0 {
            if let Some(Some(c)) = text::international(self.st.intl, b) {
                ch = c;
            }
        }
        let look = if look.rotated
            && look.size != (1, 1)
            && self.p.has_quirk(crate::emit::ESC_V_SIZES_GARBLED)
        {
            look.garbled()
        } else {
            look
        };
        self.line.char(ch, look, gap, &mut self.page, &place);
    }

    /// A double-byte character, `c` as the printer's set reads `bytes`, in
    /// a cell of the settings' `double_byte_size`, drawn from the first `fallback` font that has it,
    /// or as a box with a note.
    fn wide(&mut self, c: Option<char>, bytes: &[u8], set: DoubleByte) {
        let fonts = self
            .cjk
            .get_or_insert_with(|| crate::outline::load(self.p, &mut Vec::new()).fallback);
        let id = c.and_then(|c| {
            fonts
                .iter()
                .copied()
                .find(|&id| crate::outline::face(id).has(c))
        });
        let hex = bytes
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        match (c, id) {
            (None, _) => self.note(diag::PREVIEW_NOT_DRAWN, format!("double-byte {hex} isn't a character in {}: drawn as a box", set.title()), "the paper may show another character, or none, here"),
            (Some(c), None) => self.note(
                diag::PREVIEW_NOT_DRAWN,
                format!("double-byte character `{c}` (U+{:04X}, {hex}): no `fallback` font in the printer settings has it, so it's drawn as a box", c as u32),
                "the printer prints it from its own font; to see it here, add a font that has it to `[fonts]` and `fallback`",
            ),
            _ => {}
        }
        let look = self.st.look;
        let cell = crate::outline::full_width_cell(
            id,
            c.unwrap_or(' '),
            self.p.double_byte_size,
            self.st.kanji_size,
            look.bold || look.double,
            self.st.kanji_underline,
            look.inverse,
        );
        let (l, r) = self.st.kanji_space;
        let place = self.place();
        let k = self.st.kanji_size.0;
        self.line
            .wide_char(cell, look, l * k, r * k, &mut self.page, &place);
    }

    /// A command the table says changes the printout.
    fn command(&mut self, cmd: &[u8]) {
        match cmd[0] {
            b'\n' => self.print_line(true),
            b'\t' => {
                let area = self.place().area;
                if let Some(&stop) = self.st.tabs.iter().find(|&&t| t > self.line.x && t <= area) {
                    self.line.x = stop;
                }
            }
            ESC => self.esc(cmd),
            GS => self.gs(cmd),
            FS => self.fs(cmd),
            _ => {}
        }
    }

    /// An `ESC` command: how text looks, the characters defined, and (in
    /// [`Self::esc_move`]) moving along the line and feeding.
    fn esc(&mut self, cmd: &[u8]) {
        let arg = |k: usize| arg(cmd, k);
        let st = &mut self.st;
        match arg(1) {
            b'@' => {
                self.print_line(false);
                self.st = St::reset(self.p);
                // Epson's `ESC @` forgets defined characters; with the
                // quirk they stay defined, but switched off either way.
                if self.p.has_quirk(crate::emit::ESC_AT_KEEPS_DEFINED_CHARS) {
                    self.user.on = false;
                } else {
                    self.user = UserChars::default();
                }
            }
            b'a' => st.align = arg(2) % 48,
            b'E' => st.look.bold = arg(2) & 1 == 1,
            b'G' => st.look.double = arg(2) & 1 == 1,
            b'-' => st.look.underline = arg(2) % 48,
            b'M' => st.look.font_b = arg(2) % 48 == 1,
            b'!' => {
                let m = arg(2);
                st.look.font_b = m & 1 != 0;
                st.look.bold = m & 8 != 0;
                st.look.size = (
                    if m & 0x20 != 0 { 2 } else { 1 },
                    if m & 0x10 != 0 { 2 } else { 1 },
                );
                st.look.underline = u8::from(m & 0x80 != 0);
            }
            b'V' => st.look.rotated = arg(2) % 48 != 0,
            b'{' => st.upside_down = arg(2) & 1 == 1,
            b'r' => {
                st.look.ink = if arg(2) & 1 == 1 {
                    Ink::Red
                } else {
                    Ink::Black
                }
            }
            b' ' => st.gap = arg(2) as usize,
            b't' => {
                st.page = arg(2);
                if self.p.codepages.get(arg(2)).is_none() {
                    let n = arg(2);
                    self.note(diag::PREVIEW_UNKNOWN_CODEPAGE, format!("code page {n} (ESC t {n}) isn't in the printer settings: shown as CP437"), "add it under [codepages] in the printer settings");
                }
            }
            b'R' => {
                st.intl = arg(2);
                if text::international(arg(2), b'#').is_none() {
                    let n = arg(2);
                    st.intl = 0;
                    self.note(
                        diag::PREVIEW_NOT_DRAWN,
                        format!(
                            "international character set {n} (ESC R {n}) isn't known: shown as USA"
                        ),
                        "the paper may show other characters for # $ @ [ \\ ] ^ ` { | } ~",
                    );
                }
            }
            b'3' => st.spacing = arg(2) as usize,
            b'2' => st.spacing = self.p.line_pitch_dots,
            b'D' => {
                let pitch = st.look.cell_w() + st.gap * st.look.size.0;
                st.tabs = cmd[2..]
                    .iter()
                    .take_while(|&&n| n != 0)
                    .map(|&n| n as usize * pitch)
                    .collect();
            }
            b'%' => self.user.on = arg(2) & 1 == 1,
            b'&' => self.user.define(cmd),
            b'?' => self.user.cancel(arg(2)),
            b'*' => {
                let place = self.place();
                let ink = self.st.look.ink;
                self.line
                    .image(graphics::bit_image(cmd), ink, &mut self.page, &place);
            }
            b'i' | b'm' => self.cut(0),
            _ => self.esc_move(cmd),
        }
    }

    /// An `ESC` command that moves along the line or feeds the paper.
    fn esc_move(&mut self, cmd: &[u8]) {
        let arg = |k: usize| arg(cmd, k);
        match arg(1) {
            b'$' => {
                let x = u16_at(cmd, 2);
                if x <= self.place().area {
                    self.line.x = x;
                }
            }
            b'\\' => {
                let x = self.line.x as i64 + u16_at(cmd, 2) as i16 as i64;
                if x >= 0 && x as usize <= self.place().area {
                    self.line.x = x as usize;
                }
            }
            b'J' => {
                self.print_line(false);
                self.page.y += arg(2) as usize;
            }
            b'd' => {
                self.print_line(false);
                self.page.y += arg(2) as usize * self.st.spacing;
            }
            b'K' => {
                self.print_line(false);
                self.page.feed_back(arg(2) as usize);
            }
            b'e' => {
                self.print_line(false);
                self.page.feed_back(arg(2) as usize * self.st.spacing);
            }
            _ => {}
        }
    }

    /// A `GS` command: size and inverse, the print area, barcodes and QR
    /// codes, pictures, and cuts.
    fn gs(&mut self, cmd: &[u8]) {
        let arg = |k: usize| arg(cmd, k);
        let st = &mut self.st;
        match arg(1) {
            b'B' => st.look.inverse = arg(2) & 1 == 1,
            b'!' => {
                let m = arg(2);
                st.look.size = (((m >> 4) & 7) as usize + 1, (m & 7) as usize + 1);
                st.kanji_size = st.look.size;
            }
            b'L' => st.margin = u16_at(cmd, 2),
            b'W' => st.area = u16_at(cmd, 2),
            b'h' => st.bar_h = arg(2) as usize,
            b'w' => st.bar_w = arg(2) as usize,
            b'H' => st.hri = arg(2) % 48,
            b'v' => {
                let img = graphics::raster(cmd);
                self.block(&[(img, self.st.look.ink)]);
            }
            b'8' => self.graphics(&cmd[7.min(cmd.len())..]),
            b'(' => match arg(2) {
                b'L' => self.graphics(&cmd[5.min(cmd.len())..]),
                b'k' => self.symbol(&cmd[5.min(cmd.len())..]),
                b'N' if arg(5) == 48 => {
                    self.st.look.ink = if arg(6) == 50 { Ink::Red } else { Ink::Black }
                }
                _ => {}
            },
            b'k' => self.barcode(cmd),
            b'V' => {
                let m = arg(2);
                let feed = if matches!(m, 65 | 66 | 97 | 98 | 103 | 104) {
                    arg(3) as usize
                } else {
                    0
                };
                self.cut(feed);
            }
            _ => {}
        }
    }

    /// An `FS` command: double-byte characters, and stored logos.
    fn fs(&mut self, cmd: &[u8]) {
        let arg = |k: usize| arg(cmd, k);
        let st = &mut self.st;
        match arg(1) {
            b'&' => {
                st.kanji = true;
                if self.p.double_byte.is_none() {
                    self.note(
                        diag::PREVIEW_NOT_DRAWN,
                        "FS & (kanji mode on): the printer settings name no double-byte set, so two-byte characters show as single bytes".into(),
                        "add `double_byte` to the printer settings, e.g. `double_byte = \"gbk\"`",
                    );
                }
            }
            b'.' => st.kanji = false,
            b'!' => {
                let m = arg(2);
                st.kanji_size = (1 + (m >> 2 & 1) as usize, 1 + (m >> 3 & 1) as usize);
                st.kanji_underline = if m & 0x80 != 0 {
                    st.kanji_underline.max(1)
                } else {
                    0
                };
            }
            b'-' => st.kanji_underline = arg(2) % 48,
            b'W' => st.kanji_size = if arg(2) & 1 == 1 { (2, 2) } else { (1, 1) },
            b'S' => st.kanji_space = (arg(2) as usize, arg(3) as usize),
            b'C' => st.jis = arg(2) % 48 == 0,
            b'p' => {
                let m = arg(3) % 48;
                // A printer with the quirk prints it at the left, whatever
                // `ESC a` says.
                let align = if self.p.has_quirk(crate::emit::FS_P_IGNORES_ALIGN) {
                    0
                } else {
                    self.st.align
                };
                self.stored_logo(Key::Number(arg(2)), (1 + (m & 1), 1 + (m >> 1 & 1)), align);
            }
            _ => {}
        }
    }

    /// A cut, after feeding `feed` dots. Full and partial cuts look the
    /// same: a gap in the paper.
    fn cut(&mut self, feed: usize) {
        self.print_line(false);
        self.page.y += feed;
        self.page.cut();
    }

    /// `GS ( L` / `GS 8 L`, from `m fn`.
    fn graphics(&mut self, body: &[u8]) {
        let at = |k: usize| body.get(k).copied().unwrap_or(0);
        if at(1) == 69 {
            let align = self.st.align;
            return self.stored_logo(Key::Code([at(2), at(3)]), (at(4), at(5)), align);
        }
        if let Some(pictures) = self.graphics.command(body) {
            self.block(&pictures);
        }
    }

    /// A logo the printer holds (`FS p`, `GS ( L` fn 69), drawn from its
    /// file in the settings' `[logos]`, placed by `align` (as `ESC a`); a
    /// labelled box, with a note, if the settings don't have it.
    fn stored_logo(&mut self, key: Key, size: (u8, u8), align: u8) {
        let (sx, sy) = (size.0.clamp(1, 2) as usize, size.1.clamp(1, 2) as usize);
        let box_ = || crate::logos::placeholder(key, self.p.line_pitch_dots);
        let bmp = match self
            .p
            .logos
            .get(key)
            .map(|l| l.stored_dots(self.p).map(|(d, _)| d))
        {
            Some(Ok(d)) => d.scaled(sx, sy),
            Some(Err(e)) => {
                self.note(
                    diag::PREVIEW_NOT_DRAWN,
                    format!("logo {key}: {e}: drawn as a box"),
                    "fix its file in the printer settings' [logos]",
                );
                box_()
            }
            None => {
                self.note(
                    diag::PREVIEW_NOT_DRAWN,
                    format!("logo {key} isn't in the printer settings' [logos]: drawn as a box"),
                    "list it under [logos] with the file it came from",
                );
                box_()
            }
        };
        self.block_at(&[(bmp, self.st.look.ink)], align);
    }

    /// A barcode in upside-down mode (`ESC {`) on a printer with the quirk
    /// `barcode_text_turns_alone`: the bars stay as they are,
    /// but its text turns like a line of text, each band turned 180 in
    /// place and moved to the other side of the print area. Without the
    /// quirk the barcode is drawn as it is upright. The barcode `b` comes
    /// back the print area wide, its alignment already applied.
    fn hri_turned(&self, b: Bitmap, height: usize, hri: u8) -> Bitmap {
        use crate::features::barcode::HRI_H;
        let place = self.place();
        let x = text::align_shift(place.align, place.area.saturating_sub(b.w));
        let mut out = Bitmap::new(place.area.max(b.w), b.h);
        let above = if hri & 1 != 0 { HRI_H } else { 0 };
        out.blit(&b.crop(0, above, b.w, height), x as i64, above as i64);
        let mirrored = out.w.saturating_sub(x + b.w) as i64;
        for (top, on) in [(0, hri & 1 != 0), (above + height, hri & 2 != 0)] {
            if on {
                out.blit(
                    &b.crop(0, top, b.w, HRI_H).rotated(180),
                    mirrored,
                    top as i64,
                );
            }
        }
        out
    }

    /// `GS k`: a barcode, or a note saying why there's none.
    fn barcode(&mut self, cmd: &[u8]) {
        let m = cmd.get(2).copied().unwrap_or(0);
        // Function A ends with NUL; function B gives a length first.
        let data = if m <= 6 {
            cmd.get(3..cmd.len().saturating_sub(1))
        } else {
            cmd.get(4..)
        }
        .unwrap_or_default();
        if self.code_lost() {
            // It prints the data as text.
            for &b in data {
                self.text(b);
            }
            return;
        }
        let (mw, h, hri) = (self.st.bar_w.max(1), self.st.bar_h, self.st.hri);
        match codes::barcode(m, data) {
            Ok(bars) => {
                if let Some(n) = bars.note {
                    self.note(
                        diag::PREVIEW_BAD_DATA,
                        format!("barcode {n}"),
                        "a scanner will reject it",
                    );
                }
                let bmp = crate::features::barcode::draw(
                    &bars.modules,
                    mw,
                    0,
                    h,
                    Default::default(),
                    crate::features::barcode::Hri {
                        text: &bars.text,
                        at: hri,
                        font: crate::font::Font::spleen_12x24(),
                    },
                );
                let bmp = if self.st.upside_down
                    && self.p.has_quirk(crate::emit::BARCODE_TEXT_TURNS_ALONE)
                {
                    self.hri_turned(bmp, h, hri)
                } else {
                    bmp
                };
                self.block(&[(bmp, self.st.look.ink)]);
            }
            Err(codes::NotDrawn::Rejected(why)) => {
                self.print_line(false);
                self.note(
                    diag::PREVIEW_BAD_DATA,
                    format!("barcode not printed: {why}"),
                    "the printer prints nothing for data it rejects",
                );
            }
            Err(codes::NotDrawn::Unsupported(name)) => {
                self.note(
                    diag::PREVIEW_NOT_DRAWN,
                    format!("{name} barcode drawn as a placeholder: the preview can't draw it"),
                    "the paper won't match this picture here",
                );
                let w = (11 * data.len() + 35) * mw;
                let bmp = codes::placeholder(w, h, name);
                self.block(&[(bmp, Ink::Black)]);
            }
        }
    }

    /// `GS ( k`, from `cn fn`: QR codes, PDF417, DataMatrix, and
    /// placeholders for other symbols.
    fn symbol(&mut self, body: &[u8]) {
        let at = |k: usize| body.get(k).copied().unwrap_or(0);
        let (cn, f) = (at(0), at(1));
        let s = &mut self.st.symbols;
        match (cn, f) {
            (_, 80) => {
                self.symbol_data
                    .insert(cn, body.get(3..).unwrap_or_default().to_vec());
            }
            (49, 65) => self.st.qr_model = at(2),
            (49, 67) => self.st.qr_module = at(2) as usize,
            (49, 69) => self.st.qr_level = at(2),
            (49, 81) => self.qr(),
            (48, 65) => s.pdf_columns = at(2) as usize,
            (48, 66) => s.pdf_rows = at(2) as usize,
            (48, 67) => s.pdf_module = (at(2) as usize).max(1),
            (48, 68) => s.pdf_row_h = (at(2) as usize).max(1),
            (48, 69) => {
                s.pdf_ecc = if at(2) == 48 {
                    codes::PdfEcc::Level(at(3).saturating_sub(48))
                } else {
                    codes::PdfEcc::Ratio(at(3))
                }
            }
            (48, 70) => s.pdf_truncated = at(2) & 1 == 1,
            (48, 81) => self.pdf417(),
            (53, 66) => {
                s.aztec_compact = at(2) % 48 == 1;
                s.aztec_layers = at(3) as usize;
            }
            (53, 67) => s.aztec_module = (at(2) as usize).max(1),
            (54, 66) => {
                s.dm_rect = at(2) % 48 == 1;
                (s.dm_columns, s.dm_rows) = (at(3) as usize, at(4) as usize);
            }
            (54, 67) => s.dm_module = (at(2) as usize).max(1),
            (54, 81) => self.datamatrix(),
            (50 | 53, 81) => {
                let name =
                    commands::lookup(&[GS, b'(', b'k', 0, 0, cn, f]).map_or("symbol", |c| c.name);
                let data = self.symbol_data.get(&cn).cloned().unwrap_or_default();
                let ((w, h), exact) =
                    codes::symbol_size(cn, &data, &self.st.symbols, self.p.dots_per_mm);
                let size = if exact { "" } else { ", its size estimated" };
                self.note(
                    diag::PREVIEW_NOT_DRAWN,
                    format!(
                        "{name} drawn as a placeholder{size}: the preview has no {name} encoder"
                    ),
                    "the paper won't match this picture here",
                );
                self.block(&[(codes::placeholder(w, h, name), Ink::Black)]);
            }
            _ => {}
        }
    }

    /// `GS ( k` DataMatrix print: the stored data, or a note saying why
    /// the printer prints nothing.
    fn datamatrix(&mut self) {
        let data = self.symbol_data.get(&54).cloned().unwrap_or_default();
        match codes::datamatrix(&data, &self.st.symbols) {
            Ok(bmp) => self.block(&[(bmp, self.st.look.ink)]),
            Err(why) => {
                self.print_line(false);
                self.note(
                    diag::PREVIEW_BAD_DATA,
                    format!("DataMatrix not printed: {why}"),
                    "the printer prints nothing for data it rejects",
                );
            }
        }
    }

    /// `GS ( k` PDF417 print: the stored data, or a note saying why the
    /// printer prints nothing.
    fn pdf417(&mut self) {
        let data = self.symbol_data.get(&48).cloned().unwrap_or_default();
        match codes::pdf417(&data, &self.st.symbols) {
            Ok(bmp) => self.block(&[(bmp, self.st.look.ink)]),
            Err(why) => {
                self.print_line(false);
                self.note(
                    diag::PREVIEW_BAD_DATA,
                    format!("PDF417 not printed: {why}"),
                    "the printer prints nothing for data it rejects",
                );
            }
        }
    }

    /// A barcode or QR code straight after a picture, on a printer with
    /// the quirk `codes_lost_after_picture`: the barcode prints its data
    /// as text, the QR code nothing.
    fn code_lost(&self) -> bool {
        self.after_picture && self.p.has_quirk(crate::emit::CODES_LOST_AFTER_PICTURE)
    }

    /// `GS ( k` QR print: the stored data, as a model 2 QR code.
    fn qr(&mut self) {
        if self.code_lost() {
            return;
        }
        if self.st.qr_model != 50 {
            self.note(
                diag::PREVIEW_NOT_DRAWN,
                "QR model 1 or micro QR drawn as model 2".into(),
                "the paper won't match this picture here",
            );
        }
        let ec = match self.st.qr_level {
            48 => qrcode::EcLevel::L,
            50 => qrcode::EcLevel::Q,
            51 => qrcode::EcLevel::H,
            _ => qrcode::EcLevel::M,
        };
        let data = self.symbol_data.get(&49).cloned().unwrap_or_default();
        if let Some(bmp) = qr::render(&data, ec, self.st.qr_module.max(1), false) {
            self.block(&[(bmp, self.st.look.ink)]);
        }
    }
}

/// The two bytes of a command at `k`, low byte first, as a number.
fn u16_at(cmd: &[u8], k: usize) -> usize {
    arg(cmd, k) as usize | (arg(cmd, k + 1) as usize) << 8
}
