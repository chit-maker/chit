//! Where chit reads files from: the disk, or files the caller hands over.
//!
//! Every file a run reads goes through a [`Source`]: `{include}` and
//! `{import}` files and `{image}` pictures through [`crate::Options::source`],
//! the printer's fonts and logos through [`crate::Printer::source`]. On the
//! disk these are the plain `std` calls. In memory (a browser, which has no
//! files) the caller supplies each file's bytes by path, and paths are
//! compared after `.` and `..` are taken out, so `a/../b.png` is `b.png`.
//!
//! A text file (a chit, an `{include}`, printer settings) is read from its
//! bytes by [`decode`]: UTF-8 or UTF-16 as written, anything else as
//! Windows-1252 with a warning, unless the caller names its [`Encoding`].

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use crate::diag::{self, Diag, Span};

/// Why a file in memory can't be read: the caller didn't give it.
pub const NOT_GIVEN: &str = "not among the files given";

#[derive(Clone, Default, PartialEq)]
pub enum Source {
    /// The file system.
    #[default]
    Disk,
    /// Files by path, as the caller gave them.
    Memory(Arc<BTreeMap<PathBuf, Vec<u8>>>),
}

impl fmt::Debug for Source {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Source::Disk => f.write_str("Disk"),
            Source::Memory(m) => f
                .debug_tuple("Memory")
                .field(&m.keys().collect::<Vec<_>>())
                .finish(),
        }
    }
}

/// Why [`Source::read_named`] won't read a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A device, a pipe or a folder.
    NotAFile,
    /// Over [`crate::limits::MAX_FILE_BYTES`].
    TooLarge,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Refused::NotAFile => "it isn't a regular file",
            Refused::TooLarge => "it's over chit's limit of 32 MB for a file",
        })
    }
}

impl std::error::Error for Refused {}

impl Refused {
    /// The guard's refusal in `e`, if that's why it failed.
    pub fn of(e: &io::Error) -> Option<Refused> {
        e.get_ref()?.downcast_ref::<Refused>().copied()
    }

    /// The problem for file `spec`, named at `at`.
    pub fn diag(self, at: Span, spec: &str) -> Diag {
        Diag::error(
            diag::FILE_TOO_LARGE,
            at,
            format!("`{spec}` isn't read: {self}, so nothing is printed"),
        )
        .help(match self {
            Refused::NotAFile => "name a file, not a device, a pipe or a folder",
            Refused::TooLarge => "make the file smaller: a picture for a receipt needs far less",
        })
    }
}

impl Source {
    /// Files in memory, by path.
    pub fn memory<P: AsRef<Path>>(files: impl IntoIterator<Item = (P, Vec<u8>)>) -> Source {
        Source::Memory(Arc::new(
            files
                .into_iter()
                .map(|(p, b)| (normal(p.as_ref()), b))
                .collect(),
        ))
    }

