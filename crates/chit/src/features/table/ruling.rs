//! Where a table's border and inside lines run, and how they're drawn.
//!
//! The table is a grid of places, each in a cell, or in none past a short
//! row's end. A line runs along the edge between two places in different
//! cells: an inside line (`lines=`) when both are shown, the border when
//! one is shown and the other is blank or outside the table, and nothing
//! when neither is. Every corner, join and step of the outline then comes
//! from which lines meet at each grid point, the same in characters and
//! in a picture.

use std::ops::Range;

use crate::diag::{self, did_you_mean, Diag, Span};
use crate::draw::{chars, line_style};
use crate::layout::Cx;
use crate::raster::{Bitmap, Ellipse, LineStyle, Sweep};

/// The lines `lines=` asks for inside the table.
#[derive(Clone, Copy, Default)]
pub struct Inside {
    pub header: bool,
    pub rows: bool,
    pub cols: bool,
}

impl Inside {
    /// A table's `lines=`: `header`, `rows` and `cols` joined with `+`, or
    /// `all` or `none` on its own.
    pub fn parse(v: &str, at: &Span, cx: &mut Cx) -> Inside {
        let (whole, named) = parse_words(v, at, cx, &["header", "rows", "cols"], "a kind of line");
        let has = |w: &str| whole == Some(true) || named.contains(&w);
        Inside {
            header: has("header"),
            rows: has("rows"),
            cols: has("cols"),
        }
    }
}

/// A cell's or row's own lines: each edge drawn, left out, or not said
/// (the row's, then the table's).
#[derive(Clone, Copy, Default)]
pub struct Edges {
    pub top: Option<bool>,
    pub bottom: Option<bool>,
    pub left: Option<bool>,
    pub right: Option<bool>,
}

impl Edges {
    /// A cell's or row's `lines=`: `top`, `bottom`, `left` and `right`
    /// joined with `+` draw those edges and leave the others as they are;
    /// `all` draws every edge and `none` leaves every one out.
    pub fn parse(v: &str, at: &Span, cx: &mut Cx) -> Edges {
        let (whole, named) = parse_words(v, at, cx, &["top", "bottom", "left", "right"], "an edge");
        let edge = |w: &str| whole.or(named.contains(&w).then_some(true));
        Edges {
            top: edge("top"),
            bottom: edge("bottom"),
            left: edge("left"),
            right: edge("right"),
        }
    }

    /// What it says about one side.
    fn side(&self, s: Side) -> Option<bool> {
        match s {
            Side::Top => self.top,
            Side::Bottom => self.bottom,
            Side::Left => self.left,
            Side::Right => self.right,
        }
    }
}

/// A side of a place in the table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Side::Top => "top",
            Side::Bottom => "bottom",
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

