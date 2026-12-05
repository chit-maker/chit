//! A table's columns: the widths written, each column's look and padding,
//! and how wide each column is in the room there is.

use std::collections::HashMap;

use super::cells::{cell_modes, rotate_pieces};
use super::ruling::Ruling;
use super::{Grid, Pos, Written};
use crate::diag::{self, did_you_mean, Diag, Span};
use crate::features::Call;
use crate::layout::{min_of, natural_of, pad_arg, parse_length, Axis, Cx, Pad, Piece};
use crate::raster::Fill;

/// A `ch` in dots: column widths are whole `ch`, so native text lines up.
pub(super) const UNIT: usize = 12;
/// The gap between two columns, in dots: room for a line down the table.
pub(super) const SEP: usize = UNIT;

pub(super) enum W {
    Share(f64),
    /// A length, in dots, and as written.
    Fixed(usize, String),
    Auto,
    /// A `%` width while measuring, as a fraction: the room is unlimited,
    /// so it's sized from its content (see [`measured_room`]).
    Pct(f64),
}

/// The column widths a table was given.
pub(super) struct WidthSpec {
    /// One for each column written; none if no widths were.
    pub(super) cols: Vec<W>,
    /// The widths as written, and where.
    pub(super) src: Option<String>,
    pub(super) at: Span,
}

/// The table's column widths: the table's own, or else its first row's.
/// They're set once, so widths on any other row are reported and left out.
pub(super) fn table_widths(t: &Written, cx: &mut Cx) -> WidthSpec {
    let (a, call, rows) = (&t.call.args, t.call, t.rows);
    let (src, at) = match a.get("widths") {
        Some(w) => (Some(w.to_owned()), a.span("widths", &call.span)),
        None => match &rows[0].widths {
            Some((w, at)) => (Some(w.clone()), at.clone()),
            None => (None, call.span.clone()),
        },
    };
    let cols: Vec<W> = src
        .as_deref()
        .map(|s| parse_widths(s, &at, cx))
        .unwrap_or_default();
    if t.fixed.is_none() {
        let from_table = a.has("widths");
        for (i, r) in rows
            .iter()
            .enumerate()
            .filter(|(i, _)| *i > 0 || from_table)
        {
            // A row on its own is laid out as a table with the row's widths.
            if let Some((_, at)) = r
                .widths
                .as_ref()
                .filter(|(_, at)| a.at.get("widths") != Some(at))
            {
                let why = if i == 0 {
                    "the table's own widths are used"
                } else {
                    "a table's widths come from the table or its first row"
                };
                cx.diag(
                    Diag::warning(
                        diag::UNUSED_OPTION,
                        at.clone(),
                        format!("these row widths are left out: {why}"),
                    )
                    .help("put the widths on the table: `{table 3|1}`"),
                );
            }
        }
    }
    WidthSpec { cols, src, at }
}

/// The column widths in `s`. An entry that isn't one is reported and
/// taken as `auto`.
fn parse_widths(s: &str, at: &Span, cx: &mut Cx) -> Vec<W> {
    let mut col = at.col;
    let mut out = Vec::new();
    for e in s.split('|') {
        let here = Span {
            col: col + (e.len() - e.trim_start().len()),
            ..at.clone()
        };
        col += e.chars().count() + 1;
        let e = e.trim();
        out.push(if e == "auto" || e.is_empty() {
            W::Auto
        } else if let Ok(n) = e.parse::<f64>() {
            W::Share(n)
        } else if let Some(l) = parse_length(e) {
            match l {
                crate::layout::Length::Pct(n) if cx.measuring => W::Pct(n / 100.0),
                l => W::Fixed(cx.length(l, Axis::Across, cx.width), e.to_owned()),
            }
        } else {
            let d = Diag::error(diag::BAD_VALUE, here, format!("`{e}` isn't a column width"));
            cx.diag(match did_you_mean(e, ["auto"]) {
                Some(s) => d.help(format!("did you mean `{s}`? It's taken as `auto`")),
                None => d.help("use a share like `1`, a length like `8ch` or `30%`, or `auto`; it's taken as `auto`"),
            });
            W::Auto
        });
    }
    out
}

