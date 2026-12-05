//! `{box}`: a border round some content.

use crate::diag::{self, did_you_mean, Diag};
use crate::draw::{
    chars, fill_area, inside_border, line_style, stack_at, stack_top, Chars, BORDERS,
};
use crate::features::{opt, Call, Feature, Kind, Opt, Ty};
use crate::layout::{pad_arg, Axis, CellFont, Cx, Inline, Item, Look, Pad, Piece, TextLine};
use crate::modes::Align;
use crate::plan::why::{self, Reason};
use crate::plan::{render_line, BOX_PITCH};
use crate::raster::{Bitmap, Fill, Rect};

pub struct Boxed;

const OPTS: &[Opt] = &[
    opt("border", Ty::Choice(BORDERS), Some("single"), "Border style."),
    opt("pad", Ty::Pad, Some("0,1"), "Space inside the border, CSS-style: `pad=1,2` leaves a line above and below and `2ch` at each side.")
        ,
    opt("width", Ty::Text, None, "How wide, border included, to the dot: a width that isn't whole `ch` (`40mm` is 320 dots) makes the box drawn. `fit` is as wide as the content (and the title). Default: the full width.")
        .shows("a length, `%`, or `fit`"),
    opt("title", Ty::Text, None, "Text set into the top border. Too long for the box, it's cut to fit, with a warning."),
    opt("title-ends", Ty::Text, Some("none"), "Marks either side of the title. `bar` joins the border.")
        .shows("`none` `bar` `slash` `bracket` `angle`, or a quoted pair like `\"( )\"`")
        ,
    opt("title-align", Ty::Choice(&["left", "center", "right"]), Some("left"), "Where the title sits. Unless this is given, a title starts at the right under `dir=rtl`, or with `dir=auto` when it starts with Hebrew or Arabic."),
    opt("fill", Ty::Choice(Fill::NAMES), Some("none"), "A pattern behind the content, up to the border. `black` prints the text white; `paper` covers a layer behind the box. On trial."),
    opt("corners", Ty::Choice(&["square", "rounded"]), Some("square"), "Rounds a box with no border. `border=rounded` implies it."),
];

impl Feature for Boxed {
    fn name(&self) -> &'static str {
        "box"
    }
    fn doc(&self) -> &'static str {
        include_str!("box.md")
    }
    fn folder(&self) -> &'static str {
        "boxes"
    }
    fn kind(&self) -> Kind {
        Kind::Block
    }
    fn summary(&self) -> &'static str {
        "A border round some content, with an optional title."
    }
    fn options(&self) -> &'static [Opt] {
        OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        cx.flush();
        let a = &call.args;
        let mut border = a.get("border").unwrap_or("single").to_owned();
        let never = cx.style_with(&a.modes).raster == crate::modes::RasterMode::Never;
        if never {
            border = undrawn(call, border, cx);
        }
        let has_border = border != "none";
        let bw = if has_border { 12 } else { 0 };
        let (pad, mut rounded) = pad_of(call, cx);
        check_title_ends(call, cx);
        let avail = cx.width;
        let Some((outer, inner, off_grid)) = box_width(call, bw, &pad, cx) else {
            return;
        };
        let title = a
            .get("title")
            .filter(|_| has_border)
            .map(|t| fitted_title(t, outer, call, cx));
        let pieces = cx.sub(&call.children, inner, &a.modes, &call.span);
        let g = Geo {
            outer,
            inner,
            avail,
            has_border,
            bw,
            pad,
            border,
            title,
            off_grid,
            edge: Look {
                never_raster: never,
                ..Look::plain()
            },
        };
        // A cut splits the box: each part is a whole box, with the cut
        // between. Only a part printed as text rounds a top or bottom `pad`
        // length to whole lines, so the first one that is says so.
        let mut draw_part = |part: Vec<Piece>, first: bool, cx: &mut Cx| {
            if draw(call, cx, part, &g, first) == Form::Text {
                for d in rounded.drain(..) {
                    cx.diag(d);
                }
            }
        };
        let mut part = Vec::new();
        let mut first = true;
        for p in pieces {
            if let Piece::Cut { .. } = p {
                draw_part(std::mem::take(&mut part), first, cx);
                first = false;
                cx.push(p);
            } else {
                part.push(p);
            }
        }
        if first || !part.is_empty() {
            draw_part(part, first, cx);
        }
    }
}

/// How a box, or a part of one, was printed.
#[derive(PartialEq)]
enum Form {
    /// As lines of text, its border in the printer's characters.
    Text,
    /// Drawn, as one picture.
    Picture,
}

/// Report a `title-ends=` that isn't a pair of ends.
fn check_title_ends(call: &Call, cx: &mut Cx) {
    let a = &call.args;
    let Some(e) = a.get("title-ends") else { return };
    if e == "none" || has_ends(e) {
        return;
    }
    let d = Diag::error(
        diag::BAD_VALUE,
        a.span("title-ends", &call.span),
        format!("`{e}` isn't a pair of title ends"),
    );
    cx.diag(match did_you_mean(e, ["none", "bar", "slash", "bracket", "angle"]) {
        Some(s) => d.help(format!("did you mean `{s}`? It's taken as `none`")),
        None => d.help("use `bar`, `slash`, `bracket`, `angle`, or two characters with a space between, quoted: `\"( )\"`; it's taken as `none`"),
    });
}

