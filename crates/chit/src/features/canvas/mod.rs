//! `{canvas}` and `{draw}`: drawing.

use crate::diag::{self, Diag};
use crate::draw::draw_items;
use crate::features::{image, opt, pos, Call, DrawFn, Feature, Kind, Opt, Ty};
use crate::layout::{parse_length, Cx, Item, Length, Piece};
use crate::raster::{
    brace_points, curve_through, Arrows, Bitmap, Circle, Ellipse, Fill, LineStyle, Rect, Sweep,
};
use crate::syntax::Tag;

pub struct Canvas;
pub struct Draw;

const SHAPES: &[&str] = &[
    "line", "path", "rect", "circle", "ellipse", "polygon", "arc", "brace", "text", "image",
];

const CANVAS_OPTS: &[Opt] = &[
    opt("height", Ty::Length, Some("10mm"), "How tall."),
    opt(
        "width",
        Ty::Length,
        None,
        "How wide. Default: the full width.",
    ),
];

const DRAW_OPTS: &[Opt] = &[
    pos("shape", Ty::Choice(SHAPES), "What to draw."),
    opt("x", Ty::Length, Some("0"), "Position across, from the left."),
    opt("y", Ty::Length, Some("0"), "Position down, from the top."),
    opt("x1", Ty::Length, Some("0"), "Line or brace start."),
    opt("y1", Ty::Length, Some("0"), "Line or brace start."),
    opt("x2", Ty::Length, Some("0"), "Line or brace end."),
    opt("y2", Ty::Length, Some("0"), "Line or brace end."),
    opt("w", Ty::Length, None, "Width of a rect, ellipse or image, or of a text block."),
    opt("h", Ty::Length, None, "Height of a rect, ellipse or image."),
    opt("r", Ty::Length, None, "Radius of a circle or arc, to the outside of its line."),
    opt("corner", Ty::Length, Some("0"), "Corner radius of a rect."),
    opt("style", Ty::Choice(LineStyle::NAMES), Some("solid"), "Line style."),
    opt("stroke", Ty::Length, Some("2dots"), "Line thickness."),
    opt("fill", Ty::Choice(Fill::NAMES), Some("none"), "Fill pattern of a rect, circle, ellipse or polygon."),
    opt("points", Ty::Text, None, "Corners of a polygon, or the points a path goes through."),
    opt("curve", Ty::Flag, None, "Smooth a path into a curve through its points."),
    opt("arrow", Ty::Choice(&["none", "start", "end", "both"]), Some("none"), "Arrowheads on a line or path."),
    opt("depth", Ty::Length, Some("3mm"), "How far a brace's point sticks out."),
    opt("from", Ty::Int, Some("0"), "Where an arc starts, in degrees."),
    opt("to", Ty::Int, Some("360"), "Where an arc ends."),
    opt("align", Ty::Choice(&["left", "center", "right"]), Some("left"), "Text: where `x` is on a single line (its left, centre or right), or, with `w=`, how the lines sit inside the block."),
    opt("side", Ty::Choice(&["down", "up", "left", "right"]), None, "Which way a brace's point faces. Default: down, or right for a brace that runs more up and down than across. Write `side=left` in full: a bare `left` is `align`."),
    opt("size", Ty::Text, Some("1x"), "Text size, as the `size` mode."),
    opt("bold", Ty::Flag, None, "Bold text."),
    opt("rotate", Ty::Choice(&["0", "90", "180", "270"]), Some("0"), "Turn text clockwise by a right angle."),
    opt("text", Ty::Text, None, "Text to draw, instead of a body."),
    opt("bg", Ty::Choice(&["none", "paper"]), Some("none"), "Behind text: `paper` clears the area first, so the text reads over lines and fills."),
    opt("src", Ty::Text, None, "Image file or URL, as for `{image}`."),
    opt("data", Ty::Text, None, "Embedded image, in base64."),
    opt("dither", Ty::Choice(&["floyd", "ordered", "threshold"]), Some("floyd"), "Image dithering, as for `{image}`."),
];

