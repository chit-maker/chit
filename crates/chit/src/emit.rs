//! Emit: bands to ESC/POS bytes.
//!
//! A block starts from the printer's current state and puts back, on exit,
//! everything it changed, so bytes after the block print as if it weren't
//! there. No `ESC @` reset.
//!
//! Nothing it sends holds a real-time command it didn't mean
//! ([`crate::realtime`]): every block is scanned once made. A picture's
//! data is changed by a dot to break one, with a warning; `{raw}` bytes
//! are sent as written, with a warning; anywhere else it's a bug in chit,
//! and the block isn't sent.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::codepage::DoubleByte;
use crate::diag::{self, Diag, Span};
use crate::layout::{Native, NativeKind};
use crate::logos::{commands, Key};
use crate::modes::Align;
use crate::plan::Band;
use crate::raster::Bitmap;
use crate::realtime;
use crate::settings::Printer;
use crate::wire::HostState;

const ESC: u8 = 0x1B;
const GS: u8 = 0x1D;
const FS: u8 = 0x1C;
const LF: u8 = b'\n';

/// What we believe the printer's state is. `None` = unknown (after raw
/// bytes chit can't interpret).
#[derive(Clone, Copy, Debug)]
struct State {
    align: Option<u8>,
    bold: Option<bool>,
    underline: Option<u8>,
    inverse: Option<bool>,
    font: Option<u8>,
    size: Option<u8>,
    spacing: Option<u8>,
    /// `ESC t`: always known, since raw bytes are taken to leave it alone
    /// unless they select a page themselves.
    page: u8,
    /// A barcode's height (`GS h`), module width (`GS w`) and where its
    /// text goes (`GS H`): unknown until this block sends them.
    bar: [Option<u8>; 3],
    /// A QR code's model (`GS ( k` fn 65), module size (fn 67) and error
    /// correction level (fn 69): the printer keeps them from one code to
    /// the next, until `ESC @`. Unknown until this block sends them.
    qr: [Option<u8>; 3],
}

impl State {
    fn from_host(h: &HostState) -> State {
        State {
            align: Some(h.align),
            bold: Some(h.bold),
            underline: Some(h.underline),
            inverse: Some(h.inverse),
            font: Some(h.font),
            size: Some(h.size),
            spacing: h.spacing,
            page: h.codepage,
            bar: [None; 3],
            qr: [None; 3],
        }
    }
    /// After raw bytes: nothing known but the page.
    fn unknown(page: u8) -> State {
        State {
            align: None,
            bold: None,
            underline: None,
            inverse: None,
            font: None,
            size: None,
            spacing: None,
            page,
            bar: [None; 3],
            qr: [None; 3],
        }
    }
}

struct W<'a> {
    out: &'a mut Vec<u8>,
    st: State,
    /// User-defined characters are on (`ESC %`). Taken to be off on entry,
    /// and turned off again after every icon.
    user: bool,
    /// The double-byte characters' state: taken to be as the printer
    /// starts (and `ESC @` leaves it), off and 1x, on entry.
    kanji: Kanji,
    /// What each run of data in the output is, for the scan at the end.
    marks: Vec<(Range<usize>, Mark)>,
    /// Upside-down mode (`ESC {`) is on.
    upside_down: bool,
}

/// A run of bytes that aren't chit's commands.
#[derive(Clone, Copy, Debug)]
enum Mark {
    /// Rows of a picture (`GS v 0` data): the band's index, the band row
    /// the run starts on, and the bytes in a row.
    Picture {
        band: usize,
        row: usize,
        width: usize,
    },
    /// Defined characters' dots (`ESC &` data).
    Icons,
    /// `{raw}` bytes: the band's index.
    Raw(usize),
}

/// Double-byte (Kanji) mode and its own settings.
#[derive(Clone, Copy, Debug, Default)]
struct Kanji {
    /// `FS &` on, `FS .` off.
    on: bool,
    /// `FS !`: double width (0x04) and height (0x08).
    mode: u8,
    /// `FS -`: underline, 0 to 2 dots.
    underline: u8,
    /// `FS C 1` (Shift-JIS) has been sent in this block, to be put back.
    code_set: bool,
    /// `FS S 0 0` has been sent in this block.
    spaced: bool,
}