/// Words joined with `+`, each one of `kinds`, or `all` or `none` on its
/// own: `Some(true)` for `all`, `Some(false)` for `none`, and the words
/// named. A word that isn't one is reported and left out; `all` with
/// others is still `all`, and `none` with others is left out.
fn parse_words(
    v: &str,
    at: &Span,
    cx: &mut Cx,
    kinds: &[&'static str],
    noun: &str,
) -> (Option<bool>, Vec<&'static str>) {
    let (mut whole, mut named) = (None, Vec::new());
    let mut col = at.col;
    let combined = v.contains('+');
    let listed = match kinds {
        [rest @ .., last] => format!(
            "{} and `{last}`",
            rest.iter()
                .map(|k| format!("`{k}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        [] => String::new(),
    };
    for part in v.split('+') {
        let here = Span {
            col: col + (part.len() - part.trim_start().len()),
            ..at.clone()
        };
        col += part.chars().count() + 1;
        match part.trim() {
            w @ ("all" | "none") => {
                if w == "all" {
                    whole = Some(true);
                } else if !combined {
                    whole = Some(false);
                }
                if combined {
                    let (what, taken) = if w == "all" {
                        ("every line", "it's taken as `all`")
                    } else {
                        ("no lines", "it's left out")
                    };
                    cx.diag(
                        Diag::error(
                            diag::BAD_VALUE,
                            here,
                            format!("`{w}` is {what}: it doesn't combine with others"),
                        )
                        .help(format!(
                            "use `{w}` on its own, or join {listed} with `+`; {taken}"
                        )),
                    );
                }
            }
            w => match kinds.iter().find(|&&k| k == w) {
                Some(k) => named.push(*k),
                None => {
                    let d = Diag::error(diag::BAD_VALUE, here, format!("`{w}` isn't {noun}"));
                    let words = kinds.iter().copied().chain(["all", "none"]);
                    let alts = kinds.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>();
                    let or_list = match alts.as_slice() {
                        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
                        [] => String::new(),
                    };
                    cx.diag(match did_you_mean(w, words) {
                        Some(s) => d.help(format!("did you mean `{s}`? It's left out")),
                        None => d.help(format!(
                            "use {or_list}, joined with `+`, or `all` or `none`; it's left out"
                        )),
                    });
                }
            },
        }
    }
    (whole, named)
}

/// A rounded corner of the outline: which way its two lines go.
#[derive(Clone, Copy)]
pub struct Corner {
    pub right: bool,
    pub down: bool,
}

/// What prints where lines meet, in a character grid.
pub enum Mark {
    /// No line: a space.
    None,
    Ch(char),
    /// A rounded corner, which no printer character set has: drawn.
    Round(Corner),
}

/// The radius of a rounded corner, in dots: it keeps the curve inside the
/// corner's own character cell, so the corner is the same as text or as a
/// picture.
const RADIUS: f64 = 6.0;

/// The lines of a table.
pub struct Ruling {
    nrows: usize,
    ncols: usize,
    /// `h[b][c]`: a line along the top of row `b` (the table's foot when
    /// `b` is the number of rows) over column `c`.
    h: Vec<Vec<bool>>,
    /// `v[r][j]`: a line down the left of column `j` (the table's right
    /// side when `j` is the number of columns) beside row `r`.
    v: Vec<Vec<bool>>,
    /// Is the place shown: not in a blank cell?
    shown: Vec<Vec<bool>>,
    /// Is there a band for a line along the top of row `b`?
    band: Vec<bool>,
    style: String,
}

/// Who set a line: a cell, by its index, or a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    Cell(usize),
    Row(usize),
}

/// Two neighbours disagreeing about the line between them: `off` leaves
/// out its `side` and `on` draws it. The line is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Disagree {
    pub off: Who,
    pub side: Side,
    pub on: Who,
}

/// What each cell and row says about its own lines.
pub struct Own<'a> {
    /// Each cell's `lines=`.
    pub cells: &'a [Edges],
    /// Each row's `lines=`.
    pub rows: &'a [Edges],
}

impl Own<'_> {
    /// What the place at row `r` in cell `i` says about its `side`, and
    /// who said it: the cell, else its row.
    fn wish(&self, r: usize, i: usize, side: Side) -> Option<(bool, Who)> {
        let cell = self.cells[i].side(side).map(|x| (x, Who::Cell(i)));
        cell.or_else(|| self.rows[r].side(side).map(|x| (x, Who::Row(r))))
    }
}