impl Feature for Canvas {
    fn holds_text(&self) -> bool {
        false
    }
    fn name(&self) -> &'static str {
        "canvas"
    }
    fn doc(&self) -> &'static str {
        include_str!("canvas.md")
    }
    fn kind(&self) -> Kind {
        Kind::Block
    }
    fn summary(&self) -> &'static str {
        "A drawing area for `{draw …}` shapes."
    }
    fn options(&self) -> &'static [Opt] {
        CANVAS_OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        if cx.left_out_never(&call.span, "this canvas", "shapes are always drawn") {
            return;
        }
        cx.flush();
        let was = cx.in_canvas;
        cx.in_canvas = true;
        let fill = cx.fill_width();
        let w = match call.args.get("width") {
            Some(v) => cx
                .length_arg(v, crate::layout::Axis::Across, fill, &call.span)
                .unwrap_or(fill),
            None => fill,
        }
        .min(cx.width)
        .max(1);
        let height = match call.args.get("height") {
            Some(v) if matches!(parse_length(v), Some(Length::Pct(_))) => {
                cx.diag(
                    Diag::warning(
                        diag::BAD_VALUE,
                        call.args.span("height", &call.span),
                        format!(
                            "a canvas's height can't be a percentage (`{v}`): it's taken as 10mm"
                        ),
                    )
                    .help("give it in mm, `dots` or `line`s"),
                );
                "10mm"
            }
            Some(v) => v,
            None => "10mm",
        };
        let h = cx
            .length_arg(height, crate::layout::Axis::Down, 0, &call.span)
            .unwrap_or(80)
            .max(1);
        let mut bmp = Bitmap::new(w, h);
        draw_items(&call.children, &mut bmp, cx);
        cx.in_canvas = was;
        let align = cx.style.align;
        cx.push(Piece::Pic {
            bmp,
            align,
            why: crate::plan::Reason::new(crate::plan::why::CANVAS, "canvas"),
            at: cx.at(),
            unturned: None,
        });
    }
}

fn has_body(t: &Tag) -> bool {
    t.positional().next().map(|v| v.as_str()) == Some("text") && t.get("text").is_none()
}

impl Feature for Draw {
    fn name(&self) -> &'static str {
        "draw"
    }
    fn doc(&self) -> &'static str {
        include_str!("draw.md")
    }
    fn part_of(&self) -> Option<&'static str> {
        Some("canvas")
    }
    fn folder(&self) -> &'static str {
        "canvas"
    }
    fn drawer(&self) -> Option<DrawFn> {
        Some(draw_one)
    }
    fn kind(&self) -> Kind {
        Kind::BodyIf(has_body)
    }
    fn summary(&self) -> &'static str {
        "A shape: line, path, rect, circle, ellipse, polygon, arc, brace, text or image."
    }
    fn options(&self) -> &'static [Opt] {
        DRAW_OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        if cx.in_canvas {
            cx.diag(Diag::error(
                diag::MISPLACED,
                call.span.clone(),
                "`draw` here should have been drawn by its canvas",
            ));
            return;
        }
        if cx.left_out_never(&call.span, "this shape", "shapes are always drawn") {
            return;
        }
        // A bare draw: a canvas as tall as the shape.
        cx.flush();
        cx.in_canvas = true;
        let w = cx.fill_width().max(1);
        let mm = |v: Option<&str>, cx: &Cx| -> usize {
            match v.and_then(parse_length) {
                Some(Length::Pct(_)) | None => 0,
                Some(l) => cx.length(l, crate::layout::Axis::Down, 0),
            }
        };
        let a = &call.args;
        let y = mm(a.get("y"), cx);
        let points = a
            .get("points")
            .unwrap_or("")
            .split_whitespace()
            .filter_map(|p| Some(mm(Some(p.split_once(',')?.1), cx)))
            .max()
            .unwrap_or(0);
        let depth = if a.get("shape") == Some("brace") {
            mm(a.get("depth"), cx)
        } else {
            0
        };
        let ext = [
            points,
            mm(a.get("y1"), cx).max(mm(a.get("y2"), cx)) + depth,
            y + mm(a.get("h"), cx),
            y + mm(a.get("r"), cx),
            mm(a.get("y1"), cx),
            mm(a.get("y2"), cx),
            if a.get("shape") == Some("text") {
                y + 16
            } else {
                0
            },
        ]
        .into_iter()
        .max()
        .unwrap_or(0);
        // Room for half an arrowhead's width beyond its tip's line.
        let head = if a.get("arrow").is_some_and(|v| v != "none") {
            cx.length(Length::Mm(1.5), crate::layout::Axis::Down, 0)
        } else {
            0
        };
        let h = (ext + mm(a.get("stroke"), cx) + head + 2).max(cx.pitch());
        let mut bmp = Bitmap::new(w, h);
        draw_one(call, &mut bmp, cx);
        cx.in_canvas = false;
        let align = cx.style.align;
        cx.push(Piece::Pic {
            bmp,
            align,
            why: crate::plan::Reason::new(crate::plan::why::DRAWING, "drawing"),
            at: cx.at(),
            unturned: None,
        });
    }
}