impl W<'_> {
    fn align(&mut self, a: u8) {
        if self.st.align != Some(a) {
            self.out.extend([ESC, b'a', a]);
            self.st.align = Some(a);
        }
    }
    fn bold(&mut self, b: bool) {
        if self.st.bold != Some(b) {
            self.out.extend([ESC, b'E', b as u8]);
            self.st.bold = Some(b);
        }
    }
    fn underline(&mut self, u: u8) {
        if self.st.underline != Some(u) {
            self.out.extend([ESC, b'-', u]);
            self.st.underline = Some(u);
        }
    }
    fn inverse(&mut self, i: bool) {
        if self.st.inverse != Some(i) {
            self.out.extend([GS, b'B', i as u8]);
            self.st.inverse = Some(i);
        }
    }
    fn font(&mut self, f: u8) {
        if self.st.font != Some(f) {
            self.out.extend([ESC, b'M', f]);
            self.st.font = Some(f);
        }
    }
    fn spacing(&mut self, n: u8) {
        if self.st.spacing != Some(n) {
            self.out.extend([ESC, b'3', n]);
            self.st.spacing = Some(n);
        }
    }
    fn page(&mut self, n: u8) {
        if self.st.page != n {
            self.out.extend([ESC, b't', n]);
            self.st.page = n;
        }
    }
    fn user(&mut self, on: bool) {
        if self.user != on {
            self.out.extend([ESC, b'%', on as u8]);
            self.user = on;
        }
    }
    fn size(&mut self, s: u8) {
        if self.st.size != Some(s) {
            self.out.extend([GS, b'!', s]);
            self.st.size = Some(s);
        }
    }
    /// Double-byte mode on or off. Before the block's first double-byte
    /// character, the spacing beside each is made none (`FS S 0 0`), as
    /// chit measures them, whatever an earlier job left; and a Shift-JIS
    /// printer is told the code system (`FS C 1`), unless it lacks `FS C`.
    fn kanji(&mut self, on: bool, p: &Printer) {
        if self.kanji.on == on {
            return;
        }
        if on && !self.kanji.spaced {
            self.out.extend([FS, b'S', 0, 0]);
            self.kanji.spaced = true;
        }
        if on
            && p.double_byte == Some(DoubleByte::ShiftJis)
            && !self.kanji.code_set
            && !p.lacks.iter().any(|l| l == "FS C")
        {
            self.out.extend([FS, b'C', 1]);
            self.kanji.code_set = true;
        }
        self.out.extend([FS, if on { b'&' } else { b'.' }]);
        self.kanji.on = on;
    }
    /// `FS !` for a double-byte run of `size`: double width and height
    /// where the size is more than 1x, as near as `FS !` can say it.
    /// `GS !` sets the double-byte characters' size too, and of the two the
    /// last one sent counts, so a size `FS !` can't say (3x and up) has
    /// `GS !` sent again after it.
    fn kanji_mode(&mut self, size: (u8, u8)) {
        let m = (u8::from(size.0 > 1) << 2) | (u8::from(size.1 > 1) << 3);
        if self.kanji.mode != m {
            self.out.extend([FS, b'!', m]);
            self.kanji.mode = m;
            if size.0 > 2 || size.1 > 2 {
                self.st.size = None;
            }
        }
    }
    fn kanji_underline(&mut self, u: u8) {
        if self.kanji.underline != u {
            self.out.extend([FS, b'-', u]);
            self.kanji.underline = u;
        }
    }
}

/// Do a native line's runs fill the paper's `width`, in dots? Only said of
/// a line of the printer's Font A and Font B: its double-byte and defined
/// characters are taken as not filling it.
fn fills(runs: &[crate::plan::Run], width: usize) -> bool {
    use crate::layout::CellFont;
    let mut w = 0;
    for r in runs {
        if r.kanji || r.defined {
            return false;
        }
        let font = if r.font_b { CellFont::B } else { CellFont::A };
        w += r.text.chars().count() * font.cell_w() * r.size.0 as usize;
    }
    w >= width
}

fn align_byte(a: Align) -> u8 {
    match a {
        Align::Left | Align::Justify => 0,
        Align::Center => 1,
        Align::Right => 2,
    }
}

