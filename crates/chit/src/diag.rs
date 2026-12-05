//! Diagnostics: errors, warnings and hints, with stable codes.
//!
//! Every problem the interpreter finds becomes a [`Diag`]. The library never
//! prints; callers decide what to show and, through [`Strictness`], whether
//! a problem stops the chit from printing.

use std::collections::HashMap;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Hint,
    Warning,
    Error,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Hint => "hint",
            Level::Warning => "warning",
            Level::Error => "error",
        }
    }
}

/// How strict the caller wants to be. Chit itself has no say in this.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Strictness {
    /// Skip mistakes and print.
    #[default]
    Lenient,
    /// Refuse to print when there are errors.
    Strict,
    /// Refuse to print when there are errors or warnings.
    Strictest,
}

impl Strictness {
    /// Whether `diags` stop the job printing: a limit or guard always
    /// does (the paper limits and the engine's guards), errors and warnings
    /// as the strictness says.
    pub fn refuses(self, diags: &[Diag]) -> bool {
        if diags.iter().any(|d| REFUSING.contains(&d.code)) {
            return true;
        }
        match self {
            Strictness::Lenient => false,
            Strictness::Strict => diags.iter().any(|d| d.level == Level::Error),
            Strictness::Strictest => diags.iter().any(|d| d.level >= Level::Warning),
        }
    }
}

/// Stable diagnostic codes. The number never changes meaning; the name is
/// for people.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Code {
    pub id: &'static str,
    pub name: &'static str,
    /// What it means, in a line, for the reference and the summary.
    pub about: &'static str,
}

macro_rules! codes {
    ($($konst:ident = $id:literal $name:literal $about:literal;)*) => {
        $(
            #[doc = $about]
            pub const $konst: Code = Code { id: $id, name: $name, about: $about };
        )*
        /// Every code, in order.
        pub const ALL: &[Code] = &[$($konst),*];
    };
}

pub use codes::*;

/// Every problem's code, as [`Diag::code`] holds it: compare a problem's
/// code with one of these (`d.code == chit::codes::BAD_VALUE`), or with its
/// name (`d.code.name == "bad-value"`).
pub mod codes {
    use super::Code;

