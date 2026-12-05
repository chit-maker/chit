//! `{table}`, `{row}` and `{cell}`: columns.

use crate::diag::{self, Diag, Span};
use crate::draw::BORDERS;
use crate::features::{opt, pos, Call, Feature, Kind, Opt, Ty};
use crate::layout::{pad_arg, Cx, Item, Pad, Piece, TextLine};
use crate::modes::Align;
use crate::raster::Fill;
use cells::{lay_cells, line_pitch, native_or_drawn, Placed, Rows};
use columns::{cell_padding, column_looks, column_widths, table_widths, Columns, WidthSpec, W};
use drawn::draw_table;
use native::native_lines;
use ruling::{Disagree, Edges, Inside, Own, Ruling, Who};

mod cells;
mod columns;
mod drawn;
mod native;
mod never;
mod ruling;

pub struct Table;
pub struct Row;
pub struct Cell;

const TABLE_OPTS: &[Opt] = &[
    pos("widths", Ty::List, "Column widths, `|`-separated: a bare number is a share, a number with a unit is fixed, `auto` fits the content.")
        .shows("`1|auto`, `2|1`, `10ch|1`, `30%|auto`")
        ,
    opt("align", Ty::PerColumn(&Ty::Choice(&["left", "center", "right", "justify"])), None, "Per-column alignment: `align=left|right|right`. A cell can still override.")
        ,
    opt("leader", Ty::List, None, "Per-column fill after the text, e.g. `leader=.` or `leader=.||`.")
        .shows("a character, per column `.|`")
        ,
    opt("border", Ty::Choice(BORDERS), Some("none"), "A border round the table, in the box styles."),
    opt("lines", Ty::Text, Some("none"), "Lines inside the table, joined with `+`: `header`, `rows`, `cols`; or `all` or `none`.")
        .shows("`none` `header` `rows` `cols` `all`, or joined: `cols+header`")
        ,
    opt("pad", Ty::PerColumn(&Ty::Pad), Some("0,1"), "Space round each cell's content, CSS-style; per column with `|`, like `align=`.")
        ,
];

const PAD_ROW: Opt = opt("pad", Ty::Pad, None, "Padding for this row's cells, as the table's `pad` (one value, not per column). Default: the table's.");
const PAD_CELL: Opt = opt(
    "pad",
    Ty::Pad,
    None,
    "Padding for this cell, as the table's `pad`. Default: the row's, else its column's.",
);

const ROW_OPTS: &[Opt] = &[
    pos(
        "widths",
        Ty::List,
        "Widths for a row on its own, outside a table.",
    )
    .shows("`3|1`, `1|auto`"),
    opt("header", Ty::Flag, None, "A header row: bold by default."),
    PAD_ROW,
    opt(
        "lines",
        Ty::Text,
        None,
        "Lines on this row's cells, as a cell's `lines=`. Default: the table's.",
    )
    .shows("`top`, `top+bottom`, `all`, `none`"),
];

const CELL_OPTS: &[Opt] = &[
    opt("span", Ty::Text, None, "Width × height in cells: `span=2` (two columns), `span=1x3` (three rows), `span=2x2`.")
        .shows("`2`, `1x3`, `2x2`")
        ,
    opt("rotate", Ty::Choice(&["90", "180", "270"]), None, "Turn the content (raster), e.g. a sideways label in a tall cell."),
    PAD_CELL,
    opt("fill", Ty::Choice(Fill::NAMES), Some("none"), "A pattern behind the cell. `black` prints the text white. On trial."),
    opt("lines", Ty::Text, None, "Which of the cell's own edges have a line. Default: the row's, else the table's.")
        .shows("`top`, `left+right`, `all`, `none`")
        ,
    opt("blank", Ty::Flag, None, "A hole in the table: no content, no lines, no border, so the paper shows. The border and lines go round it. An empty cell (`{cell/}`) isn't blank: it keeps its lines."),
];