/// How wide the box is, and how wide inside its border (`bw` dots at each
/// side) and padding, in dots: its `width=` to the dot, or all the room in
/// whole `ch`. A `width=` that isn't whole `ch` comes back too, as written:
/// such a box is drawn. `None`, with an error, if that leaves no room for
/// content.
fn box_width(
    call: &Call,
    bw: usize,
    pad: &Pad,
    cx: &mut Cx,
) -> Option<(usize, usize, Option<String>)> {
    let a = &call.args;
    // The padding at the sides, in dots.
    let padx = (pad.left + pad.right) * 12;
    let avail = cx.width;
    // Measured (a table sizing a column, a turn finding its length), a
    // box that fills the room or part of it is as wide as its content,
    // as a rule takes none.
    let fills = a.get("width").is_none_or(|v| {
        matches!(
            crate::layout::parse_length(v),
            Some(crate::layout::Length::Pct(_))
        )
    });
    let fit = a.get("width") == Some("fit") || (fills && cx.measuring);
    let mut outer = if fit {
        let nat = cx.natural_width(&call.children, &a.modes, &call.span);
        // Wide enough for the title too: corners, a line each side, the spaces round it, and any ends.
        let ends = a
            .get("title-ends")
            .map_or(0, |e| usize::from(has_ends(e)) * 2);
        let title = a
            .get("title")
            .map_or(0, |t| (t.chars().count() + 6 + ends) * 12);
        // Proportional (outline font) text needn't end on the
        // character grid: round up, so the widest line still fits.
        (nat + 2 * bw + padx).max(title).div_ceil(12) * 12
    } else {
        match a.get("width") {
            Some(v) => cx
                .length_arg(v, Axis::Across, avail, &a.span("width", &call.span))
                .unwrap_or(avail),
            None => avail,
        }
    };
    let off_grid = off_grid_width(call, fit, outer, cx);
    if off_grid.is_none() {
        outer = (outer.min(avail) / 12) * 12;
    }
    let inner = outer.saturating_sub(2 * bw + padx);
    if inner >= 12 {
        return Some((outer, inner, off_grid));
    }
    let least = (2 * bw + padx + 12) / 12;
    let at = if a.get("width").is_some() {
        a.span("width", &call.span)
    } else {
        call.span.clone()
    };
    let help = if least * 12 > avail {
        "the border and `pad` leave no room here: use less `pad`, or `border=none`".to_owned()
    } else if padx > 0 {
        format!("make it at least `width={least}ch`, or use less `pad`")
    } else {
        format!("make it at least `width={least}ch`")
    };
    cx.diag(
        Diag::error(
            diag::DOES_NOT_FIT,
            at,
            "the box is too narrow for any content",
        )
        .help(help),
    );
    None
}

/// The box's `width=` as written, when it's `outer` dots, which aren't whole
/// `ch`, and fits the room: the box is drawn that wide. With raster=never it
/// can't be, so it's `None` and the box is rounded down, with a warning.
fn off_grid_width(call: &Call, fit: bool, outer: usize, cx: &mut Cx) -> Option<String> {
    let a = &call.args;
    let w = a
        .get("width")
        .filter(|_| !fit && outer <= cx.width && !outer.is_multiple_of(12))?;
    if cx.style_with(&a.modes).raster != crate::modes::RasterMode::Never {
        return Some(w.to_owned());
    }
    if !cx.measuring {
        cx.diag(
            Diag::warning(
                diag::CANNOT_DRAW,
                a.span("width", &call.span),
                format!(
                    "this box needs drawing (`width={w}` isn't whole characters), and raster=never forbids it: it's {}ch ({} dots) wide, not {outer} dots",
                    outer / 12,
                    outer / 12 * 12
                ),
            )
            .help("allow drawing here (`raster=auto`), or give a width in whole characters (`ch`)"),
        );
    }
    None
}

/// Under raster=never, a box's border as the nearest the printer's
/// characters make: `single` for one that's drawn. A border that's drawn,
/// a fill and rounded corners are each warned of; the box has none of them.
fn undrawn(call: &Call, border: String, cx: &mut Cx) -> String {
    let a = &call.args;
    let mut warn = |opt: &str, why: String, what: &str, instead: &str| {
        if !cx.measuring {
            cx.diag(
                Diag::warning(
                    diag::CANNOT_DRAW,
                    a.span(opt, &call.span),
                    format!("this box needs drawing ({why}), and raster=never forbids it: {what}"),
                )
                .help(format!("allow drawing here (`raster=auto`), or {instead}")),
            );
        }
    };
    if let Some(f) = a.get("fill").filter(|f| *f != "none") {
        warn(
            "fill",
            format!("`fill={f}`"),
            "it has no fill",
            "leave out `fill`",
        );
    }
    if a.get("corners") == Some("rounded") {
        warn(
            "corners",
            "`corners=rounded`".to_owned(),
            "its corners are square",
            "leave out `corners`",
        );
    }
    if matches!(border.as_str(), "single" | "double" | "none") {
        return border;
    }
    warn(
        "border",
        format!("`border={border}` isn't in the printer's characters"),
        "its border is `single`",
        "use `border=single` or `border=double`",
    );
    "single".to_owned()
}

/// The title as it fits the top border of a box `outer` dots wide: one too
/// long is cut, keeping a line and a space at each side, with a warning.
fn fitted_title(t: &str, outer: usize, call: &Call, cx: &mut Cx) -> String {
    let a = &call.args;
    let ends = usize::from(a.get("title-ends").is_some_and(has_ends)) * 2;
    let room = (outer / 12).saturating_sub(6 + ends);
    if t.chars().count() <= room {
        return t.to_owned();
    }
    let cut: String = t
        .chars()
        .take(room)
        .collect::<String>()
        .trim_end()
        .to_owned();
    cx.diag(
        Diag::warning(
            diag::DOES_NOT_FIT,
            a.span("title", &call.span),
            format!("the title is cut to `{cut}`: the box has room for {room} characters"),
        )
        .help("shorten the title, or widen the box (`width=fit` makes room for it)"),
    );
    cut
}

