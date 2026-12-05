//! `{barcode}`: 1-D barcodes, native where the printer can.

use crate::diag::{self, Code, Diag};
use crate::features::{int_in, opt, pos, Call, Feature, Kind, Opt, Ty};
use crate::font::Font;
use crate::layout::{Cx, Native, NativeKind, Piece};
use crate::plan::{why, Reason};
use crate::raster::Bitmap;
use crate::symbology::code128::Set;
use crate::symbology::{code128, code39, ean, itf};

pub struct Barcode;

const TYPES: &[&str] = &["code128", "code39", "ean13", "ean8", "upca", "itf"];

const OPTS: &[Opt] = &[
    pos(
        "data",
        Ty::Text,
        "What the barcode holds. The body works too.",
    ),
    opt(
        "type",
        Ty::Choice(TYPES),
        Some("code128"),
        "The symbology: which characters it takes, and how it draws them.",
    ),
    opt("height", Ty::Int, Some("60"), "Bar height in dots, 1-255."),
    opt(
        "width",
        Ty::Int,
        Some("2"),
        "Narrow bar width in dots, 2-6.",
    ),
    opt(
        "text",
        Ty::Choice(&["below", "above", "both", "none"]),
        Some("below"),
        "Where the human-readable text goes.",
    ),
];

impl Feature for Barcode {
    fn name(&self) -> &'static str {
        "barcode"
    }
    fn doc(&self) -> &'static str {
        include_str!("barcode.md")
    }
    fn kind(&self) -> Kind {
        Kind::BodyOptional("data")
    }
    fn summary(&self) -> &'static str {
        "A barcode: code128, code39, ean13, ean8, upca or itf."
    }
    fn options(&self) -> &'static [Opt] {
        OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        let data = call
            .args
            .get("data")
            .map(str::to_owned)
            .or_else(|| call.body_text.as_ref().map(|t| t.trim().to_owned()))
            .unwrap_or_default();
        let ty = call.args.get("type").unwrap_or("code128").to_owned();
        let height = int_in(call, cx, "height", 60, 1, 255) as u8;
        let width = int_in(call, cx, "width", 2, 2, 6) as u8;
        let hri = match call.args.get("text").unwrap_or("below") {
            "none" => 0,
            "above" => 1,
            "both" => 3,
            _ => 2,
        };
        let data = match validate(&ty, &data) {
            Ok(d) => d,
            Err(bad) => {
                let mut d = Diag::error(bad.code, call.span.clone(), bad.msg);
                if let Some(h) = bad.help {
                    d = d.help(h);
                }
                cx.diag(d);
                return;
            }
        };
        let (m, native_data) = native(&ty, &data);
        let brace = braced(m, &data);
        // `GS k m n data`: the length, then the data as it is. Only Code
        // 128's control characters (set A) can make a real-time command.
        let sent = [&[native_data.len() as u8][..], &native_data].concat();
        if cx.env.printer.native_barcode && !brace && crate::realtime::find(&sent).next().is_some()
        {
            cx.diag(
                Diag::error(diag::REALTIME_IN_CODE, call.span.clone(), format!("the barcode's data holds a printer command ({}): it's left out", crate::realtime::describe_all(&sent)))
                    .help("a printer acts on these bytes wherever they come, even inside a barcode's data: take the control characters out"),
            );
            return;
        }
        let modules = modules(&ty, &data);
        if let Some(m) = &modules {
            let w = m.len() * width as usize;
            if w > cx.width && !cx.measuring {
                let d = Diag::warning(diag::DOES_NOT_FIT, call.span.clone(), format!("the barcode is {w} dots wide, but there's room for {}: the printer may cut it off or skip it", cx.width));
                cx.diag(if width > 2 {
                    d.help("use a smaller `width=`, or less data")
                } else {
                    d.help("use less data")
                });
            }
        }
        if cx.turned % 180 == 90 && width == 2 && !cx.measuring {
            cx.diag(
                Diag::hint(diag::TURNED_BARCODE, call.span.clone(), "a turned barcode's bars lie across the paper, where heat thickens them: with the thinnest bars, scanners may not read it")
                    .help("use `width=3` for a barcode on its side"),
            );
        }
        let fallback = match &modules {
            Some(m) => draw(
                m,
                width as usize,
                10 * width as usize,
                height as usize,
                shave_for(width as usize, cx),
                Hri {
                    text: &hri_text(&ty, &data),
                    at: hri,
                    font: Font::raster(&cx.env.printer.raster_font),
                },
            ),
            None => {
                let mut b = Bitmap::new(8, 8);
                b.fill_rect(0, 0, 8, 8, true);
                b
            }
        };
        let align = cx.style.align;
        if brace {
            if cx.left_out_never(&call.span, "this barcode", BRACE_WHY) {
                return;
            }
            let why = Reason::new(why::BARCODE_BRACE, BRACE_WHY);
            cx.push(Piece::Pic {
                bmp: fallback,
                align,
                why,
                at: call.span.clone(),
                unturned: None,
            });
            return;
        }
        cx.push(Piece::Native(Native {
            kind: NativeKind::Barcode {
                m,
                data: native_data,
                height,
                width,
                hri,
            },
            align,
            fallback,
            never: (cx.style.raster == crate::modes::RasterMode::Never).then(|| call.span.clone()),
            at: call.span.clone(),
        }));
    }
}