/// Each column's alignment and leader character, from the table's `align=`
/// and `leader=`.
pub(super) struct ColumnLooks {
    pub(super) align: Vec<Option<String>>,
    pub(super) leader: Vec<Option<char>>,
}

/// Each of the `ncols` columns' alignment and leader. The lists are in the
/// order written, so in a table that runs right to left the first entry is
/// the rightmost column's.
pub(super) fn column_looks(t: &Written, ncols: usize, cx: &mut Cx) -> ColumnLooks {
    let a = &t.call.args;
    let written = |c: usize| if t.rtl { ncols - 1 - c } else { c };
    let align = (0..ncols)
        .map(|i| list_item(a.get("align"), written(i)))
        .collect();
    let leader = (0..ncols)
        .map(|i| list_item(a.get("leader"), written(i)).and_then(|s| s.chars().next()))
        .collect();
    // Each entry is one character: a longer one prints its first.
    if t.fixed.is_none() {
        if let Some(long) = a
            .get("leader")
            .and_then(|l| l.split('|').find(|e| e.chars().count() > 1))
        {
            let first = long.chars().next().unwrap_or('.');
            cx.diag(
                Diag::warning(
                    diag::BAD_VALUE,
                    a.span("leader", &t.call.span),
                    format!("a column's leader is one character: `{long}` fills with `{first}`"),
                )
                .help("for a pattern, put `{leader char=…}` in the cell's text"),
            );
        }
    }
    ColumnLooks { align, leader }
}

fn list_item(list: Option<&str>, i: usize) -> Option<String> {
    let parts: Vec<&str> = list?.split('|').collect();
    let v = if parts.len() == 1 {
        parts[0]
    } else {
        parts.get(i).copied()?
    };
    (!v.is_empty()).then(|| v.to_owned())
}

/// The table's padding.
pub(super) struct Padding {
    /// Each cell's: its sides in `ch`, its top and bottom in lines.
    pub(super) cells: Vec<Pad>,
    /// Each column's at its left and right, in `ch`.
    pub(super) col_l: Vec<usize>,
    pub(super) col_r: Vec<usize>,
    /// The warnings that a top or bottom `pad` is rounded to whole lines,
    /// for a table that prints as text to give.
    pub(super) rounded: Vec<Diag>,
}

/// Each cell's padding, and each column's at its sides.
///
/// For a cell the nearest `pad=` wins: the cell's, then its row's, then its
/// column's in the table's. Its top and bottom are in lines; its sides in
/// `ch`, and only beside a line (the border or a column line) or in a
/// filled cell: a fill reaches the cell's edges, so without its side
/// padding the text would touch the fill's edge, where a box pads its sides
/// whatever its border.
///
/// A column's padding at each side is the most any of its cells has there;
/// a cell with less has the extra as content width. A column no cell starts
/// or ends in has its own. A blank cell has none.
pub(super) fn cell_padding(t: &Written, grid: &Grid, ruling: &Ruling, cx: &mut Cx) -> Padding {
    let (rows, placed, ncols) = (t.rows, &grid.placed, grid.ncols);
    let mut rounded = Vec::new();
    let mut col_pad = table_pads(&t.call.args, t.call, ncols, cx, &mut rounded);
    for r in rows {
        rounded.extend(r.pad_rounded.iter().cloned());
        rounded.extend(r.cells.iter().flat_map(|c| c.pad_rounded.iter().cloned()));
    }
    if t.rtl {
        col_pad.truncate(ncols);
        col_pad.reverse();
    }
    let cells: Vec<Pad> = placed
        .iter()
        .map(|p| {
            let row = &rows[p.row];
            let cell = &row.cells[p.k];
            let mut pad = cell.pad.or(row.pad).unwrap_or(col_pad[p.col]);
            let (left, right, _, _) =
                ruling.round_cell(p.row..p.row + p.rows, p.col..p.col + p.cols);
            let filled = cell.fill != Fill::None;
            if !left && !filled {
                pad.left = 0;
            }
            if !right && !filled {
                pad.right = 0;
            }
            pad
        })
        .collect();
    let shown = |i: usize| !rows[placed[i].row].cells[placed[i].k].blank;
    let mut col_l: Vec<usize> = (0..ncols)
        .map(|c| {
            (0..placed.len())
                .filter(|&i| shown(i) && placed[i].col == c)
                .map(|i| cells[i].left)
                .max()
                .unwrap_or(if ruling.down_any(c) {
                    col_pad[c].left
                } else {
                    0
                })
        })
        .collect();
    let mut col_r: Vec<usize> = (0..ncols)
        .map(|c| {
            (0..placed.len())
                .filter(|&i| shown(i) && placed[i].col + placed[i].cols - 1 == c)
                .map(|i| cells[i].right)
                .max()
                .unwrap_or(if ruling.down_any(c + 1) {
                    col_pad[c].right
                } else {
                    0
                })
        })
        .collect();
    // The parts of a table split by a cut keep the whole table's: no cell
    // has more than those.
    if let Some(f) = t.fixed {
        for (mine, theirs) in [(&mut col_l, &f.pad_l), (&mut col_r, &f.pad_r)] {
            for (m, t) in mine.iter_mut().zip(theirs) {
                *m = *t;
            }
        }
    }
    Padding {
        cells,
        col_l,
        col_r,
        rounded,
    }
}

