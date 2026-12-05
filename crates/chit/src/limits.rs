//! Limits on what one job may do.
//!
//! Two kinds. The paper limits ([`Limits`]) guard against a chit that's
//! valid but wasteful, a typo feeding metres of paper: the printer
//! settings' `[limits]` raise them, and the run (`--limit`), never the chit.
//! The engine's guards are fixed, far above any real chit: they turn what
//! would hang, overflow the stack or run out of memory into an ordinary
//! error. Going over either refuses the whole job, whatever the caller's
//! strictness ([`crate::diag::REFUSING`]).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::diag::{self, Code, Diag, Span};
use crate::layout::{parse_length, Length, Piece};
use crate::settings::Printer;

/// Macro calls and includes one job may expand, together.
pub const MAX_EXPANSIONS: usize = 1_000_000;
/// How deep blocks, macros and includes may nest.
pub const MAX_DEPTH: usize = 256;
/// The longest length a chit may give, in mm: 10 m.
pub const MAX_LENGTH_MM: f64 = 10_000.0;
/// The largest number a chit may give for anything: a million.
pub const MAX_COUNT: f64 = 1_000_000.0;
/// The largest file a chit may read, in bytes: 32 MB.
pub const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

/// The paper limits for one job.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// The paper the whole job may use, in mm.
    pub job_mm: f64,
    /// How many times it may cut.
    pub cuts: usize,
    /// How far one `{feed}` may move the paper, in mm.
    pub feed_mm: f64,
    /// How tall one picture may be, in mm.
    pub picture_mm: f64,
}

impl Default for Limits {
    /// 2 m of paper, 20 cuts, a feed of 50 cm, a picture 1 m tall.
    fn default() -> Self {
        Limits {
            job_mm: 2_000.0,
            cuts: 20,
            feed_mm: 500.0,
            picture_mm: 1_000.0,
        }
    }
}

/// The paper limits' names, as `[limits]` and `--limit` write them.
pub const NAMES: [&str; 4] = ["job", "cuts", "feed", "picture"];

/// `[limits]` in the printer settings, as written: each a length in `mm`
/// or `dots` (`job = "5000mm"`), `cuts` a whole number.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct LimitTable {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cuts: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
}

impl LimitTable {
    pub fn is_empty(&self) -> bool {
        *self == LimitTable::default()
    }

    /// Each limit given, as `--limit` would write it.
    fn entries(&self) -> Vec<(&'static str, String)> {
        let mut v = Vec::new();
        if let Some(j) = &self.job {
            v.push(("job", j.clone()));
        }
        if let Some(c) = self.cuts {
            v.push(("cuts", c.to_string()));
        }
        if let Some(f) = &self.feed {
            v.push(("feed", f.clone()));
        }
        if let Some(p) = &self.picture {
            v.push(("picture", p.clone()));
        }
        v
    }
}

impl Limits {
    /// The defaults, then the printer settings' `[limits]`, then the run's
    /// (`--limit job=5000mm`), each replacing what came before. The error
    /// says which went wrong: `[limits] job: …` or `job: …`.
    pub(crate) fn new(p: &Printer, run: &BTreeMap<String, String>) -> Result<Limits, String> {
        let mut l = Limits::default();
        for (k, v) in p.limits.entries() {
            l.set(k, &v, p.dots_per_mm)
                .map_err(|e| format!("[limits] {k}: {e}"))?;
        }
        for (k, v) in run {
            l.set(k, v, p.dots_per_mm)
                .map_err(|e| format!("{k}: {e}"))?;
        }
        Ok(l)
    }

    /// Set limit `key` to `value`: a length in `mm` or `dots` (at
    /// `dots_per_mm`), or for `cuts` a whole number.
    pub(crate) fn set(&mut self, key: &str, value: &str, dots_per_mm: f64) -> Result<(), String> {
        let value = value.trim();
        if key == "cuts" {
            self.cuts = value
                .parse()
                .map_err(|_| format!("`{value}` isn't a whole number of cuts"))?;
            return Ok(());
        }
        let slot = match key {
            "job" => &mut self.job_mm,
            "feed" => &mut self.feed_mm,
            "picture" => &mut self.picture_mm,
            _ => {
                return Err(format!(
                    "there's no limit `{key}`: the limits are {}",
                    NAMES.join(", ")
                ))
            }
        };
        let mm = match parse_length(value) {
            Some(Length::Mm(n)) => n,
            Some(Length::Dots(n)) => n / dots_per_mm,
            _ => {
                return Err(format!(
                    "`{value}` isn't a length in `mm` or `dots`, like `5000mm`"
                ))
            }
        };
        if !(mm.is_finite() && mm >= 0.0) {
            return Err(format!("`{value}` isn't a length of paper"));
        }
        *slot = mm;
        Ok(())
    }
}

/// The first number in `v` over [`MAX_COUNT`], if any: `pad=1,42949672960`
/// has one.
pub fn too_many(v: &str) -> Option<f64> {
    v.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .filter_map(|n| n.parse::<f64>().ok())
        .find(|n| *n > MAX_COUNT)
}

/// A number over [`MAX_COUNT`], `n`, in option `name`'s value, at `at`.
pub fn too_many_at(at: Span, name: &str, n: f64) -> Diag {
    Diag::error(
        diag::VALUE_TOO_LARGE,
        at,
        format!("`{name}` is given {n}, over chit's limit of a million for any number: nothing is printed"),
    )
    .help("no receipt needs that many: check the number")
}