/// Why a Code 128 barcode with `{` in its data is drawn.
const BRACE_WHY: &str = "Code 128 data with `{`, which printers misread in their own barcodes";

/// Is this a Code 128 barcode (`GS k` function 73) whose data holds `{`?
/// Epson's form sends it doubled, `{{`, and some printers read that
/// wrongly: it's always drawn, on every printer.
fn braced(m: u8, data: &str) -> bool {
    m == 73 && data.contains('{')
}

/// Why barcode data can't print: the problem code, the message and a hint.
#[derive(Debug)]
pub struct BadData {
    pub code: Code,
    pub msg: String,
    pub help: Option<String>,
}

fn bad(code: Code, msg: String, help: Option<String>) -> BadData {
    BadData { code, msg, help }
}

/// The most data `GS k` takes: its length is one byte.
const MAX_SENT: usize = 255;

/// Check the data; returns it with any check digit added.
pub fn validate(ty: &str, data: &str) -> Result<String, BadData> {
    if data.is_empty() {
        return Err(bad(
            diag::MISSING_REQUIRED,
            "`barcode` needs data: `{barcode TRIP-0417}`".into(),
            None,
        ));
    }
    let not_digit = || data.chars().find(|c| !c.is_ascii_digit());
    let digits_only = |full: usize| -> Result<String, BadData> {
        if let Some(c) = not_digit() {
            return Err(bad(
                diag::BARCODE_CHARACTER,
                format!("{ty} takes digits only, not `{c}`"),
                Some("use only 0-9".into()),
            ));
        }
        let d = ean::digits(data).unwrap_or_default();
        if data.len() == full - 1 {
            return Ok(format!("{data}{}", ean::check_digit(&d)));
        }
        if data.len() == full {
            let body = &data[..full - 1];
            let want = ean::check_digit(&d[..full - 1]);
            let got = d[full - 1];
            if want != got {
                return Err(bad(
                    diag::BAD_CHECK_DIGIT,
                    format!("check digit is {got}, should be {want}"),
                    Some(format!("use {body}{want}")),
                ));
            }
            return Ok(data.to_owned());
        }
        Err(bad(
            diag::BARCODE_LENGTH,
            format!(
                "{ty} needs {} digits (or {} without the check digit), not {}",
                full,
                full - 1,
                data.len()
            ),
            Some(format!(
                "give {} digits, and the check digit is added",
                full - 1
            )),
        ))
    };
    let data = match ty {
        "ean13" => digits_only(13)?,
        "ean8" => digits_only(8)?,
        "upca" => digits_only(12)?,
        "itf" => {
            if let Some(c) = not_digit() {
                return Err(bad(
                    diag::BARCODE_CHARACTER,
                    format!("itf takes digits only, not `{c}`"),
                    Some("use only 0-9".into()),
                ));
            }
            if !data.len().is_multiple_of(2) {
                return Err(bad(
                    diag::BARCODE_LENGTH,
                    format!("itf takes an even number of digits, not {}", data.len()),
                    Some(format!("add a leading 0: `0{data}`")),
                ));
            }
            data.to_owned()
        }
        "code39" => {
            if let Some(c) = data
                .chars()
                .find(|&c| !(c.is_ascii_uppercase() || c.is_ascii_digit() || " -.$/+%".contains(c)))
            {
                let help = if c.is_lowercase() {
                    "use capitals, or code128 for lowercase"
                } else {
                    "use code128 for other characters"
                };
                return Err(bad(
                    diag::BARCODE_CHARACTER,
                    format!("code39 can't take `{c}`: only A-Z, 0-9 and - . $ / + % space"),
                    Some(help.into()),
                ));
            }
            data.to_owned()
        }
        _ => {
            if let Some(c) = data.chars().find(|c| !c.is_ascii()) {
                return Err(bad(
                    diag::BARCODE_CHARACTER,
                    format!("code128 can't take `{c}`: only ASCII"),
                    Some("spell it without accents or symbols".into()),
                ));
            }
            data.to_owned()
        }
    };
    let sent = native(ty, &data).1.len();
    if sent > MAX_SENT {
        return Err(bad(
            diag::BARCODE_TOO_LONG,
            "too much data for a barcode".into(),
            Some(format!("it's {sent} bytes as sent to the printer, and the most is {MAX_SENT}: use less data")),
        ));
    }
    Ok(data)
}

