//! Stored logos: `[logos]` in the printer settings, a key for each logo
//! the printer holds in its flash memory, and the file it came from.
//!
//! ```toml
//! [logos]
//! A1 = "logos/shop.png"                                  # held by the printer
//! B2 = { file = "logos/stamp.png", dither = "floyd", width = "40mm" }
//! 1  = { file = "logos/old.png", stored = false }        # not held: chit draws it
//! ```
//!
//! The key says which commands store and print it: a number (1-255) is an
//! old NV bit image (`FS q` / `FS p`), two characters are NV graphics
//! (`GS ( L`). Being listed means the printer holds it, unless
//! `stored = false`. The file, with `dither`, `width` and `inverse`, says
//! what the dots are; upload, the preview and drawing it in raster all use
//! the same function, so all three show the same dots.

pub(crate) mod commands;
#[cfg(feature = "logos")]
mod edit;
#[cfg(feature = "logos")]
pub mod link;
#[cfg(feature = "logos")]
pub mod manage;

use std::fmt;
use std::path::{Path, PathBuf};

use serde::de::{self, Deserializer, MapAccess, Visitor};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};

use crate::features::image::{Fit, Grey};
use crate::layout::{parse_length, Length};
use crate::raster::Bitmap;
use crate::settings::Printer;

/// How a logo is named on the printer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    /// An NV bit image, `FS q` / `FS p`: 1-255.
    Number(u8),
    /// NV graphics, `GS ( L`: two characters from 0x20 to 0x7E.
    Code([u8; 2]),
}

impl Key {
    /// A key as written: digits are a number, else two characters.
    pub fn parse(s: &str) -> Result<Key, String> {
        if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
            return match s.parse::<u16>() {
                Ok(n @ 1..=255) => Ok(Key::Number(n as u8)),
                _ => Err(format!(
                    "`{s}` isn't a logo key: numbered logos go from 1 to 255"
                )),
            };
        }
        match s.as_bytes() {
            &[a, b] if (0x20..0x7F).contains(&a) && (0x20..0x7F).contains(&b) => {
                Ok(Key::Code([a, b]))
            }
            _ => Err(format!(
                "`{s}` isn't a logo key: use a number from 1 to 255, or two characters like `A1`"
            )),
        }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Key::Number(n) => write!(f, "{n}"),
            Key::Code([a, b]) => write!(f, "{}{}", *a as char, *b as char),
        }
    }
}

/// `size=` on `{logo}`: what both print commands can do.
pub(crate) const SIZES: &[&str] = &["1x", "2x", "2x1", "1x2"];

/// A `size=` value as (across, down).
pub(crate) fn size(s: &str) -> (u8, u8) {
    match s {
        "2x" => (2, 2),
        "2x1" => (2, 1),
        "1x2" => (1, 2),
        _ => (1, 1),
    }
}

/// The dither a logo gets unless it says: logos are usually flat colours.
pub(crate) const DEFAULT_DITHER: &str = "threshold";
const DITHERS: &[&str] = &["threshold", "floyd", "ordered"];

/// One `[logos]` entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Logo {
    pub key: Key,
    /// As written: relative to the settings file.
    pub file: PathBuf,
    /// The printer holds it. `false`: chit always draws the file.
    pub stored: bool,
    pub dither: String,
    /// A length in `mm`, `dots` or `%` of the paper. Default: the file's own width.
    pub width: Option<String>,
    pub inverse: bool,
    /// The entry as written, so the settings are written back unchanged.
    written: toml::Value,
}

impl Logo {
    /// The file, found from the settings file's folder.
    pub(crate) fn path(&self, p: &Printer) -> PathBuf {
        p.dir.clone().unwrap_or_default().join(&self.file)
    }

    /// The dots the printer holds: the file through the `{image}` code,
    /// at `width` (or its own size). A numbered logo is padded with white
    /// to a multiple of 8 dots each way, as `FS q` stores it.
    pub(crate) fn dots(&self, p: &Printer) -> Result<Bitmap, String> {
        let grey = self.grey(p)?;
        let w = match &self.width {
            Some(w) => width_dots(w, p)?.max(1),
            None => grey.w,
        };
        let h = (w * grey.h).div_ceil(grey.w).max(1);
        let bmp = grey.dots(w, h, Fit::default(), self.inverse, &self.dither);
        Ok(match self.key {
            Key::Number(_) => pad8(&bmp),
            Key::Code(_) => bmp,
        })
    }