    /// A file's bytes: from the disk, or from the files given. An error
    /// says what went wrong in chit's words ([`plain`]).
    pub fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        match self {
            Source::Disk => std::fs::read(path).map_err(plain),
            Source::Memory(m) => m
                .get(&normal(path))
                .cloned()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, NOT_GIVEN)),
        }
    }

    /// A file a chit names (`{include}`, `{import}`, `{image}`): only a
    /// regular file, of at most [`crate::limits::MAX_FILE_BYTES`]. A
    /// device or a pipe could be read for ever. Refused, the error holds a
    /// [`Refused`].
    pub(crate) fn read_named(&self, path: &Path) -> io::Result<Vec<u8>> {
        use std::io::Read;
        let most = crate::limits::MAX_FILE_BYTES;
        let refuse = |r: Refused| Err(io::Error::other(r));
        match self {
            Source::Disk => {
                let meta = std::fs::metadata(path).map_err(plain)?;
                if !meta.is_file() {
                    return refuse(Refused::NotAFile);
                }
                if meta.len() > most {
                    return refuse(Refused::TooLarge);
                }
                // It may have grown since: read no more than the limit allows.
                let mut bytes = Vec::new();
                std::fs::File::open(path)
                    .map_err(plain)?
                    .take(most + 1)
                    .read_to_end(&mut bytes)
                    .map_err(plain)?;
                if bytes.len() as u64 > most {
                    return refuse(Refused::TooLarge);
                }
                Ok(bytes)
            }
            Source::Memory(_) => {
                let bytes = self.read(path)?;
                if bytes.len() as u64 > most {
                    return refuse(Refused::TooLarge);
                }
                Ok(bytes)
            }
        }
    }

    pub(crate) fn is_file(&self, path: &Path) -> bool {
        match self {
            Source::Disk => path.is_file(),
            Source::Memory(m) => m.contains_key(&normal(path)),
        }
    }

    /// The one name a file has, so the same file reached two ways is
    /// known as one: resolved on the disk, `.` and `..` taken out in memory.
    pub(crate) fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        match self {
            Source::Disk => path.canonicalize(),
            Source::Memory(_) => Ok(normal(path)),
        }
    }
}

/// `e` said in chit's words where its kind is a common one (a file that
/// isn't there, a refused connection), so a problem reads the same on
/// every system: each system words these its own way. An error that
/// already carries its own message, and a rare kind, keep theirs. The
/// kind is kept.
pub(crate) fn plain(e: io::Error) -> io::Error {
    if e.get_ref().is_some() {
        return e;
    }
    match words(e.kind()) {
        Some(w) => io::Error::new(e.kind(), w),
        None => e,
    }
}

/// What chit says for an error of kind `k`, if it's one chit words itself.
fn words(k: io::ErrorKind) -> Option<&'static str> {
    use io::ErrorKind as K;
    Some(match k {
        K::NotFound => "there's no such file",
        K::PermissionDenied => "permission denied",
        K::AlreadyExists => "it already exists",
        K::IsADirectory => "it's a folder",
        K::NotADirectory => "part of the path isn't a folder",
        K::InvalidFilename => "the name isn't one a file can have",
        K::ReadOnlyFilesystem => "the disk is read-only",
        K::StorageFull => "the disk is full",
        K::ResourceBusy => "it's busy",
        K::ConnectionRefused => "the connection was refused",
        K::ConnectionReset => "the connection was reset",
        K::ConnectionAborted => "the connection was dropped",
        K::NotConnected => "not connected",
        K::BrokenPipe => "the other end has closed",
        K::TimedOut => "timed out",
        K::HostUnreachable => "the host can't be reached",
        K::NetworkUnreachable => "the network can't be reached",
        K::NetworkDown => "the network is down",
        K::AddrInUse => "the address is already in use",
        K::AddrNotAvailable => "the address isn't one this machine has",
        _ => return None,
    })
}

/// The file `spec` names, written in a file in folder `dir`: `dir` as it
/// was given, then `/`, then `spec` as written, so a problem names it the
/// same way on every system (Windows takes `/` as well as `\`). A chit in
/// the current folder (`.`) or in none names it as written. A `spec` that
/// isn't a plain relative path (`/x`, `C:\x`, `\\server\x`) is joined
/// as the system joins paths.
pub(crate) fn beside(dir: &Path, spec: &str) -> PathBuf {
    let p = Path::new(spec);
    let plain = p.components().all(|c| {
        matches!(
            c,
            Component::Normal(_) | Component::CurDir | Component::ParentDir
        )
    });
    if !plain {
        return dir.join(p);
    }
    let d = dir.to_string_lossy();
    if d.is_empty() || d == "." {
        return p.to_path_buf();
    }
    match d.ends_with(['/', std::path::MAIN_SEPARATOR]) {
        true => PathBuf::from(format!("{d}{spec}")),
        false => PathBuf::from(format!("{d}/{spec}")),
    }
}