impl Feature for Table {
    fn holds_text(&self) -> bool {
        false
    }
    fn name(&self) -> &'static str {
        "table"
    }
    fn doc(&self) -> &'static str {
        include_str!("table.md")
    }
    fn kind(&self) -> Kind {
        Kind::Block
    }
    fn summary(&self) -> &'static str {
        "Rows of cells sharing column widths."
    }
    fn options(&self) -> &'static [Opt] {
        TABLE_OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        let mut cuts = Vec::new();
        let rows = collect_rows(&call.children, cx, &mut cuts);
        // Its direction is the whole table's, so every part of one split by
        // a cut runs the same way.
        let rtl = table_rtl(&call.args.modes, &rows, cx);
        if cuts.is_empty() {
            lay_table(call, rows, cx, None, rtl);
            return;
        }
        // A cut between rows splits the table: each part is a whole table,
        // with the cut between and the same column widths throughout.
        // The problems come from laying out the whole table once; the parts
        // would only repeat them.
        let np = cx.pieces.len();
        let widths = lay_table(call, rows.clone(), cx, None, rtl);
        cx.pieces.truncate(np);
        let part_of = |part: Vec<RowIn>, cx: &mut Cx| {
            let nd = cx.diags.len();
            lay_table(call, part, cx, Some(&widths), rtl);
            cx.diags.truncate(nd);
        };
        let mut rows = rows.into_iter();
        let mut done = 0;
        for (before, cut) in cuts {
            let part: Vec<RowIn> = rows.by_ref().take(before - done).collect();
            done = before;
            part_of(part, cx);
            cx.push(cut);
        }
        part_of(rows.collect(), cx);
    }
}

impl Feature for Row {
    fn holds_text(&self) -> bool {
        false
    }
    fn name(&self) -> &'static str {
        "row"
    }
    fn doc(&self) -> &'static str {
        include_str!("row.md")
    }
    fn part_of(&self) -> Option<&'static str> {
        Some("table")
    }
    fn folder(&self) -> &'static str {
        "table"
    }
    fn kind(&self) -> Kind {
        Kind::Block
    }
    fn summary(&self) -> &'static str {
        "A row of cells. On its own it sizes itself; in a table it follows the table."
    }
    fn options(&self) -> &'static [Opt] {
        ROW_OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        // A row outside a table: a one-row table with the row's widths.
        let mut t = call.clone();
        t.args.map.remove("header");
        // The row's padding and lines are its own, below.
        t.args.map.remove("pad");
        t.args.map.remove("lines");
        // The row's modes apply as the row's, not again as a table's.
        t.args.modes.clear();
        let rows = vec![row_of(call, cx)];
        let rtl = table_rtl(&call.args.modes, &rows, cx);
        lay_table(&t, rows, cx, None, rtl);
    }
}

impl Feature for Cell {
    fn name(&self) -> &'static str {
        "cell"
    }
    fn doc(&self) -> &'static str {
        include_str!("cell.md")
    }
    fn part_of(&self) -> Option<&'static str> {
        Some("table")
    }
    fn folder(&self) -> &'static str {
        "table"
    }
    fn kind(&self) -> Kind {
        Kind::Block
    }
    fn summary(&self) -> &'static str {
        "One cell of a row. It's a block: open and close every one."
    }
    fn options(&self) -> &'static [Opt] {
        CELL_OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        cx.diag(Diag::error(
            diag::MISPLACED,
            call.span.clone(),
            "`cell` belongs inside a `row`",
        ));
    }
}

#[derive(Clone)]
struct CellIn {
    items: Vec<Item>,
    /// `{behind}` and `{front}` drawings, drawn at the cell's final size.
    layers: Vec<(crate::features::Layer, Call)>,
    modes: Vec<(String, Option<String>)>,
    cols: usize,
    rows: usize,
    rotate: Option<u32>,
    /// The cell's tag, and its `span=` value.
    span: Span,
    span_at: Span,
    /// The cell's own `pad=`, and the warnings that its top or bottom is
    /// rounded to whole lines, for a native table to give.
    pad: Option<Pad>,
    pad_rounded: Vec<Diag>,
    /// Its `fill=`, and where it was written.
    fill: Fill,
    fill_at: Span,
    /// Where its `rotate=` was written.
    rotate_at: Span,
    /// `blank`: a hole in the table.
    blank: bool,
    /// Its own `lines=`, and where it was written.
    lines: Edges,
    lines_at: Span,
}