/// The table's `pad=`, one per column: a single entry is every column's, and
/// an empty or missing one is the default. A bad entry is reported and
/// taken as the default. The warnings that a top or bottom is rounded to
/// whole lines go in `rounded`, for a native table to give.
fn table_pads(
    a: &crate::features::Args,
    call: &Call,
    ncols: usize,
    cx: &mut Cx,
    rounded: &mut Vec<Diag>,
) -> Vec<Pad> {
    let v = a.get("pad").unwrap_or("0,1");
    let at = a.span("pad", &call.span);
    let mut col = at.col;
    let mut out = Vec::new();
    for e in v.split('|') {
        let here = Span {
            col: col + (e.len() - e.trim_start().len()),
            ..at.clone()
        };
        col += e.chars().count() + 1;
        let e = e.trim();
        out.push(if e.is_empty() {
            Pad::DEFAULT
        } else {
            pad_arg(cx, e, &here, "`0,1`", rounded).unwrap_or(Pad::DEFAULT)
        });
    }
    if out.len() == 1 {
        out.resize(ncols, out[0]);
    }
    out.resize(ncols.max(out.len()), Pad::DEFAULT);
    out
}

/// A table's columns: how wide each is, and where it sits across the table.
#[derive(Clone, Default)]
pub(super) struct Columns {
    /// Each column's content width and its padding at the left and right,
    /// in `ch`.
    pub(super) widths: Vec<usize>,
    /// The dots each column is wider than its whole `ch`: a fixed width
    /// that isn't whole `ch`, and the share column that takes up what that
    /// leaves. Any makes the table drawn.
    pub(super) extra: Vec<usize>,
    /// The first fixed width that isn't whole `ch`, as written.
    pub(super) off_grid: Option<String>,
    pub(super) pad_l: Vec<usize>,
    pub(super) pad_r: Vec<usize>,
    /// The room at each side of the table for a line down it, in dots:
    /// none where no line runs there.
    pub(super) edge_l: usize,
    pub(super) edge_r: usize,
    /// Each column's slot, its content and its padding, in dots, and where
    /// the slot starts.
    pub(super) slot: Vec<usize>,
    pub(super) x: Vec<usize>,
    /// While measuring, each one-column cell's content as its column was
    /// measured, by (row, cell): laid out at its natural width it's the
    /// same, so it isn't laid out again. Measuring each cell twice at each
    /// level would double the work for every table nested inside.
    pub(super) measured: HashMap<(usize, usize), Vec<Piece>>,
}