/// A text encoding a file can be read in: one `encoding_rs` knows (the
/// WHATWG set: `windows-1251`, `shift_jis`, `gbk`, `utf-16le`…), or one of
/// the DOS code pages chit has for printers (`cp437`, `cp850`…), which the
/// Windows console still writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encoding(Kind);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Web(&'static encoding_rs::Encoding),
    /// A standard code page from [`crate::codepage`], by name.
    Page(&'static str),
}

impl Encoding {
    pub const UTF_8: Encoding = Encoding(Kind::Web(encoding_rs::UTF_8));
    pub const WINDOWS_1252: Encoding = Encoding(Kind::Web(encoding_rs::WINDOWS_1252));

    /// The encoding a label names: any label `encoding_rs` knows
    /// (`cp1251`, `latin1`, `utf-16`, `sjis`…), or `cpNNN` / `ibmNNN` for
    /// a DOS code page it doesn't have.
    pub fn for_label(label: &str) -> Result<Encoding, String> {
        let l = label.trim();
        if let Some(e) = encoding_rs::Encoding::for_label_no_replacement(l.as_bytes()) {
            return Ok(Encoding(Kind::Web(e)));
        }
        let low = l.to_ascii_lowercase();
        let num = ["cp", "ibm-", "ibm"]
            .iter()
            .find_map(|p| low.strip_prefix(p))
            .unwrap_or(&low);
        let name = format!("cp{num}");
        crate::codepage::standard_names()
            .find(|n| *n == name)
            .map(|n| Encoding(Kind::Page(n)))
            .ok_or_else(|| format!("`{l}` isn't an encoding chit knows: try utf-8, utf-16le, windows-1252, cp1251, cp437, shift_jis or gbk"))
    }

    /// Its name: `windows-1251`, `Shift_JIS`, `cp437`.
    pub fn name(self) -> &'static str {
        match self.0 {
            Kind::Web(e) => e.name(),
            Kind::Page(n) => n,
        }
    }

    /// `bytes` as text, and whether any couldn't be read (each such is
    /// U+FFFD in the text).
    fn decode(self, bytes: &[u8]) -> (String, bool) {
        match self.0 {
            Kind::Web(e) => {
                let (t, bad) = e.decode_without_bom_handling(bytes);
                (t.into_owned(), bad)
            }
            Kind::Page(n) => {
                let high = crate::codepage::standard_high(n).expect("a standard page");
                let mut bad = false;
                let t = bytes
                    .iter()
                    .map(|&b| match b {
                        0..0x80 => b as char,
                        _ => high[b as usize - 0x80].unwrap_or_else(|| {
                            bad = true;
                            char::REPLACEMENT_CHARACTER
                        }),
                    })
                    .collect();
                (t, bad)
            }
        }
    }
}

/// A text file's text, and what there is to say about how it was read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    pub text: String,
    /// A warning when the bytes weren't certain: not UTF-8 or UTF-16, or
    /// not valid in the encoding given.
    pub notes: Vec<Diag>,
}