#[derive(Clone)]
struct RowIn {
    header: bool,
    /// Modes written on the row, for each of its cells.
    modes: Vec<(String, Option<String>)>,
    /// The row's own widths, and where they were written.
    widths: Option<(String, Span)>,
    cells: Vec<CellIn>,
    /// The row's own `pad=`, and the warnings that its top or bottom is
    /// rounded to whole lines, for a native table to give.
    pad: Option<Pad>,
    pad_rounded: Vec<Diag>,
    /// Its own `lines=`, and where it was written.
    lines: Edges,
    lines_at: Span,
}

/// The table's rows. A `{cut}` between rows is noted in `cuts`, with the
/// number of rows before it.
fn collect_rows(items: &[Item], cx: &mut Cx, cuts: &mut Vec<(usize, Piece)>) -> Vec<RowIn> {
    let mut out = Vec::new();
    collect_rows_into(items, cx, cuts, &mut out);
    out
}

fn collect_rows_into(
    items: &[Item],
    cx: &mut Cx,
    cuts: &mut Vec<(usize, Piece)>,
    out: &mut Vec<RowIn>,
) {
    for i in items {
        match i {
            Item::Call(c) if c.name == "row" => out.push(row_of(c, cx)),
            Item::Seal(inner) => collect_rows_into(inner, cx, cuts, out),
            Item::Call(c) if c.name == "cut" => {
                // Lay the cut out on its own to get its piece.
                let pieces = cx.sub(std::slice::from_ref(i), cx.width, &[], &c.span);
                cuts.extend(
                    pieces
                        .into_iter()
                        .filter(|p| matches!(p, Piece::Cut { .. }))
                        .map(|p| (out.len(), p)),
                );
            }
            Item::Call(c) => cx.diag(Diag::error(
                diag::MISPLACED,
                c.span.clone(),
                format!(
                    "`{}` can't go directly in a table: put it in a `{{cell}}`",
                    c.name
                ),
            )),
            Item::Text(t, sp) if !t.trim().is_empty() => cx.diag(Diag::warning(
                diag::MISPLACED,
                sp.clone(),
                "text directly inside a table is ignored: put it in a `{cell}`",
            )),
            _ => {}
        }
    }
}

fn collect_cells(items: &[Item], cx: &mut Cx, out: &mut Vec<CellIn>) {
    for i in items {
        match i {
            Item::Call(c) if c.name == "cell" => {
                let (cols, rows) = match c.args.get("span") {
                    Some(s) => parse_span(s).unwrap_or_else(|| {
                        cx.diag(Diag::error(
                            diag::BAD_VALUE,
                            c.args.span("span", &c.span),
                            format!("`{s}` isn't a span: use `2`, `1x3` or `2x2`"),
                        ));
                        (1, 1)
                    }),
                    None => (1, 1),
                };
                let blank = c.args.flag("blank");
                let mut fill = c
                    .args
                    .get("fill")
                    .and_then(Fill::parse)
                    .unwrap_or(Fill::None);
                let mut lines = own_lines(c, cx);
                if blank {
                    blank_holds_nothing(c, &mut fill, &mut lines, cx);
                }
                let (items, layers) = if blank {
                    (Vec::new(), Vec::new())
                } else {
                    crate::draw::split_layers(&c.children, cx)
                };
                let layers = layers.into_iter().map(|(l, c)| (l, c.clone())).collect();
                let mut pad_rounded = Vec::new();
                let pad = own_pad(c, cx, &mut pad_rounded);
                out.push(CellIn {
                    items,
                    layers,
                    modes: c.args.modes.clone(),
                    cols,
                    rows,
                    rotate: c.args.get("rotate").and_then(|r| r.parse().ok()),
                    span: c.span.clone(),
                    span_at: c.args.span("span", &c.span),
                    pad,
                    pad_rounded,
                    // A bad value is reported with the options; it's taken as `none`.
                    fill,
                    fill_at: c.args.span("fill", &c.span),
                    rotate_at: c.args.span("rotate", &c.span),
                    blank,
                    lines,
                    lines_at: c.args.span("lines", &c.span),
                });
            }
            Item::Seal(inner) => collect_cells(inner, cx, out),
            Item::Call(c) => cx.diag(Diag::error(
                diag::MISPLACED,
                c.span.clone(),
                format!(
                    "`{}` can't go directly in a row: put it in a `{{cell}}`",
                    c.name
                ),
            )),
            Item::Text(t, sp) if !t.trim().is_empty() => cx.diag(Diag::warning(
                diag::MISPLACED,
                sp.clone(),
                "text directly inside a row is ignored: put it in a `{cell}`",
            )),
            _ => {}
        }
    }
}