/// Bytes for one block. `host` is the sender's state on entry. Returns
/// the problems found in the bytes made: real-time commands broken in
/// pictures, or held by `{raw}`. Adds to `asked` where in `out` each
/// status question the chit asks on purpose (`{status}`, a `DLE EOT n` on
/// its own in `{raw}`) starts, so a sender can tell the printer's answers
/// to them from answers to questions nobody meant.
pub fn emit_block(
    bands: &[Band],
    host: &HostState,
    p: &Printer,
    out: &mut Vec<u8>,
    asked: &mut Vec<usize>,
) -> Vec<Diag> {
    let start = out.len();
    // Enter.
    if host.mid_line {
        out.push(LF);
    }
    if p.has_quirk(SEND_FS_DOT_ON_CONNECT) {
        out.extend([FS, b'.']);
    }
    let mut w = W {
        out,
        st: State::from_host(host),
        user: false,
        kanji: Kanji::default(),
        marks: Vec::new(),
        upside_down: false,
    };
    // The icons' characters, to define again after raw bytes reset the printer.
    let mut defs: Option<&Band> = None;
    let mut lost = false;
    // The last band printed was a picture (`GS v 0`).
    let mut after_picture = false;
    for (k, b) in bands.iter().enumerate() {
        if after_picture && matches!(b, Band::Code(_)) && p.has_quirk(CODES_LOST_AFTER_PICTURE) {
            w.out.extend([ESC, b'J', 0]);
        }
        after_picture = match b {
            Band::Raster(..) => true,
            Band::Define { .. } | Band::UpsideDown(_) => after_picture,
            _ => false,
        };
        match b {
            Band::Define { first, cells } => {
                define(&mut w, *first, cells);
                defs = Some(b);
            }
            Band::Native { align, runs, pitch } => {
                if let (true, Some(Band::Define { first, cells })) =
                    (lost && runs.iter().any(|r| r.defined), defs)
                {
                    define(&mut w, *first, cells);
                    lost = false;
                }
                w.text_line(*align, runs, *pitch, p);
            }
            Band::Raster(bmp, _) => w.picture(bmp, k, p),
            Band::Code(Native {
                kind: NativeKind::Logo { key, size },
                align,
                fallback,
                ..
            }) => logo(&mut w, *key, *size, *align, fallback.w, p),
            Band::Code(n) => w.code(n, p),
            Band::Feed(d) => w.feed(*d),
            Band::Cut { partial } => w.cut(*partial, p),
            Band::Raw(bytes, _) => lost |= w.raw(bytes, k, start, p),
            Band::UpsideDown(on) => {
                w.out.extend([ESC, b'{', u8::from(*on)]);
                w.upside_down = *on;
            }
        }
    }
    w.leave(host, p);
    let marks = std::mem::take(&mut w.marks);
    scan(out, start, &marks, bands, asked)
}