/// A text file's bytes as text. `file` names it in a warning.
///
/// - A byte-order mark says what the file is: UTF-8, UTF-16LE or UTF-16BE,
///   whatever `encoding` says.
/// - Else the `encoding` given, if one is.
/// - Else UTF-16 without a mark, when it looks like it: at least
///   [`UTF16_UNMARKED_MIN`] bytes and an even length, at least half the characters with a zero byte on the same side (as
///   mostly-ASCII text has), almost none on the other side, and it reads
///   as UTF-16 with no NUL in it. Text that's mostly not ASCII needs the mark.
/// - Else UTF-8, when it is.
/// - Else Windows-1252 (every byte is a character), with a warning at the
///   first byte that wasn't UTF-8.
///
/// Bytes not valid in the encoding used are U+FFFD, with a warning at the
/// first. Line ends are kept, except that a lone CR (old Mac files) is made
/// LF, so whatever reads the text sees the line end; it's one byte for
/// one, so places in the text stay where they were.
pub fn decode(bytes: &[u8], encoding: Option<Encoding>, file: Option<&str>) -> Text {
    let span = |(line, col)| Span {
        file: file.map(str::to_owned),
        line,
        col,
        offset: None,
    };
    let mut notes = Vec::new();
    let (text, used, bad) = if let Some((enc, len)) = encoding_rs::Encoding::for_bom(bytes) {
        let e = Encoding(Kind::Web(enc));
        let (t, bad) = e.decode(&bytes[len..]);
        (t, e, bad)
    } else if let Some(e) = encoding {
        let (t, bad) = e.decode(bytes);
        (t, e, bad)
    } else if let Some(e) = utf16_unmarked(bytes) {
        (e.decode(bytes).0, e, false)
    } else {
        match std::str::from_utf8(bytes) {
            Ok(t) => (t.to_owned(), Encoding::UTF_8, false),
            Err(err) => {
                let (t, _) = Encoding::WINDOWS_1252.decode(bytes);
                // One character a byte, so the first bad byte is character `at`.
                let at = err.valid_up_to();
                let before: String = t.chars().take(at).collect();
                let c = t.chars().nth(at).unwrap_or(char::REPLACEMENT_CHARACTER);
                let shown = if c.is_control() {
                    format!("U+{:04X}", c as u32)
                } else {
                    format!("`{c}`")
                };
                notes.push(
                    Diag::warning(diag::NOT_UTF8, span(place(&before)), format!("not UTF-8: read as Windows-1252, so byte {:02X} is {shown}", bytes[at]))
                        .help("if letters look wrong, save the file as UTF-8, or give its encoding with `--encoding`"),
                );
                (t, Encoding::WINDOWS_1252, false)
            }
        }
    };
    if bad {
        let at = text.find(char::REPLACEMENT_CHARACTER).unwrap_or(0);
        notes.push(
            Diag::warning(
                diag::MALFORMED_TEXT,
                span(place(&text[..at])),
                format!("bytes that aren't {}: each is printed as �", used.name()),
            )
            .help("give the file's encoding with `--encoding`, or save it as UTF-8"),
        );
    }
    let text = match lone_cr_to_lf(&text) {
        Cow::Borrowed(_) => text,
        Cow::Owned(t) => t,
    };
    Text { text, notes }
}

/// The fewest bytes a file without a byte-order mark is taken as UTF-16
/// from: in fewer, a NUL or two in a short UTF-8 file would make the
/// pattern by chance.
pub const UTF16_UNMARKED_MIN: usize = 16;

/// UTF-16 without a byte-order mark, LE or BE, if `bytes` look like it
/// (see [`decode`]).
fn utf16_unmarked(bytes: &[u8]) -> Option<Encoding> {
    if bytes.len() < UTF16_UNMARKED_MIN || !bytes.len().is_multiple_of(2) {
        return None;
    }
    let units = bytes.len() / 2;
    let zeros = |side: usize| {
        bytes
            .iter()
            .skip(side)
            .step_by(2)
            .filter(|&&b| b == 0)
            .count()
    };
    let (even, odd) = (zeros(0), zeros(1));
    let enc = if odd * 2 >= units && even * 8 <= odd {
        encoding_rs::UTF_16LE
    } else if even * 2 >= units && odd * 8 <= even {
        encoding_rs::UTF_16BE
    } else {
        return None;
    };
    let (t, bad) = enc.decode_without_bom_handling(bytes);
    (!bad && !t.contains('\0')).then_some(Encoding(Kind::Web(enc)))
}

/// Whether `bytes` are an ESC/POS stream (perhaps with chit blocks in it)
/// rather than a chit: they have `ESC`, `GS` or `FS` in them, and aren't
/// UTF-16 text (whose bytes can look like them). For a program that takes
/// either, to [`filter`](crate::filter) or [`compile`](crate::compile).
pub fn looks_like_escpos(bytes: &[u8]) -> bool {
    bytes.iter().any(|&b| matches!(b, 0x1B..=0x1D)) && !is_utf16(bytes)
}