    /// The file's own size in pixels, across and down: the shape its dots
    /// keep at any `width`.
    #[cfg(feature = "logos")]
    pub(crate) fn source_size(&self, p: &Printer) -> Result<(usize, usize), String> {
        let g = self.grey(p)?;
        Ok((g.w, g.h))
    }

    fn grey(&self, p: &Printer) -> Result<Grey, String> {
        let bytes = p
            .source
            .read(&self.path(p))
            .map_err(|e| format!("can't read `{}`: {e}", self.file.display()))?;
        Grey::decode(&bytes).map_err(|e| format!("`{}`: {e}", self.file.display()))
    }

    /// The dots as the printer stores them: [`Logo::dots`], made safe to
    /// send. A printer acts on a real-time command (`10 04`, `10 05`,
    /// `10 14`) even inside the store command's data, so each one the
    /// bytes would hold is broken: in the data by clearing the one dot of
    /// its `0x10` byte, in the header (a length, a width or the count of
    /// numbered logos) by adding a blank row or column until it holds none.
    /// With what was changed, in words, if anything was. Upload and the
    /// preview of a stored logo both use this, so they agree.
    pub(crate) fn stored_dots(&self, p: &Printer) -> Result<(Bitmap, Option<String>), String> {
        let list = p.logos.numbered();
        let count = (list.first().is_some_and(|l| l.key == self.key)).then_some(list.len() as u8);
        let last = list.last().is_some_and(|l| l.key == self.key);
        let (
            bmp,
            Mended {
                cleared,
                rows,
                cols,
            },
        ) = store_safe(self.key, self.dots(p)?, count, last);
        let mut changes = Vec::new();
        let n = |k: usize, one: &str, many: &str| {
            if k == 1 {
                format!("1 {one}")
            } else {
                format!("{k} {many}")
            }
        };
        if cleared > 0 {
            changes.push(format!("{} cleared", n(cleared, "dot", "dots")));
        }
        if rows > 0 {
            changes.push(format!(
                "{} added below",
                n(rows, "blank row", "blank rows")
            ));
        }
        if cols > 0 {
            changes.push(format!(
                "{} added on the right",
                n(cols, "blank column", "blank columns")
            ));
        }
        let note = (!changes.is_empty()).then(|| {
            format!("logo {}: {}, so the bytes that store it hold no printer command (a printer acts on DLE EOT, ENQ and DC4 even inside a logo's data)", self.key, changes.join(" and "))
        });
        Ok((bmp, note))
    }
}

/// What [`store_safe`] changed: dots cleared, blank rows and columns added.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Mended {
    pub cleared: usize,
    pub rows: usize,
    pub cols: usize,
}

/// `bmp` changed so the command that stores it under `key` holds no
/// real-time command (see [`Logo::stored_dots`]). For a numbered logo,
/// `count` is the number of logos `FS q` stores when this is the first
/// (the count comes just before its width), and `last` says no other
/// logo's width follows its data.
pub(crate) fn store_safe(
    key: Key,
    mut bmp: Bitmap,
    count: Option<u8>,
    last: bool,
) -> (Bitmap, Mended) {
    let mut m = Mended::default();
    // The header: mended by the logo's size, a blank row (or column) at a time.
    for _ in 0..64 {
        let head = match key {
            Key::Code(k) => commands::graphics_header(k, bmp.w, bmp.h),
            Key::Number(_) => {
                let (x, y) = (bmp.w / 8, bmp.h / 8);
                vec![
                    count.unwrap_or(0),
                    x as u8,
                    (x >> 8) as u8,
                    y as u8,
                    (y >> 8) as u8,
                ]
            }
        };
        let Some(at) = crate::realtime::find(&head).next() else {
            break;
        };
        // A blank column mends a pair in the width (or, for numbered
        // logos, the count before it), else a blank row; numbered logos
        // grow 8 dots at a time.
        let (widen, step) = match key {
            Key::Code(_) => (at == head.len() - 5, 1),
            Key::Number(_) => (at <= 1, 8),
        };
        let mut grown = if widen {
            Bitmap::new(bmp.w + step, bmp.h)
        } else {
            Bitmap::new(bmp.w, bmp.h + step)
        };
        if widen {
            m.cols += step;
        } else {
            m.rows += step;
        }
        grown.blit(&bmp, 0, 0);
        bmp = grown;
    }
    // The data: clear the dot of each 0x10 byte that starts one (its
    // fourth from the left in a row's byte, or from the top in a column's).
    match key {
        Key::Code(_) => {
            let (bw, mut data) = bmp.pack_rows();
            for k in crate::realtime::clear(&mut data, None) {
                bmp.set(((k % bw) * 8 + 3) as i64, (k / bw) as i64, false);
                m.cleared += 1;
            }
        }
        Key::Number(_) => {
            let y = bmp.h / 8;
            let mut data: Vec<u8> = (0..bmp.w * y)
                .map(|k| {
                    (0..8).fold(0u8, |b, bit| {
                        if bmp.get(k / y, (k % y) * 8 + bit) {
                            b | 0x80 >> bit
                        } else {
                            b
                        }
                    })
                })
                .collect();
            // Another logo's width may follow, so a last 0x10 is cleared too.
            for k in crate::realtime::clear(&mut data, if last { None } else { Some(0x04) }) {
                bmp.set((k / y) as i64, ((k % y) * 8 + 3) as i64, false);
                m.cleared += 1;
            }
        }
    }
    (bmp, m)
}

