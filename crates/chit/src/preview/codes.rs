//! Barcodes (`GS k`) and 2D symbols (`GS ( k`) as the printer reads them.
//!
//! EAN, UPC-A, ITF and Code39 are checked and drawn as the barcode
//! feature does, after the data is read the printer's way (a missing check
//! digit is computed, as the printer does). The data forms chit doesn't
//! write itself (UPC-E, Codabar, Code93, and Code128 with Epson's code set
//! switches) are read here, and drawn by the same symbology rules. DataMatrix
//! is drawn with the `datamatrix` crate and PDF417 with `rxing`; Aztec and
//! MaxiCode are labelled boxes.

use crate::diag;
use crate::features::barcode;
use crate::font::Font;
use crate::raster::Bitmap;
use crate::symbology::code128::{self, Set};
use crate::symbology::{codabar, code93, ean};

/// A barcode the preview can draw: its modules and the text under it.
pub struct Bars {
    pub modules: Vec<bool>,
    pub text: String,
    /// Something worth a note, though it's drawn.
    pub note: Option<String>,
}

/// Why a barcode isn't drawn.
pub enum NotDrawn {
    /// The data is wrong for the symbology: the printer prints nothing.
    Rejected(String),
    /// A symbology the preview doesn't draw.
    Unsupported(&'static str),
}

/// Read `GS k m` data as the printer does. `m` is 0-6 (function A) or
/// 65-79 (function B).
pub fn barcode(m: u8, data: &[u8]) -> Result<Bars, NotDrawn> {
    let kind = if m >= 65 { m - 65 } else { m };
    let text = String::from_utf8_lossy(data).into_owned();
    let plain = |ty: &str, text: String| -> Result<Bars, NotDrawn> {
        let (full, note) = match barcode::validate(ty, &text) {
            Ok(full) => (full, None),
            // A wrong check digit: drawn as sent, which a scanner rejects.
            Err(bad) if bad.code == diag::BAD_CHECK_DIGIT => {
                (text.clone(), Some(format!("{ty}: {}", bad.msg)))
            }
            Err(bad) => return Err(NotDrawn::Rejected(bad.msg)),
        };
        let modules = barcode::modules(ty, &full).ok_or(NotDrawn::Unsupported("this barcode"))?;
        Ok(Bars {
            modules,
            text: barcode::hri_text(ty, &full),
            note,
        })
    };
    match kind {
        0 => plain("upca", text),
        1 => upc_e(&text),
        2 => plain("ean13", text),
        3 => plain("ean8", text),
        4 => plain("code39", text.trim_matches('*').to_owned()),
        5 => plain("itf", text),
        6 => codabar(&text),
        7 => code93(data),
        8 => code128(data),
        9 => Err(NotDrawn::Unsupported("GS1-128")),
        10..=13 => Err(NotDrawn::Unsupported("GS1 DataBar")),
        14 => Err(NotDrawn::Unsupported("Code128 auto")),
        _ => Err(NotDrawn::Rejected(format!("unknown barcode type {m}"))),
    }
}

/// UPC-E, sent as 6 digits, 7 (with the number system), 8 (and check
/// digit), or as the UPC-A number it suppresses, 11 or 12 digits.
fn upc_e(text: &str) -> Result<Bars, NotDrawn> {
    let d =
        ean::digits(text).ok_or_else(|| NotDrawn::Rejected("UPC-E takes digits only".into()))?;
    let (ns, six) = match d.len() {
        6 => (0, d.clone()),
        7 | 8 => (d[0], d[1..7].to_vec()),
        11 | 12 => (
            d[0],
            ean::upce_compress(&d)
                .ok_or_else(|| {
                    NotDrawn::Rejected(format!("UPC-A {text} can't be written as UPC-E"))
                })?
                .to_vec(),
        ),
        n => {
            return Err(NotDrawn::Rejected(format!(
                "UPC-E needs 6, 7, 8, 11 or 12 digits, not {n}"
            )))
        }
    };
    if ns > 1 {
        return Err(NotDrawn::Rejected(
            "UPC-E's number system must be 0 or 1".into(),
        ));
    }
    let (m, check) = ean::upce(ns, &six);
    let text = format!(
        "{ns}{}{check}",
        six.iter().map(|d| d.to_string()).collect::<String>()
    );
    Ok(Bars {
        modules: m,
        text,
        note: None,
    })
}

/// Codabar (NW-7): the data includes its start and stop characters, A-D.
fn codabar(text: &str) -> Result<Bars, NotDrawn> {
    let ends = |c: Option<char>| c.is_some_and(|c| "ABCDabcd".contains(c));
    if !ends(text.chars().next()) || !ends(text.chars().last()) || text.len() < 2 {
        return Err(NotDrawn::Rejected(
            "Codabar must start and end with A, B, C or D".into(),
        ));
    }
    let m = codabar::modules(text)
        .map_err(|c| NotDrawn::Rejected(format!("Codabar can't encode `{c}`")))?;
    Ok(Bars {
        modules: m,
        text: text.to_owned(),
        note: None,
    })
}

/// Code93, full ASCII, with its two check characters.
fn code93(data: &[u8]) -> Result<Bars, NotDrawn> {
    let mut vals = Vec::new();
    for &b in data {
        vals.extend(
            code93::values(b)
                .ok_or_else(|| NotDrawn::Rejected(format!("Code93 can't encode byte {b:#04x}")))?,
        );
    }
    let m = code93::modules(vals);
    let text = data
        .iter()
        .map(|&b| {
            if (0x20..0x7F).contains(&b) {
                b as char
            } else {
                ' '
            }
        })
        .collect();
    Ok(Bars {
        modules: m,
        text,
        note: None,
    })
}

/// Code128 as Epson sends it: `{A`, `{B` or `{C` first, then the data,
/// where `{A` `{B` `{C` switch code set, `{S` shifts one character to the
/// other of A and B, `{1`-`{4` are FNC1-4, and `{{` is a `{`. In code set C
/// each byte is a value 0-99, two digits.
fn code128(data: &[u8]) -> Result<Bars, NotDrawn> {
    let bad = |why: String| NotDrawn::Rejected(why);
    let set_of = |b: u8| match b {
        b'A' => Some(Set::A),
        b'B' => Some(Set::B),
        b'C' => Some(Set::C),
        _ => None,
    };
    let (Some(b'{'), Some(start)) = (data.first(), data.get(1).copied().and_then(set_of)) else {
        return Err(bad("Code128 data must start with {A, {B or {C".into()));
    };
    let mut set = start;
    let mut vals = vec![start.start()];
    let mut text = String::new();
    let mut shift = false;
    let mut i = 2;
    while i < data.len() {
        let b = data[i];
        i += 1;
        if b == b'{' {
            let Some(&n) = data.get(i) else {
                return Err(bad("Code128 data ends after `{`".into()));
            };
            i += 1;
            let v = match (n, set) {
                (b'A', Set::A) | (b'B', Set::B) | (b'C', Set::C) => continue,
                (b'A', _) => Set::A.switch(),
                (b'B', _) => Set::B.switch(),
                (b'C', _) => Set::C.switch(),
                (b'S', Set::A | Set::B) => {
                    shift = true;
                    vals.push(code128::SHIFT);
                    continue;
                }
                (b'1', _) => code128::FNC1,
                (b'2', Set::A | Set::B) => code128::FNC2,
                (b'3', Set::A | Set::B) => code128::FNC3,
                (b'4', Set::A) => code128::FNC4_A,
                (b'4', Set::B) => code128::FNC4_B,
                (b'{', Set::A | Set::B) => {
                    vals.push(b'{' as usize - 32);
                    text.push('{');
                    continue;
                }
                _ => {
                    return Err(bad(format!(
                        "Code128 can't take `{{{}` in code set {}",
                        n as char,
                        set.letter() as char
                    )))
                }
            };
            if let Some(s) = set_of(n) {
                set = s;
            }
            vals.push(v);
            continue;
        }
        let cur = if shift {
            if set == Set::A {
                Set::B
            } else {
                Set::A
            }
        } else {
            set
        };
        shift = false;
        let Some(v) = cur.value(b) else {
            return Err(bad(format!(
                "Code128 code set {} can't take byte {b:#04x}",
                cur.letter() as char
            )));
        };
        vals.push(v);
        if cur == Set::C {
            text += &format!("{b:02}");
        } else {
            text.push(if (0x20..0x7F).contains(&b) {
                b as char
            } else {
                ' '
            });
        }
    }
    Ok(Bars {
        modules: code128::modules(&vals),
        text,
        note: None,
    })
}

/// A box with a label in it, standing in for something the preview can't
/// draw.
pub fn placeholder(w: usize, h: usize, label: &str) -> Bitmap {
    let (w, h) = (w.max(40), h.max(24));
    let mut b = Bitmap::new(w, h);
    b.fill_rect(0, 0, w as i64, 2, true);
    b.fill_rect(0, h as i64 - 2, w as i64, 2, true);
    b.fill_rect(0, 0, 2, h as i64, true);
    b.fill_rect(w as i64 - 2, 0, 2, h as i64, true);
    // The larger font if the label fits, else the smaller, cut short.
    let room = w - 8;
    let f = if label.chars().count() * 8 <= room {
        Font::spleen_8x16()
    } else {
        Font::spleen_6x12()
    };
    let fit: String = label.chars().take(room / f.cell_w).collect();
    let x0 = (w - fit.chars().count() * f.cell_w) / 2;
    for (k, c) in fit.chars().enumerate() {
        b.draw_char(
            f,
            c,
            (x0 + k * f.cell_w) as i64,
            (h - f.cell_h) as i64 / 2,
            (1, 1),
            Default::default(),
        );
    }
    b
}

/// PDF417 error correction as `GS ( k` fn 69 sets it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PdfEcc {
    /// A level, 0 to 8 (2 to 512 codewords).
    Level(u8),
    /// A ratio: n x 10% of the data codewords (Epson's default is 1).
    Ratio(u8),
}