/// A blank cell holds nothing: its content, fill and lines are reported
/// and left out.
fn blank_holds_nothing(c: &Call, fill: &mut Fill, lines: &mut Edges, cx: &mut Cx) {
    if let Some(at) = content_at(&c.children) {
        cx.diag(
            Diag::error(
                diag::MISPLACED,
                at,
                "a blank cell holds nothing: this is left out",
            )
            .help("remove `blank` to show it, or put it in another cell"),
        );
    }
    if *fill != Fill::None {
        cx.diag(
            Diag::error(
                diag::UNUSED_OPTION,
                c.args.span("fill", &c.span),
                "a blank cell has no fill: it's left out",
            )
            .help("remove `blank` or the `fill`"),
        );
        *fill = Fill::None;
    }
    if c.args.has("lines") {
        cx.diag(
            Diag::error(
                diag::UNUSED_OPTION,
                c.args.span("lines", &c.span),
                "a blank cell has no lines: `lines=` is left out",
            )
            .help("the cells beside it can draw the line between: put `lines=` on one of them"),
        );
        *lines = Edges::default();
    }
}

/// A cell's or row's own `lines=`.
fn own_lines(c: &Call, cx: &mut Cx) -> Edges {
    c.args
        .get("lines")
        .map(|v| Edges::parse(v, &c.args.span("lines", &c.span), cx))
        .unwrap_or_default()
}

/// Where the first content in `items` is, if there's any.
fn content_at(items: &[Item]) -> Option<Span> {
    items.iter().find_map(|i| match i {
        Item::Text(t, sp) if !t.trim().is_empty() => Some(sp.clone()),
        Item::Call(c) => Some(c.span.clone()),
        Item::Seal(inner) => content_at(inner),
        _ => None,
    })
}

fn row_of(c: &Call, cx: &mut Cx) -> RowIn {
    let mut cells = Vec::new();
    collect_cells(&c.children, cx, &mut cells);
    let widths = c
        .args
        .get("widths")
        .map(|w| (w.to_owned(), c.args.span("widths", &c.span)));
    let mut pad_rounded = Vec::new();
    let pad = own_pad(c, cx, &mut pad_rounded);
    RowIn {
        header: c.args.flag("header"),
        modes: c.args.modes.clone(),
        widths,
        cells,
        pad,
        pad_rounded,
        lines: own_lines(c, cx),
        lines_at: c.args.span("lines", &c.span),
    }
}

/// A row's or cell's own `pad=`: one value. `|` (per column) is the table's.
fn own_pad(c: &Call, cx: &mut Cx, rounded: &mut Vec<Diag>) -> Option<Pad> {
    let v = c.args.get("pad")?;
    let at = c.args.span("pad", &c.span);
    if v.contains('|') {
        cx.diag(
            Diag::error(
                diag::BAD_VALUE,
                at,
                format!("`{v}` is per column: only a table's `pad` is"),
            )
            .help(format!(
                "give a {} one value, or put `pad={v}` on the table; it's ignored",
                c.name
            )),
        );
        return None;
    }
    pad_arg(cx, v, &at, "the table's", rounded)
}

fn parse_span(s: &str) -> Option<(usize, usize)> {
    let (w, h) = match s.split_once('x') {
        Some((w, h)) => (w.parse().ok()?, h.parse().ok()?),
        None => (s.parse().ok()?, 1),
    };
    (w >= 1 && h >= 1).then_some((w, h))
}