/// What stands in for a logo chit can't draw: a box `line` dots tall,
/// labelled with its key. In the printout inside a raster block, and in
/// the preview.
pub(crate) fn placeholder(key: Key, line: usize) -> Bitmap {
    let label = format!("logo {key}");
    crate::preview::codes::placeholder(label.chars().count() * 8 + 16, line, &label)
}

/// White added round `b` to make each side a multiple of 8, split evenly
/// (the extra dot, if odd, on the right or below).
pub(crate) fn pad8(b: &Bitmap) -> Bitmap {
    let (w, h) = (b.w.div_ceil(8) * 8, b.h.div_ceil(8) * 8);
    let mut out = Bitmap::new(w, h);
    out.blit(b, ((w - b.w) / 2) as i64, ((h - b.h) / 2) as i64);
    out
}

/// A logo's `width` in dots: `mm`, `dots`, or `%` of the paper.
pub(crate) fn width_dots(w: &str, p: &Printer) -> Result<usize, String> {
    match parse_length(w) {
        Some(Length::Mm(n)) => Ok(p.mm(n).round() as usize),
        Some(Length::Dots(n)) => Ok(n.round() as usize),
        Some(Length::Pct(n)) => Ok((n / 100.0 * p.width_dots as f64).round() as usize),
        _ => Err(format!(
            "`width = \"{w}\"` isn't a width: use `mm`, `dots` or `%`, like `\"40mm\"`"
        )),
    }
}

/// The printer's stored logos, in the order the settings list them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Logos {
    list: Vec<Logo>,
}

impl Logos {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Logo> {
        self.list.iter()
    }

    pub fn get(&self, key: Key) -> Option<&Logo> {
        self.list.iter().find(|l| l.key == key)
    }

    /// The numbered logos, 1 to n: what one `FS q` stores.
    pub(crate) fn numbered(&self) -> Vec<&Logo> {
        let mut v: Vec<&Logo> = self
            .list
            .iter()
            .filter(|l| matches!(l.key, Key::Number(_)))
            .collect();
        v.sort_by_key(|l| l.key);
        v
    }

    /// Check every file can be read, from the settings file's folder `dir`.
    pub(crate) fn check_files(&self, dir: &Path) -> Result<(), String> {
        for l in &self.list {
            let path = dir.join(&l.file);
            std::fs::File::open(&path).map_err(|e| {
                let e = crate::source::plain(e);
                format!("logos.{}: can't read `{}`: {e}", l.key, l.file.display())
            })?;
        }
        Ok(())
    }

    fn from_entries(entries: Vec<(String, toml::Value)>) -> Result<Logos, String> {
        let mut list: Vec<Logo> = Vec::new();
        for (k, v) in entries {
            let l = read_logo(&k, v).map_err(|e| format!("logos.{k}: {e}"))?;
            if let Some(o) = list.iter().find(|o| o.key == l.key) {
                return Err(format!("logos.{k}: the same key as `{}`", o.key));
            }
            list.push(l);
        }
        let logos = Logos { list };
        // `FS q` stores the numbered ones as one list, 1 to n.
        for (i, l) in logos.numbered().iter().enumerate() {
            if l.key != Key::Number(i as u8 + 1) {
                return Err(format!("logos.{}: numbered logos go 1, 2, 3… with no gaps, and {} is missing (`FS q` stores them as one list)", l.key, i + 1));
            }
        }
        Ok(logos)
    }
}

