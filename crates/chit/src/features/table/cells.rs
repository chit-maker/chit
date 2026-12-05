//! A table's cells: each one's content laid out in its width, the rows
//! they make, and whether the table can print as text or must be drawn.

use super::columns::{ColumnLooks, Columns};
use super::ruling::Ruling;
use super::{CellIn, Pos, RowIn, Written};
use crate::diag::{self, Diag, Span};
use crate::draw::stack;
use crate::features::Call;
use crate::layout::{natural_of, CellFont, Cx, Inline, Look, Pad, Pattern, Piece};
use crate::modes::{mode_def, Align};
use crate::plan::BOX_PITCH;
use crate::raster::{Bitmap, Fill};

/// A placed cell.
pub(super) struct Placed {
    pub(super) row: usize,
    pub(super) col: usize,
    pub(super) cols: usize,
    pub(super) rows: usize,
    pub(super) pieces: Vec<Piece>,
    pub(super) valign: crate::modes::VAlign,
    pub(super) layers: Vec<(crate::features::Layer, Call)>,
    pub(super) fill: Fill,
    /// Its padding: sides in `ch` (none where there's no line), top and
    /// bottom in lines.
    pub(super) pad: Pad,
    /// A hole in the table: nothing in it, no lines round it.
    pub(super) blank: bool,
}

impl Placed {
    /// It holds something text can't show: a layer, a fill, or content
    /// that isn't a line of text (a picture, a rotated cell).
    fn needs_drawing(&self) -> bool {
        !self.layers.is_empty()
            || self.fill != Fill::None
            || self.pieces.iter().any(|p| !matches!(p, Piece::Line(_)))
    }

    /// The padding above and below, in dots: in whole lines, or `drawn`,
    /// a length exactly.
    pub(super) fn pad_h(&self, pitch: usize, drawn: bool) -> usize {
        if drawn {
            self.pad.drawn_top(pitch) + self.pad.drawn_bottom(pitch)
        } else {
            (self.pad.top + self.pad.bottom) * pitch
        }
    }
}

/// Lay out each cell's content in the width its columns give it. `pads` is
/// each cell's padding.
pub(super) fn lay_cells(
    t: &Written,
    placed: &[Pos],
    cols: &Columns,
    pads: &[Pad],
    looks: &ColumnLooks,
    cx: &mut Cx,
) -> Vec<Placed> {
    let mut cells = Vec::new();
    for (&at, &pad) in placed.iter().zip(pads) {
        let cin = &t.rows[at.row].cells[at.k];
        cells.push(if cin.blank {
            Placed {
                row: at.row,
                col: at.col,
                cols: at.cols,
                rows: at.rows,
                pieces: Vec::new(),
                valign: crate::modes::VAlign::Top,
                layers: Vec::new(),
                fill: Fill::None,
                pad,
                blank: true,
            }
        } else {
            let w = cols.span_w(at.col, at.cols, &pad);
            // A column's alignment is for the cells in it alone.
            let align = looks.align[at.col].as_deref().filter(|_| at.cols == 1);
            lay_cell(t, at, (pad, w), (align, looks.leader[at.col]), cols, cx)
        });
    }
    cells
}

/// Lay out one cell's content, `w` dots wide inside its padding `pad`, with
/// its column's alignment and leader.
fn lay_cell(
    t: &Written,
    at: Pos,
    (pad, w): (Pad, usize),
    (align, leader): (Option<&str>, Option<char>),
    cols: &Columns,
    cx: &mut Cx,
) -> Placed {
    let row = &t.rows[at.row];
    let cin = &row.cells[at.k];
    let modes = cell_modes(&t.call.args, row, cin, align, t.rtl);
    // Turned sideways, the text runs along the row, not across the column.
    let lay_w = if matches!(cin.rotate, Some(90 | 270)) {
        cx.width
    } else {
        w
    };
    let mut pieces = match cols.measured.get(&(at.row, at.k)) {
        Some(p) if cx.measuring && natural_of(p) <= lay_w => p.clone(),
        _ => cx.sub(&cin.items, lay_w, &modes, &t.call.span),
    };
    // A cut can't split a row: say where to put it instead.
    pieces.retain(|p| match p {
        Piece::Cut { at, .. } => {
            if !cx.measuring {
                cx.diag(
                    Diag::warning(
                        diag::MISPLACED,
                        at.clone(),
                        "a cut inside a table cell is ignored",
                    )
                    .help("put it between rows to split the table"),
                );
            }
            false
        }
        _ => true,
    });
    if let Some(ch) = leader {
        add_leaders(&mut pieces, ch, w, &modes, &t.call.span, cx);
    }
    if let Some(deg) = cin.rotate {
        let img = rotate_pieces(&pieces, deg, cx);
        pieces = vec![Piece::Pic {
            bmp: img,
            align: cx.style.align,
            why: crate::plan::Reason::new(crate::plan::why::ROTATED_CELL, "rotated cell"),
            at: cx.at(),
            unturned: None,
        }];
    }
    let valign = cx.style_with(&modes).valign;
    Placed {
        row: at.row,
        col: at.col,
        cols: at.cols,
        rows: at.rows,
        pieces,
        valign,
        layers: cin.layers.clone(),
        fill: cin.fill,
        pad,
        blank: false,
    }
}

