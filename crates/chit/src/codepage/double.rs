//! The printer's double-byte characters: Chinese, Japanese or Korean in
//! its own font, read two bytes at a time while double-byte ("Kanji")
//! mode is on (`FS &` on, `FS .` off).
//!
//! The printer settings name the set its font has, one per printer:
//!
//! ```toml
//! double_byte = "gbk"
//! ```
//!
//! Only full-width characters (CJK ideographs, kana, Hangul, CJK
//! punctuation, full-width forms) print from it, and only those the set
//! holds in two bytes: they take two Font A cells (24 dots at `1x`).
//! Narrow characters (Latin, Greek, box drawing) the set also has stay on
//! the code pages, where they're one cell wide as written.

use std::fmt;

use encoding_rs::Encoding;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A double-byte character set a printer's font can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoubleByte {
    /// Simplified Chinese, GB 2312 (EUC-CN): both bytes 0xA1-0xFE.
    Gb2312,
    /// Simplified and traditional Chinese, GBK: GB 18030's two-byte part.
    /// Its four-byte characters aren't sent: printers' fonts don't have
    /// them. Settings that say `gb18030` mean this set, with a warning.
    Gbk,
    /// Traditional Chinese, Big5.
    Big5,
    /// Japanese, Shift-JIS: the JIS X 0208 characters (kanji levels 1 and
    /// 2, kana, symbols). chit selects it with `FS C 1` and puts JIS
    /// (`FS C 0`, Epson's default) back after, unless the printer `lacks`
    /// `FS C`.
    ShiftJis,
    /// Korean, KS C 5601 (KS X 1001, EUC-KR): the 2,350 Hangul syllables
    /// and the hanja it has, both bytes 0xA1-0xFE.
    Ksc5601,
}

impl DoubleByte {
    pub const ALL: [DoubleByte; 5] = [
        DoubleByte::Gb2312,
        DoubleByte::Gbk,
        DoubleByte::Big5,
        DoubleByte::ShiftJis,
        DoubleByte::Ksc5601,
    ];