/// Draw one `{draw}` on the canvas `bmp`.
fn draw_one(c: &Call, bmp: &mut Bitmap, cx: &mut Cx) {
    let a = &c.args;
    check_points(c, cx);
    let Some(shape) = a.get("shape") else {
        // An unknown shape was reported already; either way nothing is drawn.
        if !a.bad.contains(&"shape") {
            cx.diag(Diag::error(
                diag::MISSING_REQUIRED,
                c.span.clone(),
                "`draw` needs a shape: `{draw circle x=50% y=50% r=5}`",
            ));
        }
        return;
    };
    warn_unused(c, shape, cx);
    if let Some(v) = a.get("stroke").filter(|_| takes(shape).contains(&"stroke")) {
        cx.warn_bare_stroke(v, &a.span("stroke", &c.span));
    }
    let d = Drawing::of(c, bmp, cx);
    if !d.line && !can_go_without_line(&d, shape, cx) {
        return;
    }
    match shape {
        "line" => draw_line(&d, bmp, cx),
        "path" => draw_path(&d, bmp, cx),
        "brace" => draw_brace(&d, bmp, cx),
        "rect" => draw_rect(&d, bmp, cx),
        "circle" => draw_circle(&d, bmp, cx),
        "ellipse" => draw_ellipse(&d, bmp, cx),
        "arc" => draw_arc(&d, bmp, cx),
        "polygon" => draw_polygon(&d, bmp, cx),
        "text" if a.has("w") => draw_text_block(&d, bmp, cx),
        "text" => draw_text_line(&d, bmp, cx),
        "image" => {
            let iw = a.has("w").then(|| d.len("w", true, cx) as usize);
            let ih = a.has("h").then(|| d.len("h", false, cx) as usize);
            if let Some(img) = image::bitmap(c, cx, iw, ih, d.w, false) {
                bmp.blit(&img, d.x as i64, d.y as i64);
            }
        }
        _ => {}
    }
}

/// The options each shape reads, besides `shape` itself.
fn takes(shape: &str) -> &'static [&'static str] {
    match shape {
        "line" => &["x1", "y1", "x2", "y2", "style", "stroke", "arrow"],
        "path" => &["points", "curve", "style", "stroke", "arrow"],
        "rect" => &["x", "y", "w", "h", "corner", "style", "stroke", "fill"],
        "circle" => &["x", "y", "r", "style", "stroke", "fill"],
        "ellipse" => &["x", "y", "w", "h", "style", "stroke", "fill"],
        "polygon" => &["points", "style", "stroke", "fill"],
        "arc" => &["x", "y", "r", "from", "to", "style", "stroke"],
        "brace" => &["x1", "y1", "x2", "y2", "depth", "side", "style", "stroke"],
        "text" => &[
            "x", "y", "w", "text", "align", "size", "bold", "rotate", "bg",
        ],
        "image" => &["x", "y", "w", "h", "src", "data", "dither"],
        _ => &[],
    }
}

/// Warn of each option written on a `{draw}` that its shape doesn't read:
/// it does nothing there.
fn warn_unused(c: &Call, shape: &str, cx: &mut Cx) {
    if cx.measuring {
        return;
    }
    let takes = takes(shape);
    let on = match shape {
        "text" => "text".to_owned(),
        "arc" | "ellipse" | "image" => format!("an {shape}"),
        _ => format!("a {shape}"),
    };
    for (&k, at) in &c.args.at {
        if k == "shape" || takes.contains(&k) {
            continue;
        }
        let help = match (shape, k) {
            ("arc", "fill") => {
                "an arc has no inside to fill: for a filled slice, draw a `polygon`".to_owned()
            }
            _ => format!("{on} takes `{}`: remove `{k}=`", takes.join("`, `")),
        };
        cx.diag(
            Diag::warning(
                diag::UNUSED_OPTION,
                at.clone(),
                format!("`{k}` does nothing on {on}"),
            )
            .help(help),
        );
    }
}

