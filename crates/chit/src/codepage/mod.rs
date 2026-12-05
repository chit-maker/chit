//! Code pages: which character each byte prints as, for each page the
//! printer has (`ESC t n`).
//!
//! A page's characters are a published standard; the number that selects
//! it is the printer's. The printer settings' `[codepages]` say which pages
//! this printer has, the number for each, and where its copy differs (a
//! change to `""`: nothing usable there, so that character is drawn):
//!
//! ```toml
//! [codepages]
//! cp437  = 0
//! cp1252 = { page = 16, changes = { 0xA4 = "" } }
//! cp850  = { page = 2, changes = { 0xD5 = "€" } }
//!
//! [codepages.katakana]
//! page = 1
//! base = "cp437"
//! chars = { 0xA1 = "｡", 0xB1 = "ｱ" }
//! ```
//!
//! Everything else asks this module: the planner which page has a
//! character, the emitter the bytes, the preview what a byte prints as.

pub mod double;
mod tables;

pub use double::DoubleByte;

use serde::de::{self, Deserializer, MapAccess, Visitor};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};

/// The printer's code pages, in the order the settings list them: the
/// order a character's page is preferred in.
#[derive(Clone, Debug, PartialEq)]
pub struct CodePages {
    pages: Vec<CodePage>,
}

/// One code page: its name, the `ESC t` number, and what each byte prints.
#[derive(Clone, Debug, PartialEq)]
pub struct CodePage {
    pub name: String,
    pub page: u8,
    chars: [Option<char>; 256],
    /// The entry as written, so the settings are written back unchanged.
    written: toml::Value,
}

impl CodePage {
    /// The byte for `c` on this page, if it has `c`.
    pub(crate) fn encode(&self, c: char) -> Option<u8> {
        self.chars
            .iter()
            .position(|&x| x == Some(c))
            .map(|b| b as u8)
    }

    /// What byte `b` prints as on this page, if anything.
    pub(crate) fn decode(&self, b: u8) -> Option<char> {
        self.chars[b as usize]
    }

    /// How many characters from the start of `text` this page has.
    fn reach(&self, text: &[char]) -> usize {
        text.iter()
            .take_while(|&&c| self.encode(c).is_some())
            .count()
    }
}

impl Default for CodePages {
    /// Only CP437, as `ESC t 0`: what every ESC/POS printer starts in.
    fn default() -> Self {
        let written = toml::Value::Integer(0);
        CodePages {
            pages: vec![CodePage {
                name: "cp437".into(),
                page: 0,
                chars: standard("cp437").unwrap(),
                written,
            }],
        }
    }
}

impl CodePages {
    pub(crate) fn is_default(&self) -> bool {
        *self == CodePages::default()
    }

    /// The pages, in preference order.
    pub fn iter(&self) -> impl Iterator<Item = &CodePage> {
        self.pages.iter()
    }

    /// The page `ESC t n` selects, if the settings list it.
    pub fn get(&self, n: u8) -> Option<&CodePage> {
        self.pages.iter().find(|p| p.page == n)
    }

    /// Can `c` print natively, from any page?
    pub(crate) fn has(&self, c: char) -> bool {
        self.pages.iter().any(|p| p.encode(c).is_some())
    }

    /// The page (its `ESC t` number) to print each character of `text` in,
    /// starting on page `start`; `None` if a character is on no page.
    ///
    /// It stays on a page while the page has the characters. When it must
    /// switch, it takes the page that goes on longest, which makes the
    /// fewest switches; between equals, the one listed first.
    pub(crate) fn choose(&self, text: &[char], start: u8) -> Option<Vec<u8>> {
        let mut cur = self.get(start);
        let mut out = Vec::with_capacity(text.len());
        for (i, &c) in text.iter().enumerate() {
            if cur.is_none_or(|p| p.encode(c).is_none()) {
                let rest = &text[i..];
                // `max_by_key` keeps the last of equals, so go from the back.
                cur = Some(
                    self.pages
                        .iter()
                        .rev()
                        .filter(|p| p.encode(c).is_some())
                        .max_by_key(|p| p.reach(rest))?,
                );
            }
            out.push(cur?.page);
        }
        Some(out)
    }