impl Columns {
    fn new(
        (widths, extra): (Vec<usize>, Vec<usize>),
        pad_l: Vec<usize>,
        pad_r: Vec<usize>,
        (edge_l, edge_r): (usize, usize),
    ) -> Columns {
        let slot: Vec<usize> = (0..widths.len())
            .map(|c| (pad_l[c] + widths[c] + pad_r[c]) * UNIT + extra[c])
            .collect();
        let x = (0..widths.len())
            .map(|c| edge_l + (0..c).map(|k| slot[k] + SEP).sum::<usize>())
            .collect();
        Columns {
            widths,
            extra,
            off_grid: None,
            pad_l,
            pad_r,
            edge_l,
            edge_r,
            slot,
            x,
            measured: HashMap::new(),
        }
    }

    /// The width `n` columns from `c` take: their slots and the gaps between.
    pub(super) fn across_w(&self, c: usize, n: usize) -> usize {
        (c..c + n).map(|k| self.slot[k]).sum::<usize>() + SEP * (n - 1)
    }

    /// The content width of a cell `n` columns wide from `c`, padded with
    /// `pad`: its slots and the gaps between, less its padding at the sides.
    pub(super) fn span_w(&self, c: usize, n: usize, pad: &Pad) -> usize {
        self.across_w(c, n) - (pad.left + pad.right) * UNIT
    }

    /// The whole table's width: its columns, the gaps between, and the room
    /// for a line at each side.
    pub(super) fn total_w(&self) -> usize {
        self.edge_l + self.edge_r + self.slot.iter().sum::<usize>() + SEP * (self.slot.len() - 1)
    }
}

/// The table's columns: how wide each is, in the room there is.
///
/// Each starts from what it wants ([`wanted_widths`]). With room to spare,
/// share columns split what the others leave, or with no widths written,
/// every column gets an equal part of it; with too little, the widest are
/// narrowed. The parts of a table split by a cut take the whole table's
/// widths.
pub(super) fn column_widths(
    t: &Written,
    grid: &Grid,
    spec: &WidthSpec,
    padding: &Padding,
    ruling: &Ruling,
    cx: &mut Cx,
) -> Columns {
    let ncols = grid.ncols;
    // The table has room at each side for a line down it, if one runs there.
    let edges = (
        if ruling.down_any(0) { UNIT } else { 0 },
        if ruling.down_any(ncols) { UNIT } else { 0 },
    );
    let (pad_l, pad_r) = (padding.col_l.clone(), padding.col_r.clone());
    let pads: usize = pad_l.iter().chain(&pad_r).sum();
    // What isn't content: the lines at the sides and the gaps between
    // columns, in dots, and the padding.
    let around = edges.0 + edges.1 + SEP * (ncols - 1);
    let (natural, least, measured) = measure_columns(t, &grid.placed, ncols, cx);
    let (mut widths, shares) = wanted_widths(&spec.cols, &natural, &least);
    let (mut extra, mut off_grid) = off_grid_columns(t, spec, cx);
    extra.resize(ncols, 0);
    // Fixed widths that aren't whole `ch` keep their extra dots, so the
    // others have what's left in whole `ch`.
    let room_dots = cx.width.saturating_sub(around);
    let left = room_dots.saturating_sub(extra.iter().sum());
    let room = (left / UNIT).saturating_sub(pads);
    let fixed_sum: usize = (0..ncols)
        .filter(|&c| matches!(spec.cols.get(c), Some(W::Fixed(..))))
        .map(|c| widths[c])
        .sum();
    if t.fixed.is_none() && fixed_sum > room {
        cx.diag(
            Diag::warning(diag::DOES_NOT_FIT, spec.at.clone(), format!("the fixed column widths add up to {fixed_sum}ch, but the table has room for {room}ch"))
                .help("they're squeezed to fit: make them smaller, or use shares like `1|1` to split the width"),
        );
    }
    widen_for_spans(t, grid, spec, padding, &mut widths, room, cx);
    // Measured, the room is unlimited: the table is as wide as its content needs.
    let room = if cx.measuring {
        let pct: Vec<(usize, f64)> = (0..ncols)
            .filter_map(|c| {
                if let Some(W::Pct(p)) = spec.cols.get(c) {
                    Some((c, *p))
                } else {
                    None
                }
            })
            .collect();
        measured_room(&mut widths, &shares, &natural, &pct, around / UNIT + pads).min(room)
    } else {
        room
    };
    let used: usize = widths.iter().sum();
    if used > room {
        // Squeezed (with a warning), the columns are whole `ch` again, so
        // they have the whole room.
        extra.fill(0);
        off_grid = None;
        let room = if cx.measuring {
            room
        } else {
            (room_dots / UNIT).saturating_sub(pads)
        };
        squeeze_to_fit(&mut widths, &shares, used.saturating_sub(room));
    } else if shares.iter().any(|&s| s > 0.0) {
        share_room(&mut widths, &shares, room);
        // The last share column takes up the dots short of a `ch`, so the
        // table still fills the room.
        if off_grid.is_some() && !cx.measuring {
            if let Some(c) = (0..ncols).rev().find(|&c| shares[c] > 0.0) {
                extra[c] += left % UNIT;
            }
        }
    } else if spec.cols.is_empty() {
        // All auto with no widths: share the leftover equally.
        let left = room - used;
        for (c, w) in widths.iter_mut().enumerate() {
            *w += left / ncols + usize::from(c < left % ncols);
        }
    }
    if let Some(f) = t.fixed {
        for (w, f) in widths.iter_mut().zip(&f.widths) {
            *w = *f;
        }
        for (e, f) in extra.iter_mut().zip(&f.extra) {
            *e = *f;
        }
        off_grid.clone_from(&f.off_grid);
    }
    let mut cols = Columns::new((widths, extra), pad_l, pad_r, edges);
    cols.measured = measured;
    cols.off_grid = off_grid;
    cols
}

