//! Layout: expanded items to pieces.
//!
//! The core knows the text flow, units, alignment, overflow and sealing.
//! Everything else is a feature, called through [`Cx`]. The output is a list
//! of [`Piece`]s: lines of text cells (which the planner prints natively or
//! as raster), pictures (always raster), native codes, feeds, cuts and raw
//! bytes.

use crate::diag::Span;
use crate::features::{Call, Registry};
use crate::modes::{Align, Style};
use crate::raster::Bitmap;
use crate::settings::Printer;

mod cells;
mod cx;
mod finish;
mod lines;
mod pad;
mod text;
mod wrap;

pub use cells::{
    min_of, natural_of, of_dots, CellFont, Inline, Look, Pattern, PicKind, TextLine, FIELD_FOOT,
};
pub use cx::Cx;
pub use pad::{pad_arg, Pad};

/// An expanded chit, ready to lay out.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Text(String, Span),
    /// Direction marks round a parameter's value where it's used in text
    /// (FSI U+2068 … PDI U+2069, see [`crate::expand::isolate`]), so the
    /// value's direction can't reach the text beside it. Laid out as text,
    /// where they print nothing; never part of a body that's data
    /// (`{qr}{$url}{/qr}`).
    Isolate(String, Span),
    Newline {
        blank: bool,
        tags_only: bool,
    },
    /// An opening mode tag: push a frame named `name`, then set each mode.
    Modes {
        name: String,
        sets: Vec<(String, Option<String>)>,
        span: Span,
        /// Where each of `sets` was written, for pointing at a bad one.
        /// Shorter than `sets` (or empty) means "at `span`".
        at: Vec<Span>,
    },
    /// `{/name}`: pop the latest frame with that name.
    ModeOff {
        name: String,
        span: Span,
    },
    /// `{reset}`: every mode back to the chit's start values.
    Reset,
    /// A macro body or include: modes changed inside are put back after.
    Seal(Vec<Item>),
    Call(Box<Call>),
}