/// A block's bands, each as its bytes.
impl W<'_> {
    /// A line of native text, its runs each in their look, then a line
    /// feed. Line spacing is set only where a line feed follows, so it's
    /// never sent twice.
    fn text_line(&mut self, align: Align, runs: &[crate::plan::Run], pitch: usize, p: &Printer) {
        self.spacing(pitch.min(255) as u8);
        // A line as wide as the paper prints the same at any alignment: it
        // keeps the one in force.
        if self.st.align.is_none() || !fills(runs, p.width_dots) {
            self.align(align_byte(align));
        }
        for r in runs {
            // Double-byte mode is switched on and off around its
            // runs: in it, a code page's bytes from 0x80 would be
            // read as the first of two. An ASCII space between two
            // runs is sent outside it too, though it costs two
            // commands: in Epson's JIS mode (`FS C 0`, its Japanese
            // printers' default) a space in double-byte mode prints
            // full-width, twice as wide as chit measured it.
            self.kanji(r.kanji, p);
            self.user(r.defined);
            self.bold(r.bold);
            self.underline(r.underline);
            self.inverse(r.inverse);
            self.font(r.font_b as u8);
            if r.kanji {
                self.kanji_mode(r.size);
                self.kanji_underline(r.underline);
            }
            self.size(((r.size.0 - 1) << 4) | (r.size.1 - 1));
            if r.to > 0 {
                self.move_to(r.to, p);
            } else if r.defined {
                self.out.extend(r.text.chars().map(|c| c as u8));
            } else if r.kanji {
                let set = p
                    .double_byte
                    .expect("double-byte runs come from the printer's set");
                self.out.extend(set.encode_str(&r.text));
            } else {
                self.page(r.page);
                self.out.extend(p.codepages.encode(r.page, &r.text));
            }
        }
        self.user(false);
        self.out.push(LF);
        // Spaced further than `ESC 3` reaches: feed the rest.
        self.feed(pitch.saturating_sub(255));
    }

    /// Move to dot `x` from the start of the line (`ESC $`), past a gap
    /// spaces can't make. A position whose two bytes would read as a
    /// real-time command is reached as one a space short, then a space.
    fn move_to(&mut self, x: usize, p: &Printer) {
        let x = x.min(0xFFFF);
        let (lo, hi) = ((x & 0xFF) as u8, (x >> 8) as u8);
        if crate::realtime::starts(lo, hi) {
            self.move_to(x - p.ch_dots(), p);
            self.out.push(b' ');
            return;
        }
        self.out.extend([ESC, b'$', lo, hi]);
    }

    /// A picture (`GS v 0`), band `k`, in parts under the height some
    /// printers allow. Its data is marked for the scan. Upside down, it's
    /// sent left-aligned, the one way tried on paper: the printer neither
    /// turns it nor moves it.
    fn picture(&mut self, bmp: &Bitmap, k: usize, p: &Printer) {
        let (align, bw, data) = trim(bmp, p.width_dots, !self.upside_down);
        if let Some(a) = align {
            self.align(a);
        }
        for (c, chunk) in data.chunks(bw * 1024).enumerate() {
            let rows = chunk.len() / bw;
            self.out.extend([
                GS,
                b'v',
                b'0',
                0,
                (bw & 0xFF) as u8,
                (bw >> 8) as u8,
                (rows & 0xFF) as u8,
                (rows >> 8) as u8,
            ]);
            let at = self.out.len();
            self.out.extend_from_slice(chunk);
            self.marks.push((
                at..self.out.len(),
                Mark::Picture {
                    band: k,
                    row: c * 1024,
                    width: bw,
                },
            ));
        }
    }

    /// The printer's own QR code or barcode.
    fn code(&mut self, n: &Native, p: &Printer) {
        self.spacing(p.line_pitch_dots.min(255) as u8);
        self.align(align_byte(n.align));
        match &n.kind {
            NativeKind::Qr {
                data,
                module,
                level,
                ..
            } => {
                // Only the settings that differ from the last QR code's.
                for (k, (f, v)) in [(65, 50), (67, *module), (69, *level)]
                    .into_iter()
                    .enumerate()
                {
                    if self.st.qr[k] != Some(v) {
                        // fn 65 (the model) takes a second byte, 0.
                        if f == 65 {
                            self.out.extend([GS, b'(', b'k', 4, 0, 49, f, v, 0]);
                        } else {
                            self.out.extend([GS, b'(', b'k', 3, 0, 49, f, v]);
                        }
                        self.st.qr[k] = Some(v);
                    }
                }
                let o = &mut *self.out;
                let len = data.len() + 3;
                o.extend([
                    GS,
                    b'(',
                    b'k',
                    (len & 0xFF) as u8,
                    (len >> 8) as u8,
                    49,
                    80,
                    48,
                ]);
                o.extend_from_slice(data);
                o.extend([GS, b'(', b'k', 3, 0, 49, 81, 48]);
                o.push(LF);
            }
            NativeKind::Barcode {
                m,
                data,
                height,
                width,
                hri,
            } => {
                // Only the settings that differ from the last barcode's.
                for (k, (cmd, v)) in [(b'h', *height), (b'w', *width), (b'H', *hri)]
                    .into_iter()
                    .enumerate()
                {
                    if self.st.bar[k] != Some(v) {
                        self.out.extend([GS, cmd, v]);
                        self.st.bar[k] = Some(v);
                    }
                }
                let o = &mut *self.out;
                o.extend([GS, b'k', *m, data.len() as u8]);
                o.extend_from_slice(data);
                o.push(LF);
            }
            NativeKind::Logo { .. } => unreachable!("logos are sent by `logo`"),
        }
    }

    /// Feed `dots` of paper (`ESC J`, at most 255 a time).
    fn feed(&mut self, dots: usize) {
        let mut left = dots;
        while left > 0 {
            let n = left.min(255);
            self.out.extend([ESC, b'J', n as u8]);
            left -= n;
        }
    }

    /// Cut, or with no cutter, bring the last line to the tear bar.
    fn cut(&mut self, partial: bool, p: &Printer) {
        if p.has_cutter {
            let n = p.mm(p.feed_before_cut_mm).round().clamp(0.0, 255.0) as u8;
            self.out
                .extend([GS, b'V', if partial { 66 } else { 65 }, n]);
        } else {
            self.feed(p.mm(p.blade_gap_mm).round() as usize);
        }
    }

    /// `{raw}` bytes, band `k`, sent as written and marked for the scan.
    /// What they may have changed in the printer is no longer known.
    /// `start` is where the block's bytes start. Returns whether they reset
    /// the printer, losing the characters defined for icons.
    fn raw(&mut self, bytes: &[u8], k: usize, start: usize, p: &Printer) -> bool {
        // Raw text bytes are read as they would be outside chit.
        self.kanji(false, p);
        // A command of chit's that ends in 0x10 (`ESC J 16`, `GS V
        // 65 16`) would make a real-time command with raw bytes
        // starting 04, 05 or 14: a feed of nothing goes between.
        let ours = self.out.len() > start
            && !self
                .marks
                .last()
                .is_some_and(|(r, _)| r.end == self.out.len());
        if ours
            && self
                .out
                .last()
                .is_some_and(|&l| bytes.first().is_some_and(|&f| realtime::starts(l, f)))
        {
            self.out.extend([ESC, b'J', 0]);
        }
        let at = self.out.len();
        self.out.extend_from_slice(bytes);
        self.marks.push((at..self.out.len(), Mark::Raw(k)));
        self.kanji.on = kanji_after(bytes).unwrap_or(false);
        let page = selected_page(bytes).unwrap_or(self.st.page);
        if !leaves_settings(bytes) {
            self.st = State::unknown(page);
            // Nor the double-byte settings, on a printer that has
            // them: sent again where needed, and put back after.
            if p.double_byte.is_some() {
                (self.kanji.mode, self.kanji.underline) = (u8::MAX, u8::MAX);
                self.kanji.spaced = false;
            }
        }
        resets(bytes)
    }

    /// Leave the block: put back what it changed, to the sender's state
    /// `host`. The double-byte settings go back to how the printer starts,
    /// `GS !` after `FS !` so its size counts, and the code system to JIS
    /// (`FS C 0`), the default in Epson's `FS C` reference for its Japanese
    /// models, so a later job's JIS codes read as they would without this
    /// one. `FS S 0 0` is the default already.
    fn leave(&mut self, host: &HostState, p: &Printer) {
        self.kanji(false, p);
        self.kanji_mode((1, 1));
        self.kanji_underline(0);
        if self.kanji.code_set {
            self.out.extend([FS, b'C', 0]);
        }
        self.align(host.align);
        self.bold(host.bold);
        self.underline(host.underline);
        self.inverse(host.inverse);
        self.font(host.font);
        self.size(host.size);
        self.page(host.codepage);
        // Spacing is put back only if the block changed it.
        if self.st.spacing != host.spacing {
            match host.spacing {
                Some(s) => self.spacing(s),
                None => self.out.extend([ESC, b'2']),
            }
        }
    }
}