/// The dots each fixed column is wider than its whole `ch`, and the first
/// such width as written: the table is drawn so they keep them. With
/// raster=never it can't be, so they're rounded down to whole `ch`, with a
/// warning.
fn off_grid_columns(t: &Written, spec: &WidthSpec, cx: &mut Cx) -> (Vec<usize>, Option<String>) {
    let extra: Vec<usize> = spec
        .cols
        .iter()
        .map(|w| match w {
            W::Fixed(d, _) if *d >= UNIT => d % UNIT,
            _ => 0,
        })
        .collect();
    // The first written: a mirrored table's columns run from the right.
    let mut firsts = spec.cols.iter().filter_map(|w| match w {
        W::Fixed(d, src) if *d >= UNIT && !d.is_multiple_of(UNIT) => Some((*d, src.clone())),
        _ => None,
    });
    let first = if t.rtl {
        firsts.next_back()
    } else {
        firsts.next()
    };
    let Some((d, src)) = first else {
        return (extra, None);
    };
    let style = cx.style_with(&t.call.args.modes);
    if style.raster != crate::modes::RasterMode::Never {
        return (extra, Some(src));
    }
    if t.fixed.is_none() && !cx.measuring {
        cx.diag(
            Diag::warning(
                diag::CANNOT_DRAW,
                spec.at.clone(),
                format!(
                    "this table needs drawing (`{src}` isn't whole characters), and raster=never forbids it: its column is {}ch ({} dots) wide, not {d} dots",
                    d / UNIT,
                    d / UNIT * UNIT
                ),
            )
            .help("allow drawing here (`raster=auto`), or give the column a width in whole characters (`ch`)"),
        );
    }
    (Vec::new(), None)
}

/// What [`measure_columns`] finds: each column's natural and narrowest
/// widths, and while measuring, each cell's content ([`Columns::measured`]).
type Measured = (Vec<usize>, Vec<usize>, HashMap<(usize, usize), Vec<Piece>>);