    /// The name the settings use.
    pub fn name(self) -> &'static str {
        match self {
            DoubleByte::Gb2312 => "gb2312",
            DoubleByte::Gbk => "gbk",
            DoubleByte::Big5 => "big5",
            DoubleByte::ShiftJis => "shift_jis",
            DoubleByte::Ksc5601 => "ks_c_5601",
        }
    }

    /// How `chit explain` names it.
    pub fn title(self) -> &'static str {
        match self {
            DoubleByte::Gb2312 => "GB2312",
            DoubleByte::Gbk => "GBK",
            DoubleByte::Big5 => "Big5",
            DoubleByte::ShiftJis => "Shift-JIS",
            DoubleByte::Ksc5601 => "KS C 5601",
        }
    }

    pub fn from_name(s: &str) -> Option<DoubleByte> {
        DoubleByte::ALL.into_iter().find(|d| d.name() == s)
    }

    fn encoding(self) -> &'static Encoding {
        match self {
            DoubleByte::Gb2312 => encoding_rs::GBK,
            DoubleByte::Gbk => encoding_rs::GB18030,
            DoubleByte::Big5 => encoding_rs::BIG5,
            DoubleByte::ShiftJis => encoding_rs::SHIFT_JIS,
            DoubleByte::Ksc5601 => encoding_rs::EUC_KR,
        }
    }

    /// Is a two-byte code in this set, as printers' fonts have it? The
    /// encoders cover more (GBK, Big5-HKSCS's encoder side, Windows-31J,
    /// UHC); this keeps to the standard sets.
    fn holds(self, b: [u8; 2]) -> bool {
        let hi = |x: u8| (0xA1..=0xFE).contains(&x);
        match self {
            DoubleByte::Gb2312 => (0xA1..=0xF7).contains(&b[0]) && hi(b[1]),
            DoubleByte::Gbk => {
                (0x81..=0xFE).contains(&b[0]) && matches!(b[1], 0x40..=0x7E | 0x80..=0xFE)
            }
            DoubleByte::Big5 => {
                (0xA1..=0xF9).contains(&b[0]) && matches!(b[1], 0x40..=0x7E | 0xA1..=0xFE)
            }
            // JIS X 0208: rows 1-8 (0x81-0x84) and 16-84 (0x88-0x9F, 0xE0-0xEA).
            DoubleByte::ShiftJis => {
                matches!(b[0], 0x81..=0x84 | 0x88..=0x9F | 0xE0..=0xEA)
                    && matches!(b[1], 0x40..=0x7E | 0x80..=0xFC)
            }
            DoubleByte::Ksc5601 => hi(b[0]) && hi(b[1]),
        }
    }

    /// The two bytes for `c`, if it's a full-width character this set has.
    pub(crate) fn encode(self, c: char) -> Option<[u8; 2]> {
        if !wide(c) {
            return None;
        }
        let mut buf = [0; 4];
        let (bytes, _, bad) = self.encoding().encode(c.encode_utf8(&mut buf));
        match (&*bytes, bad) {
            (&[a, b], false) if self.holds([a, b]) => Some([a, b]),
            _ => None,
        }
    }

    /// The bytes for `text`, every character of which [`DoubleByte::encode`]
    /// has; one it hasn't is sent as the set's full-width `？`.
    pub(crate) fn encode_str(self, text: &str) -> Vec<u8> {
        text.chars()
            .flat_map(|c| {
                self.encode(c)
                    .or_else(|| self.encode('？'))
                    .unwrap_or(*b"??")
            })
            .collect()
    }

    /// Does `b` start a character of more than one byte, in double-byte
    /// mode?
    pub(crate) fn is_lead(self, b: u8) -> bool {
        match self {
            DoubleByte::Gb2312 | DoubleByte::Ksc5601 => (0xA1..=0xFE).contains(&b),
            DoubleByte::Gbk | DoubleByte::Big5 => (0x81..=0xFE).contains(&b),
            DoubleByte::ShiftJis => matches!(b, 0x81..=0x9F | 0xE0..=0xFC),
        }
    }

    /// How many bytes the character starting `bytes` (a lead byte, then
    /// what followed) takes: 4 for GB18030's four-byte codes, else 2.
    pub(crate) fn len(self, bytes: &[u8]) -> usize {
        match (self, bytes.get(1)) {
            (DoubleByte::Gbk, Some(0x30..=0x39)) => 4,
            _ => 2,
        }
    }

    /// The character `bytes` print as, if the set has one there.
    pub(crate) fn decode(self, bytes: &[u8]) -> Option<char> {
        let s = self
            .encoding()
            .decode_without_bom_handling_and_without_replacement(bytes)?;
        let mut cs = s.chars();
        match (cs.next(), cs.next()) {
            (Some(c), None) => Some(c),
            _ => None,
        }
    }

    /// The character JIS X 0208 bytes print as (Epson's `FS C 0`, both
    /// bytes 0x21-0x7E), read as the Shift-JIS they stand for.
    pub(crate) fn decode_jis(bytes: [u8; 2]) -> Option<char> {
        let [j1, j2] = bytes;
        if !(0x21..=0x7E).contains(&j1) || !(0x21..=0x7E).contains(&j2) {
            return None;
        }
        let s1 = j1.div_ceil(2) + if j1 <= 0x5E { 0x70 } else { 0xB0 };
        let s2 = if j1 % 2 == 1 {
            j2 + if j2 <= 0x5F { 0x1F } else { 0x20 }
        } else {
            j2 + 0x7E
        };
        DoubleByte::ShiftJis.decode(&[s1, s2])
    }
}

/// What `double_byte = "gbk"` was first called. Still read, meaning the
/// same: chit sends only GB 18030's two-byte part, which is GBK.
pub const OLD_GBK: &str = "gb18030";

impl fmt::Display for DoubleByte {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl Serialize for DoubleByte {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for DoubleByte {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        // GBK's old name, read as it: `Printer::from_toml` warns.
        if s == OLD_GBK {
            return Ok(DoubleByte::Gbk);
        }
        DoubleByte::from_name(&s).ok_or_else(|| {
            let names: Vec<String> = DoubleByte::ALL
                .iter()
                .map(|d| format!("`{}`", d.name()))
                .collect();
            serde::de::Error::custom(format!(
                "double_byte: no double-byte set is called `{s}`: it's one of {}",
                names.join(", ")
            ))
        })
    }
}

/// The size of the printer's double-byte characters at `1x`, in dots
/// (`double_byte_size = "24x24"`): what a character steps across and how
/// tall it is. Most printers' are 24x24, two Font A cells; some 58 mm
/// printers' are 16x16 or 20x20.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CellSize {
    pub w: u8,
    pub h: u8,
}

impl CellSize {
    /// The sizes a setting may say, each way, in dots.
    const RANGE: std::ops::RangeInclusive<u8> = 8..=48;