/// The end of the mark that holds byte `i`.
fn marks_end(marks: &[(Range<usize>, Mark)], i: usize) -> usize {
    marks
        .iter()
        .find(|(r, _)| r.contains(&i))
        .map_or(i, |(r, _)| r.end)
}

/// Does a command start at `bytes[at]`, walking `bytes` a command at a time?
fn command_starts(bytes: &[u8], at: usize) -> bool {
    let mut i = 0;
    while i < at {
        i += match crate::wire::command_len(bytes, i) {
            crate::wire::Len::Whole(n) => n.max(1),
            _ => 1,
        };
    }
    i == at
}

/// Find every real-time command in the block's bytes (`out[start..]`),
/// break those in pictures by a dot, and say what was found. Where a
/// status question is asked on purpose goes in `asked`. One outside any
/// picture or `{raw}` is a bug: the block is taken back out, with an
/// error, so it can't reach the printer.
fn scan(
    out: &mut Vec<u8>,
    start: usize,
    marks: &[(Range<usize>, Mark)],
    bands: &[Band],
    asked: &mut Vec<usize>,
) -> Vec<Diag> {
    let first_asked = asked.len();
    let mark = |i: usize| {
        let k = marks.partition_point(|(r, _)| r.end <= i);
        marks
            .get(k)
            .filter(|(r, _)| r.contains(&i))
            .map(|(r, m)| (r.start, *m))
    };
    // Dots cleared, by picture (its band, and which part of it), with
    // the first command they'd have sent.
    let mut pictures: BTreeMap<(usize, usize), (usize, String)> = BTreeMap::new();
    let mut icons: Option<(usize, String)> = None;
    let mut raws: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut leaks: Vec<String> = Vec::new();
    let mut i = start;
    while i + 1 < out.len() {
        if !realtime::starts(out[i], out[i + 1]) {
            i += 1;
            continue;
        }
        let what = realtime::describe(out, i);
        let mut dot = |m: Mark, from: usize, at: usize| match m {
            Mark::Picture { band, row, width } => {
                let row = row + (at - from) / width;
                let part = match bands.get(band) {
                    Some(Band::Raster(_, parts)) => {
                        parts.iter().rposition(|(r, _)| *r <= row).unwrap_or(0)
                    }
                    _ => 0,
                };
                pictures.entry((band, part)).or_insert((0, what.clone())).0 += 1;
            }
            _ => icons.get_or_insert((0, what.clone())).0 += 1,
        };
        match (mark(i), mark(i + 1)) {
            // Clearing the DLE byte's one dot can't start another.
            (Some((from, m @ (Mark::Picture { .. } | Mark::Icons))), _) => {
                out[i] = 0;
                dot(m, from, i);
            }
            // A status request on its own (what `{status}` sends) changes
            // nothing: it's sent quietly. Any other is warned about.
            (Some((from, Mark::Raw(_))), _)
                if out[i + 1] == 0x04
                    && i + 3 <= marks_end(marks, i)
                    && command_starts(&out[from..], i - from) =>
            {
                asked.push(i)
            }
            (Some((_, Mark::Raw(r))), _) | (_, Some((_, Mark::Raw(r)))) => {
                raws.entry(r).or_default().push(what)
            }
            // Chit's own 0x10 just before data: the data's byte loses a dot
            // instead (04 and 05 their lowest; 14 its 04, as 04 would
            // still follow the 0x10).
            (_, Some((from, m))) => {
                out[i + 1] = match out[i + 1] {
                    0x04 => 0x00,
                    0x05 => 0x01,
                    _ => 0x10,
                };
                dot(m, from, i + 1);
            }
            _ => leaks.push(format!("{what}, at byte {} of the block", i - start)),
        }
        i += 1;
    }
    let mut diags = Vec::new();
    let dots = |n: usize| {
        if n == 1 {
            "1 dot".to_owned()
        } else {
            format!("{n} dots")
        }
    };
    let help = "a printer acts on these bytes wherever they come, even inside a picture's data; the preview shows the dots as sent";
    for ((band, part), (n, what)) in pictures {
        let Some(Band::Raster(_, parts)) = bands.get(band) else {
            continue;
        };
        let at = parts.get(part).map(|(_, s)| s.clone()).unwrap_or_default();
        diags.push(
            Diag::hint(diag::REALTIME_IN_PICTURE, at, format!("this picture's data would hold a printer command ({what}): {} cleared to break it", dots(n)))
                .help(help),
        );
    }
    if let Some((n, what)) = icons {
        diags.push(
            Diag::hint(
                diag::REALTIME_IN_PICTURE,
                Span::default(),
                format!(
                    "an icon's dots would hold a printer command ({what}): {} cleared to break it",
                    dots(n)
                ),
            )
            .help(help),
        );
    }
    for (band, mut found) in raws {
        let Some(Band::Raw(_, at)) = bands.get(band) else {
            continue;
        };
        found.dedup();
        diags.push(
            Diag::warning(diag::REALTIME_IN_RAW, at.clone(), format!("`{{raw}}` holds a real-time command: {}", found.join("; ")))
                .help("the printer acts on it as soon as it arrives, wherever it is in the bytes; it's sent as written"),
        );
    }
    if !leaks.is_empty() {
        debug_assert!(false, "a real-time command in chit's own output: {leaks:?}");
        out.truncate(start);
        asked.truncate(first_asked);
        diags.push(
            Diag::error(diag::REALTIME_LEAK, Span::default(), format!("internal error: chit's output would hold a real-time command ({}): nothing from this chit is sent", leaks.join("; ")))
                .help("this is a bug in chit: please report it, with the chit"),
        );
    }
    diags
}