    codes! {
        UNKNOWN_TAG = "C001" "unknown-tag"
            "a tag no feature, mode or macro answers to";
        UNCLOSED = "C002" "unclosed-tag"
            "a block not closed before its parent closes";
        MISMATCHED_CLOSE = "C003" "mismatched-close"
            "a closing tag for nothing that's open";
        BAD_VALUE = "C004" "bad-value"
            "a value the option or mode can't take: the wrong kind, out of range, or not one of its choices";
        UNKNOWN_OPTION = "C005" "unknown-option"
            "an option the tag doesn't have";
        MISSING_REQUIRED = "C006" "missing-required"
            "a parameter or option with no default, not given";
        MISSING_GLYPH = "C007" "missing-glyph"
            "a character no font has: printed as a box";
        DOES_NOT_FIT = "C008" "does-not-fit"
            "wider than the space: shortened to fit";
        RAW_IN_CANVAS = "C009" "raw-in-canvas"
            "`{raw}` inside a canvas";
        UNKNOWN_VERSION = "C010" "unknown-version"
            "a language version this interpreter doesn't speak: skipped";
        INVALID_UTF8 = "C011" "invalid-utf8"
            "a block that isn't UTF-8: bad bytes replaced";
        CONTROL_CHAR = "C012" "control-character"
            "a control character in the text: dropped";
        INCLUDE_MISSING = "C013" "include-missing"
            "an include or import whose file isn't there or can't be read";
        INCLUDE_LOOP = "C014" "include-loop"
            "a file that includes itself";
        LEADER_TWICE = "C015" "leader-twice"
            "two `{leader}`s on one line";
        ICON_SIZE = "C016" "icon-size"
            "an icon that won't scale crisply";
        UNKNOWN_PARAM = "C017" "unknown-parameter"
            "a `$name` nothing declares";
        BAD_CHECK_DIGIT = "C018" "bad-check-digit"
            "a barcode whose check digit is wrong";
        UNTERMINATED_COMMENT = "C019" "unterminated-comment"
            "a comment never closed";
        BLOCK_NOT_CLOSED = "C020" "block-not-closed"
            "the stream ends inside a block: dropped";
        CANCELLED = "C021" "cancelled"
            "a block cancelled with `CAN`: nothing printed";
        TRUNCATED_COMMAND = "C022" "truncated-command"
            "an ESC/POS command cut off by the end of the stream";
        RAW_EFFECTS = "C023" "raw-effects"
            "chit can't follow what raw bytes change";
        RAW_DISABLED = "C024" "raw-disabled"
            "`{raw}` (or `{drawer}`, `{beep}`, `{status}`), when the caller turned it off";
        MACRO_DEPTH = "C025" "macro-too-deep"
            "a style that refers to itself (a macro that uses itself is `nested-too-deep`, C070)";
        BODY_NOT_ALLOWED = "C026" "body-not-allowed"
            "a body on a tag or macro that takes none";
        INCLUDE_TWICE = "C027" "include-twice"
            "one file included twice";
        FILES_DISABLED = "C028" "files-disabled"
            "a file read the caller doesn't allow";
        BAD_IMAGE = "C029" "bad-image"
            "a picture that can't be read";
        QUERY = "C030" "query"
            "a version query, answered";
        UNKNOWN_VENDOR_COMMAND = "C031" "unknown-vendor-command"
            "an ESC/POS command chit doesn't know: passed through";
        URLS_DISABLED = "C032" "urls-disabled"
            "an image URL, when the caller allows none";
        URL_FAILED = "C033" "url-failed"
            "a URL that couldn't be fetched";
        URL_TOO_LARGE = "C034" "url-too-large"
            "a URL's picture over the size limit";
        URL_TIMEOUT = "C035" "url-timeout"
            "a URL that took too long";
        BAD_BLOCK_HEADER = "C036" "bad-block-header"
            "an `FS $` or `FS ?` header that can't be read";
        BLOCK_TOO_LARGE = "C037" "block-too-large"
            "a block over 16 MB: dropped";
        BLOCK_TIMED_OUT = "C038" "block-timed-out"
            "a block the proxy waited too long for: dropped";
        BAD_FONT = "C039" "bad-font"
            "a font file that's missing or isn't a font";
        BARCODE_CHARACTER = "C040" "barcode-character"
            "a character the barcode type can't take";
        BARCODE_LENGTH = "C041" "barcode-length"
            "barcode data of the wrong length for its type";
        BARCODE_TOO_LONG = "C042" "barcode-too-long"
            "barcode data over the printer's 255 bytes";
        PREVIEW_UNKNOWN_COMMAND = "C043" "preview-unknown-command"
            "an ESC/POS command the preview doesn't know: not drawn";
        PREVIEW_NOT_DRAWN = "C044" "preview-not-drawn"
            "something the preview can't draw: skipped or a placeholder";
        PREVIEW_UNKNOWN_CODEPAGE = "C045" "preview-unknown-codepage"
            "a code page the settings don't list: previewed as CP437";
        PREVIEW_BAD_DATA = "C046" "preview-bad-data"
            "barcode data the printer would reject or a scanner can't read";
        UNKNOWN_LOGO = "C047" "unknown-logo"
            "a logo key the printer settings don't list: sent anyway";
        BAD_LOGO = "C048" "bad-logo"
            "a logo's file isn't a picture";
        LINES_DISAGREE = "C049" "lines-disagree"
            "table neighbours disagree about a line: it's drawn";
        PREVIEW_PRINTER_LACKS = "C050" "preview-printer-lacks"
            "a command the printer settings say it lacks: not drawn";
        BOX_LINES_GAP = "C051" "box-lines-gap"
            "box lines kept native by raster=never that won't join on this printer (`min_line_dots`)";
        TURNED_BARCODE = "C052" "turned-barcode"
            "a barcode turned on its side with the thinnest bars: wider ones scan more surely";
        SETTING_RENAMED = "C053" "setting-renamed"
            "a printer setting's old name for a value: read as the new one";
        NOT_UTF8 = "C054" "not-utf8"
            "a file that isn't UTF-8 or UTF-16: read as Windows-1252";
        MALFORMED_TEXT = "C055" "malformed-text"
            "bytes a file's encoding has no character for: printed as �";
        REALTIME_IN_PICTURE = "C056" "realtime-in-picture"
            "a picture whose data would hold a real-time command: a dot cleared to break each";
        REALTIME_IN_CODE = "C057" "realtime-in-code"
            "barcode or QR bytes that would hold a real-time command";
        REALTIME_IN_RAW = "C058" "realtime-in-raw"
            "`{raw}` bytes that hold a real-time command (status, cash drawer, power off…)";
        REALTIME_LEAK = "C059" "realtime-leak"
            "a real-time command in chit's own output: a bug in chit";
        REALTIME_IN_DATA = "C060" "realtime-in-data"
            "bytes from elsewhere with a real-time command inside another command's data";
        DIRECTION_OVERRIDE = "C061" "direction-override"
            "a parameter's value with a direction override (RLO, LRO…): it can disguise its own text";
        PARAM_REFUSED = "C062" "param-refused"
            "a `$param` naming a file or URL, or giving `{raw}` bytes, when the caller refuses that";
        FILE_OUTSIDE = "C063" "file-outside"
            "a file not found in the folders the caller allows";
        URL_PRIVATE = "C064" "url-private"
            "a URL to a loopback or private address, when the caller allows public ones only";
        JOB_TOO_LONG = "C065" "job-too-long"
            "a job that would use more paper than its limit (`job`): nothing printed";
        TOO_MANY_CUTS = "C066" "too-many-cuts"
            "a job with more cuts than its limit (`cuts`): nothing printed";
        FEED_TOO_LONG = "C067" "feed-too-long"
            "a feed longer than its limit (`feed`): nothing printed";
        PICTURE_TOO_TALL = "C068" "picture-too-tall"
            "a picture taller than its limit (`picture`): nothing printed";
        TOO_MANY_EXPANSIONS = "C069" "too-many-expansions"
            "macros and includes expanded over a million times: nothing printed";
        NESTED_TOO_DEEP = "C070" "nested-too-deep"
            "blocks, macros or includes nested over 256 deep, or a macro that uses itself: nothing printed";
        VALUE_TOO_LARGE = "C071" "value-too-large"
            "a length over 10 m, or a number over a million: nothing printed";
        FILE_TOO_LARGE = "C072" "file-too-large"
            "a file over 32 MB, or one that isn't a regular file: nothing printed";
        ENGINE_FAILED = "C073" "engine-failed"
            "chit failed inside: a bug in chit; nothing printed";
        BARE_STROKE = "C074" "bare-stroke"
            "a `stroke=` with no unit: lines (mm in a drawing), not dots";
        UNUSED_OPTION = "C075" "unused-option"
            "an option that does nothing where it's written, such as one the `{draw}` shape doesn't read, or `spacing` on box lines: left out";
        CANNOT_DRAW = "C076" "cannot-draw"
            "something that needs drawing, under `raster=never`: printed as near as native allows, or left out";
        UNKNOWN_QUIRK = "C077" "unknown-quirk"
            "a printer settings quirk chit doesn't know: it does nothing";
        NO_GRAPHICS_LOGO = "C078" "no-graphics-logo"
            "a logo with a two-character key on a printer that lacks `GS ( L`: drawn from its file, or left out";
        MISPLACED = "C079" "misplaced"
            "something where it can't go, such as text directly in a table or a cut inside a picture: left out";
        DOES_NOTHING = "C080" "does-nothing"
            "something that, as written, prints nothing or changes nothing, such as an empty turn or a rule with no width";
        LENGTH_NEEDED = "C081" "length-needed"
            "a turn or `draw text` with nothing to say how long its lines are: give it `length=` or `w=`";
        INEXACT = "C082" "inexact"
            "a size, padding or spacing that can't be given exactly here: the nearest that can is used";
        TOO_MANY_CELLS = "C083" "too-many-cells"
            "a row with more cells than the table has columns (each extra gets an `auto` one), or a cell spanning past its edge (cut to fit)";
        BAD_TAG = "C084" "bad-tag"
            "a tag that can't be read: empty, a quote never closed, or a `$name` a parameter can't have";
        SET_TWICE = "C085" "set-twice"
            "an option set twice on one tag: the second is left out";
        BLANK_CUT = "C086" "blank-cut"
            "a cut with nothing printed before it: it cuts off blank paper";
    }
}