/// A PDF417 symbol of `data`, `pdf_module` dots a module and `pdf_row_h`
/// modules a row, with the columns, rows, error correction and truncation
/// `GS ( k` fn 65-70 set. Bytes are encoded as they are (Latin-1, no ECI),
/// as the printer does. The printer chooses its own compaction and, left
/// on automatic, its own shape (taken here as the fewest columns that hold
/// the data), so the symbol may differ from the paper's while holding the
/// same data. `Err` says why the printer prints nothing.
pub fn pdf417(data: &[u8], s: &Symbols) -> Result<Bitmap, String> {
    use rxing::common::CharacterSet;
    use rxing::pdf417::encoder::PDF417;
    if data.is_empty() {
        return Err("PDF417 has no data stored (fn 80)".into());
    }
    let text: String = data.iter().map(|&b| char::from(b)).collect();
    let level = match s.pdf_ecc {
        PdfEcc::Level(l) => u32::from(l.min(8)),
        PdfEcc::Ratio(n) => {
            // About two characters a codeword; the smallest level giving at
            // least n x 10% of them (2^(level+1) codewords).
            let want = (data.len().div_ceil(2) * usize::from(n.max(1)))
                .div_ceil(10)
                .max(2);
            (0..=8u32).find(|l| 2usize << l >= want).unwrap_or(8)
        }
    };
    let mut enc = PDF417::with_compact_hint(s.pdf_truncated);
    enc.setEncoding(Some(CharacterSet::ISO8859_1));
    let (r0, r1) = if s.pdf_rows > 0 {
        (s.pdf_rows, s.pdf_rows)
    } else {
        (3, 90)
    };
    // Columns left on automatic: as few as hold the data, as a printer
    // tested printed (one column for a short text), not rxing's squarer choice.
    let columns: Vec<usize> = if s.pdf_columns > 0 {
        vec![s.pdf_columns]
    } else {
        (1..=30).collect()
    };
    let fits = columns.into_iter().any(|c| {
        enc.setDimensions(c as u32, c as u32, r1 as u32, r0 as u32);
        enc.generateBarcodeLogic(&text, level).is_ok()
    });
    if !fits {
        return Err(format!(
            "PDF417 can't hold {} bytes in the columns and rows set (fn 65, 66)",
            data.len()
        ));
    }
    let Some(matrix) = enc.getBarcodeMatrix() else {
        return Err("PDF417 couldn't be encoded".into());
    };
    // rxing gives the rows bottom first.
    let rows: Vec<Vec<u8>> = matrix.getMatrix().into_iter().rev().collect();
    let m = s.pdf_module.max(1);
    let row_h = s.pdf_row_h.max(1) * m;
    let width = rows
        .iter()
        .map(|r| r.iter().rposition(|&v| v == 1).map_or(0, |x| x + 1))
        .max()
        .unwrap_or(0);
    let mut b = Bitmap::new(width * m, rows.len() * row_h);
    for (y, row) in rows.iter().enumerate() {
        for (x, _) in row.iter().enumerate().filter(|(_, v)| **v == 1) {
            b.fill_rect(
                (x * m) as i64,
                (y * row_h) as i64,
                m as i64,
                row_h as i64,
                true,
            );
        }
    }
    Ok(b)
}