/// The quirk of a printer whose `FS p` ignores `ESC a`: numbered logos
/// are then placed with the left margin (`GS L`).
pub const FS_P_IGNORES_ALIGN: &str = "fs_p_ignores_align";

/// The quirk of a printer that garbles turned characters (`ESC V`) with a
/// size: double width prints them upside down (mirrored), double height not turned
/// and doubled both ways.
pub const ESC_V_SIZES_GARBLED: &str = "esc_v_sizes_garbled";

/// The quirk of a printer that, upside down (`ESC {`), turns a barcode's
/// text like a line of text, to the other side of the paper, while its
/// bars stay as they are.
pub const BARCODE_TEXT_TURNS_ALONE: &str = "barcode_text_turns_alone";

/// The quirk of a printer whose `ESC @` keeps user-defined characters
/// (`ESC &`) defined, though it switches them off (`ESC %`) as Epson's
/// does. Epson's `ESC @` clears them. Chit's own
/// output doesn't depend on either: it defines the characters it uses in
/// each block, and again after raw bytes that reset the printer, and
/// switches them on only around the runs that use them.
pub const ESC_AT_KEEPS_DEFINED_CHARS: &str = "esc_at_keeps_defined_chars";

/// The quirk of a printer that needs `FS .` (Kanji mode off) at the start
/// of each block.
pub const SEND_FS_DOT_ON_CONNECT: &str = "send_fs_dot_on_connect";