/// Each of the `ncols` columns' natural width (its longest line) and its
/// narrowest (its longest word), in `ch`, from its one-column cells.
fn measure_columns(t: &Written, placed: &[Pos], ncols: usize, cx: &mut Cx) -> Measured {
    let mut natural = vec![0usize; ncols];
    let mut least = vec![0usize; ncols];
    let mut kept = HashMap::new();
    for p in placed {
        if p.cols != 1 {
            continue;
        }
        let cin = &t.rows[p.row].cells[p.k];
        let modes = cell_modes(&t.call.args, &t.rows[p.row], cin, None, t.rtl);
        let pieces = cx.measure(&cin.items, &modes, &t.call.span);
        let (w, min) = match cin.rotate {
            // Turned sideways, the cell is as wide as the picture.
            Some(deg @ (90 | 270)) => {
                let was = std::mem::replace(&mut cx.measuring, true);
                let w = rotate_pieces(&pieces, deg, cx).w;
                cx.measuring = was;
                (w, w)
            }
            _ => (natural_of(&pieces), min_of(&pieces)),
        };
        natural[p.col] = natural[p.col].max(w.div_ceil(UNIT));
        least[p.col] = least[p.col].max(min.div_ceil(UNIT));
        if cx.measuring && cin.rotate.is_none() {
            kept.insert((p.row, p.k), pieces);
        }
    }
    (natural, least, kept)
}

/// Widen the `auto` columns a spanning cell covers, while the table has
/// `room` (in `ch` of content), so the cell's content fits on one line:
/// what it needs goes a `ch` at a time to each of them from the left.
/// Narrower spans go first.
fn widen_for_spans(
    t: &Written,
    grid: &Grid,
    spec: &WidthSpec,
    padding: &Padding,
    widths: &mut [usize],
    room: usize,
    cx: &mut Cx,
) {
    let ncols = widths.len();
    let mut spans: Vec<usize> = (0..grid.placed.len())
        .filter(|&i| grid.placed[i].cols > 1)
        .collect();
    spans.sort_by_key(|&i| grid.placed[i].cols);
    for i in spans {
        let p = &grid.placed[i];
        let cols = p.col..(p.col + p.cols).min(ncols);
        let cin = &t.rows[p.row].cells[p.k];
        if cin.blank || matches!(cin.rotate, Some(90 | 270)) {
            continue;
        }
        let auto: Vec<usize> = cols
            .clone()
            .filter(|&c| matches!(spec.cols.get(c).unwrap_or(&W::Auto), W::Auto))
            .collect();
        if auto.is_empty() {
            continue;
        }
        let modes = cell_modes(&t.call.args, &t.rows[p.row], cin, None, t.rtl);
        let need = natural_of(&cx.measure(&cin.items, &modes, &t.call.span)).div_ceil(UNIT);
        let pad = &padding.cells[i];
        let has = (cols.clone())
            .map(|c| padding.col_l[c] + widths[c] + padding.col_r[c])
            .sum::<usize>()
            + (cols.len() - 1) * SEP / UNIT;
        let has = has.saturating_sub(pad.left + pad.right);
        let free = room.saturating_sub(widths.iter().sum());
        for &c in auto.iter().cycle().take(need.saturating_sub(has).min(free)) {
            widths[c] += 1;
        }
        // Widened to the whole room and still too narrow: it wraps.
        if free > 0 && need > has + free && !cx.measuring {
            cx.diag(
                Diag::warning(
                    diag::DOES_NOT_FIT,
                    cin.span_at.clone(),
                    format!(
                        "this cell needs {need}ch to sit on one line, but its columns have room for {}ch at most: they're widened to fill the table, and it wraps",
                        has + free
                    ),
                )
                .help("shorten it; or, for it to wrap as it is, give the columns it covers shares (`1|1`) or fixed widths, which aren't widened for it"),
            );
        }
    }
}

/// What each column wants, in `ch`, and its share (0 if it isn't a share
/// column): fixed and `auto` columns their width, share columns their
/// longest word. A column with no width written is `auto`.
fn wanted_widths(spec: &[W], natural: &[usize], least: &[usize]) -> (Vec<usize>, Vec<f64>) {
    let ncols = natural.len();
    let mut widths = vec![0usize; ncols];
    let mut shares = vec![0.0f64; ncols];
    for c in 0..ncols {
        match spec.get(c).unwrap_or(&W::Auto) {
            W::Fixed(d, _) => widths[c] = (d / UNIT).max(1),
            W::Auto | W::Pct(_) => widths[c] = natural[c].max(1),
            W::Share(s) => {
                shares[c] = *s;
                widths[c] = least[c].max(1);
            }
        }
    }
    (widths, shares)
}