/// Does a table run right to left ([`crate::writing::runs_rtl`]): under the
/// `dir` in force with the table's own `modes`, and with `auto`, if the
/// first letter with a direction in its cells, read row by row in the order
/// written, is right to left?
fn table_rtl(modes: &[(String, Option<String>)], rows: &[RowIn], cx: &Cx) -> bool {
    fn text_of(items: &[Item], out: &mut String) {
        for i in items {
            match i {
                Item::Text(t, _) | Item::Isolate(t, _) => out.push_str(t),
                Item::Call(c) => text_of(&c.children, out),
                Item::Seal(inner) => text_of(inner, out),
                _ => out.push(' '),
            }
        }
    }
    let dir = cx.style_with(modes).dir;
    let mut text = String::new();
    if dir == crate::modes::Dir::Auto {
        for cell in rows.iter().flat_map(|r| &r.cells) {
            text_of(&cell.items, &mut text);
            text.push(' ');
        }
    }
    crate::writing::runs_rtl(&text, dir)
}

/// Lay out a table and return its columns. `fixed` gives the columns to
/// use instead (the parts of a table split by a cut); `rtl`, that it runs
/// right to left ([`table_rtl`]).
fn lay_table(
    call: &Call,
    mut rows: Vec<RowIn>,
    cx: &mut Cx,
    fixed: Option<&Columns>,
    rtl: bool,
) -> Columns {
    cx.flush();
    if rows.is_empty() {
        return Columns::default();
    }
    // Under raster=never, a table that would be drawn prints as text.
    let never = never::in_force(call, cx);
    if never {
        never::plain_cells(&mut rows, cx);
    } else {
        never::upright_cells(&mut rows, call, cx);
    }
    let t = Written {
        call,
        rows: &rows,
        rtl,
        fixed,
    };
    let a = &call.args;
    let mut border = a.get("border").unwrap_or("none");
    if never {
        border = never::border(call, border, cx);
    }
    let inside = a
        .get("lines")
        .map(|v| Inside::parse(v, &a.span("lines", &call.span), cx))
        .unwrap_or_default();

    // What's written: the widths, where each cell goes, each column's look.
    let mut spec = table_widths(&t, cx);
    let (mut placed, ncols) = place_cells(&t, &spec, cx);
    // A table that runs right to left is mirrored: from here on columns
    // are counted from the left of the paper, so the first one written is
    // the last, and each column's width, alignment, leader and padding go
    // with it. A cell's own `pad=` and `lines=` sides are the paper's.
    if rtl {
        mirror_columns(&mut placed, &mut spec.cols, ncols);
    }
    let grid = Grid::new(placed, rows.len(), ncols);
    let looks = column_looks(&t, ncols, cx);

    // Across the table: its lines, the padding beside them, the columns.
    let ruling = rule_table(&t, &grid, border, inside, cx);
    let padding = cell_padding(&t, &grid, &ruling, cx);
    let cols = column_widths(&t, &grid, &spec, &padding, &ruling, cx);

    // Down the table: each cell's content, then the rows it makes.
    let mut cells = lay_cells(&t, &grid.placed, &cols, &padding.cells, &looks, cx);
    if never {
        never::text_only(&mut cells, call, cx);
        never::unspaced(&mut cells, &ruling, call, cx);
    }
    let lines = line_pitch(&mut cells, &ruling, cx.pitch());
    let mut form = native_or_drawn(&t, &cells, &cols, &ruling, &lines, cx);
    if never {
        never::as_text(&mut form, (&cells, &ruling, rows.len()), &lines, call, cx);
    }
    let down = Rows::new(form.row_h, &ruling, lines.pitch);

    // Out: lines of text, or one picture.
    let align = table_align(
        cx.style.align,
        cx.style.align_set,
        rtl,
        cols.total_w(),
        cx.width,
    );
    let laid = Laid {
        grid: &grid,
        cols: &cols,
        rows: &down,
        ruling: &ruling,
        cells: &cells,
    };
    if let Some(why) = form.why {
        let bmp = draw_table(&laid, cx);
        cx.push(Piece::Pic {
            bmp,
            align,
            why: why.reason(),
            at: cx.at(),
            unturned: None,
        });
    } else {
        // Only text rounds a top or bottom `pad` to whole lines.
        for d in padding.rounded {
            cx.diag(d);
        }
        for l in native_lines(&laid, border, &lines, rtl) {
            cx.push(Piece::Line(TextLine {
                cells: l.cells,
                align,
                width: cx.width,
                line: call.span.line,
                spacing: l.spacing,
                rtl: false,
                written: l.written,
            }));
        }
    }
    cols
}