/// One entry: a path, or a table.
fn read_logo(key: &str, v: toml::Value) -> Result<Logo, String> {
    let key = Key::parse(key)?;
    let mut l = Logo {
        key,
        file: PathBuf::new(),
        stored: true,
        dither: DEFAULT_DITHER.into(),
        width: None,
        inverse: false,
        written: v.clone(),
    };
    match &v {
        toml::Value::String(s) => l.file = s.into(),
        toml::Value::Table(t) => {
            const KEYS: &[&str] = &["file", "stored", "dither", "width", "inverse"];
            if let Some(k) = t.keys().find(|k| !KEYS.contains(&k.as_str())) {
                return Err(format!("unknown option `{k}`: a logo takes {}", KEYS.iter().map(|a| format!("`{a}`")).collect::<Vec<_>>().join(", ")));
            }
            l.file = match t.get("file") {
                Some(toml::Value::String(s)) => s.into(),
                _ => return Err("needs `file`: the picture's path, like `file = \"logos/shop.png\"`".into()),
            };
            let flag = |name: &str, default: bool| match t.get(name) {
                None => Ok(default),
                Some(toml::Value::Boolean(b)) => Ok(*b),
                Some(_) => Err(format!("`{name}` is true or false")),
            };
            l.stored = flag("stored", true)?;
            l.inverse = flag("inverse", false)?;
            if let Some(d) = t.get("dither") {
                match d.as_str() {
                    Some(d) if DITHERS.contains(&d) => l.dither = d.into(),
                    _ => return Err(format!("`dither` is one of {}", DITHERS.join(", "))),
                }
            }
            if let Some(w) = t.get("width") {
                let w = w.as_str().ok_or("`width` is a length in quotes, like `\"40mm\"`")?;
                width_dots(w, &Printer::default())?;
                l.width = Some(w.into());
            }
        }
        _ => return Err("expected the picture's path (`A1 = \"logos/shop.png\"`) or a table (`{ file = \"…\", stored = false }`)".into()),
    }
    Ok(l)
}

impl<'de> Deserialize<'de> for Logos {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Logos;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a table of logos, like `A1 = \"logos/shop.png\"`")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Logos, A::Error> {
                let mut entries = Vec::new();
                while let Some(e) = m.next_entry::<String, toml::Value>()? {
                    entries.push(e);
                }
                Logos::from_entries(entries).map_err(de::Error::custom)
            }
        }
        d.deserialize_map(V)
    }
}