    /// The bytes for `text` on page `n`. Every character must be on it
    /// ([`CodePages::choose`] sees to that); one that isn't is sent as `?`.
    pub(crate) fn encode(&self, n: u8, text: &str) -> Vec<u8> {
        let page = self.get(n);
        text.chars()
            .map(|c| page.and_then(|p| p.encode(c)).unwrap_or(b'?'))
            .collect()
    }

    /// What byte `b` prints as with `ESC t n` selected, and whether page `n`
    /// is one the settings list. A page they don't list is shown as CP437;
    /// a byte the page leaves undefined as `?`.
    pub(crate) fn decode(&self, n: u8, b: u8) -> (char, bool) {
        match self.get(n) {
            Some(p) => (p.decode(b).unwrap_or('?'), true),
            None => (standard("cp437").unwrap()[b as usize].unwrap_or('?'), false),
        }
    }

    /// Read `[codepages]` from its entries, in the order written.
    fn from_entries(entries: Vec<(String, toml::Value)>) -> Result<CodePages, String> {
        if entries.is_empty() {
            return Err("`[codepages]` lists no pages: list at least one, e.g. `cp437 = 0`".into());
        }
        let mut pages: Vec<CodePage> = Vec::new();
        for (name, v) in entries {
            let p = read_page(&name, v).map_err(|e| format!("codepages.{name}: {e}"))?;
            if let Some(other) = pages.iter().find(|o| o.page == p.page) {
                return Err(format!(
                    "codepages.{name}: page {} is already `{}`: each page has one number",
                    p.page, other.name
                ));
            }
            pages.push(p);
        }
        Ok(CodePages { pages })
    }
}

/// The names of the built-in standard pages.
pub fn standard_names() -> impl Iterator<Item = &'static str> {
    tables::STANDARD.iter().map(|(n, _)| *n)
}

/// What bytes 0x80-0xFF are on a built-in standard page (for reading text
/// files written in it, [`crate::source::Encoding`]).
pub(crate) fn standard_high(name: &str) -> Option<&'static [Option<char>; 128]> {
    tables::STANDARD
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, high)| high)
}

/// A built-in standard page's table: ASCII, then the generated 0x80-0xFF.
fn standard(name: &str) -> Option<[Option<char>; 256]> {
    let (_, high) = tables::STANDARD.iter().find(|(n, _)| *n == name)?;
    let mut t = ascii();
    t[0x80..].copy_from_slice(high);
    Some(t)
}

/// Printable ASCII at 0x20-0x7E, and nothing else.
fn ascii() -> [Option<char>; 256] {
    let mut t = [None; 256];
    for b in 0x20..0x7F_u8 {
        t[b as usize] = Some(b as char);
    }
    t
}

/// One `[codepages]` entry: `name = n`, or a table.
fn read_page(name: &str, v: toml::Value) -> Result<CodePage, String> {
    let builtin = standard(name);
    let (page, chars) = match (&v, builtin) {
        (toml::Value::Integer(n), Some(t)) => (page_number(*n)?, t),
        (toml::Value::Integer(_), None) => {
            return Err(format!("no standard page is called `{name}` (they are {}); a page of your own needs `page` and `chars`", standard_names().collect::<Vec<_>>().join(", ")))
        }
        (toml::Value::Table(t), Some(mut chars)) => {
            only_keys(t, &["page", "changes"], "a standard page")?;
            set_bytes(&mut chars, t.get("changes"), "changes")?;
            (page_number(required_int(t)?)?, chars)
        }
        (toml::Value::Table(t), None) => {
            only_keys(t, &["page", "base", "chars"], "a page of your own")?;
            let mut chars = match t.get("base") {
                None => ascii(),
                Some(toml::Value::String(b)) => standard(b).ok_or_else(|| format!("no standard page is called `{b}`, for `base` (they are {})", standard_names().collect::<Vec<_>>().join(", ")))?,
                Some(_) => return Err("`base` is the name of a standard page, like `base = \"cp437\"`".into()),
            };
            if t.get("chars").is_none() {
                return Err("a page of your own needs `chars`: the characters it has, like `chars = { 0xA1 = \"｡\" }`".into());
            }
            set_bytes(&mut chars, t.get("chars"), "chars")?;
            (page_number(required_int(t)?)?, chars)
        }
        _ => return Err("expected the page number (`cp1252 = 16`) or a table (`{ page = 19, changes = { … } }`)".into()),
    };
    Ok(CodePage {
        name: name.to_owned(),
        page,
        chars,
        written: v,
    })
}