/// Settings for the 2D symbols `GS ( k` draws other than QR.
#[derive(Clone, Copy)]
pub struct Symbols {
    pub pdf_columns: usize,
    pub pdf_rows: usize,
    pub pdf_module: usize,
    pub pdf_row_h: usize,
    /// PDF417 error correction (fn 69): `Level(0..=8)`, or a ratio in
    /// tens of percent of the data.
    pub pdf_ecc: PdfEcc,
    /// PDF417 truncated (fn 70): no right row indicator, a one-module stop.
    pub pdf_truncated: bool,
    pub dm_module: usize,
    /// DataMatrix shape and size (fn 66): rectangular or square, and its
    /// columns and rows in modules, 0 for the smallest that holds the data.
    pub dm_rect: bool,
    pub dm_columns: usize,
    pub dm_rows: usize,
    pub aztec_module: usize,
    pub aztec_compact: bool,
    pub aztec_layers: usize,
}

impl Default for Symbols {
    fn default() -> Self {
        Symbols {
            pdf_columns: 0,
            pdf_rows: 0,
            pdf_module: 3,
            pdf_row_h: 3,
            pdf_ecc: PdfEcc::Ratio(1),
            pdf_truncated: false,
            dm_module: 3,
            dm_rect: false,
            dm_columns: 0,
            dm_rows: 0,
            aztec_module: 3,
            aztec_compact: false,
            aztec_layers: 0,
        }
    }
}