/// Whether `bytes` are UTF-16 text by the rules of [`decode`] (a mark, or
/// the look of it): text, though some of its bytes may look like ESC/POS.
fn is_utf16(bytes: &[u8]) -> bool {
    matches!(encoding_rs::Encoding::for_bom(bytes), Some((e, _)) if e != encoding_rs::UTF_8)
        || utf16_unmarked(bytes).is_some()
}

/// The line and column (from 1, in characters) just after `before`, with
/// LF, CRLF and a lone CR each ending a line, as the reader counts them.
fn place(before: &str) -> (usize, usize) {
    let (mut line, mut col) = (1, 1);
    let mut chars = before.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                line += 1;
                col = 1;
            }
            _ => col += 1,
        }
    }
    (line, col)
}

/// `text` with each CR that isn't followed by LF made LF, so a lone CR
/// ends a line as LF and CRLF do. Byte for byte, so offsets don't move.
pub fn lone_cr_to_lf(text: &str) -> Cow<'_, str> {
    let b = text.as_bytes();
    let lone = |i: usize| b[i] == b'\r' && b.get(i + 1) != Some(&b'\n');
    if !(0..b.len()).any(lone) {
        return Cow::Borrowed(text);
    }
    let out: Vec<u8> = (0..b.len())
        .map(|i| if lone(i) { b'\n' } else { b[i] })
        .collect();
    // Only ASCII bytes changed, so it's still UTF-8.
    Cow::Owned(String::from_utf8(out).expect("UTF-8"))
}