impl Ruling {
    /// `cell[r][c]` is the cell at each place, `None` past a short row's
    /// end, and `blank[i]` says whether cell `i` is blank. `row_line(r)`
    /// says whether `lines=` puts a line under row `r`. `own` is what the
    /// cells and rows say about their own edges, which wins over the
    /// table: a cell's, then its row's. Where two neighbours disagree, the
    /// line is drawn, and it's noted in `disagree`.
    pub fn new(
        cell: &[Vec<Option<usize>>],
        blank: &[bool],
        border: &str,
        inside: Inside,
        row_line: impl Fn(usize) -> bool,
        own: &Own,
        disagree: &mut Vec<Disagree>,
    ) -> Ruling {
        let nrows = cell.len();
        let ncols = cell.first().map_or(0, Vec::len);
        let has_border = border != "none";
        let shown: Vec<Vec<bool>> = cell
            .iter()
            .map(|row| row.iter().map(|k| k.is_none_or(|i| !blank[i])).collect())
            .collect();
        // A line between two places: none inside one cell; by default an
        // inside line between two shown places and the border between a
        // shown place and a blank one or the outside; and what the cells
        // or rows either side say over that.
        let mut edge = |a: Option<(usize, usize)>,
                        sa: Side,
                        b: Option<(usize, usize)>,
                        sb: Side,
                        inner: bool|
         -> bool {
            let owner = |p: Option<(usize, usize)>| p.and_then(|(r, c)| cell[r][c]);
            if a.is_some() && b.is_some() && owner(a).is_some() && owner(a) == owner(b) {
                return false;
            }
            let on = |p: Option<(usize, usize)>| p.is_some_and(|(r, c)| shown[r][c]);
            let wish = |p: Option<(usize, usize)>, s: Side| {
                p.and_then(|(r, c)| {
                    cell[r][c]
                        .filter(|&i| !blank[i])
                        .and_then(|i| own.wish(r, i, s))
                })
            };
            let default = match (on(a), on(b)) {
                (true, true) => inner,
                (true, false) | (false, true) => has_border,
                _ => return false,
            };
            match (wish(a, sa), wish(b, sb)) {
                (None, None) => default,
                (Some((x, _)), None) | (None, Some((x, _))) => x,
                (Some((x, wa)), Some((y, wb))) => {
                    if x != y {
                        let d = if x {
                            Disagree {
                                off: wb,
                                side: sb,
                                on: wa,
                            }
                        } else {
                            Disagree {
                                off: wa,
                                side: sa,
                                on: wb,
                            }
                        };
                        if !disagree.contains(&d) {
                            disagree.push(d);
                        }
                    }
                    x || y
                }
            }
        };
        let mut h = vec![vec![false; ncols]; nrows + 1];
        for (b, row) in h.iter_mut().enumerate() {
            for (c, x) in row.iter_mut().enumerate() {
                *x = edge(
                    b.checked_sub(1).map(|r| (r, c)),
                    Side::Bottom,
                    (b < nrows).then_some((b, c)),
                    Side::Top,
                    b > 0 && b < nrows && row_line(b - 1),
                );
            }
        }
        let mut v = vec![vec![false; ncols + 1]; nrows];
        for (r, row) in v.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                *x = edge(
                    j.checked_sub(1).map(|c| (r, c)),
                    Side::Right,
                    (j < ncols).then_some((r, j)),
                    Side::Left,
                    inside.cols,
                );
            }
        }
        // A line asked for between rows keeps its band where a cell spans
        // across it, so the rows stay where they'd be.
        let spanned =
            |b: usize| (0..ncols).any(|c| cell[b][c].is_some() && cell[b][c] == cell[b - 1][c]);
        let band = (0..=nrows)
            .map(|b| {
                h[b].iter().any(|&x| x) || (b > 0 && b < nrows && row_line(b - 1) && spanned(b))
            })
            .collect();
        let style = if has_border {
            border.to_owned()
        } else {
            "single".into()
        };
        Ruling {
            nrows,
            ncols,
            h,
            v,
            shown,
            band,
            style,
        }
    }

    /// Is there a band for a line along the top of row `b` (the foot at
    /// the number of rows)?
    pub fn band(&self, b: usize) -> bool {
        self.band[b]
    }

    /// Is there a line along the top of row `b` over column `c`?
    pub fn across(&self, b: usize, c: usize) -> bool {
        self.h[b][c]
    }

    /// Is there a line down the left of column `j` beside row `r`?
    pub fn down(&self, r: usize, j: usize) -> bool {
        self.v[r][j]
    }

    /// Is there a line down the left of column `j` beside any row?
    pub fn down_any(&self, j: usize) -> bool {
        self.v.iter().any(|row| row[j])
    }

    /// Is any line drawn down the table? Then every line is box-drawing,
    /// 24 dots apart so they join.
    pub fn boxed(&self) -> bool {
        self.v.iter().flatten().any(|&x| x)
    }

    /// The lines round a cell at `rows` × `cols`: left, right, top, bottom.
    pub fn round_cell(&self, rows: Range<usize>, cols: Range<usize>) -> (bool, bool, bool, bool) {
        let side = |j: usize| rows.clone().any(|r| self.v[r][j]);
        let end = |b: usize| cols.clone().any(|c| self.h[b][c]);
        (
            side(cols.start),
            side(cols.end),
            end(rows.start),
            end(rows.end),
        )
    }

    /// The lines meeting at the grid point above row `b`, left of column
    /// `j`: up, down, left, right.
    fn arms(&self, b: usize, j: usize) -> (bool, bool, bool, bool) {
        (
            b > 0 && self.v[b - 1][j],
            b < self.nrows && self.v[b][j],
            j > 0 && self.h[b][j - 1],
            j < self.ncols && self.h[b][j],
        )
    }

    /// Does a line end at this grid point with nothing else there? It
    /// stops at the edge of its cell, short of the point, as a cell's own
    /// edge does.
    fn lone(&self, b: usize, j: usize) -> bool {
        let (u, d, l, r) = self.arms(b, j);
        [u, d, l, r].iter().filter(|&&x| x).count() == 1
    }

    /// Is the corner at this grid point an outside corner of the outline:
    /// only one of the four places round it shown?
    fn outside(&self, b: usize, j: usize) -> bool {
        let shown = |r: Option<usize>, c: Option<usize>| match (r, c) {
            (Some(r), Some(c)) if r < self.nrows && c < self.ncols => self.shown[r][c],
            _ => false,
        };
        let n = [
            (b.checked_sub(1), j.checked_sub(1)),
            (b.checked_sub(1), Some(j)),
            (Some(b), j.checked_sub(1)),
            (Some(b), Some(j)),
        ]
        .iter()
        .filter(|(r, c)| shown(*r, *c))
        .count();
        n == 1
    }

    /// What prints at a grid point in a character grid: nothing where a
    /// line ends with nothing else there. Only the outline's outside
    /// corners are rounded: a step in it, or a corner of lines inside, is
    /// square.
    pub fn mark(&self, b: usize, j: usize) -> Mark {
        let bc = chars(&self.style);
        let sq = chars(if self.style == "rounded" {
            "single"
        } else {
            &self.style
        });
        if self.lone(b, j) {
            return Mark::None;
        }
        let (u, d, l, r) = self.arms(b, j);
        let ch = match (u, d, l, r) {
            (false, false, false, false) => return Mark::None,
            (_, _, false, false) => bc.v,
            (false, false, _, _) => bc.h,
            (true, true, true, true) => bc.x,
            (false, true, true, true) => bc.t,
            (true, false, true, true) => bc.b,
            (true, true, false, true) => bc.l,
            (true, true, true, false) => bc.r,
            (_, down, _, right) => {
                if self.style == "rounded" && self.outside(b, j) {
                    return Mark::Round(Corner { right, down });
                }
                match (down, right) {
                    (true, true) => sq.tl,
                    (true, false) => sq.tr,
                    (false, true) => sq.bl,
                    (false, false) => sq.br,
                }
            }
        };
        Mark::Ch(ch)
    }

    /// The rounded corners, as (row boundary, column boundary, corner).
    pub fn rounded(&self) -> Vec<(usize, usize, Corner)> {
        let mut out = Vec::new();
        for b in 0..=self.nrows {
            for j in 0..=self.ncols {
                if let Mark::Round(k) = self.mark(b, j) {
                    out.push((b, j, k));
                }
            }
        }
        out
    }

    /// Draw the lines onto `frame`. `xs[j]` is the middle of the line left
    /// of column `j` and `ys[b]` the middle of the band above row `b` (or
    /// the edge between rows, with no band); `half_w[j]` and `half_h[b]`
    /// are half the room a grid point has across and down, nothing where
    /// there's none. Lines are drawn where the characters would print, so
    /// a drawn table looks as it does in text.
    pub fn draw(&self, frame: &mut Bitmap, xs: &[f64], ys: &[f64], half_w: &[f64], half_h: &[f64]) {
        let (ls, _) = line_style(&self.style);
        // Solid lines are drawn as rectangles, so they meet square; a
        // double line is a wide one with its middle taken out again.
        let (t, hollow) = match self.style.as_str() {
            "double" => (6.0, Some(2.0)),
            "thick" => (4.0, None),
            _ => (2.0, None),
        };
        let solid = matches!(ls, LineStyle::Solid | LineStyle::Double);
        // A line ending at a point with nothing else there stops at the
        // edge of the point's room, as its character would: the rectangle
        // it's drawn as is pulled back by its half width.
        let stop = |lone: bool, half: f64| {
            if lone && half > 0.0 {
                half + if solid { t / 2.0 } else { 0.0 }
            } else {
                0.0
            }
        };
        // Each line, and how far a double line's middle runs on past its
        // ends: to the end where it stops, so it's left open.
        let mut segs: Vec<(Seg, (f64, f64))> = Vec::new();
        let open = |lone: bool| {
            if lone {
                hollow.map_or(0.0, |g| (t - g) / 2.0)
            } else {
                0.0
            }
        };
        for (b, row) in self.h.iter().enumerate() {
            for (c, _) in row.iter().enumerate().filter(|(_, &on)| on) {
                let (s, e) = (self.lone(b, c), self.lone(b, c + 1));
                let x0 = xs[c] + stop(s, half_w[c]);
                let x1 = xs[c + 1] - stop(e, half_w[c + 1]);
                segs.push(((x0, ys[b], x1, ys[b]), (open(s), open(e))));
            }
        }
        for (r, row) in self.v.iter().enumerate() {
            for (j, _) in row.iter().enumerate().filter(|(_, &on)| on) {
                let (s, e) = (self.lone(r, j), self.lone(r + 1, j));
                let y0 = ys[r] + stop(s, half_h[r]);
                let y1 = ys[r + 1] - stop(e, half_h[r + 1]);
                segs.push(((xs[j], y0, xs[j], y1), (open(s), open(e))));
            }
        }
        let rect = |frame: &mut Bitmap, &(x0, y0, x1, y1): &Seg, t: f64, v: bool| {
            let (a, b) = ((x0 - t / 2.0).round() as i64, (y0 - t / 2.0).round() as i64);
            let (c, d) = ((x1 + t / 2.0).round() as i64, (y1 + t / 2.0).round() as i64);
            frame.fill_rect(a, b, c - a, d - b, v);
        };
        for (s, _) in &segs {
            if solid {
                rect(frame, s, t, true);
            } else {
                frame.line(s.0, s.1, s.2, s.3, ls, 2.0);
            }
        }
        if let Some(gap) = hollow {
            for &((x0, y0, x1, y1), (a, b)) in &segs {
                let s = if y0 == y1 {
                    (x0 - a, y0, x1 + b, y1)
                } else {
                    (x0, y0 - a, x1, y1 + b)
                };
                rect(frame, &s, gap, false);
            }
        }
        for (b, j, k) in self.rounded() {
            let h = (2.0 * half_h[b]) as usize;
            let (x, y) = ((xs[j] - half_w[j]) as i64, (ys[b] - half_h[b]) as i64);
            frame.fill_rect(x, y, (2.0 * half_w[j]) as i64, h as i64, false);
            frame.blit(&corner(k, h), x, y);
        }
    }
}