/// Give the share columns the `room` the other columns leave, in
/// proportion to their `shares`, but none narrower than its longest word
/// (its width coming in). What doesn't divide evenly goes one `ch` at a
/// time to the leftmost.
fn share_room(widths: &mut [usize], shares: &[f64], room: usize) {
    let ncols = widths.len();
    let is_share: Vec<bool> = shares.iter().map(|&s| s > 0.0).collect();
    let mut pool = room
        - (0..ncols)
            .filter(|&c| !is_share[c])
            .map(|c| widths[c])
            .sum::<usize>();
    let mut open = is_share.clone();
    loop {
        let total: f64 = (0..ncols).filter(|&c| open[c]).map(|c| shares[c]).sum();
        let short: Vec<usize> = (0..ncols)
            .filter(|&c| open[c] && (pool as f64 * shares[c] / total) < widths[c] as f64)
            .collect();
        if short.is_empty() {
            break;
        }
        for c in short {
            open[c] = false;
            pool -= widths[c];
        }
    }
    // Each its whole `ch`, then what rounding leaves one `ch` each from
    // the left.
    let open: Vec<usize> = (0..ncols).filter(|&c| open[c]).collect();
    let total: f64 = open.iter().map(|&c| shares[c]).sum();
    let mut given = 0;
    for &c in &open {
        let n = (pool as f64 * shares[c] / total).floor() as usize;
        widths[c] = n;
        given += n;
    }
    for &c in open.iter().cycle().take(pool.saturating_sub(given)) {
        widths[c] += 1;
    }
    for &c in &open {
        widths[c] = widths[c].max(1);
    }
}

/// The table is `over` `ch` too wide: narrow the widest column, a share
/// column first where widths tie, then the rightmost, until it fits or
/// every column is 1ch.
fn squeeze_to_fit(widths: &mut [usize], shares: &[f64], mut over: usize) {
    while over > 0 {
        let wi = (0..widths.len())
            .max_by_key(|&c| (widths[c], shares[c] > 0.0, c))
            .unwrap();
        if widths[wi] <= 1 {
            break;
        }
        widths[wi] -= 1;
        over -= 1;
    }
}

/// A measured table's content width, in `ch`, so that nothing in it has to
/// wrap: its share columns keep their proportions, each as wide as its
/// longest line, and its `%` columns (`pct`, as fractions of the whole
/// table) are their share of a table wide enough for their own longest line
/// and for everything else. `around` is the table's lines and padding.
/// Sets the `%` columns' widths.
fn measured_room(
    widths: &mut [usize],
    shares: &[f64],
    natural: &[usize],
    pct: &[(usize, f64)],
    around: usize,
) -> usize {
    let total: f64 = shares.iter().sum();
    let is_pct = |c: usize| pct.iter().any(|&(k, _)| k == c);
    let others: usize = (0..widths.len())
        .filter(|&c| shares[c] == 0.0 && !is_pct(c))
        .map(|c| widths[c])
        .sum();
    let pool = (0..widths.len())
        .filter(|&c| shares[c] > 0.0)
        .map(|c| (natural[c] as f64 * total / shares[c]).ceil() as usize)
        .max()
        .unwrap_or(0);
    let rest = others + pool;
    let part: f64 = pct.iter().map(|&(_, p)| p).sum();
    if pct.is_empty() || part >= 1.0 {
        // `%` columns that take the whole table keep their longest line.
        return rest.max(widths.iter().sum());
    }
    // The whole table, lines and padding included.
    let whole = pct
        .iter()
        .map(|&(c, p)| natural[c] as f64 / p)
        .fold((rest + around) as f64 / (1.0 - part), f64::max)
        .ceil() as usize;
    for &(c, p) in pct {
        widths[c] = ((p * whole as f64).floor() as usize).max(1);
    }
    whole.saturating_sub(around)
}