/// The `GS k` function and data bytes for valid `data`. Code 128 is sent
/// in Epson's form (m=73): each code set announced with `{A`, `{B` or `{C`,
/// and a `{` in set B doubled (though data with `{` is drawn: [`braced`]).
pub fn native(ty: &str, data: &str) -> (u8, Vec<u8>) {
    match ty {
        "upca" => (65, data.as_bytes().to_vec()),
        "ean13" => (67, data.as_bytes().to_vec()),
        "ean8" => (68, data.as_bytes().to_vec()),
        "code39" => (69, data.as_bytes().to_vec()),
        "itf" => (70, data.as_bytes().to_vec()),
        _ => {
            let mut v = Vec::new();
            for (set, part) in code128_sets(data.as_bytes()) {
                v.extend([b'{', set.letter()]);
                match set {
                    Set::C => v.extend(part.chunks(2).map(|p| (p[0] - b'0') * 10 + (p[1] - b'0'))),
                    _ => {
                        for &b in part {
                            if b == b'{' {
                                v.push(b'{');
                            }
                            v.push(b);
                        }
                    }
                }
            }
            (73, v)
        }
    }
}

/// Whether code set `set` has character `b` of `{barcode}` data: in set
/// C, a digit, two to a symbol.
fn has(set: Set, b: u8) -> bool {
    match set {
        Set::C => b.is_ascii_digit(),
        _ => set.value(b).is_some(),
    }
}