/// The table as written: its tag and rows, whether it runs right to left
/// ([`table_rtl`]), and for a part of a table split by a cut, the whole
/// table's columns, to use instead of its own.
struct Written<'a> {
    call: &'a Call,
    rows: &'a [RowIn],
    rtl: bool,
    fixed: Option<&'a Columns>,
}

/// A table laid out, ready to print as text or to be drawn: its grid, its
/// columns and rows, its lines, and each cell with its content.
struct Laid<'a> {
    grid: &'a Grid,
    cols: &'a Columns,
    rows: &'a Rows,
    ruling: &'a Ruling,
    cells: &'a [Placed],
}

/// Where a cell sits: its row and column, its size in cells (cut to fit
/// the table), and its index in the row.
#[derive(Clone, Copy)]
struct Pos {
    row: usize,
    col: usize,
    cols: usize,
    rows: usize,
    k: usize,
}

/// The table's grid: which cell is at each place.
struct Grid {
    nrows: usize,
    ncols: usize,
    /// Where each cell sits, in the order written.
    placed: Vec<Pos>,
    /// `at[r][c]`: the cell at that place, by its index in `placed`, or
    /// none past a short row's end.
    at: Vec<Vec<Option<usize>>>,
}

impl Grid {
    fn new(placed: Vec<Pos>, nrows: usize, ncols: usize) -> Grid {
        let mut at: Vec<Vec<Option<usize>>> = vec![vec![None; ncols]; nrows];
        for (i, p) in placed.iter().enumerate() {
            for row in &mut at[p.row..p.row + p.rows] {
                row[p.col..p.col + p.cols].fill(Some(i));
            }
        }
        Grid {
            nrows,
            ncols,
            placed,
            at,
        }
    }
}

/// Place the cells on a grid, in the order written, skipping places covered
/// by spans from above, and count the table's columns: one for each width,
/// or as many as its rows need. A span doesn't add columns, but a cell past
/// the last one does. Cells past the widths given, and spans cut to fit,
/// are reported.
fn place_cells(t: &Written, spec: &WidthSpec, cx: &mut Cx) -> (Vec<Pos>, usize) {
    let rows = t.rows;
    let starts = place(rows, usize::MAX);
    let ncols = spec
        .cols
        .len()
        .max(starts.iter().map(|p| p.col + 1).max().unwrap_or(0))
        .max(1);
    let placed = place(rows, ncols);
    let mut warned_row = vec![false; rows.len()];
    for p in &placed {
        let cell = &rows[p.row].cells[p.k];
        if !spec.cols.is_empty() && p.col >= spec.cols.len() && !warned_row[p.row] {
            warned_row[p.row] = true;
            let n = spec.cols.len();
            cx.diag(
                Diag::warning(
                    diag::TOO_MANY_CELLS,
                    cell.span.clone(),
                    format!(
                        "this row has more cells than the table's {n} column{}",
                        if n == 1 { "" } else { "s" }
                    ),
                )
                .help(format!(
                    "each extra cell gets an `auto` column: add a width for it to `{}`",
                    spec.src.as_deref().unwrap_or("")
                )),
            );
        }
        if p.cols < cell.cols {
            cx.diag(
                Diag::warning(
                    diag::TOO_MANY_CELLS,
                    cell.span_at.clone(),
                    format!(
                        "this cell spans {} columns, but the table has only {} from here",
                        cell.cols, p.cols
                    ),
                )
                .help(format!("it's cut to {}", plural(p.cols, "column"))),
            );
        }
        if p.rows < cell.rows {
            cx.diag(
                Diag::warning(
                    diag::TOO_MANY_CELLS,
                    cell.span_at.clone(),
                    format!(
                        "this cell spans {} rows, but the table has only {} from here",
                        cell.rows, p.rows
                    ),
                )
                .help(format!("it's cut to {}", plural(p.rows, "row"))),
            );
        }
    }
    (placed, ncols)
}