/// A box's size, worked out once and shared by its parts.
struct Geo {
    outer: usize,
    inner: usize,
    avail: usize,
    has_border: bool,
    bw: usize,
    pad: Pad,
    border: String,
    title: Option<String>,
    /// The `width=` as written, when it isn't whole `ch`: the box is drawn
    /// that wide.
    off_grid: Option<String>,
    /// How the border's characters look: under raster=never, they print as
    /// near as native allows, as the content does.
    edge: Look,
}

/// Draw one box (or one part of a box split by a cut) around `pieces`, and
/// say how it was printed. Only the first part has the title.
fn draw(call: &Call, cx: &mut Cx, pieces: Vec<Piece>, g: &Geo, first: bool) -> Form {
    let s = box_style(call, g, first, cx);
    if g.edge.never_raster {
        push_undrawn(call, pieces, g, &s, cx);
        return Form::Text;
    }
    let outline_title = s
        .title
        .as_deref()
        .is_some_and(|t| title_needs_drawing(t, cx));
    // Spaced lines (`spacing=`) are drawn as such in a box that's drawn
    // anyway (a fill); a border of box-drawing characters joins only with
    // its lines 24 dots apart, so a box with one whose lines are spaced
    // otherwise is drawn too.
    let spacings = line_spacings(&pieces);
    let spaced = spacings.iter().any(Option::is_some);
    let spread = g.has_border && spacings.iter().any(|s| s.is_some_and(|s| s != BOX_PITCH));
    let reaching = reaches_past_line(&pieces, g, chars(&g.border).v, cx.printer());
    // Raw bytes in a box of text go out in place, between its lines.
    // Text taller than one line (`{big}`) can't sit between single-height
    // border characters, so such a box is drawn instead.
    let all_text = !outline_title
        && g.off_grid.is_none()
        && !reaching
        && !(s.drawn && spaced)
        && !spread
        && pieces.iter().all(|p| match p {
            Piece::Line(l) => l.cells.iter().all(|c| c.size_h() <= 100) && l.field_room() == 0,
            Piece::Raw(..) => true,
            _ => false,
        });

    let (bmp, why) = if !all_text {
        // Pictures inside: draw everything.
        let why = why_drawn(&pieces, &s, outline_title, reaching, spread)
            .map_or_else(|| off_grid_why(g), str::to_owned);
        let cause = if s.forced {
            why::RASTER_ALWAYS
        } else {
            why::BOX
        };
        (draw_box(call, &pieces, g, &s, cx), Reason::new(cause, why))
    } else {
        let rows = text_rows(&pieces, g, &s, &spacings);
        if !s.drawn {
            push_native(rows, g, s.align, call.span.line, cx);
            return Form::Text;
        }
        // Filled: draw the composed lines, then the pattern.
        warn_raws_ignored(&rows.raws, s.fill, cx);
        let why = if s.fill == Fill::None && s.forced {
            Reason::new(why::RASTER_ALWAYS, "raster=always")
        } else {
            Reason::new(why::BOX, "box with a fill")
        };
        (draw_text_rows(&rows, g, &s, call.span.line, cx), why)
    };
    cx.push(Piece::Pic {
        bmp,
        align: s.align,
        why,
        at: cx.at(),
        unturned: None,
    });
    Form::Picture
}

/// Under raster=never, the box that would be drawn for its content prints
/// as text all the same: text taller than a line has the border break
/// beside it, lines spaced apart are a line apart so the border joins, and
/// what isn't text (a QR code, a feed) goes out in place between its rows.
/// Each is warned of. Text the printer lacks prints as near as it allows,
/// with a warning when it's sent; so does a title in an outline font.
fn push_undrawn(call: &Call, pieces: Vec<Piece>, g: &Geo, s: &BoxStyle, cx: &mut Cx) {
    let spacings = line_spacings(&pieces);
    let tall = pieces
        .iter()
        .any(|p| matches!(p, Piece::Line(l) if l.cells.iter().any(|c| c.size_h() > 100)));
    let spread = g.has_border && spacings.iter().any(|s| s.is_some_and(|s| s != BOX_PITCH));
    let other = pieces.iter().find_map(|p| match p {
        Piece::Native(_) => Some("a barcode or QR code"),
        Piece::Pic { .. } => Some("a picture"),
        Piece::Feed(_) => Some("a feed"),
        _ => None,
    });
    let mut warn = |why: &str, what: &str| {
        if !cx.measuring {
            cx.diag(
                Diag::warning(
                    diag::CANNOT_DRAW,
                    call.span.clone(),
                    format!("this box needs drawing ({why}), and raster=never forbids it: {what}"),
                )
                .help("allow drawing here (`raster=auto`)"),
            );
        }
    };
    if g.has_border && tall {
        warn(
            "it holds text taller than a line",
            "its border breaks beside it",
        );
    }
    if spread {
        warn(
            "its lines are spaced apart",
            "they're a line apart, so its border joins",
        );
    }
    if let Some(what) = other.filter(|_| g.has_border) {
        warn(
            &format!("it holds {what}"),
            "that goes out between its lines, breaking its border",
        );
    }
    let mut rows = text_rows(&pieces, g, s, &spacings);
    if spread {
        rows.spacing.fill(None);
    }
    push_native(rows, g, s.align, call.span.line, cx);
}