/// An `ESC t` number: 0 to 255.
fn page_number(n: i64) -> Result<u8, String> {
    u8::try_from(n).map_err(|_| format!("page {n} can't be sent: `ESC t` takes 0 to 255"))
}

fn required_int(t: &toml::Table) -> Result<i64, String> {
    match t.get("page") {
        Some(toml::Value::Integer(n)) => Ok(*n),
        Some(_) => Err("`page` is a number, the one `ESC t` selects it with".into()),
        None => Err("needs `page`: the number `ESC t` selects it with".into()),
    }
}

fn only_keys(t: &toml::Table, allowed: &[&str], what: &str) -> Result<(), String> {
    match t.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(format!(
            "unknown option `{k}`: {what} takes {}",
            allowed
                .iter()
                .map(|a| format!("`{a}`"))
                .collect::<Vec<_>>()
                .join(", ")
        )),
        None => Ok(()),
    }
}

/// Put `changes` or `chars` (`{ 0xD5 = "€" }`) into the table. A change
/// may be `""`: the printer has nothing usable at that byte.
fn set_bytes(
    chars: &mut [Option<char>; 256],
    v: Option<&toml::Value>,
    key: &str,
) -> Result<(), String> {
    let Some(v) = v else { return Ok(()) };
    let toml::Value::Table(t) = v else {
        return Err(format!(
            "`{key}` is a table of bytes and characters, like `{key} = {{ 0xD5 = \"€\" }}`"
        ));
    };
    for (k, c) in t {
        let b = byte_key(k).map_err(|e| format!("`{key}`: {e}"))?;
        chars[b as usize] = match c {
            toml::Value::String(s) if s.chars().count() == 1 => s.chars().next(),
            // Nothing usable at that byte on this printer: its character is drawn.
            toml::Value::String(s) if s.is_empty() && key == "changes" => None,
            _ => {
                let empty = match key {
                    "changes" => format!(", or `{k} = \"\"` if it prints nothing usable"),
                    _ => String::new(),
                };
                return Err(format!(
                    "`{key}`: {k} should be one character, like `{k} = \"€\"`{empty}"
                ));
            }
        };
    }
    Ok(())
}

/// A byte written as a key: `0xD5` (or `"0xD5"`, which TOML reads the same).
fn byte_key(k: &str) -> Result<u8, String> {
    let hex = k
        .strip_prefix("0x")
        .or_else(|| k.strip_prefix("0X"))
        .filter(|h| (1..=2).contains(&h.len()) && h.chars().all(|c| c.is_ascii_hexdigit()));
    let Some(hex) = hex else {
        return Err(if k.starts_with("0x") || k.starts_with("0X") {
            format!("`{k}` isn't a byte: they go from 0x20 to 0xFF")
        } else {
            format!("`{k}` isn't a byte: write bytes in hex, like `0xD5`")
        });
    };
    let b = u8::from_str_radix(hex, 16).unwrap();
    if b < 0x20 {
        return Err(format!(
            "`{k}` is a control code, not a character: bytes go from 0x20 to 0xFF"
        ));
    }
    Ok(b)
}