/// Split ASCII Code 128 data into the code sets that give the shortest
/// symbol, by the standard's rules (ISO/IEC 15417 annex E): set C for
/// digits, two to a symbol, where a run is long enough to pay for the
/// switch (4 or more at the start or end, 6 or more between; a whole of
/// exactly 2); an odd run's first digit stays in the set before. Set A
/// only for control characters, set B otherwise.
fn code128_sets(data: &[u8]) -> Vec<(Set, &[u8])> {
    let n = data.len();
    let run = |i: usize| data[i..].iter().take_while(|b| b.is_ascii_digit()).count();
    // A or B, whichever the next character that only one of them has needs.
    let a_or_b = |i: usize| match data[i..]
        .iter()
        .find(|&&b| !(has(Set::A, b) && has(Set::B, b)))
    {
        Some(&b) if has(Set::A, b) => Set::A,
        _ => Set::B,
    };
    let mut out: Vec<(Set, &[u8])> = Vec::new();
    let mut push = |set: Set, from: usize, to: usize| match out.last_mut() {
        Some((s, part)) if *s == set => *part = &data[from - part.len()..to],
        _ => out.push((set, &data[from..to])),
    };
    let mut cur: Option<Set> = None;
    // A set C run was cut short, so the next character goes in A or B.
    let mut cut = false;
    let mut i = 0;
    while i < n {
        let d = run(i);
        let worth_c = !std::mem::take(&mut cut)
            && if i == 0 {
                d >= 4 || (d == 2 && n == 2)
            } else {
                d >= 6 || (d >= 4 && i + d == n)
            };
        if worth_c {
            if d % 2 == 1 {
                let set = cur.filter(|&s| s != Set::C).unwrap_or_else(|| a_or_b(i));
                push(set, i, i + 1);
                i += 1;
            }
            let even = d / 2 * 2;
            let take = c_safe(&data[i..i + even]);
            push(Set::C, i, i + take);
            cur = Some(Set::C);
            i += take;
            cut = take < even;
        } else {
            let set = match cur {
                Some(s) if s != Set::C && has(s, data[i]) => s,
                _ => a_or_b(i),
            };
            push(set, i, i + 1);
            cur = Some(set);
            i += 1;
        }
    }
    out
}

/// How many of `digits` (an even number) set C can take from the start.
/// Each pair goes as one byte, its value, so `16` then `04`, `05` or `20`
/// would send a real-time command (`10 04`, …): the run stops after the
/// `16`, and the next digit goes in set A or B, which scans the same.
fn c_safe(digits: &[u8]) -> usize {
    let value = |k: usize| (digits[2 * k] - b'0') * 10 + (digits[2 * k + 1] - b'0');
    let pairs = digits.len() / 2;
    (0..pairs.saturating_sub(1))
        .find(|&k| crate::realtime::starts(value(k), value(k + 1)))
        .map_or(digits.len(), |k| 2 * (k + 1))
}

/// Code 128 symbol values: the start code, then the data with its set
/// switches. `None` for data that isn't ASCII.
fn code128_values(data: &[u8]) -> Option<Vec<usize>> {
    if !data.is_ascii() {
        return None;
    }
    let mut vals = Vec::new();
    for (k, (set, part)) in code128_sets(data).into_iter().enumerate() {
        vals.push(if k == 0 { set.start() } else { set.switch() });
        match set {
            Set::C => vals.extend(
                part.chunks(2)
                    .map(|p| ((p[0] - b'0') * 10 + (p[1] - b'0')) as usize),
            ),
            _ => vals.extend(part.iter().map(|&b| {
                set.value(b)
                    .expect("code128_sets puts each byte in a set that has it")
            })),
        }
    }
    Some(vals)
}

/// The barcode as modules: `true` = bar, one entry per narrowest unit.
pub fn modules(ty: &str, data: &str) -> Option<Vec<bool>> {
    let d: Vec<usize> = data
        .chars()
        .filter_map(|c| c.to_digit(10))
        .map(|d| d as usize)
        .collect();
    match ty {
        "ean13" => Some(ean::ean13(&d)),
        "upca" => Some(ean::upca(&d)),
        "ean8" => Some(ean::ean8(&d)),
        "code128" => Some(code128::modules(&code128_values(data.as_bytes())?)),
        "code39" => code39::modules(data),
        "itf" => Some(itf::modules(&d)),
        _ => None,
    }
}

/// The text printed with a barcode (its HRI): the data, and for code39
/// its `*` start and stop signs too, as Epson prints them.
pub fn hri_text(ty: &str, data: &str) -> String {
    if ty == "code39" {
        format!("*{data}*")
    } else {
        data.to_owned()
    }
}

