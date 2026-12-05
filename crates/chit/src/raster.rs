//! One-bit bitmaps and the drawing primitives that canvases, boxes, icons
//! and raster text are built from.

use crate::font::Font;

/// A 1-bit image. `true` is ink.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub w: usize,
    pub h: usize,
    px: Vec<bool>,
}

/// A box in dots: its top-left corner, its width and its height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// An ellipse in dots: its centre, and its radii across and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ellipse {
    pub cx: f64,
    pub cy: f64,
    pub rx: f64,
    pub ry: f64,
}

/// A circle in dots: its centre and its radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
}

/// The part of a turn an arc covers: from angle `from` to `to`, in degrees,
/// 0 = east, clockwise (y down).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sweep {
    pub from: f64,
    pub to: f64,
}

/// Dash patterns for lines and outlines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineStyle {
    Solid,
    Dashed,
    Dotted,
    Double,
    Thick,
    Wavy,
    Zigzag,
}

impl LineStyle {
    pub const NAMES: &'static [&'static str] = &[
        "solid", "dashed", "dotted", "double", "thick", "wavy", "zigzag",
    ];
    pub fn parse(s: &str) -> Option<LineStyle> {
        Some(match s {
            "solid" | "single" => LineStyle::Solid,
            "dashed" => LineStyle::Dashed,
            "dotted" => LineStyle::Dotted,
            "double" => LineStyle::Double,
            "thick" => LineStyle::Thick,
            "wavy" => LineStyle::Wavy,
            "zigzag" => LineStyle::Zigzag,
            _ => return None,
        })
    }
}

/// Dither patterns that stand in for grey on 1-bit paper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    None,
    Dots,
    Hatch,
    Crosshatch,
    Grey25,
    Grey50,
    Grey75,
    Black,
    /// Bare paper: clears what's under the shape, so a later shape covers
    /// earlier ones.
    Paper,
}

impl Fill {
    pub const NAMES: &'static [&'static str] = &[
        "none",
        "dots",
        "hatch",
        "crosshatch",
        "grey25",
        "grey50",
        "grey75",
        "black",
        "paper",
    ];
    pub fn parse(s: &str) -> Option<Fill> {
        Some(match s {
            "none" => Fill::None,
            "dots" => Fill::Dots,
            "hatch" => Fill::Hatch,
            "crosshatch" => Fill::Crosshatch,
            "grey25" | "gray25" => Fill::Grey25,
            "grey50" | "gray50" => Fill::Grey50,
            "grey75" | "gray75" => Fill::Grey75,
            "black" => Fill::Black,
            "paper" => Fill::Paper,
            _ => return None,
        })
    }
    /// Is the pattern inked at (x, y)? Patterns are anchored to the page,
    /// so neighbouring fills line up.
    pub fn at(self, x: usize, y: usize) -> bool {
        let (x, y) = (x as i64, y as i64);
        match self {
            Fill::None | Fill::Paper => false,
            Fill::Black => true,
            Fill::Dots => x % 4 == 0 && y % 4 == 0,
            Fill::Hatch => (x + y) % 6 == 0,
            Fill::Crosshatch => (x + y) % 6 == 0 || (x - y).rem_euclid(6) == 0,
            Fill::Grey25 => x % 2 == 0 && y % 2 == 0,
            Fill::Grey50 => (x + y) % 2 == 0,
            Fill::Grey75 => !(x % 2 == 1 && y % 2 == 1),
        }
    }
}

/// Text decoration for raster text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextLook {
    pub bold: bool,
    pub underline: u8,
    pub italic: bool,
    pub strike: bool,
    pub inverse: bool,
}

impl TextLook {
    /// The band an underline covers, as (first row, rows), under letters
    /// whose baseline is row `base`, at `sh` rows a dot: one line, as the
    /// printer's `ESC -` prints it, 1 dot thick (`single`) or 2 (`double`),
    /// its foot 2 dots under the baseline, so a double grows up from where
    /// a single sits.
    pub fn underline_band(&self, base: i64, sh: i64) -> Option<(i64, i64)> {
        let dots = i64::from(self.underline.min(2));
        (dots > 0).then(|| (base + sh * (3 - dots), sh * dots))
    }
}

impl Bitmap {
    pub fn new(w: usize, h: usize) -> Bitmap {
        Bitmap {
            w,
            h,
            px: vec![false; w * h],
        }
    }

    pub fn get(&self, x: usize, y: usize) -> bool {
        x < self.w && y < self.h && self.px[y * self.w + x]
    }