/// A box of text as rows of characters: its border, padding and content.
struct TextRows {
    /// Each row, and its spacing: a content line keeps its own.
    lines: Vec<Vec<Inline>>,
    spacing: Vec<Option<usize>>,
    /// The source line of each content row, for problems found later; a
    /// border or padding row has none.
    source: Vec<Option<usize>>,
    /// Raw bytes in the box, each with the row it goes out before; under
    /// raster=never, anything else that isn't text too.
    raws: Vec<(usize, Piece)>,
    /// How many rows of padding there are above and below the content.
    n_top: usize,
    n_bottom: usize,
}

/// The rows of a box whose content is all lines of text: the top border
/// with its title, the padding, each line between the sides, the bottom
/// border. `spacings` is each content line's spacing.
fn text_rows(pieces: &[Piece], g: &Geo, s: &BoxStyle, spacings: &[Option<usize>]) -> TextRows {
    let (c, plain, pad) = (chars(&g.border), g.edge, g.pad);
    let mut lines: Vec<Vec<Inline>> = Vec::new();
    let mut spacing: Vec<Option<usize>> = Vec::new();
    if g.has_border {
        lines.push(top_line(
            &c,
            g.outer / 12,
            s.title.as_deref(),
            s.ends,
            &s.title_align,
            plain,
        ));
        spacing.push(None);
    }
    // Padding lines are spaced like the content next to them.
    let (first, last) = (
        spacings.first().copied().flatten(),
        spacings.last().copied().flatten(),
    );
    // Drawn (a fill), a top or bottom given as a length is one blank
    // line, made that many dots tall when it's drawn; native, it's whole
    // lines.
    let (n_top, n_bottom) = if s.drawn {
        (
            pad.top_dots.map_or(pad.top, |d| usize::from(d > 0)),
            pad.bottom_dots.map_or(pad.bottom, |d| usize::from(d > 0)),
        )
    } else {
        (pad.top, pad.bottom)
    };
    for _ in 0..n_top {
        lines.push(blank_row(g, c.v));
    }
    spacing.resize(lines.len(), first);
    let mut source = vec![None; lines.len()];
    let mut raws: Vec<(usize, Piece)> = Vec::new();
    for p in pieces {
        if let Piece::Line(tl) = p {
            spacing.push(tl.spacing);
            source.push((tl.line > 0).then_some(tl.line));
            lines.push(content_row(tl, g, c.v));
        } else {
            raws.push((lines.len(), p.clone()));
        }
    }
    for _ in 0..n_bottom {
        lines.push(blank_row(g, c.v));
    }
    spacing.resize(lines.len(), last);
    if g.has_border {
        let mut l = vec![Inline::Ch(c.bl, plain)];
        l.extend(std::iter::repeat_n(
            Inline::Ch(c.h, plain),
            g.outer / 12 - 2,
        ));
        l.push(Inline::Ch(c.br, plain));
        lines.push(l);
    }
    spacing.resize(lines.len(), None);
    source.resize(lines.len(), None);
    TextRows {
        lines,
        spacing,
        source,
        raws,
        n_top,
        n_bottom,
    }
}

/// Print a box's rows as lines of text, its raw bytes in place between
/// them. A content row keeps its own source line; the rest are the box's,
/// `line`.
fn push_native(rows: TextRows, g: &Geo, align: Align, line: usize, cx: &mut Cx) {
    let mut raws = rows.raws.into_iter().peekable();
    let each = rows.lines.into_iter().zip(rows.spacing).zip(rows.source);
    for (i, ((l, spacing), source)) in each.enumerate() {
        while let Some((_, r)) = raws.next_if(|(at, _)| *at == i) {
            cx.push(r);
        }
        cx.push(Piece::Line(TextLine {
            cells: l,
            align,
            width: g.avail,
            line: source.unwrap_or(line),
            spacing,
            rtl: false,
            written: None,
        }));
    }
}

/// Raw bytes can't go out inside a picture: say they're left out of a box
/// of text that's drawn.
fn warn_raws_ignored(raws: &[(usize, Piece)], fill: Fill, cx: &mut Cx) {
    for (_, r) in raws {
        if let Piece::Raw(_, at) = r {
            cx.diag(
                Diag::warning(
                    diag::MISPLACED,
                    at.clone(),
                    if fill == Fill::None {
                        "raw bytes inside a box drawn as a picture are ignored"
                    } else {
                        "raw bytes inside a filled box are ignored"
                    },
                )
                .help("put them after the box"),
            );
        }
    }
}