/// Place each cell on the grid, skipping places taken by spans from rows
/// above. Spans are cut to `ncols` columns and to the rows there are.
fn place(rows: &[RowIn], ncols: usize) -> Vec<Pos> {
    let nrows = rows.len();
    let mut occupied: Vec<Vec<bool>> = vec![Vec::new(); nrows];
    let mut out = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        let mut c = 0;
        for (k, cell) in row.cells.iter().enumerate() {
            while occupied[r].get(c).copied().unwrap_or(false) {
                c += 1;
            }
            let cols = cell.cols.min(ncols.saturating_sub(c)).max(1);
            let rws = cell.rows.min(nrows - r);
            for occ in &mut occupied[r..r + rws] {
                if occ.len() < c + cols {
                    occ.resize(c + cols, false);
                }
                occ[c..c + cols].fill(true);
            }
            out.push(Pos {
                row: r,
                col: c,
                cols,
                rows: rws,
                k,
            });
            c += cols;
        }
    }
    out
}

/// Turn the cells' places and the widths written, in a table of `ncols`
/// columns, to count columns from the left of the paper in a table that
/// runs right to left.
fn mirror_columns(placed: &mut [Pos], spec: &mut Vec<W>, ncols: usize) {
    if !spec.is_empty() {
        spec.resize_with(ncols, || W::Auto);
        spec.reverse();
    }
    for p in placed {
        p.col = ncols - p.col - p.cols;
    }
}

/// Where the table's lines run: its `border`, the lines `inside` it, and
/// each row's and cell's own `lines=`. Neighbours that disagree about the
/// line between them are reported.
fn rule_table(t: &Written, grid: &Grid, border: &str, inside: Inside, cx: &mut Cx) -> Ruling {
    let rows = t.rows;
    let cell_of = |p: &Pos| &rows[p.row].cells[p.k];
    let blank: Vec<bool> = grid.placed.iter().map(|p| cell_of(p).blank).collect();
    let row_sep = |r: usize| -> bool {
        r + 1 < grid.nrows
            && (inside.rows || (inside.header && rows[r].header && !rows[r + 1].header))
    };
    let cell_lines: Vec<Edges> = grid.placed.iter().map(|p| cell_of(p).lines).collect();
    let row_lines: Vec<Edges> = rows.iter().map(|r| r.lines).collect();
    let mut disagree = Vec::new();
    let ruling = Ruling::new(
        &grid.at,
        &blank,
        border,
        inside,
        row_sep,
        &Own {
            cells: &cell_lines,
            rows: &row_lines,
        },
        &mut disagree,
    );
    for d in disagree {
        report_disagree(d, rows, &grid.placed, cx);
    }
    ruling
}

/// Two neighbours disagree about the line between them: it's drawn, and
/// the one that leaves it out is told.
fn report_disagree(d: Disagree, rows: &[RowIn], placed: &[Pos], cx: &mut Cx) {
    let at = |w: Who| match w {
        Who::Cell(i) => (&rows[placed[i].row].cells[placed[i].k].lines_at, "cell"),
        Who::Row(r) => (&rows[r].lines_at, "row"),
    };
    let ((off_at, off), (on_at, on)) = (at(d.off), at(d.on));
    let side = d.side.name();
    cx.diag(
        Diag::warning(diag::LINES_DISAGREE, off_at.clone(), format!("this {off} leaves out its {side} line, but the {on} on line {} draws it: it's drawn", on_at.line))
            .help("make them agree: leave the line out of both, or draw it on both"),
    );
}

/// Where the table sits across the `room`, `total_w` dots wide, under the
/// alignment in force (`align_set`: it was set, not the default). A table
/// running right to left starts at the right, unless aligned; one as wide
/// as the room has nowhere to go.
fn table_align(align: Align, align_set: bool, rtl: bool, total_w: usize, room: usize) -> Align {
    match align {
        _ if rtl && total_w >= room => Align::Left,
        _ if rtl && !align_set => Align::Right,
        Align::Justify => Align::Left,
        x => x,
    }
}