/// A DataMatrix (ECC200) symbol of `data`, in the shape and size `GS ( k`
/// fn 66 set, `dm_module` dots a module. `Err` says why the printer
/// prints nothing: there's no data, or it doesn't fit.
pub fn datamatrix(data: &[u8], s: &Symbols) -> Result<Bitmap, String> {
    use datamatrix::{DataMatrix, SymbolList};
    if data.is_empty() {
        return Err("DataMatrix has no data stored (fn 80)".into());
    }
    let mut sizes = SymbolList::default();
    sizes = if s.dm_rect {
        sizes.enforce_rectangular()
    } else {
        sizes.enforce_square()
    };
    if s.dm_columns > 0 {
        sizes = sizes.enforce_width_in(s.dm_columns..=s.dm_columns);
    }
    if s.dm_rect && s.dm_rows > 0 {
        sizes = sizes.enforce_height_in(s.dm_rows..=s.dm_rows);
    }
    let shape = if !s.dm_rect {
        format!("{0}x{0}", s.dm_columns)
    } else {
        format!("{}x{}", s.dm_columns, s.dm_rows)
    };
    if sizes.is_empty() {
        return Err(format!("DataMatrix has no {shape} size (fn 66)"));
    }
    let code = DataMatrix::encode(data, sizes).map_err(|_| {
        let size = if s.dm_columns > 0 {
            format!("a {shape} symbol")
        } else {
            "any symbol".into()
        };
        format!("DataMatrix can't hold {} bytes in {size}", data.len())
    })?;
    let bits = code.bitmap();
    let m = s.dm_module.max(1);
    let mut b = Bitmap::new(bits.width() * m, bits.height() * m);
    for (x, y) in bits.pixels() {
        b.fill_rect((x * m) as i64, (y * m) as i64, m as i64, m as i64, true);
    }
    Ok(b)
}