/// A box of text as a picture: its rows drawn as their characters, so it's
/// the size it would be native, then its fill.
fn draw_text_rows(rows: &TextRows, g: &Geo, s: &BoxStyle, line: usize, cx: &Cx) -> Bitmap {
    let (outer, has_border, bw, pad) = (g.outer, g.has_border, g.bw, g.pad);
    let mut drawn: Vec<Bitmap> = rows
        .lines
        .iter()
        .map(|l| {
            render_line(
                &TextLine {
                    cells: l.clone(),
                    align: Align::Left,
                    width: outer,
                    line,
                    spacing: None,
                    rtl: false,
                    written: None,
                },
                outer,
                cx.printer(),
            )
        })
        .collect();
    // A padding line given as a length is made that tall: the blank
    // line (its border characters) repeated down, then cut.
    let edge = usize::from(has_border);
    let exact = [
        (pad.top_dots.filter(|_| rows.n_top > 0), edge),
        (
            pad.bottom_dots.filter(|_| rows.n_bottom > 0),
            drawn.len().saturating_sub(1 + edge),
        ),
    ];
    for (dots, i) in exact {
        if let Some(d) = dots {
            let line = &drawn[i];
            let mut b = Bitmap::new(line.w, d);
            let mut y = 0;
            while y < d && line.h > 0 {
                b.blit(line, 0, y as i64);
                y += line.h;
            }
            drawn[i] = b;
        }
    }
    let h: usize = drawn.iter().map(|r| r.h).sum();
    let mut bmp = Bitmap::new(outer, h);
    let mut y = 0;
    for r in &drawn {
        bmp.blit(r, 0, y as i64);
        y += r.h;
    }
    if s.middle {
        let (above, below) = if has_border {
            (drawn[0].h, drawn[drawn.len() - 1].h)
        } else {
            (0, 0)
        };
        centre_inside(&mut bmp, bw, above, outer - 2 * bw, h - above - below);
    }
    fill_inside(
        &mut bmp,
        has_border,
        s.title.is_some(),
        cx.pitch(),
        s.rounded,
        s.fill,
    );
    bmp
}

/// The box as a picture, drawn round its content: for a box that holds
/// something its border characters can't sit beside.
fn draw_box(call: &Call, pieces: &[Piece], g: &Geo, s: &BoxStyle, cx: &mut Cx) -> Bitmap {
    let (outer, has_border, bw, pad) = (g.outer, g.has_border, g.bw, g.pad);
    // Inside a border, lines are as far apart as a native box's, whose
    // border characters join only 24 dots apart: so a box is as tall
    // drawn as native.
    let pitch = if has_border { BOX_PITCH } else { cx.pitch() };
    let content = stack_at(pieces, g.inner, pitch, cx);
    // Padding lines are spaced like the content.
    let pad_h = line_spacings(pieces)
        .first()
        .copied()
        .flatten()
        .unwrap_or(pitch);
    let edge = if has_border { pitch } else { 0 };
    let top = edge + pad.drawn_top(pad_h);
    let h = top + content.h + pad.drawn_bottom(pad_h) + edge;
    let mut bmp = Bitmap::new(outer, h);
    bmp.blit(&content, (bw + pad.left * 12) as i64, top as i64);
    if s.middle {
        centre_inside(&mut bmp, bw, edge, outer - 2 * bw, h - 2 * edge);
    }
    // A title whose ink reaches above its line, and how far: the box is
    // that much taller, so it isn't cut.
    let mut title_above: Option<(Bitmap, i64, usize)> = None;
    if has_border {
        border_line(&mut bmp, &g.border, s.rounded, pitch);
        if let Some(t) = &s.title {
            title_above = draw_title(&mut bmp, call, t, s, pitch, cx);
        }
    }
    if s.fill != Fill::None {
        fill_inside(
            &mut bmp,
            has_border,
            s.title.is_some(),
            pitch,
            s.rounded,
            s.fill,
        );
    }
    if let Some((img, x, up)) = title_above {
        let mut taller = Bitmap::new(bmp.w, bmp.h + up);
        taller.blit(&bmp, 0, up as i64);
        taller.blit(&img, x, 0);
        bmp = taller;
    }
    bmp
}

/// Draw a box's border line round `bmp`, in the middle of the edge
/// characters' places (`pitch` dots down, a `ch` across) as the border's
/// characters have it: a solid or double line with square corners, as the
/// characters meet, or any other style with the pen.
fn border_line(bmp: &mut Bitmap, border: &str, rounded: bool, pitch: usize) {
    use crate::raster::LineStyle;
    let (ls, stroke) = line_style(border);
    let sw = stroke as i64;
    let half = (pitch / 2) as i64;
    match ls {
        LineStyle::Solid if !rounded => ring(bmp, sw, half, true),
        // A double line is a ring 6 dots wide with its middle 2 taken out
        // again, as `═` and `║` are: two lines 2 dots apart.
        LineStyle::Double if !rounded => {
            ring(bmp, 6, half, true);
            ring(bmp, 2, half, false);
        }
        _ => {
            let (w, h) = (bmp.w as i64, bmp.h as i64);
            let (x, y) = (6 - sw / 2, half - sw / 2);
            let line = Rect {
                x: x as f64,
                y: y as f64,
                w: (w - 2 * x) as f64,
                h: (h - 2 * y) as f64,
            };
            bmp.rect(
                line,
                if rounded { 10.0 } else { 0.0 },
                ls,
                stroke,
                Fill::None,
            );
        }
    }
}

/// Set (or clear, `ink` false) a ring `t` dots thick round `bmp`, centred
/// where a border character's line prints: 6 dots in from each side, `half`
/// (half the line's pitch) down from the top and up from the bottom.
fn ring(bmp: &mut Bitmap, t: i64, half: i64, ink: bool) {
    let (w, h) = (bmp.w as i64, bmp.h as i64);
    let (x, y) = (6 - t / 2, half - t / 2);
    let (iw, ih) = (w - 2 * x, h - 2 * y);
    bmp.fill_rect(x, y, iw, t, ink);
    bmp.fill_rect(x, h - y - t, iw, t, ink);
    bmp.fill_rect(x, y, t, ih, ink);
    bmp.fill_rect(w - x - t, y, t, ih, ink);
}

