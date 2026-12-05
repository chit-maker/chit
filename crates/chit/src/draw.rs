//! Drawing shared by blocks: border character sets and line styles, dither
//! fills, stacking laid-out pieces into one picture, drawing a list of
//! drawable calls (a canvas or a layer), and a block's `{behind}` and
//! `{front}` layers.
//!
//! None of it names a tag. Which calls can be drawn, and which are layers,
//! is asked of the features through the registry.

use crate::diag::{self, Diag};
use crate::features::{Call, Layer};
use crate::layout::{Cx, Item, Piece, TextLine};
use crate::plan::{draw_line, place, Inked};
use crate::raster::{Bitmap, Fill, LineStyle};
use crate::settings::Printer;

/// The border styles a block can have.
pub const BORDERS: &[&str] = &[
    "single", "double", "thick", "rounded", "dashed", "dotted", "none",
];

/// Box-drawing characters for one border style.
#[derive(Clone, Copy)]
pub struct Chars {
    pub tl: char,
    pub tr: char,
    pub bl: char,
    pub br: char,
    pub h: char,
    pub v: char,
    pub t: char,
    pub b: char,
    pub l: char,
    pub r: char,
    pub x: char,
    /// Title ends for `title-ends=bar`.
    pub bar: (char, char),
}

/// The box-drawing characters for a border style.
pub fn chars(style: &str) -> Chars {
    let light = |h, v| Chars {
        tl: '┌',
        tr: '┐',
        bl: '└',
        br: '┘',
        h,
        v,
        t: '┬',
        b: '┴',
        l: '├',
        r: '┤',
        x: '┼',
        bar: ('┤', '├'),
    };
    match style {
        "double" => Chars {
            tl: '╔',
            tr: '╗',
            bl: '╚',
            br: '╝',
            h: '═',
            v: '║',
            t: '╦',
            b: '╩',
            l: '╠',
            r: '╣',
            x: '╬',
            bar: ('╡', '╞'),
        },
        "thick" => Chars {
            tl: '┏',
            tr: '┓',
            bl: '┗',
            br: '┛',
            h: '━',
            v: '┃',
            t: '┳',
            b: '┻',
            l: '┣',
            r: '┫',
            x: '╋',
            bar: ('┫', '┣'),
        },
        "rounded" => Chars {
            tl: '╭',
            tr: '╮',
            bl: '╰',
            br: '╯',
            ..light('─', '│')
        },
        "dashed" => light('╌', '╎'),
        "dotted" => light('┈', '┊'),
        _ => light('─', '│'),
    }
}

/// The drawn line, and its thickness in dots, for a border style.
pub fn line_style(border: &str) -> (LineStyle, f64) {
    match border {
        "double" => (LineStyle::Double, 2.0),
        "thick" => (LineStyle::Solid, 4.0),
        "dashed" => (LineStyle::Dashed, 2.0),
        "dotted" => (LineStyle::Dotted, 2.0),
        _ => (LineStyle::Solid, 2.0),
    }
}

/// The area inside a border already drawn in `b`, found from its ink:
/// `bw` dots across at each side, `band` dots down at the top and bottom.
/// Measured rather than worked out, so a fill lines up with the border
/// whether it's box-drawing characters or a drawn line, of any style.
pub fn inside_border(b: &Bitmap, bw: usize, band: usize) -> (usize, usize, usize, usize) {
    let (w, h) = (b.w, b.h);
    let rows = h / 3..(2 * h / 3).max(h / 3 + 1);
    let cols = bw..(2 * bw).min(w);
    let left = rows
        .clone()
        .filter_map(|y| (0..bw).rev().find(|&x| b.get(x, y)))
        .max()
        .map_or(0, |x| x + 1);
    let right = rows
        .filter_map(|y| (w.saturating_sub(bw)..w).find(|&x| b.get(x, y)))
        .min()
        .unwrap_or(w);
    let top = cols
        .clone()
        .filter_map(|x| (0..band.min(h)).rev().find(|&y| b.get(x, y)))
        .max()
        .map_or(0, |y| y + 1);
    let bottom = cols
        .filter_map(|x| (h.saturating_sub(band)..h).find(|&y| b.get(x, y)))
        .min()
        .unwrap_or(h);
    (
        left,
        top,
        right.saturating_sub(left),
        bottom.saturating_sub(top),
    )
}