impl<'de> Deserialize<'de> for CodePages {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = CodePages;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a table of code pages, like `cp437 = 0`")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<CodePages, A::Error> {
                let mut entries = Vec::new();
                while let Some(e) = m.next_entry::<String, toml::Value>()? {
                    entries.push(e);
                }
                CodePages::from_entries(entries).map_err(de::Error::custom)
            }
        }
        d.deserialize_map(V)
    }
}

impl Serialize for CodePages {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(self.pages.len()))?;
        for p in &self.pages {
            m.serialize_entry(&p.name, &p.written)?;
        }
        m.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(src: &str) -> Result<CodePages, String> {
        #[derive(Deserialize)]
        struct S {
            codepages: CodePages,
        }
        toml::from_str::<S>(src)
            .map(|s| s.codepages)
            .map_err(|e| e.to_string())
    }

    fn err(src: &str) -> String {
        read(src).unwrap_err()
    }

    #[test]
    fn cp437_is_the_default() {
        let d = CodePages::default();
        assert_eq!(d.get(0).unwrap().encode('ü'), Some(0x81));
        assert_eq!(d.encode(0, "Aü£─"), vec![b'A', 0x81, 0x9C, 0xC4]);
        assert!(!d.has('€'));
        assert_eq!(d.decode(0, 0x9C), ('£', true));
    }

    #[test]
    fn listed_in_order_written() {
        let p = read("[codepages]\ncp1252 = 16\ncp437 = 0\n[codepages.mine]\npage = 1\nchars = { 0xA1 = \"｡\" }\n").unwrap();
        let names: Vec<_> = p.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["cp1252", "cp437", "mine"]);
    }

    #[test]
    fn changes_and_custom_pages() {
        let p = read("[codepages]\ncp858 = { page = 19, changes = { 0xD5 = \"Ω\" } }\nk = { page = 1, chars = { \"0xA1\" = \"｡\" } }\nb = { page = 2, base = \"cp437\", chars = { 0xa1 = \"｢\" } }\n").unwrap();
        assert_eq!(p.get(19).unwrap().decode(0xD5), Some('Ω'));
        assert_eq!(p.get(19).unwrap().decode(0x80), Some('Ç'));
        assert_eq!(p.get(1).unwrap().decode(0xA1), Some('｡'));
        assert_eq!(p.get(1).unwrap().decode(0x80), None);
        assert_eq!(p.get(1).unwrap().decode(b'A'), Some('A'));
        assert_eq!(p.get(2).unwrap().decode(0xA1), Some('｢'));
        assert_eq!(p.get(2).unwrap().decode(0x80), Some('Ç'));
    }

    /// A change to `""`: the byte prints nothing usable, so its character
    /// isn't on the page any more, and a line with it is drawn.
    #[test]
    fn a_change_can_empty_a_byte() {
        let p =
            read("[codepages]\ncp1252 = { page = 16, changes = { 0xA4 = \"\", 0xB5 = \"\" } }\n")
                .unwrap();
        let page = p.get(16).unwrap();
        assert_eq!(page.decode(0xA4), None);
        assert_eq!(page.encode('¤'), None);
        assert_eq!(page.encode('µ'), None);
        assert_eq!(page.encode('€'), Some(0x80));
        assert!(!p.has('¤'));
        // Only a change: a page of your own lists what it has.
        let e = err("[codepages]\nk = { page = 1, chars = { 0xA1 = \"\" } }\n");
        assert!(e.contains("0xA1 should be one character"), "{e}");
        assert!(!e.contains("prints nothing usable"), "{e}");
        let e = err("[codepages]\ncp437 = { page = 0, changes = { 0xA1 = \"ab\" } }\n");
        assert!(
            e.contains("or `0xA1 = \"\"` if it prints nothing usable"),
            "{e}"
        );
    }

    #[test]
    fn chooses_fewest_switches_then_listed_order() {
        let p = read("[codepages]\ncp437 = 0\ncp1252 = 16\ncp866 = 17\n").unwrap();
        let text = |s: &str| s.chars().collect::<Vec<_>>();
        // ASCII stays where it is.
        assert_eq!(p.choose(&text("ab"), 16), Some(vec![16, 16]));
        // é is on both: the first listed, unless the other goes further.
        assert_eq!(p.choose(&text("é"), 5), Some(vec![0]));
        assert_eq!(p.choose(&text("é €"), 5), Some(vec![16, 16, 16]));
        // Already on a page with é: stay, and switch for €.
        assert_eq!(p.choose(&text("é €"), 0), Some(vec![0, 0, 16]));
        assert_eq!(p.choose(&text("€ Ж"), 0), Some(vec![16, 16, 17]));
        assert_eq!(p.choose(&text("→"), 0), None);
        // A page not listed: switch at the first character.
        assert_eq!(p.choose(&text("a"), 5), Some(vec![0]));
    }

    #[test]
    fn written_back_as_given() {
        let src = "[codepages]\ncp1252 = 16\ncp858 = { page = 19, changes = { 0xD5 = \"€\" } }\n";
        let p = read(src).unwrap();
        #[derive(Serialize)]
        struct S<'a> {
            codepages: &'a CodePages,
        }
        let back = toml::to_string(&S { codepages: &p }).unwrap();
        assert_eq!(read(&back).unwrap(), p);
    }

    #[test]
    fn problems_are_reported() {
        let cases = [
            ("[codepages]\n", "lists no pages"),
            (
                "[codepages]\ncp9999 = 3\n",
                "no standard page is called `cp9999`",
            ),
            ("[codepages]\ncp437 = 256\n", "page 256 can't be sent"),
            ("[codepages]\ncp437 = -1\n", "page -1 can't be sent"),
            (
                "[codepages]\ncp437 = 0\ncp850 = 0\n",
                "codepages.cp850: page 0 is already `cp437`",
            ),
            (
                "[codepages]\ncp858 = { page = 19, chnages = {} }\n",
                "unknown option `chnages`: a standard page takes `page`, `changes`",
            ),
            (
                "[codepages]\nk = { page = 1, changes = {} }\n",
                "unknown option `changes`: a page of your own takes `page`, `base`, `chars`",
            ),
            (
                "[codepages]\nk = { page = 1, base = \"cp000\", chars = {} }\n",
                "no standard page is called `cp000`, for `base`",
            ),
            ("[codepages]\nk = { page = 1 }\n", "needs `chars`"),
            ("[codepages]\nk = { chars = {} }\n", "needs `page`"),
            (
                "[codepages]\nk = { page = 1, chars = { 0xA1 = \"ab\" } }\n",
                "`chars`: 0xA1 should be one character",
            ),
            (
                "[codepages]\nk = { page = 1, chars = { 0xA1 = \"\" } }\n",
                "should be one character",
            ),
            (
                "[codepages]\nk = { page = 1, chars = { 0x100 = \"a\" } }\n",
                "`0x100` isn't a byte: they go from 0x20 to 0xFF",
            ),
            (
                "[codepages]\nk = { page = 1, chars = { 161 = \"a\" } }\n",
                "write bytes in hex",
            ),
            (
                "[codepages]\nk = { page = 1, chars = { 0x0A = \"a\" } }\n",
                "is a control code",
            ),
            ("[codepages]\ncp437 = \"0\"\n", "expected the page number"),
        ];
        for (src, want) in cases {
            let e = err(src);
            assert!(e.contains(want), "{src:?}: got {e}");
        }
    }

    #[test]
    fn standard_tables_are_whole() {
        // Generated from unicode.org: spot checks against the published pages.
        assert_eq!(standard("cp858").unwrap()[0xD5], Some('€'));
        assert_eq!(standard("cp850").unwrap()[0xD5], Some('ı'));
        assert_eq!(standard("cp1252").unwrap()[0x80], Some('€'));
        assert_eq!(standard("cp1252").unwrap()[0x81], None);
        assert_eq!(standard("cp866").unwrap()[0x80], Some('А'));
        assert_eq!(standard("cp852").unwrap()[0xA5], Some('ą'));
    }
}
