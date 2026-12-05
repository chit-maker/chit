//! `{rule}`: a line across the paper.

use crate::diag::{self, Diag};
use crate::features::{icon, opt, Call, Feature, Kind, Opt, Ty};
use crate::layout::{Axis, CellFont, Cx, Inline, Look, Piece, TextLine};
use crate::modes::{Align, RasterMode};
use crate::raster::{Bitmap, LineStyle};

pub struct Rule;

/// How tall an `icon=` is drawn, in dots.
const ICON: usize = 24;

const STYLES: &[&str] = &[
    "solid", "dashed", "dotted", "double", "thick", "wavy", "zigzag",
];

const OPTS: &[Opt] = &[
    opt(
        "style",
        Ty::Choice(STYLES),
        Some("solid"),
        "Line style. A bare style name works too: `{rule dashed}`.",
    ),
    opt(
        "char",
        Ty::Text,
        None,
        "Repeat this character or pattern instead of drawing a line: `char=*`, `char=-=`.",
    ),
    opt(
        "width",
        Ty::Length,
        None,
        "How long. Default: the full width of the line, box or cell.",
    ),
    opt(
        "align",
        Ty::Choice(&["left", "center", "right"]),
        None,
        "Where a shorter rule sits. Default: the current alignment, or left under `{justify}`.",
    ),
    opt(
        "stroke",
        Ty::Length,
        None,
        "Line thickness, e.g. `stroke=4dots` or `stroke=1mm`.",
    ),
    opt(
        "height",
        Ty::Length,
        None,
        "How much paper the rule takes, the line through its middle. Default: a whole line.",
    ),
    opt(
        "icon",
        Ty::Text,
        None,
        "An icon drawn at the start, e.g. `scissors` for a tear line.",
    )
    .def("icon"),
];

impl Feature for Rule {
    fn name(&self) -> &'static str {
        "rule"
    }
    fn doc(&self) -> &'static str {
        include_str!("rule.md")
    }
    fn kind(&self) -> Kind {
        Kind::Item
    }
    fn summary(&self) -> &'static str {
        "A line across the paper."
    }
    fn options(&self) -> &'static [Opt] {
        OPTS
    }

    fn layout(&self, call: &Call, cx: &mut Cx) {
        cx.flush();
        let avail = cx.width;
        let Some(width) = rule_width(call, cx) else {
            return;
        };
        let align = match call.args.get("align") {
            Some("left") => Align::Left,
            Some("center") => Align::Center,
            Some("right") => Align::Right,
            _ => match cx.style.align {
                Align::Justify => Align::Left,
                x => x,
            },
        };
        let mut line = rule_line(call, cx);
        // raster=never: a rule that would be drawn is made of characters
        // instead, and the warning says what changed.
        if cx.style.raster == RasterMode::Never && (line.pattern.is_none() || line.icon) {
            use_characters(&mut line, call, cx);
        }
        match &line.pattern {
            Some(pat) if !line.icon => push_char_rule(pat, (width, avail), align, call, cx),
            _ => {
                let bmp = draw_rule(&line, width, call, cx);
                cx.push(Piece::Pic {
                    bmp,
                    align,
                    why: crate::plan::Reason::new(crate::plan::why::RULE, why_drawn(&line, call)),
                    at: cx.at(),
                    unturned: None,
                });
            }
        }
    }
}

/// How wide the rule is, in dots: its `width=`, cut to the room here, or
/// all the room. `None` if it has no width, so prints nothing.
fn rule_width(call: &Call, cx: &mut Cx) -> Option<usize> {
    let a = &call.args;
    let avail = cx.width;
    let fill = cx.fill_width();
    let width = match a.get("width") {
        Some(v) => {
            let w = cx
                .length_arg(v, Axis::Across, fill, &call.span)
                .unwrap_or(fill);
            if !cx.measuring && w > avail {
                cx.diag(
                    Diag::warning(diag::DOES_NOT_FIT, a.span("width", &call.span), format!("`width={v}` is wider than the space here: the rule is shortened to fit"))
                        .help("use `width=100%` for the full width"),
                );
            }
            w.min(avail)
        }
        None => fill,
    };
    if width == 0 && !cx.measuring {
        if a.has("width") {
            cx.diag(Diag::warning(
                diag::DOES_NOTHING,
                a.span("width", &call.span),
                "a rule with no width prints nothing",
            ));
        }
        return None;
    }
    Some(width)
}