/// The quirk of a printer that loses a barcode or QR code sent straight
/// after a picture (`GS v 0`): a barcode prints its data as text, a QR
/// code prints nothing. Chit sends `ESC J 0` (a feed
/// of no dots) between them, which clears it, as a line of text does. It's
/// sent before a stored logo too, which the printer also makes itself,
/// though only barcodes and QR codes were tested.
pub const CODES_LOST_AFTER_PICTURE: &str = "codes_lost_after_picture";

/// Every quirk chit knows: a name in the settings that isn't one of these
/// does nothing, and is a warning (`unknown-quirk`).
pub const QUIRKS: &[&str] = &[
    FS_P_IGNORES_ALIGN,
    ESC_V_SIZES_GARBLED,
    BARCODE_TEXT_TURNS_ALONE,
    ESC_AT_KEEPS_DEFINED_CHARS,
    SEND_FS_DOT_ON_CONNECT,
    CODES_LOST_AFTER_PICTURE,
];

/// A stored logo, `w` dots wide, placed by `align`. Neither command needs
/// a line feed: each feeds past the logo *(check)*.
fn logo(w: &mut W, key: Key, size: (u8, u8), align: Align, width: usize, p: &Printer) {
    let by_margin =
        matches!(key, Key::Number(_)) && p.has_quirk(FS_P_IGNORES_ALIGN) && align_byte(align) != 0;
    if !by_margin {
        w.align(align_byte(align));
        w.out.extend(commands::print(key, size));
        return;
    }
    let free = p.width_dots.saturating_sub(width);
    let x = if align == Align::Center {
        free / 2
    } else {
        free
    };
    w.out.extend([GS, b'L', x as u8, (x >> 8) as u8]);
    w.out.extend(commands::print(key, size));
    w.out.extend([GS, b'L', 0, 0]);
}