/// A line from one point to another: x0, y0, x1, y1.
type Seg = (f64, f64, f64, f64);

/// A rounded corner in a character cell 12 dots wide and `h` high, its
/// lines where `─` and `│` print: the same picture for a table printed as
/// text and one drawn.
pub fn corner(k: Corner, h: usize) -> Bitmap {
    let mut b = Bitmap::new(12, h);
    let (x, y) = (6.0, (h / 2) as f64);
    let cx = if k.right { x + RADIUS } else { x - RADIUS };
    let cy = if k.down { y + RADIUS } else { y - RADIUS };
    // Angles go clockwise from east, y down.
    let (from, to): (f64, f64) = match (k.right, k.down) {
        (true, true) => (180.0, 270.0),
        (false, true) => (270.0, 360.0),
        (true, false) => (90.0, 180.0),
        (false, false) => (0.0, 90.0),
    };
    let corner = Ellipse {
        cx,
        cy,
        rx: RADIUS,
        ry: RADIUS,
    };
    b.arc(corner, Sweep { from, to }, 2.0);
    let (y0, y1) = if k.down {
        (cy as i64, h as i64)
    } else {
        (0, cy as i64)
    };
    b.fill_rect(5, y0, 2, y1 - y0, true);
    b
}

/// Is the point inside the curve of a rounded corner at `(x, y)` (where
/// its lines meet), or clear of the corner altogether? A fill keeps to it.
pub fn inside_corner(k: Corner, x: f64, y: f64, px: usize, py: usize) -> bool {
    let cx = if k.right { x + RADIUS } else { x - RADIUS };
    let cy = if k.down { y + RADIUS } else { y - RADIUS };
    let (fx, fy) = (px as f64 + 0.5, py as f64 + 0.5);
    let beyond =
        (if k.right { fx < cx } else { fx > cx }) && (if k.down { fy < cy } else { fy > cy });
    !beyond || (fx - cx).powi(2) + (fy - cy).powi(2) <= (RADIUS - 1.0).powi(2)
}