/// What the rule is made of, from its options: `char=` characters, or a
/// line in its `style=` with its `stroke=` and `height=`. A plain solid or
/// double line is made of the printer's own `─` or `═`.
fn rule_line(call: &Call, cx: &mut Cx) -> RuleLine {
    let a = &call.args;
    let style = LineStyle::parse(a.get("style").unwrap_or("solid")).unwrap_or(LineStyle::Solid);
    let icon = a.has("icon");
    let pattern: Option<Vec<char>> = match a.get("char") {
        Some("") => {
            cx.diag(
                Diag::warning(
                    diag::BAD_VALUE,
                    a.span("char", &call.span),
                    "`char=` is empty: printing an ordinary rule",
                )
                .help("give a character or pattern, e.g. `char=*`"),
            );
            None
        }
        Some(c) => Some(c.chars().collect()),
        None => None,
    };
    // A set stroke needs the drawn line; the characters have their own weight.
    let stroke = a
        .get("stroke")
        .and_then(|v| cx.length_arg(v, Axis::Down, 0, &a.span("stroke", &call.span)));
    if let Some(v) = a.get("stroke") {
        cx.warn_bare_stroke(v, &a.span("stroke", &call.span));
    }
    let height = rule_height(call, cx);
    if pattern.is_some() && !cx.measuring {
        for k in ["stroke", "style", "height"]
            .into_iter()
            .filter(|k| a.at.contains_key(k))
        {
            cx.diag(
                Diag::warning(
                    diag::UNUSED_OPTION,
                    a.span(k, &call.span),
                    format!("a rule of `char=` characters has their own look: `{k}=` is left out"),
                )
                .help(format!(
                    "remove `char=` for a drawn line with `{k}=`, or remove `{k}=`"
                )),
            );
        }
    }
    let plain = !icon && stroke.is_none() && height.is_none();
    let pattern = pattern.or(match style {
        LineStyle::Solid if plain => Some(vec!['─']),
        LineStyle::Double if plain => Some(vec!['═']),
        _ => None,
    });
    RuleLine {
        style,
        pattern,
        icon,
        stroke,
        height,
    }
}

/// The rule's `height=`, in dots, when it's a height of its own: `None` is
/// a whole line, as is one that comes to exactly the line pitch, so
/// `height=1` stays native.
fn rule_height(call: &Call, cx: &mut Cx) -> Option<usize> {
    let a = &call.args;
    match a.get("height") {
        Some(v) if v.trim().ends_with('%') => {
            if !cx.measuring {
                cx.diag(
                    Diag::warning(
                        diag::BAD_VALUE,
                        a.span("height", &call.span),
                        format!(
                            "a rule's height can't be a percentage (`{v}`): it takes a whole line"
                        ),
                    )
                    .help("give it in `mm`, `dots` or `line`s"),
                );
            }
            None
        }
        Some(v) => cx.length_arg(v, Axis::Down, 0, &a.span("height", &call.span)),
        None => None,
    }
    .filter(|&h| h != cx.pitch())
}

/// Make a rule that would be drawn of characters instead, for
/// `raster=never`: the nearest characters to its style, and no icon. The
/// warning says what changed.
fn use_characters(line: &mut RuleLine, call: &Call, cx: &mut Cx) {
    let (pat, what): (&[char], &str) = match line.style {
        LineStyle::Dashed => (&['-'], "`-` characters"),
        LineStyle::Dotted => (&['.'], "`.` characters"),
        LineStyle::Double => (&['═'], "`═` characters"),
        LineStyle::Wavy => (&['~'], "`~` characters"),
        LineStyle::Zigzag => (&['/', '\\'], "`/\\` characters"),
        _ => (&['─'], "a plain native rule"),
    };
    let mut changes = Vec::new();
    if line.pattern.is_none() {
        changes.push(format!("printed as {what}"));
    }
    if line.icon {
        changes.push("its icon left out".to_owned());
    }
    if line.stroke.is_some() && line.pattern.is_none() {
        changes.push("`stroke=` ignored".to_owned());
    }
    if line.height.is_some() && line.pattern.is_none() {
        changes.push("`height=` ignored".to_owned());
    }
    let native_style = matches!(line.style, LineStyle::Solid | LineStyle::Double);
    let why = if !native_style {
        format!(
            "the printer has no {} line",
            call.args.get("style").unwrap_or("such")
        )
    } else if line.stroke.is_some() && line.pattern.is_none() {
        "`stroke=` is drawn exactly".to_owned()
    } else if line.height.is_some() && line.pattern.is_none() {
        "`height=` is drawn".to_owned()
    } else {
        "it starts with an icon".to_owned()
    };
    if !cx.measuring {
        cx.diag(
            Diag::warning(
                diag::CANNOT_DRAW,
                call.span.clone(),
                format!(
                    "this rule needs drawing ({why}), and raster=never forbids it: {}",
                    changes.join(", ")
                ),
            )
            .help("allow drawing here (`raster=auto`), or use a rule the printer has: `{rule}` or `{rule double}`"),
        );
    }
    if line.pattern.is_none() {
        line.pattern = Some(pat.to_vec());
    }
    line.icon = false;
}

/// What a rule is made of.
struct RuleLine {
    style: LineStyle,
    /// The characters it's made of, repeating, or `None` for a drawn line.
    pattern: Option<Vec<char>>,
    /// It starts with an icon, so it's drawn, its characters too.
    icon: bool,
    /// `stroke=`, in dots.
    stroke: Option<usize>,
    /// `height=`, in dots, when it isn't a whole line.
    height: Option<usize>,
}