/// A native code the printer draws itself, with a raster stand-in.
#[derive(Clone, Debug, PartialEq)]
pub enum NativeKind {
    /// `GS ( k`: model 2, module size in dots, error level 48-51 (L/M/Q/H).
    Qr {
        data: Vec<u8>,
        module: u8,
        level: u8,
        /// Where `quiet=` was written: only a drawn code reads it.
        quiet: Option<Span>,
    },
    /// `GS k m n data`.
    Barcode {
        m: u8,
        data: Vec<u8>,
        height: u8,
        width: u8,
        hri: u8,
    },
    /// A stored logo: `FS p` or `GS ( L` fn 69, `size` (across, down) each 1 or 2.
    Logo {
        key: crate::logos::Key,
        size: (u8, u8),
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Native {
    pub kind: NativeKind,
    pub align: Align,
    /// What to print when the printer can't (or the code sits inside
    /// something raster).
    pub fallback: Bitmap,
    /// Where it was written, if raster=never was in force: then the
    /// fallback is left out, with a warning.
    pub never: Option<Span>,
    /// Where it was written.
    pub at: Span,
}

/// Laid-out output, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Line(TextLine),
    /// Always raster. `why` is for `chit explain`; `at` is the tag that
    /// made it, for problems found when it's sent.
    Pic {
        bmp: Bitmap,
        align: Align,
        why: crate::plan::Reason,
        at: Span,
        /// A block turned 180° (`{turn 180}`): its content as laid out
        /// before turning, `bmp.w` wide, which the plan may send in
        /// upside-down mode (`ESC {`) instead of the picture. Anywhere
        /// else (in a box, a table, a drawn block) the picture is used.
        unturned: Option<Vec<Piece>>,
    },
    Native(Native),
    /// Blank paper, in dots.
    Feed(usize),
    /// `at` is where it was written, for problems found later.
    Cut {
        partial: bool,
        at: Span,
    },
    Raw(Vec<u8>, Span),
}

/// What's fixed for a whole run.
pub struct Env {
    pub printer: Printer,
    pub registry: &'static Registry,
    pub now: chrono::DateTime<chrono::FixedOffset>,
    pub allow_raw: bool,
    /// Whether a parameter's value may decide which file, URL or raw bytes chit uses.
    pub param_sources: bool,
    pub files: crate::expand::Files,
    /// Where `files` are read from.
    pub source: crate::source::Source,
    pub urls: crate::fetch::Urls,
    /// URLs fetched in this run, so a picture used twice is fetched once
    /// (and a dead link only waited for once).
    pub fetched: std::cell::RefCell<
        std::collections::HashMap<String, Result<Vec<u8>, crate::fetch::FetchError>>,
    >,
    /// The printer's outline fonts, loaded.
    pub fonts: crate::outline::Fonts,
    /// Characters no font has that have been warned about, so each is
    /// reported once.
    pub warned: std::cell::RefCell<std::collections::HashSet<char>>,
    /// A fractional size has been rounded for a font that prints only whole
    /// sizes, and warned about (once per chit).
    pub warned_size: std::cell::Cell<bool>,
    /// A spacing tighter than the text has been widened, and warned about
    /// (once per chit).
    pub warned_spacing: std::cell::Cell<bool>,
    /// The job's paper limits.
    pub limits: crate::limits::Limits,
    /// Lengths over the guard's 10 m, in dots, and the tag that gave each:
    /// [`Cx::length`] takes them as 10 m, and they're reported once the
    /// layout is done ([`crate::limits::too_long`]).
    pub too_long: std::cell::RefCell<Vec<(Span, f64)>>,
}

/// A length as written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    Ch(f64),
    Line(f64),
    Mm(f64),
    Dots(f64),
    Pct(f64),
    /// A bare number: `ch` across or `line` down in the flow, `mm` in a canvas.
    Bare(f64),
}