/// Whether a shape with `stroke=0` still draws something: a rect, circle,
/// ellipse or polygon with a fill draws the fill alone. Any other shape that
/// draws a line warns that nothing is drawn.
fn can_go_without_line(d: &Drawing, shape: &str, cx: &mut Cx) -> bool {
    let filled = matches!(shape, "rect" | "circle" | "ellipse" | "polygon") && d.fill != Fill::None;
    if filled || matches!(shape, "text" | "image") {
        return true;
    }
    if !cx.measuring {
        let help = if matches!(shape, "rect" | "circle" | "ellipse" | "polygon") {
            "give it a `fill=` to draw the inside alone, or leave `stroke=` off for the usual 2 dots"
        } else {
            "leave `stroke=` off for the usual 2 dots"
        };
        cx.diag(
            Diag::warning(
                diag::DOES_NOTHING,
                d.c.args.span("stroke", &d.c.span),
                format!("`draw {shape}` with `stroke=0` has no line: nothing is drawn"),
            )
            .help(help),
        );
    }
    false
}

/// Report each entry of `points=` that isn't a point.
fn check_points(c: &Call, cx: &mut Cx) {
    let a = &c.args;
    let Some(v) = a.get("points").filter(|_| !cx.measuring) else {
        return;
    };
    let bad: Vec<&str> = v
        .split_whitespace()
        .filter(|p| {
            p.split_once(',')
                .is_none_or(|(px, py)| parse_length(px).is_none() || parse_length(py).is_none())
        })
        .collect();
    if !bad.is_empty() {
        let list = bad
            .iter()
            .map(|p| format!("`{p}`"))
            .collect::<Vec<_>>()
            .join(", ");
        cx.diag(Diag::warning(diag::BAD_VALUE, a.span("points", &c.span), format!("{list} isn't a point: left out")).help("write each point as `x,y`, with no space after the comma: `points=\"0,0 10,5 20,0\"`"));
    }
}

/// One `{draw}`, with what every shape reads from it.
struct Drawing<'a> {
    c: &'a Call,
    /// The canvas's size, in dots.
    w: usize,
    h: usize,
    /// `x=` and `y=`, in dots.
    x: f64,
    y: f64,
    /// The line it's drawn with: its width in dots, and its style.
    stroke: f64,
    style: LineStyle,
    fill: Fill,
    /// False for `stroke=0`: a filled shape is drawn without its edge, and
    /// a shape that is only a line isn't drawn. `stroke` stays at least a
    /// dot, as the arithmetic of dashes, arcs and outlines needs one.
    line: bool,
}