/// The modes a cell is laid out with: the table's, the table's direction
/// (`dir=rtl` if it runs right to left, else `dir=ltr`), then its column's
/// alignment, the row's, bold for a header, and the cell's own, so the
/// nearest wins. The table is one unit for direction: its cells run the
/// way it does, so under `auto` a Hebrew cell in a left-to-right table
/// starts at the left of its column like the rest, and a row or cell sets
/// its own `dir` to run otherwise.
pub(super) fn cell_modes(
    a: &crate::features::Args,
    row: &RowIn,
    cell: &CellIn,
    col_align: Option<&str>,
    rtl: bool,
) -> Vec<(String, Option<String>)> {
    let mut modes: Vec<(String, Option<String>)> = a
        .modes
        .iter()
        .filter(|&(m, _)| mode_def(m).is_some())
        .cloned()
        .collect();
    modes.push((
        "dir".to_owned(),
        Some(if rtl { "rtl" } else { "ltr" }.to_owned()),
    ));
    if let Some(al) = col_align {
        modes.push(("align".to_owned(), Some(al.to_owned())));
    }
    modes.extend(
        row.modes
            .iter()
            .filter(|&(m, _)| mode_def(m).is_some())
            .cloned(),
    );
    if row.header {
        modes.push(("bold".to_owned(), None));
    }
    modes.extend(
        cell.modes
            .iter()
            .filter(|&(m, _)| mode_def(m).is_some())
            .cloned(),
    );
    modes
}

/// Fill each line of a cell out to `w` dots with its column's leader `ch`:
/// a space, then as many leader characters as fit. `modes` are the cell's,
/// and `at` is the table's tag.
fn add_leaders(
    pieces: &mut [Piece],
    ch: char,
    w: usize,
    modes: &[(String, Option<String>)],
    at: &Span,
    cx: &Cx,
) {
    let cell_font = Look::from_style(&cx.style_with(modes)).font;
    for p in pieces {
        let Piece::Line(l) = p else { continue };
        // After a left-aligned line; before a right-aligned
        // right-to-left one, which reads from the right.
        let before = l.rtl && l.align == Align::Right;
        if l.align != Align::Left && !before {
            continue;
        }
        // The text's look, in the cell's font rather than the
        // one a letter fell back to: dots after Hebrew are
        // `mono`'s, as after English, so they line up.
        let look = l
            .cells
            .iter()
            .find_map(|x| {
                if let Inline::Ch(_, k) = x {
                    Some(*k)
                } else {
                    None
                }
            })
            .unwrap_or_else(Look::plain);
        let look = if matches!(look.font, CellFont::Outline(_)) {
            Look {
                font: cell_font,
                ..look
            }
        } else {
            look
        };
        let look = cx.resolve(ch, look).unwrap_or(Look {
            font: CellFont::A,
            ..look
        });
        let (used, sp) = (l.content_width(), look.advance(' '));
        if used + sp > w {
            continue;
        }
        // Measuring, the width is unlimited: one leader character.
        let n = if cx.measuring {
            1
        } else {
            (w - used - sp) / look.advance(ch).max(1)
        };
        let fill = std::iter::once(Inline::Ch(' ', look)).chain(std::iter::repeat_n(
            Inline::Leader(ch, look, at.clone(), Pattern::single()),
            n,
        ));
        // As written, the leader follows the text, whichever side it prints.
        if let Some(written) = &mut l.written {
            written.extend(fill.clone());
        }
        if before {
            let mut cells: Vec<Inline> = fill.collect();
            cells.reverse();
            cells.append(&mut l.cells);
            l.cells = cells;
        } else {
            l.cells.extend(fill);
        }
    }
}