/// The size in dots of a placeholder for 2D symbol `cn` (MaxiCode, or
/// otherwise Aztec) holding `data`, and whether that's exact (`false`: an
/// estimate).
pub fn symbol_size(cn: u8, data: &[u8], s: &Symbols, dots_per_mm: f64) -> ((usize, usize), bool) {
    let n = data.len();
    match cn {
        // MaxiCode is always about 28.14 x 26.91 mm.
        50 => (
            (
                (28.14 * dots_per_mm) as usize,
                (26.91 * dots_per_mm) as usize,
            ),
            true,
        ),
        // Aztec.
        _ => {
            let alnum = data
                .iter()
                .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase() || *b == b' ');
            let need = n * if alnum { 5 } else { 8 } * 100 / 77;
            let compact = (1..=4).map(|l| (l, true, 11 + 4 * l, (88 + 16 * l) * l));
            let full = (1..=32).map(|l| {
                (
                    l,
                    false,
                    15 + 4 * l + 2 * ((l + 1) / 4 + l / 8),
                    (112 + 16 * l) * l,
                )
            });
            let fixed = s.aztec_layers > 0;
            let side = compact
                .filter(|_| !fixed || s.aztec_compact)
                .chain(full.filter(|_| !fixed || !s.aztec_compact))
                .find(|&(l, _, _, cap)| {
                    if fixed {
                        l == s.aztec_layers
                    } else {
                        cap >= need
                    }
                })
                .map_or(151, |(_, _, side, _)| side);
            ((side * s.aztec_module, side * s.aztec_module), false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf417_automatic_is_narrow() {
        // As a printer tested printed it: one data column, then as many rows as needed.
        let auto = pdf417(
            b"chit test 1 PDF417",
            &Symbols {
                pdf_module: 1,
                ..Symbols::default()
            },
        )
        .unwrap();
        assert_eq!(auto.w, 17 * 5 + 1);
    }

    #[test]
    fn pdf417_follows_its_settings() {
        let s = Symbols {
            pdf_columns: 3,
            pdf_module: 2,
            pdf_row_h: 3,
            ..Symbols::default()
        };
        let full = pdf417(b"chit test 1 PDF417", &s).unwrap();
        // 3 data columns, plus start, stop and two row indicators: 17 x 7 + 1 modules.
        assert_eq!(full.w, (17 * 7 + 1) * 2);
        assert_eq!(full.h % 6, 0);
        let cut = pdf417(
            b"chit test 1 PDF417",
            &Symbols {
                pdf_truncated: true,
                ..s
            },
        )
        .unwrap();
        assert!(
            cut.w < full.w,
            "truncated drops the right indicator and most of the stop"
        );
        assert!(pdf417(b"", &s).is_err());
        let tight = Symbols {
            pdf_columns: 1,
            pdf_rows: 3,
            ..s
        };
        assert!(
            pdf417(&[b'x'; 200], &tight).is_err(),
            "too much data for 1 x 3"
        );
    }

    #[test]
    fn upce_round_trips() {
        // Sent as the UPC-A 0 12345 00006 5 it suppresses.
        let b = upc_e("01234500006").ok().unwrap();
        assert_eq!(b.text, "01234565");
        assert_eq!(b.modules.len(), 51);
    }

    #[test]
    fn code128_sets() {
        // Set C holds two digits a byte; switching back to B costs one value.
        let b = code128(b"{BAB{C\x0c\x22\x38\x4e{Bcd").ok().unwrap();
        assert_eq!(b.text, "AB12345678cd");
        // start + 2 + switch + 4 + switch + 2 + check = 12 symbols of 11, stop 13.
        assert_eq!(b.modules.len(), 12 * 11 + 13);
        assert!(code128(b"Chit").is_err());
        assert!(code128(b"{C\xC8").is_err());
    }

    #[test]
    fn code128_b_matches_the_barcode_feature() {
        let b = code128(b"{BChit-abc").ok().unwrap();
        assert_eq!(Some(b.modules), barcode::modules("code128", "Chit-abc"));
    }
}