/// Fill a (rounded) rectangle with a pattern, keeping a white halo round
/// ink. `Black` inverts.
pub fn fill_area(b: &mut Bitmap, x: usize, y: usize, w: usize, h: usize, r: usize, fill: Fill) {
    let orig = b.clone();
    let inside = |px: usize, py: usize| -> bool {
        if px < x || py < y || px >= x + w || py >= y + h {
            return false;
        }
        if r == 0 {
            return true;
        }
        let cx = (px as i64).clamp((x + r) as i64, (x + w - r) as i64 - 1);
        let cy = (py as i64).clamp((y + r) as i64, (y + h - r) as i64 - 1);
        let (dx, dy) = (px as i64 - cx, py as i64 - cy);
        dx * dx + dy * dy <= (r * r) as i64
    };
    for py in y..(y + h).min(b.h) {
        for px in x..(x + w).min(b.w) {
            if !inside(px, py) {
                continue;
            }
            if fill == Fill::Black {
                b.set(px as i64, py as i64, !orig.get(px, py));
                continue;
            }
            if orig.get(px, py) || !fill.at(px, py) {
                continue;
            }
            if !near_ink(&orig, px, py, 2) {
                b.ink(px as i64, py as i64);
            }
        }
    }
}

/// Is there ink within `r` dots of (x, y)?
fn near_ink(b: &Bitmap, x: usize, y: usize, r: i64) -> bool {
    (-r..=r).any(|dy| {
        (-r..=r).any(|dx| {
            let (a, c) = (x as i64 + dx, y as i64 + dy);
            a >= 0 && c >= 0 && b.get(a as usize, c as usize)
        })
    })
}

/// Draw pieces one under another, `width` dots wide, as [`stacked`] does.
pub fn stack(pieces: &[Piece], width: usize, cx: &mut Cx) -> Bitmap {
    stack_top(pieces, width, cx).0
}

/// [`stack`], with lines of text `pitch` dots apart at `1x` rather than the
/// printer's pitch: inside a border, as a native box's lines are.
pub fn stack_at(pieces: &[Piece], width: usize, pitch: usize, cx: &mut Cx) -> Bitmap {
    if pitch == cx.printer().line_pitch_dots {
        return stack(pieces, width, cx);
    }
    warn_left_out(pieces, cx);
    let p = Printer {
        line_pitch_dots: pitch,
        ..cx.printer().clone()
    };
    stacked(pieces, width, &p).0
}

/// Draw pieces one under another, `width` dots wide, as [`stacked`] does,
/// with how far the first line grew above its box.
pub fn stack_top(pieces: &[Piece], width: usize, cx: &mut Cx) -> (Bitmap, usize) {
    warn_left_out(pieces, cx);
    stacked(pieces, width, cx.printer())
}

/// Warn of the cuts and raw bytes a picture leaves out.
fn warn_left_out(pieces: &[Piece], cx: &mut Cx) {
    for piece in pieces {
        if let Piece::Cut { at, .. } | Piece::Raw(_, at) = piece {
            cx.diag(
                Diag::warning(
                    diag::MISPLACED,
                    at.clone(),
                    "a cut or raw bytes inside something drawn as a picture is ignored",
                )
                .help("put it after the block"),
            );
        }
    }
}

/// Draw pieces one under another, `width` dots wide, with how far the
/// first line grew above its box. As when printed, a line grows to fit
/// ink that reaches past its box, and a spaced line's ink goes over the
/// line drawn next to it instead, when there is one. Cuts and raw bytes
/// are left out.
pub fn stacked(pieces: &[Piece], width: usize, p: &Printer) -> (Bitmap, usize) {
    // Each row, and the drawn line it is, if it's one, and whether it's spaced.
    let mut rows: Vec<(Bitmap, Option<(Inked, bool)>)> = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Line(l) => rows.push((
                Bitmap::new(0, 0),
                Some((
                    draw_line(&TextLine { width, ..l.clone() }, width, p),
                    l.spacing.is_some(),
                )),
            )),
            Piece::Pic { bmp, align, .. } => rows.push((place(bmp, *align, width), None)),
            Piece::Native(n) => rows.push((place(&n.fallback, n.align, width), None)),
            Piece::Feed(d) => rows.push((Bitmap::new(width, *d), None)),
            Piece::Cut { .. } | Piece::Raw(..) => {}
        }
    }
    let line = |i: Option<usize>| i.and_then(|i| rows.get(i)).is_some_and(|r| r.1.is_some());
    let mut first_up = 0;
    let grown: Vec<Option<Bitmap>> = (0..rows.len())
        .map(|i| {
            let (d, spaced) = rows[i].1.as_ref()?;
            let up = if *spaced && line(i.checked_sub(1)) {
                0
            } else {
                d.reach.0
            };
            let down = if *spaced && line(Some(i + 1)) {
                0
            } else {
                d.reach.1
            };
            if i == 0 {
                first_up = up;
            }
            Some(d.grown(up, down))
        })
        .collect();
    for (r, g) in rows.iter_mut().zip(grown) {
        if let Some(g) = g {
            r.0 = g;
        }
    }
    for i in 1..rows.len() {
        let (head, tail) = rows.split_at_mut(i);
        if let ((prev, Some((up, up_spaced))), (next, Some((down, down_spaced)))) =
            (&mut head[i - 1], &mut tail[0])
        {
            if *up_spaced {
                up.spill_down(next);
            }
            if *down_spaced {
                down.spill_up(prev);
            }
        }
    }
    let h: usize = rows.iter().map(|r| r.0.h).sum();
    let mut b = Bitmap::new(width, h);
    let mut y = 0;
    for (r, _) in rows {
        b.blit(&r, 0, y as i64);
        y += r.h;
    }
    (b, first_up)
}