/// The problems that refuse the whole job, whatever the caller's
/// strictness: the paper limits and the engine's guards.
pub const REFUSING: &[Code] = &[
    JOB_TOO_LONG,
    TOO_MANY_CUTS,
    FEED_TOO_LONG,
    PICTURE_TOO_TALL,
    TOO_MANY_EXPANSIONS,
    NESTED_TOO_DEEP,
    VALUE_TOO_LARGE,
    FILE_TOO_LARGE,
    ENGINE_FAILED,
];

/// Where in the source a problem is. Lines and columns are 1-based; 0 means
/// unknown.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    pub file: Option<String>,
    pub line: usize,
    pub col: usize,
    /// Byte offset in the input stream, for problems found by the wire layer.
    pub offset: Option<usize>,
}

impl Span {
    pub(crate) fn at(line: usize, col: usize) -> Span {
        Span {
            file: None,
            line,
            col,
            offset: None,
        }
    }
    pub(crate) fn offset(offset: usize) -> Span {
        Span {
            file: None,
            line: 0,
            col: 0,
            offset: Some(offset),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diag {
    pub level: Level,
    pub code: Code,
    pub message: String,
    pub help: Option<String>,
    pub span: Span,
    /// A second place worth pointing at, e.g. "opened here".
    pub note: Option<(Span, String)>,
    /// For the line that stands for the problems of this code over
    /// the most reported (20): how many there were. 0 for any other problem.
    pub more: usize,
}

impl Diag {
    pub(crate) fn new(level: Level, code: Code, span: Span, message: impl Into<String>) -> Diag {
        Diag {
            level,
            code,
            message: message.into(),
            help: None,
            span,
            note: None,
            more: 0,
        }
        .tidied()
    }
    pub(crate) fn error(code: Code, span: Span, message: impl Into<String>) -> Diag {
        Diag::new(Level::Error, code, span, message)
    }
    pub(crate) fn warning(code: Code, span: Span, message: impl Into<String>) -> Diag {
        Diag::new(Level::Warning, code, span, message)
    }
    pub(crate) fn hint(code: Code, span: Span, message: impl Into<String>) -> Diag {
        Diag::new(Level::Hint, code, span, message)
    }
    pub(crate) fn help(mut self, help: impl Into<String>) -> Diag {
        self.help = Some(tidy(&help.into()));
        self
    }
    pub(crate) fn note(mut self, span: Span, text: impl Into<String>) -> Diag {
        self.note = Some((span, tidy(&text.into())));
        self
    }

    /// The message with its quotes cut and its control characters shown
    /// as escapes ([`tidy`]), as every message is.
    fn tidied(mut self) -> Diag {
        self.message = tidy(&self.message);
        self
    }

    /// rustc-style text, with the source line and a caret when the source
    /// is available. The line is cut to 80 characters around
    /// the caret, its control characters shown as escapes.
    pub fn render(&self, source: Option<&str>) -> String {
        let mut s = format!(
            "{}[{} {}]: {}\n",
            self.level.as_str(),
            self.code.id,
            self.code.name,
            self.message
        );
        let file = self
            .span
            .file
            .as_deref()
            .map_or_else(|| "<chit>".to_owned(), printable);
        if self.span.line > 0 {
            s += &format!("  --> {}:{}:{}\n", file, self.span.line, self.span.col);
            if let Some(line) = source.and_then(|src| src.lines().nth(self.span.line - 1)) {
                let (shown, caret_pad) = excerpt(line, self.span.col);
                let gutter = self.span.line.to_string().len();
                s += &format!("{:gutter$} |\n", "");
                s += &format!("{} | {}\n", self.span.line, shown);
                s += &format!("{:gutter$} | {}^\n", "", caret_pad);
            }
        } else if let Some(o) = self.span.offset {
            s += &format!("  --> byte {o}\n");
        }
        if let Some((span, text)) = &self.note {
            s += &format!(
                "  note: {} (line {}, column {})\n",
                text, span.line, span.col
            );
        }
        if let Some(h) = &self.help {
            s += &format!("  help: {h}\n");
        }
        s
    }

    /// The same as data, one JSON object.
    pub fn to_json(&self) -> String {
        fn esc(s: &str) -> String {
            let mut o = String::with_capacity(s.len() + 2);
            o.push('"');
            for c in s.chars() {
                match c {
                    '"' => o += "\\\"",
                    '\\' => o += "\\\\",
                    '\n' => o += "\\n",
                    c if (c as u32) < 0x20 => o += &format!("\\u{:04x}", c as u32),
                    c => o.push(c),
                }
            }
            o.push('"');
            o
        }
        let opt = |v: Option<String>| v.map(|s| esc(&s)).unwrap_or_else(|| "null".into());
        format!(
            "{{\"level\":{},\"code\":{},\"name\":{},\"message\":{},\"help\":{},\"file\":{},\"line\":{},\"column\":{},\"offset\":{},\"more\":{}}}",
            esc(self.level.as_str()),
            esc(self.code.id),
            esc(self.code.name),
            esc(&self.message),
            opt(self.help.clone()),
            opt(self.span.file.as_deref().map(printable)),
            self.span.line,
            self.span.col,
            self.span.offset.map(|o| o.to_string()).unwrap_or_else(|| "null".into()),
            self.more,
        )
    }
}

impl fmt::Display for Diag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.render(None))
    }
}