    pub(crate) fn set(&mut self, x: i64, y: i64, v: bool) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            let i = y as usize * self.w + x as usize;
            self.px[i] = v;
        }
    }

    pub(crate) fn ink(&mut self, x: i64, y: i64) {
        self.set(x, y, true);
    }

    /// Fill one dot of a shape: ink where the pattern has it, or clear it
    /// for `Fill::Paper`.
    fn paint(&mut self, x: i64, y: i64, fill: Fill) {
        if fill == Fill::Paper {
            self.set(x, y, false);
        } else if fill.at(x.max(0) as usize, y.max(0) as usize) {
            self.ink(x, y);
        }
    }

    pub fn is_blank(&self) -> bool {
        !self.px.iter().any(|&p| p)
    }

    pub(crate) fn fill_rect(&mut self, x: i64, y: i64, w: i64, h: i64, v: bool) {
        for yy in y.max(0)..(y + h).min(self.h as i64) {
            for xx in x.max(0)..(x + w).min(self.w as i64) {
                self.set(xx, yy, v);
            }
        }
    }

    /// Put `src` over this bitmap at (x, y), paper and ink alike.
    pub(crate) fn paste(&mut self, src: &Bitmap, x: usize, y: usize) {
        for sy in 0..src.h {
            for sx in 0..src.w {
                self.set((x + sx) as i64, (y + sy) as i64, src.get(sx, sy));
            }
        }
    }

    /// Copy `src` onto this bitmap at (x, y), OR-ing ink.
    pub(crate) fn blit(&mut self, src: &Bitmap, x: i64, y: i64) {
        for sy in 0..src.h {
            for sx in 0..src.w {
                if src.get(sx, sy) {
                    self.ink(x + sx as i64, y + sy as i64);
                }
            }
        }
    }

    /// A pen of `stroke` dots, centred on (x, y).
    fn dab(&mut self, x: f64, y: f64, stroke: f64) {
        let r = (stroke / 2.0).max(0.5);
        // Only the dots on the bitmap: a pen may be far wider than it.
        let (x0, x1) = ((x - r).floor() as i64, (x + r).ceil() as i64);
        let (y0, y1) = ((y - r).floor() as i64, (y + r).ceil() as i64);
        let (x0, x1) = (x0.max(0), x1.min(self.w as i64 - 1));
        let (y0, y1) = (y0.max(0), y1.min(self.h as i64 - 1));
        for yy in y0..=y1 {
            for xx in x0..=x1 {
                let (dx, dy) = (xx as f64 + 0.5 - x, yy as f64 + 0.5 - y);
                if stroke <= 1.5 {
                    if dx.abs() <= 0.5 && dy.abs() <= 0.5 {
                        self.ink(xx, yy);
                    }
                } else if dx * dx + dy * dy <= r * r {
                    self.ink(xx, yy);
                }
            }
        }
    }

    /// A straight line in any style. Coordinates are dot centres.
    pub(crate) fn line(
        &mut self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        style: LineStyle,
        stroke: f64,
    ) {
        let (dx, dy) = (x2 - x1, y2 - y1);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.01 {
            self.dab(x1, y1, stroke);
            return;
        }
        let (ux, uy) = (dx / len, dy / len);
        let (nx, ny) = (-uy, ux);
        let steps = (len * 2.0).ceil() as usize;
        let stroke = if style == LineStyle::Thick {
            stroke.max(4.0)
        } else {
            stroke
        };
        // Only the steps that can mark the bitmap, at the same places.
        let Some((t0, t1)) = self.visible((x1, y1), (ux, uy), len, reach(stroke)) else {
            return;
        };
        let first = (t0 / len * steps as f64).floor().max(0.0) as usize;
        let last = ((t1 / len * steps as f64).ceil() as usize).min(steps);
        for i in first..=last {
            let t = len * i as f64 / steps as f64;
            let (px, py) = (x1 + ux * t, y1 + uy * t);
            match style {
                LineStyle::Solid | LineStyle::Thick => self.dab(px, py, stroke),
                LineStyle::Dashed => {
                    if (t / (stroke * 3.0 + 6.0)) as i64 % 2 == 0 {
                        self.dab(px, py, stroke);
                    }
                }
                LineStyle::Dotted => {
                    let period = stroke * 2.0 + 2.0;
                    if t % period < stroke.max(1.0) {
                        self.dab(px, py, stroke);
                    }
                }
                LineStyle::Double => {
                    let off = stroke + 1.0;
                    self.dab(px + nx * off, py + ny * off, stroke.min(2.0));
                    self.dab(px - nx * off, py - ny * off, stroke.min(2.0));
                }
                LineStyle::Wavy => {
                    let a = 3.0 * (t / 12.0 * std::f64::consts::TAU).sin();
                    self.dab(px + nx * a, py + ny * a, stroke);
                }
                LineStyle::Zigzag => {
                    let ph = (t / 6.0) % 2.0;
                    let a = 3.0
                        * if ph < 1.0 {
                            ph * 2.0 - 1.0
                        } else {
                            3.0 - ph * 2.0
                        };
                    self.dab(px + nx * a, py + ny * a, stroke);
                }
            }
        }
    }

    /// The outline of `area`, with optional rounded corners of radius `r`.
    pub(crate) fn rect(&mut self, area: Rect, r: f64, style: LineStyle, stroke: f64, fill: Fill) {
        let Rect { x, y, w, h } = area;
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        self.fill_rect_round(x, y, w, h, r, fill);
        if style == LineStyle::Double {
            // Two whole outlines, one each side of the centre line, so each
            // pair of lines meets at its own corner (╔ ╗ ╚ ╝), rather than
            // four doubled sides crossing at the corners.
            let s = stroke / 2.0;
            let off = stroke + 1.0;
            let thin = stroke.min(2.0);
            let (cx, cy, cw, ch) = (x + s, y + s, w - stroke, h - stroke);
            for d in [off, -off] {
                let (ox, oy, ow, oh) = (
                    cx - d - thin / 2.0,
                    cy - d - thin / 2.0,
                    cw + 2.0 * d + thin,
                    ch + 2.0 * d + thin,
                );
                if ow > thin && oh > thin {
                    let rr = if r > 0.0 { (r + d).max(0.0) } else { 0.0 };
                    let outline = Rect {
                        x: ox,
                        y: oy,
                        w: ow,
                        h: oh,
                    };
                    self.rect(outline, rr, LineStyle::Solid, thin, Fill::None);
                }
            }
            return;
        }
        let s = stroke / 2.0;
        let (l, t, rr, b) = (x + s, y + s, x + w - s, y + h - s);
        self.line(l + r, t, rr - r, t, style, stroke);
        self.line(l + r, b, rr - r, b, style, stroke);
        self.line(l, t + r, l, b - r, style, stroke);
        self.line(rr, t + r, rr, b - r, style, stroke);
        if r > 0.0 {
            let rs = (r - s).max(0.0);
            let corner = |cx, cy| Ellipse {
                cx,
                cy,
                rx: rs,
                ry: rs,
            };
            let quarter = |from| Sweep {
                from,
                to: from + 90.0,
            };
            self.arc(corner(l + r, t + r), quarter(180.0), stroke);
            self.arc(corner(rr - r, t + r), quarter(270.0), stroke);
            self.arc(corner(rr - r, b - r), quarter(0.0), stroke);
            self.arc(corner(l + r, b - r), quarter(90.0), stroke);
        }
    }

    /// The inside of a rectangle with corners of radius `r`, in `fill`.
    pub(crate) fn fill_rect_round(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, fill: Fill) {
        if fill == Fill::None {
            return;
        }
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        let (ys, xs) = (
            (y.floor() as i64).max(0)..((y + h).ceil() as i64).min(self.h as i64),
            (x.floor() as i64).max(0)..((x + w).ceil() as i64).min(self.w as i64),
        );
        for yy in ys {
            for xx in xs.clone() {
                let (cx, cy) = (xx as f64 + 0.5, yy as f64 + 0.5);
                if in_round_rect(cx, cy, x, y, w, h, r) {
                    self.paint(xx, yy, fill);
                }
            }
        }
    }

    /// How far a double line's outer outline reaches past the outside of a
    /// single line of the same stroke: [`Bitmap::rect`] and
    /// [`Bitmap::ellipse`] draw the pair either side of the single line's
    /// centre. A shape that must stay inside its bounds is drawn that much
    /// smaller.
    pub(crate) fn double_overhang(stroke: f64) -> f64 {
        let (off, thin) = (stroke + 1.0, stroke.min(2.0));
        off + thin / 2.0 - stroke / 2.0
    }

    /// The part `part` of the outline of `e`.
    pub(crate) fn arc(&mut self, e: Ellipse, part: Sweep, stroke: f64) {
        let Ellipse { cx, cy, rx, ry } = e;
        let (from, to) = sweep(part.from, part.to);
        let steps = ((to - from) / 360.0 * (rx.max(ry) * 8.0).max(16.0)).ceil() as usize;
        let near = reach(stroke);
        for i in 0..=steps {
            let a = (from + (to - from) * i as f64 / steps.max(1) as f64).to_radians();
            let (x, y) = (cx + rx * a.cos(), cy + ry * a.sin());
            if self.near(x, y, near) {
                self.dab(x, y, stroke);
            }
        }
    }

    /// The part `part` of circle `c` (its radius to the outside of the
    /// line), in any style, the pattern running on round it.
    pub(crate) fn arc_styled(&mut self, c: Circle, part: Sweep, style: LineStyle, stroke: f64) {
        let (Circle { cx, cy, r }, Sweep { from, to }) = (c, part);
        let stroke = if style == LineStyle::Thick {
            stroke.max(4.0)
        } else {
            stroke
        };
        let rc = r - stroke / 2.0;
        if matches!(style, LineStyle::Solid | LineStyle::Thick) {
            let e = Ellipse {
                cx,
                cy,
                rx: rc,
                ry: rc,
            };
            self.arc(e, part, stroke);
            return;
        }
        let (from, to) = sweep(from, to);
        let n = ((to - from) / 360.0 * (rc * 3.0).max(24.0)).ceil().max(2.0) as usize;
        let pts: Vec<(f64, f64)> = (0..=n)
            .map(|i| {
                let a = (from + (to - from) * i as f64 / n as f64).to_radians();
                (cx + rc * a.cos(), cy + rc * a.sin())
            })
            .collect();
        self.stroke_open(&pts, style, stroke);
    }

    /// An ellipse centred at `(cx, cy)` with radii `rx` and `ry`.
    pub(crate) fn ellipse(&mut self, e: Ellipse, style: LineStyle, stroke: f64, fill: Fill) {
        let Ellipse { cx, cy, rx, ry } = e;
        self.fill_ellipse(cx, cy, rx, ry, fill);
        if style == LineStyle::Solid || style == LineStyle::Thick {
            let st = if style == LineStyle::Thick {
                stroke.max(4.0)
            } else {
                stroke
            };
            let inside = Ellipse {
                rx: rx - st / 2.0,
                ry: ry - st / 2.0,
                ..e
            };
            let whole = Sweep {
                from: 0.0,
                to: 360.0,
            };
            self.arc(inside, whole, st);
        } else {
            // Other styles: round short segments, with the pattern running
            // on unbroken from one to the next (a dash or a wave is longer
            // than a segment).
            let n = ((rx + ry) * 1.5).max(24.0) as usize;
            let pts: Vec<(f64, f64)> = (0..=n)
                .map(|i| {
                    let a = i as f64 / n as f64 * std::f64::consts::TAU;
                    (
                        cx + (rx - stroke / 2.0) * a.cos(),
                        cy + (ry - stroke / 2.0) * a.sin(),
                    )
                })
                .collect();
            if style == LineStyle::Double {
                for w in pts.windows(2) {
                    self.line(w[0].0, w[0].1, w[1].0, w[1].1, style, stroke);
                }
            } else {
                self.stroke_open(&pts, style, stroke);
            }
        }
    }

    /// The inside of an ellipse, in `fill`.
    pub(crate) fn fill_ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, fill: Fill) {
        if fill == Fill::None {
            return;
        }
        let ys =
            ((cy - ry).floor() as i64).max(0)..=((cy + ry).ceil() as i64).min(self.h as i64 - 1);
        let xs =
            ((cx - rx).floor() as i64).max(0)..=((cx + rx).ceil() as i64).min(self.w as i64 - 1);
        for yy in ys {
            for xx in xs.clone() {
                let (dx, dy) = (
                    (xx as f64 + 0.5 - cx) / rx.max(0.5),
                    (yy as f64 + 0.5 - cy) / ry.max(0.5),
                );
                if dx * dx + dy * dy <= 1.0 {
                    self.paint(xx, yy, fill);
                }
            }
        }
    }

    pub(crate) fn polygon(
        &mut self,
        pts: &[(f64, f64)],
        style: LineStyle,
        stroke: f64,
        fill: Fill,
    ) {
        if pts.len() < 2 {
            return;
        }
        if fill != Fill::None {
            self.fill_polygon(pts, fill);
        }
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            self.line(a.0, a.1, b.0, b.1, style, stroke);
        }
    }

    /// Fill the inside of a polygon, without an outline. Dots whose centres
    /// fall inside are painted, so a corner comes to a sharp point.
    pub(crate) fn fill_polygon(&mut self, pts: &[(f64, f64)], fill: Fill) {
        if pts.len() >= 3 {
            let ymin = pts.iter().map(|p| p.1).fold(f64::MAX, f64::min).floor() as i64;
            let ymax = pts.iter().map(|p| p.1).fold(f64::MIN, f64::max).ceil() as i64;
            let (ymin, ymax) = (ymin.max(0), ymax.min(self.h as i64 - 1));
            for yy in ymin..=ymax {
                let sy = yy as f64 + 0.5;
                let mut xs = Vec::new();
                for i in 0..pts.len() {
                    let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                    if (a.1 <= sy && b.1 > sy) || (b.1 <= sy && a.1 > sy) {
                        xs.push(a.0 + (sy - a.1) / (b.1 - a.1) * (b.0 - a.0));
                    }
                }
                xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
                for pair in xs.chunks(2) {
                    if let [x0, x1] = pair {
                        let xs = (x0.round() as i64).max(0)..(x1.round() as i64).min(self.w as i64);
                        for xx in xs {
                            self.paint(xx, yy, fill);
                        }
                    }
                }
            }
        }
    }

    /// An open line through `pts`, in any style, with optional arrowheads.
    /// The pen is round, so corners join cleanly at any stroke. Wavy and
    /// zigzag lines come back to the centre at the ends and at sharp
    /// corners, so the corners stay points.
    pub(crate) fn path(
        &mut self,
        pts: &[(f64, f64)],
        style: LineStyle,
        stroke: f64,
        arrows: Arrows,
    ) {
        let stroke = if style == LineStyle::Thick {
            stroke.max(4.0)
        } else {
            stroke
        };
        // An odd stroke is centred on a dot, not between two, so it comes
        // out the same width all along.
        let nudge = if stroke.round() as i64 % 2 == 1 {
            0.5
        } else {
            0.0
        };
        let pts: Vec<(f64, f64)> = dedupe(pts)
            .into_iter()
            .map(|(x, y)| (x + nudge, y + nudge))
            .collect();
        if pts.len() < 2 {
            if let Some(p) = pts.first() {
                self.dab(p.0, p.1, stroke);
            }
            return;
        }
        let total = path_length(&pts);
        let heads = arrows.start as u8 + arrows.end as u8;
        let head = if heads == 0 {
            0.0
        } else {
            arrows.min_len.max(stroke * 7.0).min(total / heads as f64)
        };
        let s0 = if arrows.start { head } else { 0.0 };
        let s1 = if arrows.end { total - head } else { total };
        if s1 - s0 > 0.01 {
            self.stroke_open(&sub_path(&pts, s0, s1), style, stroke);
        }
        if arrows.start {
            self.arrowhead(pts[0], point_at(&pts, s0), head);
        }
        if arrows.end {
            self.arrowhead(pts[pts.len() - 1], point_at(&pts, s1), head);
        }
    }

    /// A filled triangular head with its tip at `tip` and the middle of its
    /// base at `base`.
    fn arrowhead(&mut self, tip: (f64, f64), base: (f64, f64), len: f64) {
        let (dx, dy) = (tip.0 - base.0, tip.1 - base.1);
        let d = (dx * dx + dy * dy).sqrt();
        if d < 0.01 {
            return;
        }
        let (nx, ny) = (-dy / d, dx / d);
        let hw = len * 0.4;
        self.fill_polygon(
            &[
                tip,
                (base.0 + nx * hw, base.1 + ny * hw),
                (base.0 - nx * hw, base.1 - ny * hw),
            ],
            Fill::Black,
        );
    }

    /// Stroke an open polyline with the style's pattern running on
    /// unbroken round the corners.
    fn stroke_open(&mut self, pts: &[(f64, f64)], style: LineStyle, stroke: f64) {
        if pts.len() < 2 {
            return;
        }
        if style == LineStyle::Double {
            let off = stroke + 1.0;
            for side in [1.0, -1.0] {
                self.stroke_open(
                    &offset_path(pts, off * side),
                    LineStyle::Solid,
                    stroke.min(2.0),
                );
            }
            return;
        }
        let mut cum = vec![0.0];
        for w in pts.windows(2) {
            cum.push(cum[cum.len() - 1] + dist(w[0], w[1]));
        }
        let total = cum[cum.len() - 1];
        // Where a wavy or zigzag line comes back to the centre.
        let mut calm = vec![0.0, total];
        for i in 1..pts.len() - 1 {
            let (a, b, c) = (pts[i - 1], pts[i], pts[i + 1]);
            let (ux, uy) = ((b.0 - a.0) / dist(a, b), (b.1 - a.1) / dist(a, b));
            let (vx, vy) = ((c.0 - b.0) / dist(b, c), (c.1 - b.1) / dist(b, c));
            if ux * vx + uy * vy < 20f64.to_radians().cos() {
                calm.push(cum[i]);
            }
        }
        for (i, w) in pts.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            let seg = cum[i + 1] - cum[i];
            let (ux, uy) = ((b.0 - a.0) / seg, (b.1 - a.1) / seg);
            let (nx, ny) = (-uy, ux);
            let steps = (seg * 2.0).ceil().max(1.0) as usize;
            // Only the steps that can mark the bitmap, at the same places.
            let Some((s0, s1)) = self.visible(a, (ux, uy), seg, reach(stroke)) else {
                continue;
            };
            let first = ((s0 / seg * steps as f64).floor() as usize).max(usize::from(i > 0));
            let last = ((s1 / seg * steps as f64).ceil() as usize).min(steps);
            for k in first..=last {
                let local = seg * k as f64 / steps as f64;
                let t = cum[i] + local;
                let (px, py) = (a.0 + ux * local, a.1 + uy * local);
                let fade =
                    || (calm.iter().map(|c| (t - c).abs()).fold(f64::MAX, f64::min) / 6.0).min(1.0);
                match style {
                    LineStyle::Solid | LineStyle::Thick | LineStyle::Double => {
                        self.dab(px, py, stroke)
                    }
                    LineStyle::Dashed => {
                        if (t / (stroke * 3.0 + 6.0)) as i64 % 2 == 0 {
                            self.dab(px, py, stroke);
                        }
                    }
                    LineStyle::Dotted => {
                        if t % (stroke * 2.0 + 2.0) < stroke.max(1.0) {
                            self.dab(px, py, stroke);
                        }
                    }
                    LineStyle::Wavy => {
                        let a = 3.0 * fade() * (t / 12.0 * std::f64::consts::TAU).sin();
                        self.dab(px + nx * a, py + ny * a, stroke);
                    }
                    LineStyle::Zigzag => {
                        let ph = (t / 6.0) % 2.0;
                        let a = 3.0
                            * fade()
                            * if ph < 1.0 {
                                ph * 2.0 - 1.0
                            } else {
                                3.0 - ph * 2.0
                            };
                        self.dab(px + nx * a, py + ny * a, stroke);
                    }
                }
            }
        }
    }

    /// Whether a pen at (x, y) can reach the bitmap, `near` dots round it.
    fn near(&self, x: f64, y: f64, near: f64) -> bool {
        x >= -near && y >= -near && x <= self.w as f64 + near && y <= self.h as f64 + near
    }

    /// The part of a line from `start` along unit vector `u` for `len`
    /// that comes within `near` dots of the bitmap, as distances along it
    /// (Liang-Barsky clipping), or `None` if none does.
    fn visible(&self, start: (f64, f64), u: (f64, f64), len: f64, near: f64) -> Option<(f64, f64)> {
        let (mut t0, mut t1) = (0.0f64, len);
        let edges = [
            (-u.0, start.0 + near),
            (u.0, self.w as f64 + near - start.0),
            (-u.1, start.1 + near),
            (u.1, self.h as f64 + near - start.1),
        ];
        for (p, q) in edges {
            if p.abs() < 1e-12 {
                if q < 0.0 {
                    return None;
                }
            } else if p < 0.0 {
                t0 = t0.max(q / p);
            } else {
                t1 = t1.min(q / p);
            }
        }
        (t0 <= t1).then_some((t0, t1))
    }

    /// Draw one character cell. `scale` = (width, height) multipliers.
    pub(crate) fn draw_char(
        &mut self,
        font: &Font,
        c: char,
        x: i64,
        y: i64,
        scale: (usize, usize),
        look: TextLook,
    ) {
        let (sw, sh) = scale;
        let cw = font.cell_w * sw;
        let ch = font.cell_h * sh;
        let mut cell = Bitmap::new(cw + 1, ch);
        for gy in 0..font.cell_h {
            for gx in 0..font.cell_w {
                if font.dot(c, gx, gy) {
                    let shear = if look.italic {
                        ((font.cell_h - gy) as i64 * sh as i64) / 5 - 2
                    } else {
                        0
                    };
                    for yy in 0..sh {
                        for xx in 0..sw {
                            let px = (gx * sw + xx) as i64 + shear;
                            let py = (gy * sh + yy) as i64;
                            cell.ink(px, py);
                            if look.bold {
                                cell.ink(px + 1, py);
                            }
                        }
                    }
                }
            }
        }
        let base = (font.ascent * sh) as i64;
        if let Some((uy, uh)) = look.underline_band(base, sh as i64) {
            cell.fill_rect(0, uy, cw as i64, uh, true);
        }
        if look.strike {
            let sy = base - (font.ascent * sh) as i64 * 2 / 5;
            cell.fill_rect(0, sy, cw as i64, sh.max(2) as i64, true);
        }
        if look.inverse {
            for yy in 0..ch {
                for xx in 0..cw {
                    let v = cell.get(xx, yy);
                    cell.set(xx as i64, yy as i64, !v);
                }
            }
            // The bold spill column stays as drawn.
        }
        self.blit(&cell, x, y);
    }

    /// Rotate by a right angle, clockwise.
    pub(crate) fn rotated(&self, degrees: u32) -> Bitmap {
        match degrees % 360 {
            90 => {
                let mut o = Bitmap::new(self.h, self.w);
                for y in 0..self.h {
                    for x in 0..self.w {
                        if self.get(x, y) {
                            o.ink((self.h - 1 - y) as i64, x as i64);
                        }
                    }
                }
                o
            }
            180 => {
                let mut o = Bitmap::new(self.w, self.h);
                for y in 0..self.h {
                    for x in 0..self.w {
                        if self.get(x, y) {
                            o.ink((self.w - 1 - x) as i64, (self.h - 1 - y) as i64);
                        }
                    }
                }
                o
            }
            270 => {
                let mut o = Bitmap::new(self.h, self.w);
                for y in 0..self.h {
                    for x in 0..self.w {
                        if self.get(x, y) {
                            o.ink(y as i64, (self.w - 1 - x) as i64);
                        }
                    }
                }
                o
            }
            _ => self.clone(),
        }
    }

    /// Scale by whole-number factors, keeping dots crisp.
    pub(crate) fn scaled(&self, sx: usize, sy: usize) -> Bitmap {
        let mut o = Bitmap::new(self.w * sx, self.h * sy);
        for y in 0..o.h {
            for x in 0..o.w {
                if self.get(x / sx, y / sy) {
                    o.ink(x as i64, y as i64);
                }
            }
        }
        o
    }

    /// Rows packed 8 dots per byte, leftmost dot in the high bit, padded to
    /// a whole byte: the layout `GS v 0` wants.
    pub(crate) fn pack_rows(&self) -> (usize, Vec<u8>) {
        let bw = self.w.div_ceil(8);
        let mut out = vec![0u8; bw * self.h];
        for y in 0..self.h {
            for x in 0..self.w {
                if self.get(x, y) {
                    out[y * bw + x / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        (bw, out)
    }

    /// Encode as a PNG (black ink on white). `margin` adds white space.
    pub fn to_png(&self, margin: usize) -> Vec<u8> {
        let (w, h) = (self.w + margin * 2, self.h + margin * 2);
        let mut data = vec![255u8; w * h];
        for y in 0..self.h {
            for x in 0..self.w {
                if self.get(x, y) {
                    data[(y + margin) * w + x + margin] = 0;
                }
            }
        }
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
            enc.set_color(png::ColorType::Grayscale);
            enc.set_depth(png::BitDepth::Eight);
            let mut wr = enc.write_header().expect("png header");
            wr.write_image_data(&data).expect("png data");
        }
        out
    }

    /// Crop to the given rectangle.
    pub fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Bitmap {
        let mut o = Bitmap::new(w, h);
        for yy in 0..h {
            for xx in 0..w {
                if self.get(x + xx, y + yy) {
                    o.ink(xx as i64, yy as i64);
                }
            }
        }
        o
    }

    /// How far down a space `room` dots tall to put this picture so that its
    /// ink, not its whole height, is centred in it: a text line keeps room
    /// below its letters for descenders, which would leave them sitting high.
    /// An odd dot left over goes below. Ink taller than the room starts at
    /// its top. `None` if the picture is blank.
    pub(crate) fn ink_centred(&self, room: usize) -> Option<i64> {
        let (_, y0, _, h) = self.ink_bounds()?;
        Some((room.saturating_sub(h) / 2) as i64 - y0 as i64)
    }

    /// The bounding box of all ink, or `None` if blank.
    pub fn ink_bounds(&self) -> Option<(usize, usize, usize, usize)> {
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        for y in 0..self.h {
            for x in 0..self.w {
                if self.get(x, y) {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        (x0 != usize::MAX).then(|| (x0, y0, x1 + 1 - x0, y1 + 1 - y0))
    }
}

/// Arrowheads on an open line. `min_len` is the shortest head; thicker
/// lines get longer heads.
#[derive(Clone, Copy, Debug, Default)]
pub struct Arrows {
    pub start: bool,
    pub end: bool,
    pub min_len: f64,
}

/// How far from its centre line a pen of `stroke` can mark: its own half,
/// and a doubled, wavy or zigzag line's offset, with a dot to spare.
fn reach(stroke: f64) -> f64 {
    stroke * 1.5 + 8.0
}

/// An arc's angles, `to` after `from` and at most a full turn on: more
/// draws nothing more.
fn sweep(from: f64, to: f64) -> (f64, f64) {
    let to = if to < from { to + 360.0 } else { to };
    (from, to.min(from + 360.0))
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt()
}

/// Drop points that sit on the one before.
fn dedupe(pts: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(pts.len());
    for &p in pts {
        if out.last().is_none_or(|&q| dist(p, q) > 0.01) {
            out.push(p);
        }
    }
    out
}

fn path_length(pts: &[(f64, f64)]) -> f64 {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// The point `s` along a polyline.
fn point_at(pts: &[(f64, f64)], s: f64) -> (f64, f64) {
    let mut left = s.max(0.0);
    for w in pts.windows(2) {
        let d = dist(w[0], w[1]);
        if left <= d {
            let f = if d > 0.0 { left / d } else { 0.0 };
            return (
                w[0].0 + (w[1].0 - w[0].0) * f,
                w[0].1 + (w[1].1 - w[0].1) * f,
            );
        }
        left -= d;
    }
    pts[pts.len() - 1]
}

/// The part of a polyline from `s0` to `s1` along it.
fn sub_path(pts: &[(f64, f64)], s0: f64, s1: f64) -> Vec<(f64, f64)> {
    let mut out = vec![point_at(pts, s0)];
    let mut at = 0.0;
    for w in pts.windows(2) {
        at += dist(w[0], w[1]);
        if at > s0 && at < s1 {
            out.push(w[1]);
        }
    }
    out.push(point_at(pts, s1));
    dedupe(&out)
}

/// A polyline moved sideways by `off`, with mitred corners (capped, so a
/// sharp turn doesn't spike).
fn offset_path(pts: &[(f64, f64)], off: f64) -> Vec<(f64, f64)> {
    let normal = |a: (f64, f64), b: (f64, f64)| {
        let d = dist(a, b);
        (-(b.1 - a.1) / d, (b.0 - a.0) / d)
    };
    let n = pts.len();
    let mut out = Vec::with_capacity(n);
    for (i, p) in pts.iter().enumerate() {
        let a = i.saturating_sub(1).min(n - 2);
        let b = i.min(n - 2);
        let (na, nb) = (normal(pts[a], pts[a + 1]), normal(pts[b], pts[b + 1]));
        let (mx, my) = (na.0 + nb.0, na.1 + nb.1);
        let m = (mx * mx + my * my).sqrt();
        // cos of half the turn: a mitre is 1/c times as far out.
        let c = if m < 1e-6 {
            0.0
        } else {
            (mx * na.0 + my * na.1) / m
        };
        // Which side the turn goes: the inside of a corner is always mitred.
        let (da, db) = (
            (pts[a + 1].0 - pts[a].0, pts[a + 1].1 - pts[a].1),
            (pts[b + 1].0 - pts[b].0, pts[b + 1].1 - pts[b].1),
        );
        let inside = (mx * (db.0 / dist((0.0, 0.0), db) - da.0 / dist((0.0, 0.0), da))
            + my * (db.1 / dist((0.0, 0.0), db) - da.1 / dist((0.0, 0.0), da)))
            * off
            > 0.0;
        if c >= 0.25 || (inside && m > 1e-6) {
            let k = off / c.max(0.25) / m;
            out.push((p.0 + mx * k, p.1 + my * k));
        } else {
            // The outside of a turn sharper than 150°: bevel it.
            out.push((p.0 + na.0 * off, p.1 + na.1 * off));
            out.push((p.0 + nb.0 * off, p.1 + nb.1 * off));
        }
    }
    out
}

/// A smooth curve through the points: a centripetal Catmull-Rom spline,
/// which follows the points without loops or overshoot, as a polyline.
pub fn curve_through(pts: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let pts = dedupe(pts);
    let n = pts.len();
    if n < 3 {
        return pts;
    }
    // Mirror the end points to give the end segments a direction.
    let get = |i: isize| -> (f64, f64) {
        if i < 0 {
            (2.0 * pts[0].0 - pts[1].0, 2.0 * pts[0].1 - pts[1].1)
        } else if i as usize >= n {
            (
                2.0 * pts[n - 1].0 - pts[n - 2].0,
                2.0 * pts[n - 1].1 - pts[n - 2].1,
            )
        } else {
            pts[i as usize]
        }
    };
    let lerp = |a: (f64, f64), b: (f64, f64), ta: f64, tb: f64, t: f64| {
        let f = (t - ta) / (tb - ta);
        (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
    };
    let mut out = vec![pts[0]];
    for i in 0..n - 1 {
        let (p0, p1, p2, p3) = (get(i as isize - 1), pts[i], pts[i + 1], get(i as isize + 2));
        let t0 = 0.0;
        let t1 = t0 + dist(p0, p1).sqrt().max(1e-3);
        let t2 = t1 + dist(p1, p2).sqrt().max(1e-3);
        let t3 = t2 + dist(p2, p3).sqrt().max(1e-3);
        let steps = (dist(p1, p2) / 2.0).ceil().max(4.0) as usize;
        for k in 1..=steps {
            let t = t1 + (t2 - t1) * k as f64 / steps as f64;
            let a1 = lerp(p0, p1, t0, t1, t);
            let a2 = lerp(p1, p2, t1, t2, t);
            let a3 = lerp(p2, p3, t2, t3, t);
            let b1 = lerp(a1, a2, t0, t2, t);
            let b2 = lerp(a2, a3, t1, t3, t);
            out.push(lerp(b1, b2, t1, t2, t));
        }
    }
    out
}

/// A curly brace from `a` to `b`, as a polyline. Its point sticks out
/// `depth` to the right of the way from `a` to `b` as drawn (y down), so a
/// left-to-right brace with a positive depth points down; a negative depth
/// puts the point on the other side.
pub fn brace_points(a: (f64, f64), b: (f64, f64), depth: f64) -> Vec<(f64, f64)> {
    let len = dist(a, b);
    if len < 0.01 {
        return vec![a];
    }
    let (ux, uy) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
    let (nx, ny) = (-uy * depth.signum(), ux * depth.signum());
    let r = (depth.abs() / 2.0).min(len / 4.0);
    let mid = len / 2.0;
    let at = |u: f64, v: f64| (a.0 + ux * u + nx * v, a.1 + uy * u + ny * v);
    let mut out = Vec::new();
    let mut quarter = |cu: f64, cv: f64, from: f64, to: f64| {
        let steps = (r * 2.0).ceil().max(8.0) as usize;
        for k in 0..=steps {
            let th = (from + (to - from) * k as f64 / steps as f64).to_radians();
            out.push(at(cu + r * th.cos(), cv + r * th.sin()));
        }
    };
    // Out from the end, along, and in to the point; then the mirror image.
    quarter(r, 0.0, 180.0, 90.0);
    quarter(mid - r, 2.0 * r, 270.0, 360.0);
    quarter(mid + r, 2.0 * r, 180.0, 270.0);
    quarter(len - r, 0.0, 90.0, 0.0);
    out
}

fn in_round_rect(px: f64, py: f64, x: f64, y: f64, w: f64, h: f64, r: f64) -> bool {
    if px < x || py < y || px > x + w || py > y + h {
        return false;
    }
    if r <= 0.0 {
        return true;
    }
    let cx = px.clamp(x + r, x + w - r);
    let cy = py.clamp(y + r, y + h - r);
    let (dx, dy) = (px - cx, py - cy);
    dx * dx + dy * dy <= r * r
}

/// Print `src` with the default printer and measure the black block in its
/// preview (rows with more than 40 dots of ink) and the white letters inside
/// it: the block's height, and the black rows above and below the letters.
/// For tests of `valign=middle` on white-on-black text.
#[cfg(test)]
pub fn white_on_black_gaps(src: &str) -> (usize, usize, usize) {
    let mut o = crate::Options::default();
    o.printer.preview_lead = false;
    let out = crate::compile(src, &o);
    assert!(out.diags.is_empty(), "{:?}", out.diags);
    white_on_black_gaps_in(&crate::preview::render(&out.bytes, &o.printer))
}

/// [`white_on_black_gaps`] in a picture already printed (turned, say).
#[cfg(test)]
pub fn white_on_black_gaps_in(b: &Bitmap) -> (usize, usize, usize) {
    let rows: Vec<usize> = (0..b.h)
        .filter(|&y| (0..b.w).filter(|&x| b.get(x, y)).count() > 40)
        .collect();
    let (y0, y1) = (rows[0], rows[rows.len() - 1]);
    assert_eq!(rows.len(), y1 + 1 - y0, "the block is one piece");
    let x0 = (0..b.w).find(|&x| b.get(x, y0)).unwrap();
    let x1 = (0..b.w).rev().find(|&x| b.get(x, y0)).unwrap();
    let ink: Vec<usize> = (y0..=y1)
        .filter(|&y| (x0..=x1).any(|x| !b.get(x, y)))
        .collect();
    (y1 + 1 - y0, ink[0] - y0, y1 - ink[ink.len() - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_is_msb_first() {
        let mut b = Bitmap::new(10, 1);
        b.ink(0, 0);
        b.ink(9, 0);
        assert_eq!(b.pack_rows(), (2, vec![0x80, 0x40]));
    }

    /// Dashed and dotted circles leave gaps, and wavy and zigzag ones swing
    /// out and in, as straight lines in those styles do.
    #[test]
    fn circle_styles_follow_their_pattern() {
        let draw = |style: LineStyle| {
            let mut b = Bitmap::new(100, 100);
            let e = Ellipse {
                cx: 50.0,
                cy: 50.0,
                rx: 40.0,
                ry: 40.0,
            };
            b.ellipse(e, style, 2.0, Fill::None);
            b
        };
        let ink = |b: &Bitmap| {
            (0..b.h)
                .flat_map(|y| (0..b.w).map(move |x| (x, y)))
                .filter(|&(x, y)| b.get(x, y))
                .count()
        };
        let solid = ink(&draw(LineStyle::Solid));
        for style in [LineStyle::Dashed, LineStyle::Dotted] {
            let n = ink(&draw(style));
            assert!(
                n * 10 < solid * 7,
                "{style:?}: {n} dots of ink, solid has {solid}"
            );
        }
        // Wavy and zigzag swing 3 dots either side of the circle (radius 39
        // to the middle of the stroke); solid stays within a dot or so.
        let reach = |b: &Bitmap| {
            let r: Vec<f64> = (0..b.h)
                .flat_map(|y| (0..b.w).map(move |x| (x, y)))
                .filter(|&(x, y)| b.get(x, y))
                .map(|(x, y)| (x as f64 + 0.5 - 50.0).hypot(y as f64 + 0.5 - 50.0))
                .collect();
            (
                r.iter().copied().fold(f64::MAX, f64::min),
                r.iter().copied().fold(0.0, f64::max),
            )
        };
        let (lo, hi) = reach(&draw(LineStyle::Solid));
        assert!(lo > 37.0 && hi < 41.0, "solid: {lo}..{hi}");
        for style in [LineStyle::Wavy, LineStyle::Zigzag] {
            let (lo, hi) = reach(&draw(style));
            assert!(lo < 36.5 && hi > 41.5, "{style:?}: {lo}..{hi}");
        }
    }

    #[test]
    fn rotation_round_trips() {
        let mut b = Bitmap::new(3, 2);
        b.ink(0, 0);
        b.ink(2, 1);
        assert_eq!(b.rotated(90).rotated(270), b);
        assert_eq!(b.rotated(180).rotated(180), b);
        assert_eq!(b.rotated(90).w, 2);
    }
}