/// Draw `items` onto `bmp`: each call is drawn by its feature, if it's one
/// that draws. Used by canvases and layers.
pub fn draw_items(items: &[Item], bmp: &mut Bitmap, cx: &mut Cx) {
    for i in items {
        match i {
            Item::Call(c) => match cx.env.registry.get(c.name).and_then(|f| f.drawer()) {
                Some(draw) => cx.at_tag(&c.span, |cx| draw(c, bmp, cx)),
                None => {
                    let names = drawable(cx)
                        .iter()
                        .map(|n| format!("`{n}`"))
                        .collect::<Vec<_>>()
                        .join(" or ");
                    let msg = format!("only {names} goes inside a canvas, not `{}`", c.name);
                    cx.diag(Diag::error(diag::MISPLACED, c.span.clone(), msg))
                }
            },
            Item::Seal(inner) => draw_items(inner, bmp, cx),
            Item::Text(t, sp) if !t.trim().is_empty() => {
                let names = drawable(cx)
                    .iter()
                    .map(|n| format!("`{{{n} …}}`"))
                    .collect::<Vec<_>>()
                    .join(" or ");
                let msg = format!("text in a canvas is ignored: draw it with {names}");
                cx.diag(Diag::warning(diag::MISPLACED, sp.clone(), msg))
            }
            _ => {}
        }
    }
}

/// The tags that can be drawn, for messages.
fn drawable(cx: &Cx) -> Vec<&'static str> {
    cx.env
        .registry
        .all()
        .iter()
        .filter(|f| f.drawer().is_some())
        .map(|f| f.name())
        .collect()
}

/// Split a block's children into its content and its layers, in order.
pub fn split_layers<'c>(children: &'c [Item], cx: &mut Cx) -> (Vec<Item>, Vec<(Layer, &'c Call)>) {
    let (mut rest, mut layers) = (Vec::new(), Vec::new());
    for i in children {
        match i {
            Item::Call(c) => match cx.env.registry.get(c.name).and_then(|f| f.layer()) {
                // A layer that draws nothing is left out, so it doesn't make the block drawn.
                Some(_) if !draws_any(&c.children) => {
                    if !cx.measuring {
                        cx.diag(
                            Diag::warning(
                                diag::DOES_NOTHING,
                                c.span.clone(),
                                format!("this `{}` layer draws nothing: it's left out", c.name),
                            )
                            .help("put `{draw …}` items in it, or remove it"),
                        );
                    }
                }
                Some(l) => layers.push((l, &**c)),
                None => rest.push(i.clone()),
            },
            // A layer from a macro (`{stamp}`) is the block's too.
            Item::Seal(inner) => {
                let (r, l) = split_layers(inner, cx);
                rest.push(Item::Seal(r));
                layers.extend(l);
            }
            other => rest.push(other.clone()),
        }
    }
    (rest, layers)
}

/// Draw the layers onto `bmp`, which holds the finished block: everything
/// behind first, then everything in front.
pub fn apply_layers(bmp: &mut Bitmap, layers: &[(Layer, &Call)], cx: &mut Cx) {
    let was = cx.in_canvas;
    cx.in_canvas = true;
    let behind = layers.iter().filter(|(l, _)| *l == Layer::Behind);
    let front = layers.iter().filter(|(l, _)| *l == Layer::Front);
    for (which, call) in behind.chain(front) {
        if *which == Layer::Front {
            // Straight onto the block, as in a canvas, so `fill=paper` and
            // `bg=paper` clear what they cover.
            draw_items(&call.children, bmp, cx);
            continue;
        }
        let mut layer = Bitmap::new(bmp.w, bmp.h);
        draw_items(&call.children, &mut layer, cx);
        // Behind: keep the block's own ink readable, dropping layer dots
        // touching it.
        let orig = bmp.clone();
        for y in 0..layer.h {
            for x in 0..layer.w {
                if layer.get(x, y) && !near_ink(&orig, x, y, 1) {
                    bmp.ink(x as i64, y as i64);
                }
            }
        }
    }
    cx.in_canvas = was;
}

/// Is there anything to draw: a call, in the items or a macro's body?
fn draws_any(items: &[Item]) -> bool {
    items.iter().any(|i| match i {
        Item::Call(_) => true,
        Item::Seal(inner) => draws_any(inner),
        _ => false,
    })
}