/// The most problems of one code a job reports; the rest are counted, in
/// one line that says how many ([`cap`]).
pub const MAX_PER_CODE: usize = 20;

/// The most characters of the source a problem quotes: the excerpts in
/// messages (between backticks) and the line shown under a caret.
pub const MAX_EXCERPT: usize = 80;

/// How a character that would act on a terminal, rather than show, is
/// written: C0 controls (but tab) and DEL as `\x1b`, C1 controls and
/// Unicode's `Bidi_Control` characters as `\u{202e}`. `None` for any other.
fn escaped(c: char) -> Option<String> {
    match c {
        '\t' => None,
        c if (c as u32) < 0x20 || c == '\u{7f}' => Some(format!("\\x{:02x}", c as u32)),
        c if c.is_control() || crate::clean::is_bidi_control(c) => {
            Some(format!("\\u{{{:x}}}", c as u32))
        }
        _ => None,
    }
}

/// `s` with each control and direction character shown as its escape
/// ([`escaped`]), safe to print on a terminal or in a log.
pub fn printable(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match escaped(c) {
            Some(e) => o += &e,
            None => o.push(c),
        }
    }
    o
}

/// A message made safe to print on a terminal or in a log, each control
/// and direction character shown as its escape; a message of several lines (a settings file's error,
/// with the line it's on and a caret under it) keeps them: each line
/// break, `\n` or `\r\n`, stays one, and any other control character is
/// escaped. A break at the end goes, as the printer of it adds its own.
pub fn printable_lines(s: &str) -> String {
    s.trim_end_matches(['\n', '\r'])
        .split('\n')
        .map(|l| printable(l.strip_suffix('\r').unwrap_or(l)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Each character of `s` as it's shown: itself, or its escape ([`escaped`]).
fn shown(s: &str) -> Vec<String> {
    s.chars()
        .map(|c| escaped(c).unwrap_or_else(|| c.to_string()))
        .collect()
}

/// A message as chit shows it: [`printable`], each quote (between
/// backticks) cut to [`MAX_EXCERPT`] characters as shown, with `…`.
pub fn tidy(message: &str) -> String {
    let cut: Vec<String> = message
        .split('`')
        .enumerate()
        .map(|(i, part)| {
            let mut out = String::new();
            let mut width = 0;
            for e in shown(part) {
                width += e.chars().count();
                if i % 2 == 1 && width > MAX_EXCERPT {
                    out.push('…');
                    break;
                }
                out += &e;
            }
            out
        })
        .collect();
    cut.join("`")
}

/// The part of a source line shown under a problem, and the padding that
/// puts a caret below column `col` (1-based, in characters): at most
/// [`MAX_EXCERPT`] characters as shown, around the caret, with `…` where
/// it was cut and control characters escaped. Tabs stay, so the caret
/// lines up with them.
fn excerpt(line: &str, col: usize) -> (String, String) {
    let pieces = shown(line);
    let width =
        |r: std::ops::Range<usize>| -> usize { pieces[r].iter().map(|e| e.chars().count()).sum() };
    let at = col.saturating_sub(1).min(pieces.len());
    let past_caret = (at + 1).min(pieces.len());
    // From the start of the line if the caret is within the first
    // MAX_EXCERPT, else from half that before it.
    let mut start = 0;
    if width(0..past_caret) > MAX_EXCERPT {
        start = at;
        while start > 0 && width(start - 1..at) <= MAX_EXCERPT / 2 {
            start -= 1;
        }
    }
    let mut end = start;
    while end < pieces.len() && width(start..end + 1) <= MAX_EXCERPT {
        end += 1;
    }
    let end = end.max(past_caret);
    let (mut text, mut pad) = (String::new(), String::new());
    if start > 0 {
        text.push('…');
        pad.push(' ');
    }
    for (i, e) in pieces[start..end].iter().enumerate() {
        if start + i < at {
            if e == "\t" {
                pad.push('\t');
            } else {
                pad += &" ".repeat(e.chars().count());
            }
        }
        text += e;
    }
    if end < pieces.len() {
        text.push('…');
    }
    (text, pad)
}

/// Counts the problems of each code in a job, to keep [`MAX_PER_CODE`] of
/// each and say how many more there were.
#[derive(Debug, Default)]
pub struct Cap {
    /// How many problems of each code there have been.
    seen: HashMap<&'static str, usize>,
    /// The codes over the cap, in the order they went over: how many more
    /// there were, and the highest level among them.
    over: Vec<(Code, usize, Level)>,
}

impl Cap {
    /// Whether `d` is reported: it is until its code has had
    /// [`MAX_PER_CODE`]; one over that is counted instead.
    pub fn admit(&mut self, d: &Diag) -> bool {
        let n = self.seen.entry(d.code.id).or_default();
        *n += 1;
        if *n <= MAX_PER_CODE {
            return true;
        }
        match self.over.iter_mut().find(|(c, ..)| c.id == d.code.id) {
            Some((_, more, level)) => {
                *more += 1;
                *level = (*level).max(d.level);
            }
            None => self.over.push((d.code, 1, d.level)),
        }
        false
    }

    /// Keep only those of `diags` from index `from` on that are reported.
    pub fn retain_from(&mut self, diags: &mut Vec<Diag>, from: usize) {
        let mut i = 0;
        diags.retain(|d| {
            i += 1;
            i <= from || self.admit(d)
        });
    }

    /// A line for each code that went over the cap, "and 80 more C012", at
    /// the highest level of the problems it stands for.
    pub fn rest(&mut self) -> Vec<Diag> {
        self.over
            .drain(..)
            .map(|(code, more, level)| {
                let mut d = Diag::new(
                    level,
                    code,
                    Span::default(),
                    format!("and {more} more {}", code.id),
                );
                d.more = more;
                d
            })
            .collect()
    }
}

/// `diags` with at most [`MAX_PER_CODE`] of each code, then a line for each
/// code over that saying how many more there were.
pub fn cap(diags: Vec<Diag>) -> Vec<Diag> {
    let mut c = Cap::default();
    let mut kept: Vec<Diag> = diags.into_iter().filter(|d| c.admit(d)).collect();
    kept.extend(c.rest());
    kept
}

/// The closest of `candidates` to `word`, for "did you mean" hints.
pub fn did_you_mean<'a>(
    word: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let mut best: Option<(usize, &str)> = None;
    for c in candidates {
        let d = edit_distance(word, c);
        let limit = (word.chars().count().max(c.chars().count()) / 3).max(1);
        // The word itself is no suggestion.
        if d > 0 && d <= limit && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, c));
        }
    }
    best.map(|(_, c)| c)
}