/// Set the title into the top border of a drawn box, on a patch of bare
/// paper: laid out like any text in the current font and style. If its ink
/// reaches above its line (`pitch` dots), returns its picture, where it
/// goes across, and how far it reaches.
fn draw_title(
    bmp: &mut Bitmap,
    call: &Call,
    title: &str,
    s: &BoxStyle,
    pitch: usize,
    cx: &mut Cx,
) -> Option<(Bitmap, i64, usize)> {
    let outer = bmp.w;
    let mut text = String::new();
    if let Some(e) = s.ends.0 {
        text.push(e);
    }
    text.push(' ');
    text.push_str(title);
    text.push(' ');
    if let Some(e) = s.ends.1 {
        text.push(e);
    }
    let modes = [
        ("wrap".to_owned(), Some("off".to_owned())),
        ("size".to_owned(), Some("1x".to_owned())),
    ];
    let lines = cx.sub(
        &[Item::Text(text, call.span.clone())],
        outer.saturating_sub(48).max(12),
        &modes,
        &call.span,
    );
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
        .unwrap_or(0);
    if tw == 0 {
        return None;
    }
    let (img, up) = stack_top(&lines[..1], tw, cx);
    let x = match s.title_align.as_str() {
        "center" => (outer.saturating_sub(tw)) / 2,
        "right" => outer.saturating_sub(tw + 32),
        _ => 32,
    } as i64;
    // A little bare paper either side, as the spaces round a mono title give.
    bmp.fill_rect(x - 8, 0, tw as i64 + 16, pitch as i64, false);
    bmp.blit(&img, x, -(up as i64));
    (up > 0).then_some((img, x, up))
}

/// Why a box is drawn as a picture, for `chit explain`; `None` when it's
/// only for a width that isn't whole `ch` ([`off_grid_why`]).
/// `outline_title`: its title can't sit in border characters; `reaching`: a
/// line's ink reaches past its box; `spread`: its lines are spaced apart.
fn why_drawn(
    pieces: &[Piece],
    s: &BoxStyle,
    outline_title: bool,
    reaching: bool,
    spread: bool,
) -> Option<&'static str> {
    Some(if s.forced {
        "raster=always"
    } else if pieces.iter().any(|p| matches!(p, Piece::Feed(_))) {
        "box containing a feed"
    } else if outline_title {
        "box with a title in an outline font"
    } else if !pieces
        .iter()
        .all(|p| matches!(p, Piece::Line(_) | Piece::Raw(..)))
    {
        "box containing a picture"
    } else if !pieces
        .iter()
        .all(|p| !matches!(p, Piece::Line(l) if l.cells.iter().any(|c| c.size_h() > 100)))
    {
        "box containing tall text"
    } else if pieces
        .iter()
        .any(|p| matches!(p, Piece::Line(l) if l.field_room() > 0))
    {
        "box containing a field"
    } else if reaching {
        "box containing text that reaches past its line"
    } else if s.fill != Fill::None {
        "box with a fill"
    } else if spread {
        "box with spaced lines: its border is drawn, to join"
    } else if s.rounded {
        "box with rounded corners"
    } else {
        return None;
    })
}

/// Why a box is drawn when its `width=` isn't whole `ch`, for `chit explain`.
fn off_grid_why(g: &Geo) -> String {
    format!(
        "box `width={}` is {} dots, not whole characters",
        g.off_grid.as_deref().unwrap_or_default(),
        g.outer
    )
}

/// How one box, or one part of a box split by a cut, is to look: its
/// options, under the style in force.
struct BoxStyle {
    fill: Fill,
    /// Rounded corners: `border=rounded`, or `corners=rounded`.
    rounded: bool,
    /// Where the box sits across the room.
    align: Align,
    /// The title (only a box's first part has one), the characters at its
    /// ends, and where it sits along the top border.
    title: Option<String>,
    ends: (Option<char>, Option<char>),
    title_align: String,
    /// `raster=always` is in force for the box (round it, or on it): the
    /// whole box is one picture, its border too, drawn as its characters,
    /// so it's the size it would be native. Set inside the box, it reaches
    /// only the content.
    forced: bool,
    /// The box is a picture whatever is in it: it has a fill, rounded
    /// corners and no border, or `raster=always`.
    drawn: bool,
    /// `valign=middle`: drawn, what's printed is centred in the box's inner
    /// height, padding included. Native, the box keeps its lines as written.
    middle: bool,
}

/// How a box's part is to look. `first`: it's the box's first part, which
/// has the title.
fn box_style(call: &Call, g: &Geo, first: bool, cx: &Cx) -> BoxStyle {
    let a = &call.args;
    let border = g.border.as_str();
    let style = cx.style_with(&a.modes);
    // Under raster=never the box has no fill and square corners
    // ([`undrawn`] says so).
    let never = g.edge.never_raster;
    let fill = Fill::parse(a.get("fill").unwrap_or("none"))
        .filter(|_| !never)
        .unwrap_or(Fill::None);
    let rounded = !never && (border == "rounded" || a.get("corners") == Some("rounded"));
    let title = g.title.clone().filter(|_| first);
    // A right-to-left title starts at the right, unless it's placed: one
    // in a box set right to left (`dir=rtl`), or with `dir=auto`, one whose
    // first letter with a direction is right to left.
    let rtl = title
        .as_deref()
        .is_some_and(|t| crate::writing::runs_rtl(t, style.dir));
    let title_align = if rtl && !a.at.contains_key("title-align") {
        "right"
    } else {
        a.get("title-align").unwrap_or("left")
    }
    .to_owned();
    let forced = style.raster == crate::modes::RasterMode::Always;
    BoxStyle {
        fill,
        rounded,
        align: match cx.style.align {
            Align::Justify => Align::Left,
            x => x,
        },
        title,
        ends: title_ends(a.get("title-ends").unwrap_or("none"), border),
        title_align,
        forced,
        drawn: fill != Fill::None || (rounded && !g.has_border) || forced,
        middle: style.valign == crate::modes::VAlign::Middle,
    }
}