/// `path` with `.` taken out and each `..` taking out the folder before it
/// (kept where there's none, as in `../fonts`).
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir
                if matches!(out.components().next_back(), Some(Component::Normal(_))) =>
            {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file beside a chit is named the same way on every system.
    #[test]
    fn a_file_beside_is_named_with_a_slash() {
        let at = |d: &str, s: &str| beside(Path::new(d), s).to_string_lossy().into_owned();
        assert_eq!(at(".", "parts/loop.chit"), "parts/loop.chit");
        assert_eq!(at("", "parts/loop.chit"), "parts/loop.chit");
        assert_eq!(at("parts", "loop.chit"), "parts/loop.chit");
        assert_eq!(at("sub/", "a.chit"), "sub/a.chit");
        assert_eq!(at(r"C:\menus", "parts/a.chit"), r"C:\menus/parts/a.chit");
        assert_eq!(at("menus", "../logo.png"), "menus/../logo.png");
        // A path from the root isn't beside anything.
        assert_eq!(
            beside(Path::new("menus"), "/srv/a.chit"),
            Path::new("/srv/a.chit")
        );
    }

    /// Common errors read the same on every system; an error with its own
    /// message keeps it.
    #[test]
    fn errors_in_chit_words() {
        // The system's number for a file that isn't there, on Unix and Windows alike.
        let e = plain(io::Error::from_raw_os_error(2));
        assert_eq!(e.kind(), io::ErrorKind::NotFound);
        assert_eq!(e.to_string(), "there's no such file");
        let e = plain(io::Error::from(io::ErrorKind::ConnectionRefused));
        assert_eq!(e.to_string(), "the connection was refused");
        let e = plain(io::Error::new(io::ErrorKind::NotFound, NOT_GIVEN));
        assert_eq!(e.to_string(), NOT_GIVEN);
        assert_eq!(
            Source::Disk
                .read(Path::new("no/such/file.png"))
                .unwrap_err()
                .to_string(),
            "there's no such file"
        );
    }

    #[test]
    fn memory_paths_are_normal() {
        let s = Source::memory([
            ("./fonts/a.ttf", b"a".to_vec()),
            ("../x.png", b"x".to_vec()),
        ]);
        assert!(s.is_file(Path::new("fonts/a.ttf")));
        assert!(s.is_file(Path::new("img/../fonts/./a.ttf")));
        assert!(s.is_file(Path::new("../x.png")));
        assert!(!s.is_file(Path::new("x.png")));
        assert_eq!(s.read(Path::new("fonts/a.ttf")).unwrap(), b"a");
        assert_eq!(
            s.read(Path::new("nope")).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(
            s.canonicalize(Path::new("a/./b/../c")).unwrap(),
            Path::new("a/c")
        );
    }

    #[test]
    fn memory_reads_as_the_disk_does() {
        // The repo's own files, read both ways, give the same bytes.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let names = [
            "fonts/NotoSansJP-Bold-subset.ttf",
            "docs/readme/sushi.chit",
            "crates/chit/src/features/image/examples/cup.png",
        ];
        let mem = Source::memory(
            names
                .iter()
                .map(|n| (*n, std::fs::read(root.join(n)).unwrap())),
        );
        for n in names {
            assert_eq!(
                mem.read(Path::new(n)).unwrap(),
                Source::Disk.read(&root.join(n)).unwrap(),
                "{n}"
            );
            assert!(mem.is_file(Path::new(n)) && Source::Disk.is_file(&root.join(n)));
        }
    }

    fn utf16(s: &str, be: bool, bom: bool) -> Vec<u8> {
        let mut v = Vec::new();
        for u in bom.then_some(0xFEFF).into_iter().chain(s.encode_utf16()) {
            v.extend(if be { u.to_be_bytes() } else { u.to_le_bytes() });
        }
        v
    }

    /// What each kind of file reads as, and what's said about it.
    #[test]
    fn decodes() {
        let text = "Café {b}Tea{/b}\r\nŽ €4.50\n";
        let quiet = |bytes: &[u8], enc: Option<Encoding>| {
            let t = decode(bytes, enc, Some("f.chit"));
            assert!(t.notes.is_empty(), "{:?}", t.notes);
            t.text
        };
        assert_eq!(quiet(text.as_bytes(), None), text);
        assert_eq!(
            quiet(&[b"\xEF\xBB\xBF", text.as_bytes()].concat(), None),
            text
        );
        for (be, bom) in [(false, true), (true, true), (false, false), (true, false)] {
            assert_eq!(
                quiet(&utf16(text, be, bom), None),
                text,
                "be {be} bom {bom}"
            );
        }
        // A mark wins over the encoding given.
        assert_eq!(
            quiet(
                &utf16(text, true, true),
                Some(Encoding::for_label("cp1251").unwrap())
            ),
            text
        );
        // Given encodings, including a DOS page encoding_rs lacks.
        let cp = |l: &str, b: &[u8]| quiet(b, Some(Encoding::for_label(l).unwrap()));
        assert_eq!(cp("cp1251", b"\xcf\xf0\xe8\xe2\xe5\xf2"), "Привет");
        assert_eq!(cp("shift_jis", b"\x82\xb1\x82\xf1"), "こん");
        assert_eq!(cp("cp437", b"Caf\x82 \xc9\xcd\xbb"), "Café ╔═╗");
        assert_eq!(cp("ibm850", b"\x82"), "é");
        assert_eq!(cp("utf-16le", &utf16("ab", false, false)), "ab");
        assert_eq!(Encoding::for_label("cp437").unwrap().name(), "cp437");
        assert_eq!(
            Encoding::for_label("CP1251").unwrap().name(),
            "windows-1251"
        );
        assert!(Encoding::for_label("klingon")
            .unwrap_err()
            .contains("`klingon` isn't an encoding"));
    }

    /// A file without a mark is taken as UTF-16 only from 16 bytes: a
    /// shorter one is UTF-8, whatever NULs it holds.
    #[test]
    fn unmarked_utf16_from_16_bytes() {
        let short = utf16("ABCDEFG", false, false);
        assert_eq!(short.len(), 14);
        assert_eq!(decode(&short, None, None).text, "A\0B\0C\0D\0E\0F\0G\0");
        assert!(!is_utf16(&short));
        let odd = b"A\0B\0C\0D\0E\0F\0G\0H";
        assert_eq!(odd.len(), 15);
        assert_eq!(decode(odd, None, None).text, "A\0B\0C\0D\0E\0F\0G\0H");
        let long = utf16("ABCDEFGH", false, false);
        assert_eq!(long.len(), 16);
        assert_eq!(decode(&long, None, None).text, "ABCDEFGH");
        assert!(is_utf16(&long));
        assert_eq!(
            decode(&utf16("ABCDEFGH", true, false), None, None).text,
            "ABCDEFGH"
        );
        // A mark says so at any length.
        assert_eq!(decode(&utf16("A", false, true), None, None).text, "A");
    }

    #[test]
    fn falls_back_to_windows_1252_with_a_warning() {
        let t = decode(b"Tea\r\nCaf\xe9 \x93x\x94\n", None, Some("menu.chit"));
        assert_eq!(t.text, "Tea\r\nCafé “x”\n");
        let [d] = &t.notes[..] else {
            panic!("{:?}", t.notes)
        };
        assert_eq!(d.code, diag::NOT_UTF8);
        assert_eq!(
            (d.span.file.as_deref(), d.span.line, d.span.col),
            (Some("menu.chit"), 2, 4)
        );
        assert_eq!(
            d.message,
            "not UTF-8: read as Windows-1252, so byte E9 is `é`"
        );
        // Valid UTF-8 before the first bad byte is read as Windows-1252 too.
        let t = decode(
            "é\r\u{1}"
                .as_bytes()
                .iter()
                .copied()
                .chain([0x81])
                .collect::<Vec<_>>()
                .as_slice(),
            None,
            None,
        );
        assert_eq!(t.text, "Ã©\n\u{1}\u{81}");
        assert_eq!((t.notes[0].span.line, t.notes[0].span.col), (2, 2));
        assert!(t.notes[0].message.ends_with("byte 81 is U+0081"));
    }

    #[test]
    fn says_where_bytes_are_bad_in_the_encoding_given() {
        let t = decode(
            b"ok\nab\x81",
            Some(Encoding::for_label("shift_jis").unwrap()),
            None,
        );
        assert_eq!(t.notes[0].code, diag::MALFORMED_TEXT);
        assert_eq!((t.notes[0].span.line, t.notes[0].span.col), (2, 3));
        let t = decode(b"\xFF\xFEa\x00\x00\xd8", None, None);
        assert_eq!(t.notes[0].code, diag::MALFORMED_TEXT);
        assert!(t.notes[0].message.contains("UTF-16LE"));
    }

    #[test]
    fn utf16_without_a_mark_is_found_carefully() {
        assert!(is_utf16(&utf16("{b}Hi{/b}", false, false)));
        assert!(is_utf16(&utf16("{b}Hi{/b}", true, false)));
        assert!(is_utf16(&utf16("日本", false, true)));
        // Mostly not ASCII, no mark: not taken for UTF-16.
        assert!(!is_utf16(&utf16("日本語のテキスト", false, false)));
        // An odd length, or NULs on both sides, isn't UTF-16.
        assert!(!is_utf16(b"a\x00b"));
        assert!(!is_utf16(b"\x00\x00\x00\x00"));
        assert!(!is_utf16(b"plain text"));
        assert!(!is_utf16(b"\x1b@\x1d\x56\x00\x00"));
    }

    #[test]
    fn a_lone_cr_ends_a_line() {
        assert_eq!(decode(b"a\rb\r\nc\r", None, None).text, "a\nb\r\nc\n");
        assert!(matches!(lone_cr_to_lf("a\r\nb\n"), Cow::Borrowed(_)));
    }
}
