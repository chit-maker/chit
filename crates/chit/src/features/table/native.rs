//! A table as lines of text: its cells' lines side by side, its border and
//! lines as box-drawing characters between them.

use std::rc::Rc;

use super::cells::{piece_h, LinePitch, Placed, Rows};
use super::columns::{Columns, SEP, UNIT};
use super::ruling::{self, Mark, Ruling};
use super::Laid;
use crate::draw::chars;
use crate::layout::{Inline, Look, Piece, TextLine};
use crate::modes::Align;
use crate::plan::BOX_PITCH;

/// One line of a table as text.
pub(super) struct NativeLine {
    /// Its cells, in the order they print.
    pub cells: Vec<Inline>,
    /// Its spacing, when it isn't the natural one.
    pub spacing: Option<usize>,
    /// In a mirrored table, the line in the order written, for
    /// `chit explain`: the table's cells first to last, each one's text in
    /// the order written.
    pub written: Option<Vec<Inline>>,
}

/// The table as lines of text, every row whole lines: each band that has a
/// line, and the lines of each row, top to bottom. `border` names the
/// characters its lines print with; `rtl`, that the table is mirrored. In
/// a boxed table, a line that no line of the table runs down through (a
/// row of blank cells, or a band of only `─` and rounded corners) keeps
/// the box pitch.
pub(super) fn native_lines(
    t: &Laid,
    border: &str,
    lines: &LinePitch,
    rtl: bool,
) -> Vec<NativeLine> {
    let bc = chars(if border == "none" { "single" } else { border });
    let (down, ruling) = (t.rows, t.ruling);
    let one = |put: &dyn Fn(&mut Line) -> bool| {
        let mut line = Line::new(rtl);
        let ruled = put(&mut line);
        let spacing = if lines.boxed && !ruled {
            Some(BOX_PITCH)
        } else {
            lines.shared
        };
        let (cells, written) = line.done();
        NativeLine {
            cells,
            spacing,
            written,
        }
    };
    let mut out = Vec::new();
    for b in 0..=t.grid.nrows {
        if ruling.band(b) {
            out.push(one(&|line| band_line(t, b, down.band_y[b], bc.h, line)));
        }
        if b < t.grid.nrows {
            for y in (down.y[b]..down.y[b] + down.h[b]).step_by(down.pitch) {
                out.push(one(&|line| row_line(t, b, y, bc.v, line)));
            }
        }
    }
    out
}

/// A line of text as it's put together, left to right: its cells in the
/// order they print and, in a mirrored table, its pieces (each cell's
/// content, and what's between them) to put back in the order written.
struct Line {
    cells: Vec<Inline>,
    pieces: Option<Vec<Vec<Inline>>>,
}

impl Line {
    fn new(rtl: bool) -> Line {
        Line {
            cells: Vec::new(),
            pieces: rtl.then(Vec::new),
        }
    }

    /// Something between cells, or at the table's edge: a line, a gap.
    fn put(&mut self, c: Inline) {
        self.between(vec![c]);
    }

    /// A run of things between cells: a line along a column. In the order
    /// written, its corners and joins face the other way.
    fn between(&mut self, cs: Vec<Inline>) {
        if let Some(p) = &mut self.pieces {
            p.push(cs.iter().map(mirror_box).collect());
        }
        self.cells.extend(cs);
    }

    /// A cell's content for the line `y` dots down the table. In the order
    /// written, it's the cell mirrored back: its text as written, and the
    /// room either side of it swapped.
    fn cell(&mut self, k: &Placed, y: usize, cols: &Columns, down: &Rows) {
        let shown = (!k.blank)
            .then(|| cell_text(k, y - down.y[k.row], down))
            .flatten();
        if let Some(p) = &mut self.pieces {
            p.push(cell_content(k, shown, cols, true));
        }
        self.cells.extend(cell_content(k, shown, cols, false));
    }

    /// The line's cells, and in a mirrored table, the line in the order
    /// written: its pieces from right to left.
    fn done(self) -> (Vec<Inline>, Option<Vec<Inline>>) {
        let written = self.pieces.map(|p| p.into_iter().rev().flatten().collect());
        (self.cells, written)
    }
}

/// A box-drawing character as it looks in a mirror: `┌` is `┐`.
fn mirror_box(c: &Inline) -> Inline {
    const PAIRS: [(char, char); 17] = [
        ('┌', '┐'),
        ('└', '┘'),
        ('├', '┤'),
        ('╔', '╗'),
        ('╚', '╝'),
        ('╠', '╣'),
        ('╒', '╕'),
        ('╓', '╖'),
        ('╘', '╛'),
        ('╙', '╜'),
        ('╞', '╡'),
        ('╟', '╢'),
        ('╭', '╮'),
        ('╰', '╯'),
        ('┏', '┓'),
        ('┗', '┛'),
        ('┣', '┫'),
    ];
    match c {
        Inline::Ch(ch, look) => {
            let other = PAIRS.iter().find_map(|&(a, b)| match *ch {
                x if x == a => Some(b),
                x if x == b => Some(a),
                _ => None,
            });
            Inline::Ch(other.unwrap_or(*ch), *look)
        }
        other => other.clone(),
    }
}