/// A raster band as sent: only the byte columns from its first ink to its
/// last, and the alignment (`ESC a`) that puts them where they are on the
/// band, so it prints the same. Of left, centred and right, the one that
/// sends the fewest blank bytes; only left when the band isn't the paper's
/// full width in whole bytes, or not `aligned`. A blank band is one byte
/// wide, at any alignment (`None`).
fn trim(bmp: &Bitmap, paper: usize, aligned: bool) -> (Option<u8>, usize, Vec<u8>) {
    let (bw, data) = bmp.pack_rows();
    let inked = |x: usize| data.iter().skip(x).step_by(bw.max(1)).any(|&b| b != 0);
    let Some(lo) = (0..bw).find(|&x| inked(x)) else {
        return (None, 1, vec![0; bmp.h]);
    };
    let hi = (0..bw).rev().find(|&x| inked(x)).unwrap_or(lo);
    let (before, after) = (lo, bw - 1 - hi);
    // (alignment, first byte column, blank bytes sent)
    let mut ways = vec![(0, 0, before)];
    if aligned && bmp.w == paper && paper.is_multiple_of(8) {
        ways.push((1, before.min(after), before.abs_diff(after)));
        ways.push((2, lo, after));
    }
    let (align, from, _) = ways.into_iter().min_by_key(|w| w.2).unwrap();
    let to = match align {
        0 => hi + 1,
        1 => bw - from,
        _ => bw,
    };
    let out = data
        .chunks(bw)
        .flat_map(|row| row[from..to].iter().copied())
        .collect();
    (Some(align), to - from, out)
}

/// `ESC & 3 first last`, then each character 12 dots wide (Font A).
fn define(w: &mut W, first: u8, cells: &[crate::features::icon::Cell]) {
    w.out
        .extend([ESC, b'&', 3, first, first + (cells.len() - 1) as u8]);
    for c in cells {
        w.out.push(12);
        let at = w.out.len();
        w.out.extend_from_slice(c);
        w.marks.push((at..w.out.len(), Mark::Icons));
    }
}

/// Do raw bytes reset the printer (`ESC @`), forgetting defined characters?
fn resets(bytes: &[u8]) -> bool {
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(&[ESC, b'@']) {
            return true;
        }
        i += match crate::wire::command_len(bytes, i) {
            crate::wire::Len::Whole(n) => n.max(1),
            _ => 1,
        };
    }
    false
}

/// Whether raw bytes leave double-byte mode on, if they send `FS &` or `FS .`.
fn kanji_after(bytes: &[u8]) -> Option<bool> {
    let mut on = None;
    let mut i = 0;
    while i < bytes.len() {
        let n = match crate::wire::command_len(bytes, i) {
            crate::wire::Len::Whole(n) => n.max(1),
            _ => 1,
        };
        match bytes[i..] {
            [FS, b'&', ..] => on = Some(true),
            [FS, b'.', ..] => on = Some(false),
            _ => {}
        }
        i += n;
    }
    on
}

/// The code page raw bytes leave selected, if they send `ESC t`.
fn selected_page(bytes: &[u8]) -> Option<u8> {
    let mut page = None;
    let mut i = 0;
    while i < bytes.len() {
        let n = match crate::wire::command_len(bytes, i) {
            crate::wire::Len::Whole(n) => n.max(1),
            _ => 1,
        };
        if let [ESC, b't', k, ..] = bytes[i..] {
            page = Some(k);
        }
        i += n;
    }
    page
}

/// Are these raw bytes only commands known to leave the print settings
/// alone (beep, cash drawer, status)? Then chit needn't send its settings
/// again after them, or warn about them.
pub fn leaves_settings(bytes: &[u8]) -> bool {
    let mut b = bytes;
    while !b.is_empty() {
        let n = match b {
            [ESC, b'B', ..] => 4,  // ESC B n t: beep
            [ESC, b'p', ..] => 5,  // ESC p m t1 t2: open the cash drawer
            [0x10, 0x04, ..] => 3, // DLE EOT n: status
            [0x07, ..] => 1,       // BEL
            _ => return false,
        };
        if b.len() < n {
            return false;
        }
        b = &b[n..];
    }
    true
}