pub fn parse_length(s: &str) -> Option<Length> {
    let s = s.trim();
    let split = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(s.len());
    let (num, unit) = s.split_at(split);
    let n: f64 = num.parse().ok()?;
    Some(match unit.trim() {
        "" => Length::Bare(n),
        "ch" => Length::Ch(n),
        "line" | "lines" => Length::Line(n),
        "mm" => Length::Mm(n),
        "dots" | "dot" => Length::Dots(n),
        "%" => Length::Pct(n),
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Across,
    Down,
}

/// How a line's words may break while wrapping.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Hyph {
    /// `hyphenate` is on: break at pattern points and after hyphens.
    pub on: bool,
    /// The patterns, if `hyphenate` is on and `lang` has some.
    pub dict: Option<crate::hyphen::Dict>,
}

impl Hyph {
    pub fn from_style(s: &Style) -> Hyph {
        Hyph {
            on: s.hyphenate,
            dict: if s.hyphenate {
                crate::hyphen::resolve(&s.lang)
            } else {
                None
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::cells::cells_width;
    use super::wrap::{break_cells, ellipsize, may_break, wrap_words};
    use super::*;

    fn cells(s: &str) -> Vec<Inline> {
        s.chars().map(|c| Inline::Ch(c, Look::plain())).collect()
    }
    fn text(l: &[Inline]) -> String {
        l.iter()
            .map(|c| if let Inline::Ch(ch, _) = c { *ch } else { '#' })
            .collect()
    }

    /// The columns `s` takes on the default printer (Font A, 12 dots each),
    /// and the problems it gives.
    fn columns(s: &str) -> (usize, usize) {
        let o = crate::Options::default();
        let env = Env {
            printer: o.printer.clone(),
            registry: crate::features::Registry::v1(),
            now: chrono::Local::now().fixed_offset(),
            allow_raw: o.allow_raw,
            param_sources: o.param_sources,
            files: o.files.clone(),
            source: o.source.clone(),
            urls: o.urls.clone(),
            fetched: Default::default(),
            fonts: Default::default(),
            warned: Default::default(),
            warned_size: Default::default(),
            warned_spacing: Default::default(),
            limits: o.limits,
            too_long: Default::default(),
        };
        let mut diags = Vec::new();
        let mut cx = Cx::new(&env, &mut diags, crate::modes::Style::default());
        cx.text(s);
        let w = cells_width(&cx.line.cells) / 12;
        (w, diags.len())
    }

    #[test]
    fn spacing_marks_take_a_column() {
        // No font here has Thai, Devanagari or halfwidth katakana: each
        // prints as a box, one column, with a warning.
        // Thai SARA AM: kam, and nam (MAI THO over the first letter).
        assert_eq!(columns("กำ").0, 2);
        assert_eq!(columns("น้ำ").0, 2);
        // Marks over the letter take none: thi.
        assert_eq!(columns("ที่").0, 1);
        // Devanagari vowel signs i and ii, and visarga, take a column;
        // anusvara and vowel sign u don't.
        assert_eq!(columns("कि").0, 2);
        assert_eq!(columns("की").0, 2);
        assert_eq!(columns("कः").0, 2);
        assert_eq!(columns("कं").0, 1);
        assert_eq!(columns("कु").0, 1);
        // Halfwidth katakana with voiced marks: two columns, as printers print them.
        assert_eq!(columns("ﾊﾞ").0, 2);
        assert_eq!(columns("ﾊﾟ").0, 2);
    }

    #[test]
    fn variation_selectors_are_silent() {
        // VS1 and VS17: nothing printed, no room, no warning.
        assert_eq!(columns("x\u{FE00}y"), (2, 0));
        assert_eq!(columns("x\u{E0100}y"), (2, 0));
    }

    #[test]
    fn no_break_before_spacing_mark() {
        let c = |ch| Inline::Ch(ch, Look::plain());
        assert!(!may_break(&c('ก'), &c('\u{0E33}')));
        assert!(!may_break(&c('ﾊ'), &c('\u{FF9E}')));
        assert!(may_break(&c('ก'), &c('ข')));
    }

    #[test]
    fn word_wrap() {
        let (lines, _) = wrap_words(cells("the quick brown fox"), 12 * 10, Hyph::default());
        let t: Vec<String> = lines.iter().map(|l| text(l)).collect();
        assert_eq!(t, ["the quick", "brown fox"]);
    }

    #[test]
    fn break_at_spaces() {
        let t = |s: &str, n: usize| -> Vec<String> {
            break_cells(cells(s), 12 * n)
                .iter()
                .map(|l| text(l))
                .collect()
        };
        assert_eq!(
            t("Another long one that also goes on", 23),
            ["Another long one that", "also goes on"]
        );
        // The space falls exactly at the break.
        assert_eq!(t("abc def", 3), ["abc", "def"]);
        assert_eq!(t("ab   cd", 3), ["ab", "cd"]);
        // Only a word longer than the line splits.
        assert_eq!(t("ab abcdefgh", 4), ["ab", "abcd", "efgh"]);
        // An indent stays, and isn't a place to break.
        assert_eq!(t("  abcdef", 4), ["  ab", "cdef"]);
        assert_eq!(t("", 4), [""]);
    }

    #[test]
    fn ellipsis_is_native_dots() {
        let l = ellipsize(cells("Ham & cheese toastie"), 12 * 12);
        assert_eq!(text(&l), "Ham & che...");
    }

    #[test]
    fn lengths() {
        assert_eq!(parse_length("3mm"), Some(Length::Mm(3.0)));
        assert_eq!(parse_length("80%"), Some(Length::Pct(80.0)));
        assert_eq!(parse_length("4"), Some(Length::Bare(4.0)));
        assert_eq!(parse_length("4xx"), None);
    }
}
