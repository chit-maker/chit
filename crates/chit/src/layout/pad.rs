//! `pad=`: the padding of a box, table, row or cell, and reading it.

use crate::diag::{self, Diag, Span};

use super::cx::Cx;
use super::{parse_length, Axis, Length};

/// `pad=` on a box, table, row or cell: whole lines at the top and bottom,
/// whole `ch` at the left and right. A top or bottom given as a length
/// (`mm`, `dots`) also keeps its exact dots, for a box or table that's
/// drawn; a native one prints the whole lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pad {
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
    pub left: usize,
    /// The top and bottom in dots, when given as a length.
    pub top_dots: Option<usize>,
    pub bottom_dots: Option<usize>,
}

impl Pad {
    /// `0,1`: a `ch` at each side, nothing above or below.
    pub const DEFAULT: Pad = Pad {
        top: 0,
        right: 1,
        bottom: 0,
        left: 1,
        top_dots: None,
        bottom_dots: None,
    };

    /// The padding above, in dots, drawn with lines `pitch` dots apart: a
    /// length exactly, lines in whole lines.
    pub fn drawn_top(&self, pitch: usize) -> usize {
        self.top_dots.unwrap_or(self.top * pitch)
    }

    /// The padding below, in dots, drawn: as [`Pad::drawn_top`].
    pub fn drawn_bottom(&self, pitch: usize) -> usize {
        self.bottom_dots.unwrap_or(self.bottom * pitch)
    }
}

/// The forms `pad=` takes, for a hint.
pub const PAD_FORMS: &str = "1 to 4 values in CSS order: `1` (all sides), `0,1` (top and bottom, then left and right), `0,1,2` (top, left and right, bottom) or `0,1,2,1` (top, right, bottom, left)";

/// Parse a `pad=` value: CSS shorthand, comma-separated. A bare number is
/// lines down and `ch` across; `mm` and `dots` work on both. Across, a
/// length is rounded to whole `ch` (with a warning if that changes it).
/// Down, it keeps its dots for a drawn box or table and is rounded to whole
/// lines for a native one: the warning that it's rounded goes in `rounded`,
/// for the caller to give once it knows the box or table is native.
/// Problems are reported at `at`; `taken` says what's used instead of a bad
/// value. `|` is the caller's to handle: its meaning depends on the tag.
pub fn pad_arg(
    cx: &mut Cx,
    v: &str,
    at: &Span,
    taken: &str,
    rounded: &mut Vec<Diag>,
) -> Option<Pad> {
    let bad = |(what, help): (String, String)| {
        Diag::error(diag::BAD_VALUE, at.clone(), what)
            .help(format!("{help}; it's taken as {taken}"))
    };
    let parts: Vec<&str> = v.split(',').map(str::trim).collect();
    if parts.len() > 4 {
        cx.diag(bad((
            format!("`pad` takes at most 4 values, not {}", parts.len()),
            format!("use {PAD_FORMS}"),
        )));
        return None;
    }
    // Which sides each value sets: top, right, bottom, left.
    let sides: &[&[usize]] = match parts.len() {
        1 => &[&[0, 1, 2, 3]],
        2 => &[&[0, 2], &[1, 3]],
        3 => &[&[0], &[1, 3], &[2]],
        _ => &[&[0], &[1], &[2], &[3]],
    };
    let mut out = [0usize; 4];
    let mut exact = [None; 4];
    let mut warned = Vec::new();
    for (p, set) in parts.iter().zip(sides) {
        let l = match pad_length(p) {
            Ok(l) => l,
            Err(problem) => {
                cx.diag(bad(problem));
                return None;
            }
        };
        for &s in *set {
            let down = s % 2 == 0;
            if let Some(problem) = pad_wrong_way(l, p, down, parts.len() == 1) {
                cx.diag(bad(problem));
                return None;
            }
            let (axis, unit) = if down {
                (Axis::Down, cx.length(Length::Line(1.0), Axis::Down, 0))
            } else {
                (Axis::Across, cx.length(Length::Ch(1.0), Axis::Across, 0))
            };
            let dots = cx.length(l, axis, 0);
            if down && matches!(l, Length::Mm(_) | Length::Dots(_)) {
                exact[s] = Some(dots);
            }
            let whole = (dots + unit / 2) / unit;
            if whole * unit != dots && !warned.contains(&(p, down)) {
                warned.push((p, down));
                let d = pad_rounded(at, p, whole, down);
                if down {
                    rounded.push(d);
                } else {
                    cx.diag(d);
                }
            }
            out[s] = whole;
        }
    }
    Some(Pad {
        top: out[0],
        right: out[1],
        bottom: out[2],
        left: out[3],
        top_dots: exact[0],
        bottom_dots: exact[2],
    })
}

/// One value of `pad=` as a length, or what's wrong with it and the help.
fn pad_length(p: &str) -> Result<Length, (String, String)> {
    let Some(l) = parse_length(p) else {
        let what = if p.is_empty() {
            "`pad` has an empty value".to_owned()
        } else {
            format!("`{p}` isn't a padding")
        };
        return Err((what, format!("use {PAD_FORMS}")));
    };
    let n = match l {
        Length::Ch(n)
        | Length::Line(n)
        | Length::Mm(n)
        | Length::Dots(n)
        | Length::Pct(n)
        | Length::Bare(n) => n,
    };
    if n < 0.0 {
        return Err((
            format!("padding can't be negative: `{p}`"),
            "use `0` for none".to_owned(),
        ));
    }
    if let Length::Pct(_) = l {
        return Err((
            format!("`{p}` isn't a padding: `%` isn't allowed"),
            "use lines (a bare number) down and `ch` across, or `mm` or `dots`".to_owned(),
        ));
    }
    Ok(l)
}

/// What's wrong with padding the top or bottom (`down`), or the left or
/// right, by `l`, written `p`: a unit that runs the other way. `alone` says
/// `p` is `pad=`'s only value, so pads all four sides.
fn pad_wrong_way(l: Length, p: &str, down: bool, alone: bool) -> Option<(String, String)> {
    match (l, down) {
        (Length::Ch(_), true) => {
            let help = if alone {
                format!("one value pads all four sides: for the sides only, write `0,{p}`")
            } else {
                "use lines (a bare number), `mm` or `dots` for the top and bottom".to_owned()
            };
            Some((
                format!("`{p}` can't pad the top or bottom: `ch` is across"),
                help,
            ))
        }
        (Length::Line(_), false) => Some((
            format!("`{p}` can't pad the left or right: a line is down"),
            "use `ch` (a bare number), `mm` or `dots` for the left and right".to_owned(),
        )),
        _ => None,
    }
}

/// The warning that padding `p` is rounded to `whole` lines (`down`) or `ch`.
fn pad_rounded(at: &Span, p: &str, whole: usize, down: bool) -> Diag {
    let (to, how, write) = if down {
        (
            format!("{whole} line{}", if whole == 1 { "" } else { "s" }),
            "padding at the top and bottom is whole lines",
            whole.to_string(),
        )
    } else {
        (
            format!("{whole}ch"),
            "padding at the left and right is whole `ch`",
            format!("{whole}ch"),
        )
    };
    Diag::warning(
        diag::INEXACT,
        at.clone(),
        format!("`{p}` is rounded to {to}: {how}"),
    )
    .help(format!("write `{write}` to say so"))
}