/// Edits from `a` to `b`: insertions, deletions, substitutions, and swaps of
/// two neighbouring characters (`auot` is one edit from `auto`).
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, x) in d[0].iter_mut().enumerate() {
        *x = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests() {
        assert_eq!(
            did_you_mean("centre", ["center", "left", "right"]),
            Some("center")
        );
        assert_eq!(did_you_mean("zzz", ["center", "left"]), None);
        assert_eq!(did_you_mean("auot", ["auto"]), Some("auto"));
    }

    #[test]
    fn renders_caret() {
        let d = Diag::error(UNKNOWN_TAG, Span::at(1, 7), "unknown tag `centre`")
            .help("did you mean `center`?");
        let r = d.render(Some("Hello {centre}"));
        assert!(r.contains("1 | Hello {centre}"));
        assert!(r.contains("|       ^"));
        assert!(r.contains("help: did you mean `center`?"));
    }

    /// 100 control bytes make 20 problems and a line for the other 80,
    /// in a compile, its JSON and a stream alike.
    #[test]
    fn at_most_twenty_of_a_code() {
        let src = format!("Hi {}\n", "\x01".repeat(100));
        let diags = crate::check(&src, &crate::Options::default());
        let c012: Vec<&Diag> = diags.iter().filter(|d| d.code == CONTROL_CHAR).collect();
        assert_eq!(c012.len(), MAX_PER_CODE + 1);
        let last = c012.last().unwrap();
        assert_eq!(last.message, "and 80 more C012");
        assert_eq!(last.more, 80);
        assert_eq!(last.level, Level::Warning);
        assert!(
            last.to_json().ends_with(",\"more\":80}"),
            "{}",
            last.to_json()
        );
        assert!(c012[0].to_json().ends_with(",\"more\":0}"));

        let mut stream = b"\x1c{\x01".to_vec();
        stream.extend(src.as_bytes());
        stream.extend(b"\x1c}");
        let out = crate::filter(&stream, &crate::Options::default());
        let c012: Vec<&Diag> = out
            .diags
            .iter()
            .filter(|d| d.code == CONTROL_CHAR)
            .collect();
        assert_eq!(c012.len(), MAX_PER_CODE + 1);
        assert_eq!(c012.last().unwrap().more, 80);
        // The block's reply to the sender is capped the same way.
        let reply = String::from_utf8_lossy(&out.wire_replies);
        assert_eq!(reply.matches("\"code\":\"C012\"").count(), MAX_PER_CODE + 1);
    }

    /// A tag holding a terminal-title sequence shows it as escapes, in the
    /// message, under the caret and in JSON: no control byte gets out.
    #[test]
    fn control_characters_are_shown_as_escapes() {
        let src = "{nope\x1b]0;pwned\x07\u{202E}}\n";
        let diags = crate::check(src, &crate::Options::default());
        let d = diags.iter().find(|d| d.code == UNKNOWN_TAG).unwrap();
        assert_eq!(d.message, "unknown tag `nope\\x1b]0;pwned\\x07\\u{202e}`");
        let r = d.render(Some(src));
        assert!(r.contains("1 | {nope\\x1b]0;pwned\\x07\\u{202e}}\n"), "{r}");
        for shown in [r, d.to_json()] {
            assert!(
                !shown
                    .chars()
                    .any(|c| (c.is_control() && c != '\n') || crate::clean::is_bidi_control(c)),
                "{shown:?}"
            );
        }
    }

    /// The caret stays under its character when what's before it is
    /// escaped, and a long line is cut to 80 characters around it.
    #[test]
    fn excerpts_are_cut_and_carets_aligned() {
        let (text, pad) = excerpt("\x1b\tab", 4);
        assert_eq!(text, "\\x1b\tab");
        assert_eq!(pad, "    \t ");

        let line = format!("{}{{x}}{}", "a".repeat(200), "b".repeat(200));
        let (text, pad) = excerpt(&line, 201);
        assert_eq!(text.chars().count(), MAX_EXCERPT + 2, "{text}");
        assert!(text.starts_with('…') && text.ends_with('…'));
        assert_eq!(text.chars().nth(pad.chars().count()), Some('{'));

        let long = format!("unknown tag `{}`", "x".repeat(500));
        assert_eq!(tidy(&long), format!("unknown tag `{}…`", "x".repeat(80)));
    }
}