/// The line of text `y` dots down the table that's the band above row `b`:
/// a line between rows, or the border, drawn with `h`, put on `line`. Where
/// a cell runs across the band, its content goes on. Is it ruled?
fn band_line(t: &Laid, b: usize, y: usize, h: char, line: &mut Line) -> bool {
    let (ncols, nrows) = (t.grid.ncols, t.grid.nrows);
    let (at, cols, ruling) = (&t.grid.at, t.cols, t.ruling);
    let plain = Look::plain();
    let ruled = (0..=ncols).any(|j| matches!(ruling.mark(b, j), Mark::Ch(ch) if ch != h));
    if cols.edge_l > 0 {
        line.put(mark_inline(ruling, b, 0));
    }
    let mut c = 0;
    while c < ncols {
        let through = (b > 0 && b < nrows)
            .then(|| at[b][c])
            .flatten()
            .filter(|&i| at[b - 1][c] == Some(i));
        match through {
            Some(i) => {
                line.cell(&t.cells[i], y, cols, t.rows);
                c = t.cells[i].col + t.cells[i].cols;
            }
            None => {
                line.between(if ruling.across(b, c) {
                    std::iter::repeat_n(Inline::Ch(h, plain), cols.slot[c] / UNIT).collect()
                } else {
                    vec![Inline::Gap(cols.slot[c])]
                });
                c += 1;
            }
        }
        if c < ncols {
            line.put(mark_inline(ruling, b, c));
        }
    }
    if cols.edge_r > 0 {
        line.put(mark_inline(ruling, b, ncols));
    }
    ruled
}

/// The line of text `y` dots down the table, in row `r`: each cell's
/// content for that line, with `v` where a line runs down between cells,
/// put on `line`. Is it ruled?
fn row_line(t: &Laid, r: usize, y: usize, v: char, line: &mut Line) -> bool {
    let ncols = t.grid.ncols;
    let (cols, ruling) = (t.cols, t.ruling);
    let side = |j: usize, w: usize| {
        if ruling.down(r, j) {
            Inline::Ch(v, Look::plain())
        } else {
            Inline::Gap(w)
        }
    };
    let ruled = (0..=ncols).any(|j| ruling.down(r, j));
    if cols.edge_l > 0 {
        line.put(side(0, UNIT));
    }
    let mut c = 0;
    while c < ncols {
        match t.grid.at[r][c] {
            Some(i) => {
                line.cell(&t.cells[i], y, cols, t.rows);
                c = t.cells[i].col + t.cells[i].cols;
            }
            None => {
                line.put(Inline::Gap(cols.slot[c]));
                c += 1;
            }
        }
        if c < ncols {
            line.put(side(c, SEP));
        }
    }
    if cols.edge_r > 0 {
        line.put(side(ncols, UNIT));
    }
    ruled
}

/// What prints in a line of text where the table's lines meet: above row
/// `b`, left of column `j`.
fn mark_inline(ruling: &Ruling, b: usize, j: usize) -> Inline {
    match ruling.mark(b, j) {
        Mark::None => Inline::Gap(UNIT),
        Mark::Ch(ch) => Inline::Ch(ch, Look::plain()),
        Mark::Round(k) => Inline::Pic(
            Rc::new(ruling::corner(k, BOX_PITCH)),
            Look::plain(),
            crate::layout::PicKind::Drawn("rounded corner"),
        ),
    }
}

/// A cell's content, all its width: `shown`, its line of text, if one
/// prints there ([`cell_text`]). `mirrored`: as it's written in a mirrored
/// table, its text in the order written and the room either side swapped.
fn cell_content(
    k: &Placed,
    shown: Option<&TextLine>,
    cols: &Columns,
    mirrored: bool,
) -> Vec<Inline> {
    if k.blank {
        return vec![Inline::Gap(cols.across_w(k.col, k.cols))];
    }
    let w = cols.span_w(k.col, k.cols, &k.pad);
    let inner = match shown {
        Some(l) if mirrored => TextLine {
            width: w,
            cells: l.written.clone().unwrap_or_else(|| l.cells.clone()),
            align: match l.align {
                Align::Left | Align::Justify => Align::Right,
                Align::Right => Align::Left,
                Align::Center => Align::Center,
            },
            ..l.clone()
        }
        .padded(),
        Some(l) => TextLine {
            width: w,
            ..l.clone()
        }
        .padded(),
        None => vec![Inline::Gap(w)],
    };
    let (left, right) = if mirrored {
        (k.pad.right, k.pad.left)
    } else {
        (k.pad.left, k.pad.right)
    };
    padded(left, right, inner)
}

/// A cell's line in the native grid: `left` and `right` characters of
/// padding either side of its content.
fn padded(left: usize, right: usize, inner: Vec<Inline>) -> Vec<Inline> {
    let mut v = Vec::with_capacity(inner.len() + 2);
    if left > 0 {
        v.push(Inline::Gap(left * UNIT));
    }
    v.extend(inner);
    if right > 0 {
        v.push(Inline::Gap(right * UNIT));
    }
    v
}

/// The line of text of `k` that prints `offset` dots into the cell, with
/// its vertical alignment, if one does.
fn cell_text<'a>(k: &'a Placed, offset: usize, down: &Rows) -> Option<&'a TextLine> {
    let pitch = down.pitch;
    // Inside the padding above and below.
    let last = k.row + k.rows - 1;
    let total: usize =
        (down.y[last] + down.h[last] - down.y[k.row]).saturating_sub(k.pad_h(pitch, false));
    let content: usize = k.pieces.iter().map(|p| piece_h(p, pitch)).sum();
    let shift = k.pad.top * pitch
        + match k.valign {
            crate::modes::VAlign::Top => 0,
            crate::modes::VAlign::Middle => (total.saturating_sub(content) / 2 / pitch) * pitch,
            crate::modes::VAlign::Bottom => (total.saturating_sub(content) / pitch) * pitch,
        };
    let mut y = shift;
    for p in &k.pieces {
        if let Piece::Line(l) = p {
            let h = l.height(pitch);
            if offset >= y && offset < y + h {
                return (offset == y + h - pitch || h == pitch).then_some(l);
            }
            y += h;
        }
    }
    None
}