/// A title that can't sit in a line of border characters, so its box is
/// drawn: one in an outline font, which is proportional, or with characters
/// only an outline font has, or that print right to left (Hebrew, Arabic).
fn title_needs_drawing(title: &str, cx: &Cx) -> bool {
    matches!(cx.look().font, CellFont::Outline(_))
        || crate::writing::text_direction(title).is_some()
        || title
            .chars()
            .any(|ch| !cx.look().font.has(ch, &cx.printer().codepages))
}

/// The spacing of each line of text in the box.
fn line_spacings(pieces: &[Piece]) -> Vec<Option<usize>> {
    pieces
        .iter()
        .filter_map(|p| {
            if let Piece::Line(l) = p {
                Some(l.spacing)
            } else {
                None
            }
        })
        .collect()
}

/// A content line as a row of the box: the border characters (`v`), the
/// padding, and the line padded out to the inside width.
fn content_row(tl: &TextLine, g: &Geo, v: char) -> Vec<Inline> {
    let (padl, padr) = (g.pad.left * 12, g.pad.right * 12);
    let plain = g.edge;
    let mut l = Vec::new();
    if g.has_border {
        l.push(Inline::Ch(v, plain));
    }
    if padl > 0 {
        l.push(Inline::Gap(padl));
    }
    l.extend(
        TextLine {
            width: g.inner,
            ..tl.clone()
        }
        .padded(),
    );
    if padr > 0 {
        l.push(Inline::Gap(padr));
    }
    if g.has_border {
        l.push(Inline::Ch(v, plain));
    }
    l
}

/// A row of the box with nothing in it, for its padding above and below:
/// the border characters (`v`) and the room between.
fn blank_row(g: &Geo, v: char) -> Vec<Inline> {
    let plain = g.edge;
    let mut l = Vec::new();
    if g.has_border {
        l.push(Inline::Ch(v, plain));
    }
    l.push(Inline::Gap((g.pad.left + g.pad.right) * 12 + g.inner));
    if g.has_border {
        l.push(Inline::Ch(v, plain));
    }
    l
}

/// Does any line's ink reach past its box (a Thai tone mark stacked over a
/// vowel, an accent over a capital)? Such a line grows to fit it, and
/// border characters beside it wouldn't join, so the box is drawn. It's
/// measured as the row it would print as: with its border characters (`v`)
/// it's spaced as they are, closer than plain text, so ink that fits a line
/// of text may not fit a row of the box.
fn reaches_past_line(
    pieces: &[Piece],
    g: &Geo,
    v: char,
    printer: &crate::settings::Printer,
) -> bool {
    pieces.iter().any(|p| {
        let Piece::Line(l) = p else { return false };
        let row = TextLine {
            cells: content_row(l, g, v),
            width: g.outer,
            ..l.clone()
        };
        crate::plan::reach(&row, printer) != (0, 0)
    })
}

/// Move what's printed in the area at (`x`, `y`), `w` by `h` dots, so
/// that its ink is centred down the area: `valign=middle` in a drawn box.
fn centre_inside(bmp: &mut Bitmap, x: usize, y: usize, w: usize, h: usize) {
    let area = bmp.crop(x, y, w, h);
    if let Some(dy) = area.ink_centred(h) {
        bmp.fill_rect(x as i64, y as i64, w as i64, h as i64, false);
        bmp.blit(&area, x as i64, y as i64 + dy);
    }
}

/// Fill the inside of a box, once its border (and title) are drawn: right up
/// to the border, with the same white gap at every side. A title keeps its
/// line clear.
fn fill_inside(
    bmp: &mut Bitmap,
    has_border: bool,
    titled: bool,
    pitch: usize,
    rounded: bool,
    fill: Fill,
) {
    let (x, mut y, w, mut h) = if has_border {
        inside_border(bmp, 12, pitch)
    } else {
        (0, 0, bmp.w, bmp.h)
    };
    if has_border && titled && y < pitch {
        h = h.saturating_sub(pitch - y);
        y = pitch;
    }
    fill_area(bmp, x, y, w, h, if rounded { 8 } else { 0 }, fill);
}

/// The box's `pad=`, or the default if it isn't one (reported). The old
/// `across|down` form gets a hint with the value in the new order.
/// With it, the warnings that its top or bottom is rounded to whole lines,
/// for a native box to give.
fn pad_of(call: &Call, cx: &mut Cx) -> (Pad, Vec<Diag>) {
    let a = &call.args;
    let v = a.get("pad").unwrap_or("0,1");
    let at = a.span("pad", &call.span);
    if let Some((x, y)) = v.split_once('|') {
        cx.diag(
            Diag::error(
                diag::BAD_VALUE,
                at,
                format!("`{v}` is the old across|down form: `pad=` is in CSS order now"),
            )
            .help(format!(
                "write `{},{}` (top and bottom first, then left and right); it's taken as `0,1`",
                y.trim(),
                x.trim()
            )),
        );
        return (Pad::DEFAULT, Vec::new());
    }
    let mut rounded = Vec::new();
    let pad = pad_arg(cx, v, &at, "`0,1`", &mut rounded).unwrap_or(Pad::DEFAULT);
    (pad, rounded)
}