    pub fn is_default(&self) -> bool {
        *self == CellSize::default()
    }
}

impl Default for CellSize {
    fn default() -> Self {
        CellSize { w: 24, h: 24 }
    }
}

impl fmt::Display for CellSize {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}x{}", self.w, self.h)
    }
}

impl Serialize for CellSize {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for CellSize {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        let dots = |t: &str| {
            t.trim()
                .parse::<u8>()
                .ok()
                .filter(|n| CellSize::RANGE.contains(n))
        };
        match s.split_once('x').map(|(w, h)| (dots(w), dots(h))) {
            Some((Some(w), Some(h))) => Ok(CellSize { w, h }),
            _ => Err(serde::de::Error::custom(format!(
                "double_byte_size: `{s}` isn't a size: write width x height in dots, each {} to {}, e.g. \"24x24\" or \"16x16\"",
                CellSize::RANGE.start(),
                CellSize::RANGE.end()
            ))),
        }
    }
}

/// Is `c` full-width: two cells wide in East Asian text (Unicode's East
/// Asian Width W or F)? The ranges that hold the CJK sets' characters.
pub fn wide(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x115F       // Hangul Jamo, leading consonants
        | 0x2E80..=0x303E     // CJK radicals, Kangxi, ideographic description, CJK symbols and punctuation
        | 0x3041..=0x33FF     // hiragana, katakana, bopomofo, Hangul compatibility Jamo, kanbun, CJK compatibility
        | 0x3400..=0x4DBF     // CJK extension A
        | 0x4E00..=0x9FFF     // CJK unified ideographs
        | 0xA000..=0xA4CF     // Yi
        | 0xAC00..=0xD7A3     // Hangul syllables
        | 0xF900..=0xFAFF     // CJK compatibility ideographs
        | 0xFE30..=0xFE4F     // CJK compatibility forms
        | 0xFF01..=0xFF60     // full-width forms
        | 0xFFE0..=0xFFE6     // full-width signs
        | 0x20000..=0x3FFFD) // CJK extensions B on
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_each_set() {
        assert_eq!(DoubleByte::Gb2312.encode('中'), Some([0xD6, 0xD0]));
        assert_eq!(DoubleByte::Gbk.encode('中'), Some([0xD6, 0xD0]));
        // 飯 is GBK, not GB 2312.
        assert_eq!(DoubleByte::Gb2312.encode('飯'), None);
        assert_eq!(DoubleByte::Gbk.encode('飯'), Some([0xEF, 0x88]));
        // Four bytes in GB 18030: not sent.
        assert_eq!(DoubleByte::Gbk.encode('똠'), None);
        assert_eq!(DoubleByte::Big5.encode('東'), Some([0xAA, 0x46]));
        assert_eq!(DoubleByte::ShiftJis.encode('東'), Some([0x93, 0x8C]));
        assert_eq!(DoubleByte::ShiftJis.encode('あ'), Some([0x82, 0xA0]));
        assert_eq!(DoubleByte::Ksc5601.encode('한'), Some([0xC7, 0xD1]));
        // UHC has it; KS C 5601 doesn't.
        assert_eq!(DoubleByte::Ksc5601.encode('똠'), None);
        // Narrow characters stay on the code pages, and half-width kana aren't two bytes.
        assert_eq!(DoubleByte::Gb2312.encode('α'), None);
        assert_eq!(DoubleByte::ShiftJis.encode('ｱ'), None);
        assert_eq!(DoubleByte::Gb2312.encode('a'), None);
    }

    #[test]
    fn decodes_what_it_encodes() {
        for d in DoubleByte::ALL {
            for c in "中東あ한，".chars() {
                if let Some(b) = d.encode(c) {
                    assert!(d.is_lead(b[0]), "{d} {c}");
                    assert_eq!(d.len(&b), 2);
                    assert_eq!(d.decode(&b), Some(c), "{d} {c}");
                }
            }
        }
        assert_eq!(DoubleByte::Gbk.len(&[0x81, 0x30]), 4);
        assert_eq!(
            DoubleByte::Gbk.decode(&[0x81, 0x30, 0x81, 0x30]),
            Some('\u{80}')
        );
        // JIS 0x3B 0x7A is 東, as Shift-JIS 0x93 0x8C.
        assert_eq!(DoubleByte::decode_jis([0x45, 0x6C]), Some('東'));
    }

    #[test]
    fn names() {
        for d in DoubleByte::ALL {
            assert_eq!(DoubleByte::from_name(d.name()), Some(d));
        }
    }
}