/// A rotated cell's content as one picture, as wide as its widest line
/// before turning.
pub(super) fn rotate_pieces(pieces: &[Piece], deg: u32, cx: &mut Cx) -> Bitmap {
    let kept: Vec<Piece> = pieces
        .iter()
        .filter(|p| !matches!(p, Piece::Cut { .. } | Piece::Raw(..)))
        .cloned()
        .collect();
    let natural_w = natural_of(&kept).max(1);
    let img = stack(&kept, natural_w, cx);
    // Across the turned text, centre what's printed, as `valign=middle` does
    // in a cell: a line keeps room for descenders below its letters, which
    // would leave caps sitting off to one side once turned.
    let img = match img.ink_centred(img.h) {
        Some(dy) => {
            let mut c = Bitmap::new(img.w, img.h);
            c.blit(&img, 0, dy);
            c
        }
        None => img,
    };
    img.rotated(deg)
}

/// How far apart the table's lines of text are.
pub(super) struct LinePitch {
    /// The height of a line of the table, in dots.
    pub(super) pitch: usize,
    /// The spacing every line of every cell has, when they all share one.
    pub(super) shared: Option<usize>,
    /// The table's lines are box-drawing characters at the box pitch.
    pub(super) boxed: bool,
    /// Some line in the table has a spacing set.
    pub(super) any_spaced: bool,
}

/// The pitch of the table's lines. Rows are counted in lines of the cells'
/// spacing, when they all share one (`{table spacing=…}`, or one on every
/// cell); otherwise in lines of the printer's pitch (`printer_pitch`), and
/// lines spaced otherwise make the table drawn. Lines down the table make
/// every line box-drawing, which prints 24 dots apart, so then each line of
/// text is given the spacing it would have had; drawn, the table keeps that
/// pitch, so it's the same size either way.
pub(super) fn line_pitch(cells: &mut [Placed], ruling: &Ruling, printer_pitch: usize) -> LinePitch {
    let spacings: Vec<Option<usize>> = cells
        .iter()
        .flat_map(|k| {
            k.pieces.iter().filter_map(|p| {
                if let Piece::Line(l) = p {
                    Some(l.spacing)
                } else {
                    None
                }
            })
        })
        .collect();
    let shared = spacings
        .first()
        .copied()
        .flatten()
        .filter(|s| spacings.iter().all(|t| t == &Some(*s)));
    let boxed = ruling.boxed() && shared.is_none();
    let pitch = shared.unwrap_or(if boxed { BOX_PITCH } else { printer_pitch });
    if boxed {
        for k in cells {
            for p in &mut k.pieces {
                if let Piece::Line(l) = p {
                    l.spacing = l.spacing.or(Some(l.natural_height(pitch)));
                }
            }
        }
    }
    LinePitch {
        pitch,
        shared,
        boxed,
        any_spaced: spacings.iter().any(Option::is_some),
    }
}

/// How tall a piece of a cell is, in a table whose lines are `pitch` dots.
pub(super) fn piece_h(p: &Piece, pitch: usize) -> usize {
    match p {
        Piece::Line(l) => l.height(pitch),
        Piece::Pic { bmp, .. } => bmp.h,
        Piece::Native(n) => n.fallback.h,
        Piece::Feed(d) => *d,
        _ => 0,
    }
}

/// How the table prints: as lines of text, or drawn as one picture.
pub(super) struct Form {
    /// Why it's drawn; `None` when it prints as text.
    pub(super) why: Option<Why>,
    /// Each row's height, in dots.
    pub(super) row_h: Vec<usize>,
}

/// Why a table is drawn, as [`native_or_drawn`] finds it.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Why {
    /// Its lines are spaced apart, and nothing else needs drawing.
    SpacedLines,
    Layer,
    Filled,
    /// A picture or a rotated cell.
    Picture,
    Forced,
    /// A fixed column width, as written, that isn't whole `ch`.
    OffGrid(String),
    InDrawnBlock,
    Tall,
    /// Lines down it, and text whose ink reaches past its line.
    Reaching,
    OffCentre,
    /// Its border or lines would be spaced so they don't join.
    Spread,
}

impl Why {
    /// The reason `chit explain` gives: [`Why::explain`], with its cause.
    pub(super) fn reason(&self) -> crate::plan::Reason {
        use crate::plan::why;
        let cause = match self {
            Why::SpacedLines => why::TABLE_SPACED_LINES,
            Why::Layer => why::TABLE_LAYER,
            Why::Filled => why::TABLE_FILLED,
            Why::Picture => why::TABLE_PICTURE,
            Why::Forced => why::RASTER_ALWAYS,
            Why::OffGrid(_) => why::TABLE_OFF_GRID,
            Why::InDrawnBlock => why::TABLE_IN_DRAWN_BLOCK,
            Why::Tall => why::TABLE_TALL,
            Why::Reaching => why::TABLE_REACHING,
            Why::OffCentre => why::TABLE_OFF_CENTRE,
            Why::Spread => why::TABLE_SPREAD,
        };
        crate::plan::Reason::new(cause, self.explain())
    }