/// How a barcode's bars are thinned: `dots` off each bar's `right` (else
/// left) edge.
#[derive(Clone, Copy, Default)]
pub struct Shave {
    pub dots: usize,
    pub right: bool,
}

/// A barcode turned on its side prints its bars across the paper, where
/// heat carries from one row of dots to the next and thickens each bar
/// along the feed: take `bar_shave_dots` (less than a module) off the edge
/// of each bar that prints last. Upright barcodes are left alone.
fn shave_for(module: usize, cx: &Cx) -> Shave {
    let turned = cx.turned % 360;
    if turned % 180 != 90 {
        return Shave::default();
    }
    // Turned 90 clockwise the right end of a bar prints last; 270, the left.
    Shave {
        dots: cx.env.printer.bar_shave_dots.min(module - 1),
        right: turned == 90,
    }
}

/// How tall the human-readable text's band is, above or below the bars.
pub const HRI_H: usize = 28;

/// A barcode's human-readable text: `text`, above the bars (`at` bit 1)
/// and below them (bit 2), as `GS H` sets, in `font`.
pub struct Hri<'a> {
    pub text: &'a str,
    pub at: u8,
    pub font: &'a Font,
}

/// Draw bars `module` dots wide, with `quiet` dots clear either side, and
/// the human-readable text, each run of bars thinned by `shave`.
pub fn draw(
    m: &[bool],
    module: usize,
    quiet: usize,
    height: usize,
    shave: Shave,
    hri: Hri,
) -> Bitmap {
    let Hri {
        text,
        at: hri,
        font,
    } = hri;
    let text_h = HRI_H;
    let above = if hri & 1 != 0 { text_h } else { 0 };
    let below = if hri & 2 != 0 { text_h } else { 0 };
    let mut b = Bitmap::new(m.len() * module + 2 * quiet, above + height + below);
    let mut i = 0;
    while i < m.len() {
        if !m[i] {
            i += 1;
            continue;
        }
        let j = (i..m.len()).find(|&k| !m[k]).unwrap_or(m.len());
        let x = quiet + i * module + if shave.right { 0 } else { shave.dots };
        let w = (j - i) * module - shave.dots;
        b.fill_rect(x as i64, above as i64, w as i64, height as i64, true);
        i = j;
    }
    let f = font;
    let tw = text.chars().count() * 12;
    let x0 = (b.w.saturating_sub(tw) / 2) as i64;
    let mut rows = Vec::new();
    if above > 0 {
        rows.push(1);
    }
    if below > 0 {
        rows.push((above + height + 3) as i64);
    }
    for y in rows {
        let mut x = x0;
        for c in text.chars() {
            b.draw_char(f, c, x, y, (1, 1), Default::default());
            x += 12;
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_digits() {
        assert_eq!(validate("ean13", "400638133393").unwrap(), "4006381333931");
        assert!(validate("ean13", "4006381333932").is_err());
        assert_eq!(validate("upca", "03600029145").unwrap(), "036000291452");
    }

    #[test]
    fn code39_draws_all_it_takes() {
        let all = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-. $/+%";
        assert_eq!(validate("code39", all).unwrap(), all);
        assert!(modules("code39", all).is_some());
    }

    #[test]
    fn code39_is_raster_without_native_barcodes() {
        let mut opts = crate::Options::default();
        opts.printer.native_barcode = false;
        let out = crate::compile("{barcode CHIT-42 type=code39}\n", &opts);
        assert!(out.diags.is_empty(), "{:?}", out.diags);
        let step = out.plan.iter().find(|s| s.what == "barcode").unwrap();
        assert_eq!(step.how, "raster");
        // No `GS k` in the output.
        assert!(!out.bytes.windows(2).any(|w| w == [0x1d, b'k']));
    }

    #[test]
    fn ean13_is_95_modules() {
        assert_eq!(modules("ean13", "4006381333931").unwrap().len(), 95);
    }
}
