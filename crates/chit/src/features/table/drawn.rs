//! A table drawn as one picture: its border and lines, and each cell's
//! content, fill and layers.

use super::cells::{span_h, Placed};
use super::columns::UNIT;
use super::ruling;
use super::Laid;
use crate::draw::{fill_area, inside_border, stack};
use crate::features::Call;
use crate::layout::Cx;
use crate::raster::{Bitmap, Fill};

/// A rounded corner of the table's outline, and where its lines meet.
type RoundedAt = (ruling::Corner, f64, f64);

/// A rectangle of the table's picture, in dots.
struct Area {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

/// The table as one picture: its border and lines, and every cell's
/// content, fill and layers. The border and lines go on a frame of their
/// own first, so a filled cell can be measured against them.
pub(super) fn draw_table(t: &Laid, cx: &mut Cx) -> Bitmap {
    let (frame, corners) = draw_frame(t);
    let mut bmp = Bitmap::new(frame.w, frame.h);
    for k in t.cells.iter().filter(|k| !k.blank) {
        draw_cell(t, k, (&frame, &corners), &mut bmp, cx);
    }
    bmp.blit(&frame, 0, 0);
    bmp
}

/// The table's border and lines, drawn where their characters would print,
/// and its rounded corners.
fn draw_frame(t: &Laid) -> (Bitmap, Vec<RoundedAt>) {
    let (nrows, ncols) = (t.grid.nrows, t.grid.ncols);
    let (cols, down, ruling) = (t.cols, t.rows, t.ruling);
    let total_w = cols.total_w();
    let mut frame = Bitmap::new(total_w, down.total_h);
    let half = (UNIT / 2) as f64;
    let has_slot = |j: usize| match j {
        0 => cols.edge_l > 0,
        j if j == ncols => cols.edge_r > 0,
        _ => true,
    };
    let xs: Vec<f64> = (0..=ncols)
        .map(|j| match j {
            0 if cols.edge_l == 0 => 0.0,
            0 => half,
            j if j == ncols && cols.edge_r == 0 => total_w as f64,
            j => (cols.x[j - 1] + cols.slot[j - 1]) as f64 + half,
        })
        .collect();
    let half_w: Vec<f64> = (0..=ncols)
        .map(|j| if has_slot(j) { half } else { 0.0 })
        .collect();
    let half_h: Vec<f64> = (0..=nrows)
        .map(|b| {
            if ruling.band(b) {
                (down.pitch / 2) as f64
            } else {
                0.0
            }
        })
        .collect();
    let ys: Vec<f64> = (0..=nrows)
        .map(|b| down.band_y[b] as f64 + half_h[b])
        .collect();
    ruling.draw(&mut frame, &xs, &ys, &half_w, &half_h);
    let corners = ruling
        .rounded()
        .into_iter()
        .map(|(b, j, k)| (k, xs[j], ys[b]))
        .collect();
    (frame, corners)
}

/// Draw one cell onto the table's picture: its content, then its `{behind}`
/// drawings, its fill and its `{front}` drawings.
fn draw_cell(
    t: &Laid,
    k: &Placed,
    (frame, corners): (&Bitmap, &[RoundedAt]),
    bmp: &mut Bitmap,
    cx: &mut Cx,
) {
    let (cols, down) = (t.cols, t.rows);
    let pitch = down.pitch;
    let w = cols.span_w(k.col, k.cols, &k.pad);
    let img = stack(&k.pieces, w, cx);
    let h_all = span_h(&down.h, t.ruling, pitch, k.row, k.rows);
    // At the top or bottom, the content sits inside the padding above and
    // below. In the middle, what's printed is centred in the cell's whole
    // height, padding included: the padding sets how tall the cell is,
    // and the letters sit evenly in it, whatever room their line keeps
    // below them.
    let top = k.pad.drawn_top(pitch);
    let h = h_all.saturating_sub(k.pad_h(pitch, true));
    let y: i64 = match k.valign {
        crate::modes::VAlign::Top => top as i64,
        crate::modes::VAlign::Middle => img.ink_centred(h_all).unwrap_or(top as i64),
        crate::modes::VAlign::Bottom => (top + h.saturating_sub(img.h)) as i64,
    };
    bmp.blit(
        &img,
        (cols.x[k.col] + k.pad.left * UNIT) as i64,
        down.y[k.row] as i64 + y,
    );
    // The cell's drawings fill its whole slot, as tall as its rows.
    let last = k.col + k.cols - 1;
    let slot = Area {
        x: cols.x[k.col],
        y: down.y[k.row],
        w: cols.x[last] + cols.slot[last] - cols.x[k.col],
        h: h_all,
    };
    draw_layers(bmp, k, crate::features::Layer::Behind, &slot, cx);
    if k.fill != Fill::None {
        fill_cell(t, k, &slot, (frame, corners), bmp);
    }
    draw_layers(bmp, k, crate::features::Layer::Front, &slot, cx);
}

/// Draw a cell's `{behind}` or `{front}` drawings (`which`) over its slot.
fn draw_layers(
    bmp: &mut Bitmap,
    k: &Placed,
    which: crate::features::Layer,
    slot: &Area,
    cx: &mut Cx,
) {
    let layers: Vec<(crate::features::Layer, &Call)> = k
        .layers
        .iter()
        .filter(|(l, _)| *l == which)
        .map(|(l, c)| (*l, c))
        .collect();
    if !layers.is_empty() {
        let mut area = bmp.crop(slot.x, slot.y, slot.w, slot.h);
        crate::draw::apply_layers(&mut area, &layers, cx);
        bmp.paste(&area, slot.x, slot.y);
    }
}

/// Fill a cell. The fill covers the whole slot and reaches the lines beside
/// it, measured from where they print in `frame`, as a box's fill reaches
/// its border; in a rounded corner it follows the corner.
fn fill_cell(
    t: &Laid,
    k: &Placed,
    slot: &Area,
    (frame, corners): (&Bitmap, &[RoundedAt]),
    bmp: &mut Bitmap,
) {
    let pitch = t.rows.pitch;
    let (line_l, line_r, line_t, line_b) = t
        .ruling
        .round_cell(k.row..k.row + k.rows, k.col..k.col + k.cols);
    // Room for the line at each side that has one: the border's edge, or
    // the gap between columns or rows the line runs down the middle of.
    let rx = slot.x - if line_l { UNIT } else { 0 };
    let ry = slot.y - if line_t { pitch } else { 0 };
    let rw = slot.x + slot.w + if line_r { UNIT } else { 0 } - rx;
    let rh = slot.y + slot.h + if line_b { pitch } else { 0 } - ry;
    let (fx, fy, iw, ih) = inside_lines(frame, (rx, ry, rw, rh), UNIT, pitch);
    let before = bmp.clone();
    fill_area(bmp, fx, fy, iw, ih, 0, k.fill);
    if !corners.is_empty() {
        let in_corners = |px: usize, py: usize| {
            corners
                .iter()
                .all(|&(k, x, y)| ruling::inside_corner(k, x, y, px, py))
        };
        for py in fy..fy + ih {
            for px in fx..fx + iw {
                if !in_corners(px, py) {
                    bmp.set(px as i64, py as i64, before.get(px, py));
                }
            }
        }
    }
}

/// The area inside the lines round `(x, y, w, h)` in `frame`, which holds
/// only lines: `bw` dots across at each side, `band` dots down at the top
/// and bottom, measured as a box measures its border. The sides are
/// measured across the middle and the top and bottom down the middle, clear
/// of a rounded corner's curve.
fn inside_lines(
    frame: &Bitmap,
    (x, y, w, h): (usize, usize, usize, usize),
    bw: usize,
    band: usize,
) -> (usize, usize, usize, usize) {
    let (l, _, iw, _) = inside_border(&frame.crop(x, y + h / 2, w, 3), bw, 0);
    // A strip two dots wide: `inside_border` looks down its second column.
    let (_, t, _, ih) = inside_border(&frame.crop(x + (w / 2).saturating_sub(1), y, 2, h), 1, band);
    (x + l, y + t, iw, ih)
}