    /// What `chit explain` says.
    pub(super) fn explain(&self) -> String {
        match self {
            Why::SpacedLines => "table with spaced lines",
            Why::Layer => "table with a cell that has a layer",
            Why::Filled => "table with a filled cell",
            Why::Picture => "table with a picture or rotated cell",
            Why::Forced => "raster=always",
            Why::OffGrid(w) => {
                return format!("table with a column `{w}` wide, not whole characters")
            }
            Why::InDrawnBlock => "table in a drawn block",
            Why::Tall => "table with text taller than a line",
            Why::Reaching => "table with lines down it and text that reaches past its line",
            Why::OffCentre => "table with a middle cell that can't be centred in whole lines",
            Why::Spread => "table with lines spaced apart, so its lines are drawn to join",
        }
        .to_owned()
    }
}

/// Decide whether the table prints as text or is drawn, and how tall each
/// row is. It's drawn when text can't show it: a picture, fill or layer in
/// a cell, lines that wouldn't join, a row that isn't whole lines.
pub(super) fn native_or_drawn(
    t: &Written,
    cells: &[Placed],
    cols: &Columns,
    ruling: &Ruling,
    lines: &LinePitch,
    cx: &Cx,
) -> Form {
    let pitch = lines.pitch;
    let content_h = |k: &Placed| k.pieces.iter().map(|p| piece_h(p, pitch)).sum::<usize>();
    let any_raster = cells.iter().any(Placed::needs_drawing);
    // In text, the row's line grows for ink that reaches past it; drawn,
    // each cell is that much taller than its lines' boxes. Lines down the
    // table are characters a line tall, which wouldn't join beside a line
    // that grows, so such a table is drawn.
    let (grown, reaches) = grown_by_reach(cells, cols, pitch, cx.printer());
    let reaching = ruling.boxed() && reaches;
    let tall = cells.iter().any(|k| {
        k.pieces
            .iter()
            .any(|p| matches!(p, Piece::Line(l) if l.height(pitch) != pitch))
    });
    // A border or column lines of box-drawing characters join only with
    // the lines 24 dots apart, so with any other spacing they're drawn.
    let spread = ruling.boxed() && lines.shared.is_some_and(|s| s != BOX_PITCH);
    // Whether the table is drawn is decided in whole lines, so a top or
    // bottom `pad` length never makes it drawn.
    let heights = |drawn: bool, exact: bool| {
        row_heights(cells, &grown, ruling, (t.rows.len(), pitch), drawn, exact)
    };
    // `raster=always` in force for the table (round it, or on it) makes the
    // whole table one picture, its lines and border too, as a drawn
    // block's is. Set inside a cell, it reaches only that cell's content.
    let forced = cx.style_with(&t.call.args.modes).raster == crate::modes::RasterMode::Always;
    let drawn = cx.drawn || forced;
    // A fixed column width that isn't whole `ch` is kept to the dot, drawn.
    let off_grid = cols.off_grid.as_deref();
    let was_raster = any_raster || reaching || tall || spread || drawn || off_grid.is_some();
    let row_h = heights(was_raster, false);
    // Tall only for its spacing: text that's naturally a line high.
    let spaced = cells.iter().all(|k| {
        k.pieces
            .iter()
            .all(|p| !matches!(p, Piece::Line(l) if l.natural_height(pitch) != pitch))
    });
    // A middle cell that can't be centred in whole lines (one line beside two)
    // would print off-centre in text, so the table is drawn instead.
    let off_centre = cells.iter().any(|k| {
        k.valign == crate::modes::VAlign::Middle && {
            let content = content_h(k) + k.pad_h(pitch, false);
            let total = span_h(&row_h, ruling, pitch, k.row, k.rows);
            (total.saturating_sub(content) / pitch) % 2 == 1
        }
    });
    let uneven = !row_h.iter().all(|h| h % pitch == 0);
    if !(was_raster || off_centre || uneven) {
        return Form { why: None, row_h };
    }
    // A table that will be drawn anyway (it has layers) draws its lines too.
    let why = if !(any_raster || off_centre || drawn)
        && spaced
        && (spread || tall || uneven)
        && lines.any_spaced
    {
        Why::SpacedLines
    } else if cells.iter().any(|k| !k.layers.is_empty()) {
        Why::Layer
    } else if cells.iter().any(|k| k.fill != Fill::None) {
        Why::Filled
    } else if any_raster {
        Why::Picture
    } else if forced {
        Why::Forced
    } else if let Some(w) = off_grid {
        Why::OffGrid(w.to_owned())
    } else if cx.drawn {
        Why::InDrawnBlock
    } else if tall || (uneven && !reaching) {
        Why::Tall
    } else if reaching {
        Why::Reaching
    } else if off_centre {
        Why::OffCentre
    } else {
        // Every other reason is ruled out above, so this is `spread`.
        Why::Spread
    };
    Form {
        why: Some(why),
        row_h: heights(true, true),
    }
}