impl<'a> Drawing<'a> {
    fn of(c: &'a Call, bmp: &Bitmap, cx: &Cx) -> Drawing<'a> {
        let a = &c.args;
        let mut d = Drawing {
            c,
            w: bmp.w,
            h: bmp.h,
            x: 0.0,
            y: 0.0,
            stroke: 0.0,
            line: true,
            style: LineStyle::parse(a.get("style").unwrap_or("solid")).unwrap_or(LineStyle::Solid),
            fill: Fill::parse(a.get("fill").unwrap_or("none")).unwrap_or(Fill::None),
        };
        d.x = d.len("x", true, cx);
        d.y = d.len("y", false, cx);
        // An icon's drawing scales the default stroke with the text.
        d.stroke = match cx.default_stroke {
            Some(s) if !a.at.contains_key("stroke") => s,
            _ => d.len("stroke", true, cx),
        };
        d.line = !(a.has("stroke") && d.stroke < 0.5);
        d.stroke = d.stroke.max(1.0);
        d
    }

    /// The length option `k`, in dots: a `%` is of the canvas's width if
    /// `across`, else of its height. 0 if it isn't given or isn't a length.
    fn len(&self, k: &str, across: bool, cx: &Cx) -> f64 {
        let Some(v) = self.c.args.get(k) else {
            return 0.0;
        };
        let (axis, of) = if across {
            (crate::layout::Axis::Across, self.w)
        } else {
            (crate::layout::Axis::Down, self.h)
        };
        match parse_length(v) {
            Some(l) => cx.length(l, axis, of) as f64,
            None => 0.0,
        }
    }
}

fn draw_line(d: &Drawing, bmp: &mut Bitmap, cx: &Cx) {
    let (x1, y1, x2, y2) = (
        d.len("x1", true, cx),
        d.len("y1", false, cx),
        d.len("x2", true, cx),
        d.len("y2", false, cx),
    );
    match arrows(&d.c.args, cx) {
        Some(ar) => bmp.path(&[(x1, y1), (x2, y2)], d.style, d.stroke, ar),
        None => bmp.line(x1, y1, x2, y2, d.style, d.stroke),
    }
}

fn draw_path(d: &Drawing, bmp: &mut Bitmap, cx: &mut Cx) {
    let a = &d.c.args;
    let pts = points(a.get("points"), cx, d.w, d.h);
    if pts.len() < 2 {
        cx.diag(Diag::error(
            diag::BAD_VALUE,
            a.span("points", &d.c.span),
            "`draw path` needs `points=\"x,y x,y\"`, at least two",
        ));
        return;
    }
    let pts = if a.flag("curve") {
        curve_through(&pts)
    } else {
        pts
    };
    bmp.path(&pts, d.style, d.stroke, arrows(a, cx).unwrap_or_default());
}

fn draw_brace(d: &Drawing, bmp: &mut Bitmap, cx: &mut Cx) {
    let a = &d.c.args;
    let (p1, p2) = (
        (d.len("x1", true, cx), d.len("y1", false, cx)),
        (d.len("x2", true, cx), d.len("y2", false, cx)),
    );
    let depth = d.len("depth", true, cx);
    // The brace's point goes out to the right of the way from p1 to
    // p2; flip it if that isn't the side asked for.
    let (dx, dy) = (p2.0 - p1.0, p2.1 - p1.1);
    let (nx, ny) = (-dy, dx);
    let side = a
        .get("side")
        .unwrap_or(if dy.abs() > dx.abs() { "right" } else { "down" });
    let (sx, sy) = match side {
        "up" => (0.0, -1.0),
        "left" => (-1.0, 0.0),
        "right" => (1.0, 0.0),
        _ => (0.0, 1.0),
    };
    let toward = nx * sx + ny * sy;
    if toward.abs() < 1e-6 * (dx.abs() + dy.abs()) {
        let along = if dx == 0.0 { "up and down" } else { "across" };
        let mut e = Diag::error(
            diag::BAD_VALUE,
            a.span("side", &d.c.span),
            format!("a brace running {along} has no `{side}` side"),
        );
        e = e.help(if dx == 0.0 {
            "use `side=left` or `side=right`"
        } else {
            "use `side=up` or `side=down`"
        });
        cx.diag(e);
    }
    let depth = if toward < 0.0 { -depth } else { depth };
    bmp.path(
        &brace_points(p1, p2, depth),
        d.style,
        d.stroke,
        Arrows::default(),
    );
}

fn draw_rect(d: &Drawing, bmp: &mut Bitmap, cx: &Cx) {
    let a = &d.c.args;
    let (x, y, style, stroke, fill) = (d.x, d.y, d.style, d.stroke, d.fill);
    let rw = if a.has("w") {
        d.len("w", true, cx)
    } else {
        d.w as f64 - x
    };
    let rh = if a.has("h") {
        d.len("h", false, cx)
    } else {
        d.h as f64 - y
    };
    let r = d.len("corner", true, cx);
    if !d.line {
        bmp.fill_rect_round(x, y, rw, rh, r, fill);
    } else if style == LineStyle::Double {
        // Both lines inside `x,y,w,h`, as a single line is; the fill
        // reaches the outer one.
        let over = Bitmap::double_overhang(stroke);
        bmp.fill_rect_round(x, y, rw, rh, r, fill);
        let r = if r > 0.0 { (r - over).max(0.5) } else { 0.0 };
        let inside = Rect {
            x: x + over,
            y: y + over,
            w: rw - 2.0 * over,
            h: rh - 2.0 * over,
        };
        bmp.rect(inside, r, style, stroke, Fill::None);
    } else {
        let area = Rect { x, y, w: rw, h: rh };
        bmp.rect(area, r, style, stroke, fill);
    }
}

fn draw_circle(d: &Drawing, bmp: &mut Bitmap, cx: &mut Cx) {
    if !d.c.args.has("r") {
        cx.diag(Diag::error(
            diag::MISSING_REQUIRED,
            d.c.span.clone(),
            "`draw circle` needs `r=`, its radius: nothing is drawn",
        ));
        return;
    }
    let r = d.len("r", true, cx).max(1.0);
    let e = Ellipse {
        cx: d.x,
        cy: d.y,
        rx: r,
        ry: r,
    };
    ellipse_shape(bmp, d, e);
}

fn draw_ellipse(d: &Drawing, bmp: &mut Bitmap, cx: &mut Cx) {
    let a = &d.c.args;
    if !a.has("w") || !a.has("h") {
        cx.diag(Diag::error(
            diag::MISSING_REQUIRED,
            d.c.span.clone(),
            "`draw ellipse` needs `w=` and `h=`: nothing is drawn",
        ));
        return;
    }
    let (ew, eh) = (
        d.len("w", true, cx).max(2.0),
        d.len("h", false, cx).max(2.0),
    );
    let e = Ellipse {
        cx: d.x,
        cy: d.y,
        rx: ew / 2.0,
        ry: eh / 2.0,
    };
    ellipse_shape(bmp, d, e);
}

fn draw_arc(d: &Drawing, bmp: &mut Bitmap, cx: &mut Cx) {
    let a = &d.c.args;
    if !a.has("r") {
        cx.diag(Diag::error(
            diag::MISSING_REQUIRED,
            d.c.span.clone(),
            "`draw arc` needs `r=`, its radius: nothing is drawn",
        ));
        return;
    }
    let r = d.len("r", true, cx).max(1.0);
    let from: f64 = a.get("from").and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let to: f64 = a.get("to").and_then(|s| s.parse().ok()).unwrap_or(360.0);
    let c = Circle {
        cx: d.x,
        cy: d.y,
        r,
    };
    bmp.arc_styled(c, Sweep { from, to }, d.style, d.stroke);
}

fn draw_polygon(d: &Drawing, bmp: &mut Bitmap, cx: &mut Cx) {
    let a = &d.c.args;
    let pts = points(a.get("points"), cx, d.w, d.h);
    if pts.len() < 3 {
        cx.diag(
            Diag::error(
                diag::BAD_VALUE,
                a.span("points", &d.c.span),
                "`draw polygon` needs `points=\"x,y x,y x,y\"`, at least three: nothing is drawn",
            )
            .help("for a line through two points, draw a `path`"),
        );
        return;
    }
    if d.line {
        bmp.polygon(&pts, d.style, d.stroke, d.fill);
    } else {
        bmp.fill_polygon(&pts, d.fill);
    }
}

/// The text a `{draw text}` draws: its `text=`, or what's inside it.
fn text_items(c: &Call, cx: &mut Cx) -> Vec<Item> {
    match c.args.get("text") {
        Some(t) => vec![Item::Text(t.to_owned(), c.span.clone())],
        None => without_raw(&c.children, cx),
    }
}

/// A text block: laid out like any text, `w` wide, with wrapping, the lines
/// as written, and every text mode. `x` is its left edge and `y` its
/// middle; `align` aligns the lines inside it.
fn draw_text_block(d: &Drawing, bmp: &mut Bitmap, cx: &mut Cx) {
    let (c, a) = (d.c, &d.c.args);
    let tw = d.len("w", true, cx).max(1.0) as usize;
    let rot: u32 = a.get("rotate").and_then(|r| r.parse().ok()).unwrap_or(0);
    let mut modes = vec![(
        "align".to_owned(),
        Some(a.get("align").unwrap_or("left").to_owned()),
    )];
    if a.flag("bold") {
        modes.push(("bold".to_owned(), None));
    }
    if let Some(sz) = a.get("size") {
        modes.push(("size".to_owned(), Some(sz.to_owned())));
    }
    let items = text_items(c, cx);
    let was = cx.in_canvas;
    cx.in_canvas = false;
    let pieces = cx.sub(&items, tw, &modes, &c.span);
    let t = crate::draw::stack(&pieces, tw, cx).rotated(rot);
    cx.in_canvas = was;
    let top = (d.y - t.h as f64 / 2.0).round() as i64;
    if a.get("bg") == Some("paper") {
        bmp.fill_rect(d.x.round() as i64, top, t.w as i64, t.h as i64, false);
    }
    bmp.blit(&t, d.x.round() as i64, top);
}

/// One line of text, laid out like any text (fonts, fallback, every mode),
/// then placed by its anchor: `x` with `align=`, `y` its middle.
fn draw_text_line(d: &Drawing, bmp: &mut Bitmap, cx: &mut Cx) {
    let (c, a) = (d.c, &d.c.args);
    let items = text_items(c, cx);
    let size = a.get("size").unwrap_or("1x").to_owned();
    let mut modes = vec![
        ("wrap".to_owned(), Some("off".to_owned())),
        ("overflow".to_owned(), Some("clip".to_owned())),
        ("size".to_owned(), Some(size)),
    ];
    if a.flag("bold") {
        modes.push(("bold".to_owned(), None));
    }
    let was = cx.in_canvas;
    cx.in_canvas = false;
    let lines = cx.sub(&items, 4096, &modes, &c.span);
    if lines.len() > 1 && !cx.measuring {
        cx.diag(
            Diag::warning(
                diag::LENGTH_NEEDED,
                c.span.clone(),
                format!(
                    "`draw text` without `w=` is one line: the other {} left out",
                    if lines.len() == 2 {
                        "line is".to_owned()
                    } else {
                        format!("{} lines are", lines.len() - 1)
                    }
                ),
            )
            .help("give `w=` for a block of text, its lines as written"),
        );
    }
    let t = first_line_letters(&lines, cx);
    cx.in_canvas = was;
    let rot: u32 = a.get("rotate").and_then(|r| r.parse().ok()).unwrap_or(0);
    let t = t.rotated(rot);
    let dx = match a.get("align").unwrap_or("left") {
        "center" => t.w as f64 / 2.0,
        "right" => t.w as f64,
        _ => 0.0,
    };
    let (tx, ty) = (
        (d.x - dx).round() as i64,
        (d.y - t.h as f64 / 2.0).round() as i64,
    );
    if a.get("bg") == Some("paper") {
        bmp.fill_rect(tx, ty, t.w as i64, t.h as i64, false);
    }
    bmp.blit(&t, tx, ty);
}

/// The first of `lines` as a picture of its letters, as wide as the widest
/// line. It's the letters' own height (a line's spacing below them isn't
/// text): 24 dots at the line's tallest size. Ink that reaches past them (a
/// Thai tone mark stacked over a vowel, an accent over a capital) is kept,
/// with as much room on the other side, so the letters stay centred.
fn first_line_letters(lines: &[Piece], cx: &mut Cx) -> Bitmap {
    let tw = lines
        .iter()
        .map(|p| {
            if let Piece::Line(l) = p {
                l.content_width()
            } else {
                0
            }
        })
        .max()
        .unwrap_or(0)
        .max(1);
    match lines.first() {
        Some(Piece::Line(l)) => {
            let p = cx.printer().clone();
            let sh = l.tallest();
            let d = crate::plan::draw_line(
                &crate::layout::TextLine {
                    width: tw,
                    ..l.clone()
                },
                tw,
                &p,
            );
            let letters = ((24 * sh + 50) / 100) as i64;
            let past = d
                .ink
                .map_or(0, |(a, b)| (-a).max(b - letters).max(0))
                .min(d.above as i64) as usize;
            d.bmp
                .crop(0, d.above - past, tw, (letters as usize + 2 * past).max(1))
        }
        _ => {
            let full = crate::draw::stack(&lines[..lines.len().min(1)], tw, cx);
            full.crop(0, 0, tw, 24.min(full.h).max(1))
        }
    }
}

/// `points="x,y x,y …"`, in dots.
fn points(v: Option<&str>, cx: &Cx, w: usize, h: usize) -> Vec<(f64, f64)> {
    v.unwrap_or("")
        .split_whitespace()
        .filter_map(|p| {
            let (px, py) = p.split_once(',')?;
            let lx = parse_length(px)?;
            let ly = parse_length(py)?;
            Some((
                cx.length(lx, crate::layout::Axis::Across, w) as f64,
                cx.length(ly, crate::layout::Axis::Down, h) as f64,
            ))
        })
        .collect()
}

/// The `arrow=` option, or `None` for no arrowheads.
fn arrows(a: &crate::features::Args, cx: &Cx) -> Option<Arrows> {
    let (start, end) = match a.get("arrow").unwrap_or("none") {
        "start" => (true, false),
        "end" => (false, true),
        "both" => (true, true),
        _ => return None,
    };
    let min_len = cx.length(Length::Mm(3.0), crate::layout::Axis::Across, 0) as f64;
    Some(Arrows {
        start,
        end,
        min_len,
    })
}

/// Text drawn in a canvas, without any `{raw}` in it: raw bytes can't go
/// inside a picture, so each is reported.
fn without_raw(items: &[Item], cx: &mut Cx) -> Vec<Item> {
    let mut out = Vec::new();
    for i in items {
        match i {
            Item::Call(c) if c.name == "raw" => cx.diag(
                Diag::error(
                    diag::RAW_IN_CANVAS,
                    c.span.clone(),
                    "`{raw}` can't go inside a canvas",
                )
                .help("a canvas is drawn as an image; put the raw bytes before or after it"),
            ),
            Item::Seal(inner) => out.push(Item::Seal(without_raw(inner, cx))),
            other => out.push(other.clone()),
        }
    }
    out
}

/// A circle or ellipse: its fill alone with `stroke=0`, else with its edge.
fn ellipse_shape(bmp: &mut Bitmap, d: &Drawing, e: Ellipse) {
    if d.line {
        double_ellipse_or(bmp, e, d.style, d.stroke, d.fill);
    } else {
        bmp.fill_ellipse(e.cx, e.cy, e.rx, e.ry, d.fill);
    }
}

/// Ellipse `e`. A double line is drawn with both its lines inside the
/// radii, as a single line is; the fill reaches the outer one.
fn double_ellipse_or(bmp: &mut Bitmap, e: Ellipse, style: LineStyle, stroke: f64, fill: Fill) {
    if style == LineStyle::Double {
        let d = Bitmap::double_overhang(stroke);
        bmp.fill_ellipse(e.cx, e.cy, e.rx, e.ry, fill);
        let inside = Ellipse {
            rx: (e.rx - d).max(1.0),
            ry: (e.ry - d).max(1.0),
            ..e
        };
        bmp.ellipse(inside, style, stroke, Fill::None);
    } else {
        bmp.ellipse(e, style, stroke, fill);
    }
}

#[cfg(test)]
mod tests {
    /// A double rect, circle or ellipse keeps both its lines inside its
    /// bounds, as a single line does, so at a canvas's edge none is cut.
    #[test]
    fn double_lines_stay_inside_the_shape() {
        for (shape, want) in [
            (
                "{draw rect x=10dots y=10dots w=100dots h=50dots style=double}",
                (10, 10, 100, 50),
            ),
            (
                "{draw rect x=10dots y=10dots w=100dots h=50dots corner=12dots style=double}",
                (10, 10, 100, 50),
            ),
            (
                "{draw circle x=60dots y=50dots r=30dots style=double fill=dots}",
                (30, 20, 60, 60),
            ),
            (
                "{draw ellipse x=60dots y=50dots w=80dots h=40dots style=double}",
                (20, 30, 80, 40),
            ),
            (
                "{draw rect x=0 y=0 w=100% h=100% style=double stroke=4dots}",
                (0, 0, 200, 100),
            ),
        ] {
            let src = format!("{{canvas width=200dots height=100dots}}{shape}{{/canvas}}\n");
            let mut o = crate::Options::default();
            o.printer.preview_lead = false;
            let out = crate::compile(&src, &o);
            assert!(out.diags.is_empty(), "{:?}", out.diags);
            let b = crate::preview::render(&out.bytes, &o.printer);
            let got = b.ink_bounds().unwrap();
            let near = |a: usize, b: usize| a.abs_diff(b) <= 1;
            assert!(
                near(got.0, want.0)
                    && near(got.1, want.1)
                    && near(got.2, want.2)
                    && near(got.3, want.3),
                "{shape}: ink at {got:?}, wanted {want:?}"
            );
        }
    }
}
