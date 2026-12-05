//! A table under raster=never that would be drawn: it prints as the nearest
//! table of text instead, with a warning for each thing text can't show.

use super::cells::{row_heights, Form, LinePitch, Placed, Why};
use super::ruling::Ruling;
use super::RowIn;
use crate::diag::{self, Diag, Span};
use crate::features::Call;
use crate::layout::{Cx, Piece};
use crate::plan::BOX_PITCH;
use crate::raster::Fill;

/// Is raster=never in force for the table, round it or on it?
pub(super) fn in_force(call: &Call, cx: &Cx) -> bool {
    cx.style_with(&call.args.modes).raster == crate::modes::RasterMode::Never
}

/// Say that the table needs drawing (`why`) and what it does instead.
fn warn(cx: &mut Cx, at: Span, why: &str, what: &str, instead: Option<&str>) {
    if cx.measuring {
        return;
    }
    let help = match instead {
        Some(i) => format!("allow drawing here (`raster=auto`), or {i}"),
        None => "allow drawing here (`raster=auto`)".to_owned(),
    };
    cx.diag(
        Diag::warning(
            diag::CANNOT_DRAW,
            at,
            format!("this table needs drawing ({why}), and raster=never forbids it: {what}"),
        )
        .help(help),
    );
}

/// The table's border as the nearest the printer's characters make:
/// `single` for one that's drawn.
pub(super) fn border<'a>(call: &Call, border: &'a str, cx: &mut Cx) -> &'a str {
    if matches!(border, "single" | "double" | "none") {
        return border;
    }
    warn(
        cx,
        call.args.span("border", &call.span),
        &format!("`border={border}` isn't in the printer's characters"),
        "its border is `single`",
        Some("use `border=single` or `border=double`"),
    );
    "single"
}

/// Each cell's fill, turn and layers, left out: the cell's content prints
/// upright on bare paper.
pub(super) fn plain_cells(rows: &mut [RowIn], cx: &mut Cx) {
    for cell in rows.iter_mut().flat_map(|r| &mut r.cells) {
        if cell.fill != Fill::None {
            let f = Fill::NAMES
                .iter()
                .find(|n| Fill::parse(n) == Some(cell.fill))
                .unwrap_or(&"none");
            warn(
                cx,
                cell.fill_at.clone(),
                &format!("`fill={f}`"),
                "the cell has no fill",
                Some("leave out `fill`"),
            );
            cell.fill = Fill::None;
        }
        if let Some(deg) = cell.rotate.take() {
            warn(
                cx,
                cell.rotate_at.clone(),
                &format!("`rotate={deg}`"),
                "the cell's content prints upright",
                Some("leave out `rotate`"),
            );
        }
        for (_, l) in cell.layers.drain(..) {
            if !cx.measuring {
                cx.diag(
                    Diag::warning(
                        diag::CANNOT_DRAW,
                        l.span.clone(),
                        "this layer needs drawing (layers are always drawn), and raster=never forbids it: it's left out",
                    )
                    .help("allow drawing here (`raster=auto`)"),
                );
            }
        }
    }
}

/// A turned cell under raster=never written on its row or itself, in a
/// table that may be drawn: its content prints upright, as it does under a
/// raster=never round the table ([`plain_cells`]).
pub(super) fn upright_cells(rows: &mut [RowIn], call: &Call, cx: &mut Cx) {
    for row in rows.iter_mut() {
        for cell in &mut row.cells {
            if cell.rotate.is_none() {
                continue;
            }
            let modes: Vec<_> = call
                .args
                .modes
                .iter()
                .chain(&row.modes)
                .chain(&cell.modes)
                .cloned()
                .collect();
            if cx.style_with(&modes).raster != crate::modes::RasterMode::Never {
                continue;
            }
            if let Some(deg) = cell.rotate.take() {
                if !cx.measuring {
                    cx.diag(
                        Diag::warning(
                            diag::CANNOT_DRAW,
                            cell.rotate_at.clone(),
                            format!("this cell needs drawing (`rotate={deg}`), and raster=never forbids it: its content prints upright"),
                        )
                        .help("allow drawing here (`raster=auto`), or leave out `rotate`"),
                    );
                }
            }
        }
    }
}

/// What's in a cell that isn't text (a barcode, a QR code, a feed), left
/// out: a line of text can't hold it.
pub(super) fn text_only(cells: &mut [Placed], call: &Call, cx: &mut Cx) {
    for k in cells {
        k.pieces.retain(|p| {
            let (at, what) = match p {
                Piece::Line(_) | Piece::Raw(..) | Piece::Cut { .. } => return true,
                Piece::Native(n) => (n.at.clone(), "a cell holds a barcode or QR code"),
                Piece::Pic { at, .. } => (at.clone(), "a cell holds a picture"),
                Piece::Feed(_) => (call.span.clone(), "a cell holds a feed"),
            };
            warn(cx, at, what, "that's left out", None);
            false
        });
    }
}

/// Lines spaced apart in a table with lines down it, a line apart, so its
/// lines join: box-drawing characters print 24 dots apart.
pub(super) fn unspaced(cells: &mut [Placed], ruling: &Ruling, call: &Call, cx: &mut Cx) {
    if !ruling.boxed() {
        return;
    }
    let mut spread = false;
    for k in cells {
        for p in &mut k.pieces {
            if let Piece::Line(l) = p {
                spread |= l.spacing.is_some_and(|s| s != BOX_PITCH);
                l.spacing = None;
            }
        }
    }
    if spread {
        warn(
            cx,
            call.span.clone(),
            "its lines are spaced apart",
            "they're a line apart, so its lines join",
            None,
        );
    }
}

/// The table as lines of text though it would be drawn: its rows whole
/// lines, each as tall as the most its cells' lines take.
pub(super) fn as_text(
    form: &mut Form,
    (cells, ruling, nrows): (&[Placed], &Ruling, usize),
    lines: &LinePitch,
    call: &Call,
    cx: &mut Cx,
) {
    let Some(why) = form.why.take() else { return };
    let pitch = lines.pitch;
    let row_h = row_heights(
        cells,
        &vec![0; cells.len()],
        ruling,
        (nrows, pitch),
        false,
        false,
    );
    // Ink past a line prints as near as native allows: the line itself
    // says so.
    let explained = why.explain();
    let what = match why {
        Why::Reaching => None,
        Why::Tall if ruling.boxed() => Some((
            "it holds text taller than a line",
            "its lines break beside it",
        )),
        Why::Tall => Some((
            "it holds text taller than a line",
            "its rows are whole lines",
        )),
        Why::OffCentre => Some((
            "a middle cell can't be centred in whole lines",
            "the cell sits half a line high",
        )),
        Why::SpacedLines => Some(("its lines are spaced apart", "its rows are whole lines")),
        _ => Some((
            explained.strip_prefix("table ").unwrap_or(&explained),
            "it prints as lines of text",
        )),
    };
    if let Some((why, what)) = what {
        warn(cx, call.span.clone(), why, what, None);
    }
    form.row_h = row_h
        .into_iter()
        .map(|h| h.div_ceil(pitch) * pitch)
        .collect();
}