impl Serialize for Logos {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(self.list.len()))?;
        for l in &self.list {
            m.serialize_entry(&l.key.to_string(), &l.written)?;
        }
        m.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A seeded xorshift, for the random logos below.
    fn rng(mut s: u64) -> impl FnMut() -> u64 {
        move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        }
    }

    /// Random dots, dense in 0x10 bytes (one dot in eight) so real-time
    /// commands turn up often.
    fn random_bitmap(next: &mut impl FnMut() -> u64, w: usize, h: usize) -> Bitmap {
        let mut b = Bitmap::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let r = next();
                if (r % 8 == 3) ^ r.is_multiple_of(41) {
                    b.ink(x as i64, y as i64);
                }
            }
        }
        b
    }

    #[test]
    fn stored_logos_hold_no_realtime_command() {
        let mut next = rng(0x5EED);
        for _ in 0..400 {
            let (w, h) = (1 + (next() % 160) as usize, 1 + (next() % 60) as usize);
            let bmp = random_bitmap(&mut next, w, h);
            let (safe, m) = store_safe(Key::Code(*b"A1"), bmp.clone(), None, true);
            let bytes = commands::define_graphics(*b"A1", &safe);
            assert_eq!(crate::realtime::find(&bytes).count(), 0, "{w}x{h}");
            // Only the dots said were cleared changed.
            let lost = (0..bmp.h)
                .flat_map(|y| (0..bmp.w).map(move |x| (x, y)))
                .filter(|&(x, y)| bmp.get(x, y) != safe.get(x, y))
                .count();
            assert_eq!(lost, m.cleared);
            // Numbered: several at once, in one FS q.
            let n = 1 + (next() % 4) as usize;
            let images: Vec<Bitmap> = (0..n)
                .map(|k| {
                    let b = pad8(&random_bitmap(&mut next, w, h));
                    store_safe(
                        Key::Number(k as u8 + 1),
                        b,
                        (k == 0).then_some(n as u8),
                        k + 1 == n,
                    )
                    .0
                })
                .collect();
            assert_eq!(
                crate::realtime::find(&commands::define_bit_images(&images)).count(),
                0,
                "{n} logos {w}x{h}"
            );
        }
    }

    #[test]
    fn stored_logo_headers_are_mended() {
        // 16 numbered logos, the first 32 dots wide: `FS q 16 4 …` is DLE EOT.
        let (b, m) = store_safe(Key::Number(1), Bitmap::new(32, 8), Some(16), false);
        assert_eq!(
            (b.w, m),
            (
                48,
                Mended {
                    cleared: 0,
                    rows: 0,
                    cols: 16
                }
            )
        );
        // NV graphics of 1029 bytes: the length is 0x0410, DLE EOT again.
        let (b, m) = store_safe(Key::Code(*b"A1"), Bitmap::new(168, 49), None, true);
        assert_eq!((b.h, m.rows), (50, 1));
        assert_eq!(
            crate::realtime::find(&commands::define_graphics(*b"A1", &b)).count(),
            0
        );
        // A drawer kick in a logo's dots loses one dot.
        let mut k = Bitmap::new(40, 1);
        for (i, byte) in [0x10u8, 0x14, 0x01, 0x00, 0x08].iter().enumerate() {
            for bit in 0..8 {
                if byte & (0x80 >> bit) != 0 {
                    k.ink((i * 8 + bit) as i64, 0);
                }
            }
        }
        let (b, m) = store_safe(Key::Code(*b"A1"), k, None, true);
        assert_eq!(m.cleared, 1);
        assert!(!b.get(3, 0));
    }

    fn err(src: &str) -> String {
        Printer::from_toml(src).unwrap_err()
    }

    #[test]
    fn keys() {
        assert_eq!(Key::parse("A1"), Ok(Key::Code(*b"A1")));
        assert_eq!(Key::parse("7"), Ok(Key::Number(7)));
        assert_eq!(Key::parse("255"), Ok(Key::Number(255)));
        for bad in ["0", "256", "A", "ABC", "é1", ""] {
            assert!(Key::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn reads_entries() {
        let p = Printer::from_toml("[logos]\nA1 = \"a.png\"\nB2 = { file = \"b.png\", dither = \"floyd\", width = \"40mm\", inverse = true }\n1 = { file = \"c.png\", stored = false }\n").unwrap();
        let a = p.logos.get(Key::Code(*b"A1")).unwrap();
        assert!(a.stored && a.dither == "threshold" && a.width.is_none());
        let b = p.logos.get(Key::Code(*b"B2")).unwrap();
        assert!(b.inverse && b.dither == "floyd" && b.width.as_deref() == Some("40mm"));
        assert!(!p.logos.get(Key::Number(1)).unwrap().stored);
        // Written back as given, and not at all when there are none.
        assert_eq!(Printer::from_toml(&p.to_toml()).unwrap(), p);
        assert!(!Printer::default().to_toml().contains("logos"));
    }

    #[test]
    fn problems_stop_the_settings() {
        let cases = [
            (
                "[logos]\nABC = \"a.png\"\n",
                "logos.ABC: `ABC` isn't a logo key",
            ),
            (
                "[logos]\n0 = \"a.png\"\n",
                "numbered logos go from 1 to 255",
            ),
            (
                "[logos]\n1 = \"a.png\"\n3 = \"c.png\"\n",
                "logos.3: numbered logos go 1, 2, 3… with no gaps, and 2 is missing",
            ),
            ("[logos]\n2 = \"a.png\"\n", "and 1 is missing"),
            (
                "[logos]\n1 = \"a.png\"\n01 = \"b.png\"\n",
                "the same key as `1`",
            ),
            (
                "[logos]\nA1 = { file = \"a.png\", size = 2 }\n",
                "unknown option `size`: a logo takes `file`, `stored`",
            ),
            ("[logos]\nA1 = { stored = false }\n", "needs `file`"),
            (
                "[logos]\nA1 = { file = \"a.png\", dither = \"blur\" }\n",
                "`dither` is one of threshold, floyd, ordered",
            ),
            (
                "[logos]\nA1 = { file = \"a.png\", width = \"3ch\" }\n",
                "isn't a width: use `mm`, `dots` or `%`",
            ),
            (
                "[logos]\nA1 = { file = \"a.png\", stored = \"no\" }\n",
                "`stored` is true or false",
            ),
            ("[logos]\nA1 = 3\n", "expected the picture's path"),
        ];
        for (src, want) in cases {
            let e = err(src);
            assert!(e.contains(want), "{src:?}: got {e}");
        }
    }

    #[test]
    fn a_missing_file_stops_loading() {
        let dir = std::env::temp_dir().join(format!("chit-logos-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p.toml");
        std::fs::write(&path, "[logos]\nA1 = \"nope.png\"\n").unwrap();
        let e = Printer::load(&path).unwrap_err();
        assert!(e.contains("logos.A1: can't read `nope.png`"), "{e}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn numbered_logos_are_padded_to_eight() {
        let b = Bitmap::new(10, 3);
        let p = pad8(&b);
        assert_eq!((p.w, p.h), (16, 8));
    }
}