/// How much taller each cell is drawn than its lines' boxes, and whether
/// any is. Ink that reaches past a line's box (a Thai tone mark stacked
/// over a vowel, an accent over a capital) grows the line to fit it.
fn grown_by_reach(
    cells: &[Placed],
    cols: &Columns,
    pitch: usize,
    printer: &crate::settings::Printer,
) -> (Vec<usize>, bool) {
    let reaches: Vec<bool> = cells
        .iter()
        .map(|k| {
            k.pieces
                .iter()
                .any(|p| matches!(p, Piece::Line(l) if crate::plan::reach(l, printer) != (0, 0)))
        })
        .collect();
    let grown = cells
        .iter()
        .zip(&reaches)
        .map(|(k, &r)| {
            if r {
                crate::draw::stacked(&k.pieces, cols.span_w(k.col, k.cols, &k.pad), printer)
                    .0
                    .h
                    .saturating_sub(k.pieces.iter().map(|p| piece_h(p, pitch)).sum())
            } else {
                0
            }
        })
        .collect();
    (grown, reaches.contains(&true))
}

/// Each of the `nrows` rows' height, counting what drawn cells grow
/// (`grown`) when `drawn`, and with a top or bottom `pad` length exact when
/// `exact`. A cell that spans rows and needs more than they have makes its
/// last row taller.
pub(super) fn row_heights(
    cells: &[Placed],
    grown: &[usize],
    ruling: &Ruling,
    (nrows, pitch): (usize, usize),
    drawn: bool,
    exact: bool,
) -> Vec<usize> {
    let cell_h = |i: usize| {
        cells[i]
            .pieces
            .iter()
            .map(|p| piece_h(p, pitch))
            .sum::<usize>()
            + cells[i].pad_h(pitch, exact)
            + if drawn { grown[i] } else { 0 }
    };
    let mut row_h = vec![pitch; nrows];
    for (i, cell) in cells.iter().enumerate().filter(|(_, c)| c.rows == 1) {
        row_h[cell.row] = row_h[cell.row].max(cell_h(i));
    }
    for (i, cell) in cells
        .iter()
        .enumerate()
        .filter(|(_, c)| c.rows > 1 && !c.blank)
    {
        let h = cell_h(i);
        let span = span_h(&row_h, ruling, pitch, cell.row, cell.rows);
        if h > span {
            row_h[cell.row + cell.rows - 1] += h - span;
        }
    }
    row_h
}

/// Down the table, in dots: a band for each line between rows that has
/// one, and the rows.
pub(super) struct Rows {
    /// The height of a line of the table, and of a band.
    pub(super) pitch: usize,
    /// Each row's height, and where it starts.
    pub(super) h: Vec<usize>,
    pub(super) y: Vec<usize>,
    /// Where the band above each row starts (or would), and last, the band
    /// under the table.
    pub(super) band_y: Vec<usize>,
    pub(super) total_h: usize,
}

impl Rows {
    pub(super) fn new(h: Vec<usize>, ruling: &Ruling, pitch: usize) -> Rows {
        let (mut band_y, mut y, mut at) = (Vec::new(), Vec::new(), 0);
        for b in 0..=h.len() {
            band_y.push(at);
            if ruling.band(b) {
                at += pitch;
            }
            if let Some(h) = h.get(b) {
                y.push(at);
                at += h;
            }
        }
        Rows {
            pitch,
            h,
            y,
            band_y,
            total_h: at,
        }
    }
}

/// The bands inside a cell `n` rows tall from `r`, in dots.
fn bands_in(ruling: &Ruling, r: usize, n: usize, pitch: usize) -> usize {
    (r + 1..r + n).filter(|&b| ruling.band(b)).count() * pitch
}

/// The height `n` rows from `r` take: the rows, and the bands between.
pub(super) fn span_h(row_h: &[usize], ruling: &Ruling, pitch: usize, r: usize, n: usize) -> usize {
    (r..r + n).map(|r| row_h[r]).sum::<usize>() + bands_in(ruling, r, n, pitch)
}