/// Print a rule of characters as a line of text, `width` dots of it in a
/// room of `avail`: whole characters, the pattern `pat` repeating and cut
/// off at the end. Each is in the current font if it has it (an outline
/// font may not have `─`), otherwise a fallback font or mono.
fn push_char_rule(
    pat: &[char],
    (width, avail): (usize, usize),
    align: Align,
    call: &Call,
    cx: &mut Cx,
) {
    let mut look = cx.look();
    look.set_size((1, 1));
    let mut cells = Vec::new();
    let mut used = 0;
    for &c in pat {
        // Mono stands in for a font that lacks it, so only a character mono lacks too is missing.
        if cx.resolve(c, look).is_none() && !CellFont::A.has(c, &cx.env.printer.codepages) {
            cx.missing_at(c, call.args.span("char", &call.span));
        }
    }
    for &c in pat.iter().cycle() {
        let l = cx.resolve(c, look).unwrap_or(Look {
            font: CellFont::A,
            ..look
        });
        let w = l.advance(c).max(1);
        if used + w > width {
            break;
        }
        used += w;
        cells.push(Inline::Ch(c, l));
    }
    // A line of characters, so it's spaced like one.
    let (spacing, at) = (cx.style.spacing, cx.style.spacing_at.clone());
    let spacing = cx.spacing_for(spacing, &at, &cells);
    cx.push(Piece::Line(TextLine {
        cells,
        align,
        width: avail,
        line: call.span.line,
        spacing,
        rtl: false,
        written: None,
    }));
}

/// The rule as a picture, `width` dots across: its icon, then the line
/// through the middle of its height.
fn draw_rule(line: &RuleLine, width: usize, call: &Call, cx: &mut Cx) -> Bitmap {
    let (style, stroke) = (line.style, line.stroke);
    let weight = stroke.map_or(2, |s| s.max(1));
    // How tall the line's ink is.
    let ink = match style {
        LineStyle::Thick => weight.max(4),
        LineStyle::Double => 2 * (weight + 1) + weight.min(2),
        LineStyle::Wavy | LineStyle::Zigzag => 6 + weight,
        _ => weight,
    };
    let h = drawn_height(line, ink, call, cx);
    let mut bmp = Bitmap::new(width, h);
    let mut x0 = 0.0;
    if line.icon {
        if let Some(ic) = icon::icon_bitmap(&call.children, ICON, cx, &call.span) {
            bmp.blit(&ic, 0, ((h - ic.h.min(h)) / 2) as i64);
            x0 = ic.w as f64 + 6.0;
        }
    }
    // The ink's middle, its top on a whole dot so an odd stroke isn't smeared over two.
    let y = ((h - ink.min(h)) / 2) as f64 + ink as f64 / 2.0;
    match &line.pattern {
        Some(pat) => {
            // A character rule with an icon: draw the characters too.
            let mut x = x0 as i64;
            let font = crate::font::Font::raster(&cx.printer().raster_font);
            for c in pat.iter().cycle() {
                if x + 12 > width as i64 {
                    break;
                }
                bmp.draw_char(font, *c, x, 3, (1, 1), Default::default());
                x += 12;
            }
        }
        None => bmp.line(
            x0,
            y,
            width as f64 - 1.0,
            y,
            style,
            stroke.map_or(2.0, |s| s.max(1) as f64),
        ),
    }
    bmp
}

/// How tall a drawn rule is: one line-pitch unless `height=` says
/// otherwise, never shorter than the line's ink (`ink` dots) or an icon.
/// A `height=` less than that is reported.
fn drawn_height(line: &RuleLine, ink: usize, call: &Call, cx: &mut Cx) -> usize {
    let a = &call.args;
    match line.height {
        None => cx.pitch().max(line.stroke.unwrap_or(0) + 4),
        Some(want) => {
            let (need, what) = if line.icon && ICON > ink {
                (ICON, "its icon")
            } else {
                (ink, "its line")
            };
            if want < need && !cx.measuring {
                let v = a.get("height").unwrap_or_default();
                cx.diag(
                    Diag::warning(
                        diag::DOES_NOT_FIT,
                        a.span("height", &call.span),
                        format!(
                            "`height={v}` is less than {what} needs: the rule is {need} dots tall"
                        ),
                    )
                    .help(format!("give a height of at least {need} dots")),
                );
            }
            want.max(need)
        }
    }
}

/// Why a rule is drawn as a picture, for `chit explain`.
fn why_drawn(line: &RuleLine, call: &Call) -> String {
    let native_style = matches!(line.style, LineStyle::Solid | LineStyle::Double);
    if line.icon {
        "rule with an icon".to_owned()
    } else if native_style && line.stroke.is_none() && line.height.is_some() {
        "rule with a height is drawn".to_owned()
    } else {
        format!(
            "{} rule is drawn",
            call.args.get("style").unwrap_or("solid")
        )
    }
}