/// The largest length the guard allows, in the printer's dots.
pub fn max_dots(p: &Printer) -> f64 {
    p.mm(MAX_LENGTH_MM)
}

/// A length over the guard, `dots` long, given at `at`.
pub fn too_long(at: Span, dots: f64, p: &Printer) -> Diag {
    Diag::error(
        diag::VALUE_TOO_LARGE,
        at,
        format!(
            "a length of {} is over chit's limit of 10 m: nothing is printed",
            metres(dots / p.dots_per_mm)
        ),
    )
    .help("no receipt is that long: check the number and its unit")
}

/// Millimetres as people say them, to the millimetre: `2.004 m`, `120 mm`.
fn metres(mm: f64) -> String {
    let mm = mm.round();
    if mm >= 1_000.0 {
        let m = format!("{:.3}", mm / 1_000.0);
        format!("{} m", m.trim_end_matches('0').trim_end_matches('.'))
    } else {
        format!("{mm} mm")
    }
}

/// A paper limit gone over: what it is, what the chit would use, and how
/// to raise it.
fn over(code: Code, at: Span, what: String, limit: &str, raise: String) -> Diag {
    Diag::error(
        code,
        at,
        format!("{what}, over its limit of {limit}: nothing is printed"),
    )
    .help(format!("if that's meant, raise the limit: {raise}"))
}

/// How to raise limit `key` to `value`, in the settings and for one run.
fn raise(key: &str, value: &str) -> String {
    format!("`{key} = \"{value}\"` in the printer settings' `[limits]`, or `--limit {key}={value}`")
}

/// The limit on one `{feed}`, checked where it's written: `dots` long.
pub fn feed(at: &Span, dots: usize, p: &Printer, l: &Limits) -> Option<Diag> {
    let mm = dots as f64 / p.dots_per_mm;
    (mm > l.feed_mm + 1e-9).then(|| {
        over(
            diag::FEED_TOO_LONG,
            at.clone(),
            format!("this feed is {}", metres(mm)),
            &metres(l.feed_mm),
            raise("feed", &format!("{}mm", mm.ceil())),
        )
    })
}

/// The paper limits on the job's laid-out pieces: each picture's height,
/// the cuts, and the paper the whole job uses. The paper is measured as
/// the plan moves it: a line its spacing, a picture or a code its height,
/// a feed its length, a cut what's fed to the blade. Bytes `{raw}` sends
/// aren't counted: chit can't follow what they do.
pub fn check(pieces: &[Piece], p: &Printer, l: &Limits) -> Vec<Diag> {
    let mut out = Vec::new();
    let mut used = 0usize;
    let mut cuts = 0usize;
    let mut crossed = false;
    let job = p.mm(l.job_mm);
    for piece in pieces {
        used += advance(piece, p);
        match piece {
            Piece::Pic { bmp, at, .. } => {
                let mm = bmp.h as f64 / p.dots_per_mm;
                if mm > l.picture_mm + 1e-9 {
                    out.push(over(
                        diag::PICTURE_TOO_TALL,
                        at.clone(),
                        format!("this picture is {} tall", metres(mm)),
                        &metres(l.picture_mm),
                        raise("picture", &format!("{}mm", mm.ceil())),
                    ));
                }
            }
            Piece::Cut { at, .. } => {
                cuts += 1;
                if cuts == l.cuts + 1 {
                    let all = cuts_in(pieces);
                    out.push(over(
                        diag::TOO_MANY_CUTS,
                        at.clone(),
                        format!("this job cuts {all} times (this is the first cut over)"),
                        &format!("{} cuts", l.cuts),
                        format!("`cuts = {all}` in the printer settings' `[limits]`, or `--limit cuts={all}`"),
                    ));
                }
            }
            _ => {}
        }
        if !crossed && used as f64 > job + 1e-9 {
            crossed = true;
            out.push(Diag::error(diag::JOB_TOO_LONG, place(piece), String::new()));
        }
    }
    // The job's own problem says how much it would use in all, known only now.
    if let Some(d) = out.iter_mut().find(|d| d.code == diag::JOB_TOO_LONG) {
        let mm = used as f64 / p.dots_per_mm;
        *d = over(
            diag::JOB_TOO_LONG,
            d.span.clone(),
            format!(
                "this job would use {} of paper (it goes over here)",
                metres(mm)
            ),
            &metres(l.job_mm),
            raise("job", &format!("{}mm", mm.ceil())),
        );
    }
    out
}

fn cuts_in(pieces: &[Piece]) -> usize {
    pieces
        .iter()
        .filter(|p| matches!(p, Piece::Cut { .. }))
        .count()
}

/// How far the paper moves for `piece`, in dots.
fn advance(piece: &Piece, p: &Printer) -> usize {
    match piece {
        Piece::Line(l) => crate::plan::line_spacing(l, p),
        Piece::Pic { bmp, .. } => bmp.h,
        Piece::Native(n) => n.fallback.h,
        Piece::Feed(d) => *d,
        Piece::Cut { .. } => p
            .mm(if p.has_cutter {
                p.feed_before_cut_mm
            } else {
                p.blade_gap_mm
            })
            .round() as usize,
        Piece::Raw(..) => 0,
    }
}

/// Where `piece` was written, as near as it's known.
fn place(piece: &Piece) -> Span {
    match piece {
        Piece::Line(l) => Span::at(l.line, 1),
        Piece::Pic { at, .. } | Piece::Cut { at, .. } | Piece::Raw(_, at) => at.clone(),
        Piece::Native(n) => n.at.clone(),
        Piece::Feed(_) => Span::default(),
    }
}