/// Does `title-ends=` give ends: a named pair or a custom one?
fn has_ends(v: &str) -> bool {
    matches!(v, "bar" | "slash" | "bracket" | "angle") || is_pair(v)
}

/// A custom pair of title ends: two characters with a space between.
fn is_pair(v: &str) -> bool {
    let parts: Vec<&str> = v.split_whitespace().collect();
    parts.len() == 2 && parts.iter().all(|p| p.chars().count() == 1)
}

fn title_ends(v: &str, border: &str) -> (Option<char>, Option<char>) {
    match v {
        "none" => (None, None),
        "bar" => {
            let c = chars(border);
            (Some(c.bar.0), Some(c.bar.1))
        }
        "slash" => (Some('/'), Some('/')),
        "bracket" => (Some('['), Some(']')),
        "angle" => (Some('<'), Some('>')),
        custom if is_pair(custom) => {
            let mut parts = custom.split_whitespace();
            (
                parts.next().and_then(|s| s.chars().next()),
                parts.next().and_then(|s| s.chars().next()),
            )
        }
        // Reported where the box is laid out.
        _ => (None, None),
    }
}

fn top_line(
    c: &Chars,
    cols: usize,
    title: Option<&str>,
    ends: (Option<char>, Option<char>),
    talign: &str,
    look: Look,
) -> Vec<Inline> {
    let inner = cols.saturating_sub(2);
    let mut mid: Vec<char> = vec![c.h; inner];
    if let Some(t) = title {
        let mut tt: Vec<char> = Vec::new();
        if let Some(e) = ends.0 {
            tt.push(e);
        }
        tt.push(' ');
        tt.extend(t.chars());
        tt.push(' ');
        if let Some(e) = ends.1 {
            tt.push(e);
        }
        let start = match talign {
            "center" => (inner - tt.len()) / 2,
            "right" => inner.saturating_sub(tt.len() + 1),
            _ => 1.min(inner.saturating_sub(tt.len())),
        };
        for (k, ch) in tt.into_iter().enumerate() {
            mid[start + k] = ch;
        }
    }
    let mut l = vec![Inline::Ch(c.tl, look)];
    l.extend(mid.into_iter().map(|ch| Inline::Ch(ch, look)));
    l.push(Inline::Ch(c.tr, look));
    l
}

#[cfg(test)]
mod tests {
    /// Guards `valign=middle` in a drawn box: the order number's digits sit
    /// evenly in the black block, padding included (within a dot), and the
    /// padding still sets its height: 8 + 60 + 8 dots.
    #[test]
    fn middle_centres_the_letters_in_a_drawn_box() {
        let src = "{center}{box border=none fill=black width=fit pad=8dots,2 valign=middle}{size=2x}•686{/size}{/box}{/center}\n";
        let (h, above, below) = crate::raster::white_on_black_gaps(src);
        assert_eq!(h, 76);
        assert!(
            above.abs_diff(below) <= 1,
            "{above} dots above the digits, {below} below"
        );
    }

    /// Guards a `thick` border's weight and place: drawn round tall or
    /// drawn text, or round a fill, its lines are as thick as the
    /// characters' round plain text (4 dots), across and down, as far in
    /// from the edge, and meet in square corners.
    #[test]
    fn thick_borders_are_as_thick_drawn_as_in_characters() {
        let weights = |src: &str| {
            let mut o = crate::Options::default();
            o.printer.preview_lead = false;
            let out = crate::compile(src, &o);
            assert!(out.diags.is_empty(), "{src}: {:?}", out.diags);
            let b = crate::preview::render(&out.bytes, &o.printer);
            let run = |ink: &dyn Fn(usize) -> bool, n: usize| {
                let start = (0..n).find(|&i| ink(i)).unwrap();
                (start, (start..n).take_while(|&i| ink(i)).count())
            };
            let mid = b.h / 2;
            let (top, down) = run(&|y| b.get(b.w / 2, y), b.h);
            let (left, across) = run(&|x| b.get(x, mid), b.w);
            (down, across, left, b.get(left, top))
        };
        let plain = weights("{box border=thick}plain{/box}\n");
        assert_eq!((plain.0, plain.1, plain.3), (4, 4, true));
        for src in [
            "{box border=thick}{size=2x}tall{/size}{/box}\n",
            "{box border=thick}{font=spleen}drawn{/font}{/box}\n",
            "{box border=thick fill=dots}x{/box}\n",
        ] {
            assert_eq!(weights(src), plain, "{src}");
        }
    }

    /// Guards where a drawn border prints: in every style, its lines are on
    /// the same rows down and columns across as the box characters' lines,
    /// at the top, bottom and left. The drawn box is 60% wide, which isn't
    /// whole characters, so it's drawn.
    #[test]
    fn drawn_borders_sit_where_the_characters_do() {
        let lines = |src: &str| {
            let mut o = crate::Options::default();
            o.printer.preview_lead = false;
            let out = crate::compile(src, &o);
            assert!(out.diags.is_empty(), "{src}: {:?}", out.diags);
            let b = crate::preview::render(&out.bytes, &o.printer);
            let down: Vec<usize> = (0..b.h).filter(|&y| b.get(200, y)).collect();
            let across: Vec<usize> = (0..24).filter(|&x| b.get(x, b.h / 2)).collect();
            (b.h, down, across)
        };
        for border in ["single", "double", "thick", "rounded"] {
            let native = lines(&format!("{{box border={border}}}x{{/box}}\n"));
            let drawn = lines(&format!("{{box border={border} width=60%}}x{{/box}}\n"));
            assert_eq!(drawn, native, "border={border}");
        }
    }
}