fn plural(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    /// Guards `valign=middle` in a drawn cell: a one-cell table's order
    /// number sits evenly in its black cell, padding included (within a
    /// dot), and the padding still sets the row's height: 8 + 60 + 8 dots.
    #[test]
    fn middle_centres_the_letters_in_a_drawn_cell() {
        let src = "{table auto pad=8dots,2 valign=middle}{row}{cell fill=black}{size=2x}•686{/size}{/cell}{/row}{/table}\n";
        let (h, above, below) = crate::raster::white_on_black_gaps(src);
        assert_eq!(h, 76);
        assert!(
            above.abs_diff(below) <= 1,
            "{above} dots above the digits, {below} below"
        );
    }

    /// Guards a filled cell's side padding: with no line beside it, the
    /// order number still has its `2ch` at each side, so the white digits
    /// sit evenly across the black (within a dot), 24 dots in at least.
    #[test]
    fn a_fill_pads_its_sides_without_lines() {
        let src = "{table auto pad=8dots,2}{row}{cell fill=black}{size=2x}686{/size}{/cell}{/row}{/table}\n";
        let mut o = crate::Options::default();
        o.printer.preview_lead = false;
        let out = crate::compile(src, &o);
        assert!(out.diags.is_empty(), "{:?}", out.diags);
        let b = crate::preview::render(&out.bytes, &o.printer);
        // The black block's top row is fill all the way across; the digits
        // are the bare paper between its sides.
        let y0 = (0..b.h).find(|&y| (0..b.w).any(|x| b.get(x, y))).unwrap();
        let x0 = (0..b.w).find(|&x| b.get(x, y0)).unwrap();
        let x1 = (0..b.w).rev().find(|&x| b.get(x, y0)).unwrap();
        let bare = |x: usize| {
            (y0..b.h)
                .take_while(|&y| b.get(x0, y))
                .any(|y| !b.get(x, y))
        };
        let d0 = (x0..=x1).find(|&x| bare(x)).unwrap();
        let d1 = (x0..=x1).rev().find(|&x| bare(x)).unwrap();
        let (w, left, right) = (x1 + 1 - x0, d0 - x0, x1 - d1);
        assert_eq!(w, 120, "72 dots of digits and 2ch each side");
        assert!(
            left >= 24 && right >= 24 && left.abs_diff(right) <= 1,
            "{left} dots of fill one side of the digits, {right} the other"
        );
    }

    /// Guards a rotated cell: its turned letters sit evenly across the
    /// cell's width (within a dot), whatever room their line kept below them.
    #[test]
    fn rotated_letters_are_centred_across_the_cell() {
        for deg in [90, 270] {
            for text in [
                "{big}ADMIT ONE{/big}",
                "{big}{bold}ADMIT ONE{/bold}{/big}",
                "{big}Jog along{/big}",
                "{big}{bold}ONE MORE{/bold}{/big}",
            ] {
                let src = format!("{{table auto pad=0 border=none}}{{row}}{{cell fill=black rotate={deg}}}{text}{{/cell}}{{/row}}{{/table}}\n");
                let mut o = crate::Options::default();
                o.printer.preview_lead = false;
                let out = crate::compile(&src, &o);
                assert!(out.diags.is_empty(), "{:?}", out.diags);
                // Turned back, the cell's width runs down the page.
                let b = crate::preview::render(&out.bytes, &o.printer).rotated(90);
                let (_, left, right) = crate::raster::white_on_black_gaps_in(&b);
                assert!(
                    left.abs_diff(right) <= 1,
                    "{src}: {left} dots of fill one side of the letters, {right} the other"
                );
            }
        }
    }

    /// Guards where a drawn table's lines print: in every style that has
    /// characters, on the same rows down and columns across as the
    /// characters' lines, the border's and the line between the columns.
    #[test]
    fn drawn_lines_sit_where_the_characters_do() {
        let lines = |src: &str| {
            let mut o = crate::Options::default();
            o.printer.preview_lead = false;
            let out = crate::compile(src, &o);
            assert!(out.diags.is_empty(), "{src}: {:?}", out.diags);
            let b = crate::preview::render(&out.bytes, &o.printer);
            let down: Vec<usize> = (0..b.h).filter(|&y| b.get(200, y)).collect();
            let across: Vec<usize> = (0..b.w).filter(|&x| b.get(x, b.h / 2)).collect();
            (b.h, down, across)
        };
        for border in ["single", "double", "thick"] {
            let table = format!(
                "{{table 1|1 lines=all border={border}}}{{row}}{{cell}}{{/cell}}{{cell}}{{/cell}}{{/row}}{{/table}}\n"
            );
            let native = lines(&table);
            let drawn = lines(&format!("{{raster=always}}\n{table}{{/raster}}\n"));
            assert_eq!(drawn, native, "border={border}");
        }
    }
}
